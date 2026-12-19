use std::collections::HashMap;
use std::time::Instant;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211,
    IF_TYPE_SOFTWARE_LOOPBACK, MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetKind {
    Offline,
    Wifi,
    Ethernet,
    Other,
}

#[derive(Debug, Clone)]
pub struct CpuMetrics {
    pub usage_pct: f32,
}

impl Default for CpuMetrics {
    fn default() -> Self {
        Self { usage_pct: 0.0 }
    }
}

#[derive(Debug, Clone)]
pub struct MemoryMetrics {
    pub used_gb: f32,
    pub total_gb: f32,
    pub usage_pct: f32,
}

impl Default for MemoryMetrics {
    fn default() -> Self {
        Self {
            used_gb: 0.0,
            total_gb: 0.0,
            usage_pct: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct NetworkMetrics {
    pub kind: NetKind,
    pub down_bytes_per_sec: f64,
    pub up_bytes_per_sec: f64,
}

impl Default for NetworkMetrics {
    fn default() -> Self {
        Self {
            kind: NetKind::Offline,
            down_bytes_per_sec: 0.0,
            up_bytes_per_sec: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BatteryMetrics {
    pub has_battery: bool,
    pub is_charging: bool,
    pub percent: u8,
}

impl Default for BatteryMetrics {
    fn default() -> Self {
        Self {
            has_battery: false,
            is_charging: false,
            percent: 100,
        }
    }
}

pub struct SystemCollector {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    cpu_initialized: bool,
    last_cpu_pct: f32,

    prev_if_counters: HashMap<u64, (u64, u64)>,
    last_net_sample: Option<Instant>,
}

impl SystemCollector {
    pub fn new() -> Self {
        let mut s = Self {
            prev_idle: 0,
            prev_kernel: 0,
            prev_user: 0,
            cpu_initialized: false,
            last_cpu_pct: 0.0,
            prev_if_counters: HashMap::new(),
            last_net_sample: None,
        };
        let _ = s.sample_cpu();
        let _ = s.sample_network();
        s
    }

    #[inline]
    fn filetime_to_u64(ft: FILETIME) -> u64 {
        ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
    }

    pub fn sample_cpu(&mut self) -> CpuMetrics {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();

        let ok = unsafe {
            GetSystemTimes(
                Some(&mut idle as *mut FILETIME),
                Some(&mut kernel as *mut FILETIME),
                Some(&mut user as *mut FILETIME),
            )
            .is_ok()
        };

        if !ok {
            return CpuMetrics {
                usage_pct: self.last_cpu_pct,
            };
        }

        let idle_u = Self::filetime_to_u64(idle);
        let kernel_u = Self::filetime_to_u64(kernel);
        let user_u = Self::filetime_to_u64(user);

        if !self.cpu_initialized {
            self.prev_idle = idle_u;
            self.prev_kernel = kernel_u;
            self.prev_user = user_u;
            self.cpu_initialized = true;
            return CpuMetrics { usage_pct: 0.0 };
        }

        let d_idle = idle_u.saturating_sub(self.prev_idle);
        let d_kernel = kernel_u.saturating_sub(self.prev_kernel);
        let d_user = user_u.saturating_sub(self.prev_user);

        self.prev_idle = idle_u;
        self.prev_kernel = kernel_u;
        self.prev_user = user_u;

        let total = d_kernel.saturating_add(d_user);
        if total > 0 {
            let busy = total.saturating_sub(d_idle);
            let pct = ((busy as f64 / total as f64) * 100.0) as f32;
            self.last_cpu_pct = pct.clamp(0.0, 100.0);
        }

        CpuMetrics {
            usage_pct: self.last_cpu_pct,
        }
    }

    pub fn sample_memory(&self) -> MemoryMetrics {
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };

        if unsafe { GlobalMemoryStatusEx(&mut mem).is_ok() } && mem.ullTotalPhys > 0 {
            let total_bytes = mem.ullTotalPhys as f64;
            let avail_bytes = mem.ullAvailPhys as f64;
            let used_bytes = (total_bytes - avail_bytes).max(0.0);
            let gib = 1024.0 * 1024.0 * 1024.0;
            let used_gb = (used_bytes / gib) as f32;
            let total_gb = (total_bytes / gib) as f32;
            let usage_pct = ((used_bytes / total_bytes) * 100.0) as f32;
            MemoryMetrics {
                used_gb,
                total_gb,
                usage_pct: usage_pct.clamp(0.0, 100.0),
            }
        } else {
            MemoryMetrics::default()
        }
    }

    pub fn sample_battery(&self) -> BatteryMetrics {
        let mut sps = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut sps).is_ok() } {
            // BatteryFlag & 128 == No system battery; 255 == Unknown status
            let no_battery = (sps.BatteryFlag & 128) != 0 || sps.BatteryFlag == 255;
            if no_battery || sps.BatteryLifePercent == 255 {
                return BatteryMetrics {
                    has_battery: false,
                    is_charging: sps.ACLineStatus == 1,
                    percent: 100,
                };
            }
            let is_charging = sps.ACLineStatus == 1 || (sps.BatteryFlag & 8) != 0;
            BatteryMetrics {
                has_battery: true,
                is_charging,
                percent: sps.BatteryLifePercent.min(100),
            }
        } else {
            BatteryMetrics::default()
        }
    }

    pub fn sample_network(&mut self) -> NetworkMetrics {
        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        let status = unsafe { GetIfTable2(&mut table_ptr) };
        if status.is_err() || table_ptr.is_null() {
            return NetworkMetrics::default();
        }

        let now = Instant::now();
        let dt = self
            .last_net_sample
            .map(|prev| now.duration_since(prev).as_secs_f64())
            .unwrap_or(0.0);
        self.last_net_sample = Some(now);

        let mut kind = NetKind::Offline;
        let mut total_down_delta: u64 = 0;
        let mut total_up_delta: u64 = 0;
        let mut current_counters: HashMap<u64, (u64, u64)> = HashMap::new();

        unsafe {
            let count = (*table_ptr).NumEntries as usize;
            let rows = std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), count);

            for row in rows {
                if row.OperStatus != IfOperStatusUp {
                    continue;
                }
                if row.Type == IF_TYPE_SOFTWARE_LOOPBACK {
                    continue;
                }
                // Sanal filtre/NDIS ara katmanlarını çift saymamak için yalnızca donanım arayüzlerini
                // veya ana Wi-Fi / Ethernet adaptörlerini dikkate al.
                let is_wifi = row.Type == IF_TYPE_IEEE80211;
                let is_eth = row.Type == IF_TYPE_ETHERNET_CSMACD;
                if !is_wifi && !is_eth {
                    continue;
                }

                // Windows NDIS filtre sürücüleri aynı adaptörü birden çok satırda gösterebilir;
                // yalnızca gerçek fiziksel veya birincil bağdaştırıcıları (HardwareInterface bit 0) seç.
                let hw_flag = (row.InterfaceAndOperStatusFlags._bitfield & 0x01) != 0;
                let filter_flag = (row.InterfaceAndOperStatusFlags._bitfield & 0x02) != 0;
                if filter_flag {
                    continue;
                }
                if !hw_flag && (row.InOctets == 0 && row.OutOctets == 0) {
                    continue;
                }

                if is_wifi {
                    kind = NetKind::Wifi;
                } else if is_eth && kind != NetKind::Wifi {
                    kind = NetKind::Ethernet;
                } else if kind == NetKind::Offline {
                    kind = NetKind::Other;
                }

                // Fiziksel olmayan tünel kopyalarını önlemek için yalnızca HardwareInterface olanları
                // hız toplamına dahil et (VPN sanal ethernet varsa ve hw değilse atla).
                if !hw_flag {
                    continue;
                }

                let luid = row.InterfaceLuid.Value;
                let rx = row.InOctets;
                let tx = row.OutOctets;
                current_counters.insert(luid, (rx, tx));

                if let Some(&(prev_rx, prev_tx)) = self.prev_if_counters.get(&luid) {
                    if rx >= prev_rx {
                        total_down_delta = total_down_delta.saturating_add(rx - prev_rx);
                    }
                    if tx >= prev_tx {
                        total_up_delta = total_up_delta.saturating_add(tx - prev_tx);
                    }
                }
            }

            FreeMibTable(table_ptr as *const _);
        }

        self.prev_if_counters = current_counters;

        let (down_bps, up_bps) = if dt > 0.05 {
            (
                total_down_delta as f64 / dt,
                total_up_delta as f64 / dt,
            )
        } else {
            (0.0, 0.0)
        };

        NetworkMetrics {
            kind,
            down_bytes_per_sec: down_bps,
            up_bytes_per_sec: up_bps,
        }
    }
}

pub fn format_speed(bytes_per_sec: f64) -> String {
    let kb = bytes_per_sec / 1024.0;
    if kb < 1000.0 {
        if kb < 10.0 {
            format!("{:.1}K", kb)
        } else {
            format!("{:.0}K", kb)
        }
    } else {
        let mb = kb / 1024.0;
        format!("{:.1}M", mb)
    }
}

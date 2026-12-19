use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use windows::core::{GUID, PCWSTR};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::Devices::Bluetooth::{
    BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindNextDevice,
    BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS,
};
use windows::Win32::Foundation::{BOOL, HANDLE};
use windows::Win32::NetworkManagement::WiFi::{
    dot11_BSS_type_any, wlan_connection_mode_profile, WlanCloseHandle, WlanConnect, WlanDisconnect,
    WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList, WlanOpenHandle, WlanScan,
    DOT11_AUTH_ALGO_80211_OPEN, WLAN_AVAILABLE_NETWORK_CONNECTED,
    WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_AVAILABLE_NETWORK_LIST, WLAN_CONNECTION_PARAMETERS,
    WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

#[derive(Debug, Clone)]
pub struct WifiNetworkItem {
    pub ssid: String,
    pub profile_name: String,
    pub signal_quality: u32,
    pub connected: bool,
    pub saved: bool,
    pub secured: bool,
}

#[derive(Debug, Clone)]
pub struct WifiSnapshot {
    pub has_adapter: bool,
    pub radio_enabled: bool,
    pub connected_ssid: Option<String>,
    pub connected_signal: u32,
    pub networks: Vec<WifiNetworkItem>,
}

impl Default for WifiSnapshot {
    fn default() -> Self {
        Self {
            has_adapter: true,
            radio_enabled: true,
            connected_ssid: None,
            connected_signal: 0,
            networks: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BluetoothDeviceItem {
    pub name: String,
    pub connected: bool,
    pub paired: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BluetoothSnapshot {
    pub has_adapter: bool,
    pub radio_enabled: bool,
    pub connected_count: usize,
    pub devices: Vec<BluetoothDeviceItem>,
}

#[derive(Debug, Clone)]
pub enum ConnectivityCommand {
    RefreshNow,
    ScanWifi,
    SetWifiEnabled(bool),
    ConnectWifi {
        ssid: String,
        profile_name: String,
    },
    DisconnectWifi,
    SetBluetoothEnabled(bool),
}

pub struct ConnectivityProvider {
    wifi_state: Arc<Mutex<WifiSnapshot>>,
    bt_state: Arc<Mutex<BluetoothSnapshot>>,
    cmd_tx: Sender<ConnectivityCommand>,
}

impl ConnectivityProvider {
    pub fn spawn() -> Self {
        let wifi_state = Arc::new(Mutex::new(WifiSnapshot::default()));
        let bt_state = Arc::new(Mutex::new(BluetoothSnapshot::default()));
        let wifi_c = Arc::clone(&wifi_state);
        let bt_c = Arc::clone(&bt_state);
        let (cmd_tx, cmd_rx) = mpsc::channel::<ConnectivityCommand>();

        thread::Builder::new()
            .name("zebar-connectivity".to_string())
            .spawn(move || Self::worker_loop(wifi_c, bt_c, cmd_rx))
            .ok();

        Self {
            wifi_state,
            bt_state,
            cmd_tx,
        }
    }

    pub fn wifi_snapshot(&self) -> WifiSnapshot {
        self.wifi_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn bt_snapshot(&self) -> BluetoothSnapshot {
        self.bt_state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn send(&self, cmd: ConnectivityCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    fn worker_loop(
        wifi_state: Arc<Mutex<WifiSnapshot>>,
        bt_state: Arc<Mutex<BluetoothSnapshot>>,
        cmd_rx: Receiver<ConnectivityCommand>,
    ) {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }

        loop {
            let (wifi_radio, bt_radio) = query_radios();
            let wifi_snap = sample_wifi(wifi_radio.as_ref());
            let bt_snap = sample_bluetooth(bt_radio.as_ref());

            if let Ok(mut g) = wifi_state.lock() {
                *g = wifi_snap;
            }
            if let Ok(mut g) = bt_state.lock() {
                *g = bt_snap;
            }

            // Normalde her 4 saniyede bir hafifçe güncelle; kullanıcı butona bastığında anında uyan!
            match cmd_rx.recv_timeout(Duration::from_millis(4000)) {
                Ok(first_cmd) => {
                    Self::execute_command(first_cmd);
                    while let Ok(extra) = cmd_rx.try_recv() {
                        Self::execute_command(extra);
                    }
                    thread::sleep(Duration::from_millis(220));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn execute_command(cmd: ConnectivityCommand) {
        match cmd {
            ConnectivityCommand::RefreshNow => {}
            ConnectivityCommand::ScanWifi => {
                trigger_wlan_scan();
            }
            ConnectivityCommand::SetWifiEnabled(enable) => {
                set_radio_kind_state(RadioKind::WiFi, enable);
            }
            ConnectivityCommand::ConnectWifi { ssid, profile_name } => {
                if !profile_name.is_empty() {
                    connect_wlan_profile(&profile_name);
                } else {
                    // Kayıtlı şifresi olmayan yeni ağ: Windows'un yerel Wi-Fi şifre penceresini aç
                    open_uri("ms-availablenetwork:");
                    let _ = ssid;
                }
            }
            ConnectivityCommand::DisconnectWifi => {
                disconnect_wlan();
            }
            ConnectivityCommand::SetBluetoothEnabled(enable) => {
                set_radio_kind_state(RadioKind::Bluetooth, enable);
            }
        }
    }
}

pub fn open_uri(uri: &str) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let target: Vec<u16> = uri.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            PCWSTR(op.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn query_radios() -> (Option<bool>, Option<bool>) {
    let mut wifi_on: Option<bool> = None;
    let mut bt_on: Option<bool> = None;

    if let Ok(op) = Radio::GetRadiosAsync() {
        if let Ok(list) = op.get() {
            let count = list.Size().unwrap_or(0);
            for i in 0..count {
                if let Ok(radio) = list.GetAt(i) {
                    let kind = radio.Kind().unwrap_or(RadioKind::Other);
                    let is_on = radio.State().map(|s| s == RadioState::On).unwrap_or(false);
                    if kind == RadioKind::WiFi {
                        wifi_on = Some(wifi_on.unwrap_or(false) || is_on);
                    } else if kind == RadioKind::Bluetooth {
                        bt_on = Some(bt_on.unwrap_or(false) || is_on);
                    }
                }
            }
        }
    }

    (wifi_on, bt_on)
}

fn set_radio_kind_state(target_kind: RadioKind, enable: bool) {
    let desired = if enable {
        RadioState::On
    } else {
        RadioState::Off
    };
    if let Ok(op) = Radio::GetRadiosAsync() {
        if let Ok(list) = op.get() {
            let count = list.Size().unwrap_or(0);
            for i in 0..count {
                if let Ok(radio) = list.GetAt(i) {
                    if radio.Kind().unwrap_or(RadioKind::Other) == target_kind {
                        if let Ok(set_op) = radio.SetStateAsync(desired) {
                            let _ = set_op.get();
                        }
                    }
                }
            }
        }
    }
}

fn sample_bluetooth(bt_radio: Option<&bool>) -> BluetoothSnapshot {
    let Some(&enabled) = bt_radio else {
        return BluetoothSnapshot {
            has_adapter: false,
            radio_enabled: false,
            connected_count: 0,
            devices: Vec::new(),
        };
    };

    if !enabled {
        return BluetoothSnapshot {
            has_adapter: true,
            radio_enabled: false,
            connected_count: 0,
            devices: Vec::new(),
        };
    }

    let mut devices = Vec::new();
    unsafe {
        let search_params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: BOOL(1),
            fReturnRemembered: BOOL(1),
            fReturnUnknown: BOOL(0),
            fReturnConnected: BOOL(1),
            fIssueInquiry: BOOL(0), // Bekleme yapmadan anında önbellekten oku
            cTimeoutMultiplier: 0,
            hRadio: HANDLE::default(),
        };

        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };

        if let Ok(find_handle) = BluetoothFindFirstDevice(&search_params, &mut info) {
            loop {
                let len = info
                    .szName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(info.szName.len());
                let name = String::from_utf16_lossy(&info.szName[..len])
                    .trim()
                    .to_string();
                let connected = info.fConnected.as_bool();
                let paired = info.fRemembered.as_bool() || info.fAuthenticated.as_bool();

                if !name.is_empty() && (connected || paired) {
                    devices.push(BluetoothDeviceItem {
                        name,
                        connected,
                        paired,
                    });
                }

                info = BLUETOOTH_DEVICE_INFO {
                    dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                    ..Default::default()
                };
                if BluetoothFindNextDevice(find_handle, &mut info).is_err() {
                    break;
                }
            }
            let _ = BluetoothFindDeviceClose(find_handle);
        }
    }

    // Önce bağlı cihazlar, sonra alfabetik sıra
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let connected_count = devices.iter().filter(|d| d.connected).count();

    BluetoothSnapshot {
        has_adapter: true,
        radio_enabled: true,
        connected_count,
        devices,
    }
}

fn with_wlan_interfaces<F>(mut f: F) -> bool
where
    F: FnMut(HANDLE, &GUID),
{
    unsafe {
        let mut negotiated = 0u32;
        let mut handle = HANDLE::default();
        if WlanOpenHandle(2, None, &mut negotiated, &mut handle) != 0 || handle.is_invalid() {
            return false;
        }

        let mut if_list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        let mut any = false;
        if WlanEnumInterfaces(handle, None, &mut if_list) == 0 && !if_list.is_null() {
            let count = (*if_list).dwNumberOfItems as usize;
            let items = std::slice::from_raw_parts((*if_list).InterfaceInfo.as_ptr(), count);
            for item in items {
                any = true;
                f(handle, &item.InterfaceGuid);
            }
            WlanFreeMemory(if_list as *const _);
        }

        let _ = WlanCloseHandle(handle, None);
        any
    }
}

fn sample_wifi(wifi_radio: Option<&bool>) -> WifiSnapshot {
    let radio_enabled = wifi_radio.copied().unwrap_or(true);
    if !radio_enabled {
        return WifiSnapshot {
            has_adapter: wifi_radio.is_some(),
            radio_enabled: false,
            connected_ssid: None,
            connected_signal: 0,
            networks: Vec::new(),
        };
    }

    let mut by_ssid: HashMap<String, WifiNetworkItem> = HashMap::new();
    let mut connected_ssid: Option<String> = None;
    let mut connected_signal: u32 = 0;

    let has_if = with_wlan_interfaces(|handle, guid| unsafe {
        let mut net_list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
        if WlanGetAvailableNetworkList(handle, guid, 0, None, &mut net_list) == 0
            && !net_list.is_null()
        {
            let count = (*net_list).dwNumberOfItems as usize;
            let items = std::slice::from_raw_parts((*net_list).Network.as_ptr(), count);

            for net in items {
                let ssid_len = (net.dot11Ssid.uSSIDLength as usize).min(net.dot11Ssid.ucSSID.len());
                if ssid_len == 0 {
                    continue;
                }
                let ssid = String::from_utf8_lossy(&net.dot11Ssid.ucSSID[..ssid_len])
                    .trim()
                    .to_string();
                if ssid.is_empty() {
                    continue;
                }

                let prof_len = net
                    .strProfileName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(net.strProfileName.len());
                let profile_name = String::from_utf16_lossy(&net.strProfileName[..prof_len])
                    .trim()
                    .to_string();

                let is_connected = (net.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED) != 0;
                let is_saved = (net.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE) != 0
                    || !profile_name.is_empty();
                let secured = net.bSecurityEnabled.as_bool()
                    && net.dot11DefaultAuthAlgorithm != DOT11_AUTH_ALGO_80211_OPEN;
                let signal = net.wlanSignalQuality.min(100);

                if is_connected {
                    connected_ssid = Some(ssid.clone());
                    connected_signal = signal;
                }

                let candidate = WifiNetworkItem {
                    ssid: ssid.clone(),
                    profile_name,
                    signal_quality: signal,
                    connected: is_connected,
                    saved: is_saved,
                    secured,
                };

                // Aynı SSID birden çok girdi üretirse (kayıtlı profil + tarama sonucu) birleştir
                by_ssid
                    .entry(ssid)
                    .and_modify(|existing| {
                        existing.connected |= candidate.connected;
                        existing.saved |= candidate.saved;
                        existing.secured |= candidate.secured;
                        if existing.profile_name.is_empty() && !candidate.profile_name.is_empty() {
                            existing.profile_name = candidate.profile_name.clone();
                        }
                        if candidate.signal_quality > existing.signal_quality {
                            existing.signal_quality = candidate.signal_quality;
                        }
                    })
                    .or_insert(candidate);
            }

            WlanFreeMemory(net_list as *const _);
        }
    });

    let mut networks: Vec<WifiNetworkItem> = by_ssid.into_values().collect();
    networks.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.saved.cmp(&a.saved))
            .then_with(|| b.signal_quality.cmp(&a.signal_quality))
            .then_with(|| a.ssid.to_lowercase().cmp(&b.ssid.to_lowercase()))
    });
    networks.truncate(9);

    WifiSnapshot {
        has_adapter: has_if || wifi_radio.is_some(),
        radio_enabled,
        connected_ssid,
        connected_signal,
        networks,
    }
}

fn trigger_wlan_scan() {
    with_wlan_interfaces(|handle, guid| unsafe {
        let _ = WlanScan(handle, guid, None, None, None);
    });
}

fn connect_wlan_profile(profile_name: &str) {
    let prof_w: Vec<u16> = profile_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    with_wlan_interfaces(|handle, guid| unsafe {
        let params = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(prof_w.as_ptr()),
            pDot11Ssid: std::ptr::null_mut(),
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: dot11_BSS_type_any,
            dwFlags: 0,
        };
        let _ = WlanConnect(handle, guid, &params, None);
    });
}

fn disconnect_wlan() {
    with_wlan_interfaces(|handle, guid| unsafe {
        let _ = WlanDisconnect(handle, guid, None);
    });
}

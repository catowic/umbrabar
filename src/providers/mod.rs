pub mod audio_media;
pub mod connectivity;
pub mod system;
pub mod window_wm;

use crate::config::AppConfig;
use audio_media::{AudioController, MediaCommand, MediaMetrics, MediaProvider, VolumeMetrics};
use connectivity::{
    BluetoothSnapshot, ConnectivityCommand, ConnectivityProvider, WifiSnapshot,
};
use system::{BatteryMetrics, CpuMetrics, MemoryMetrics, NetworkMetrics, SystemCollector};
use window_wm::{
    cycle_keyboard_layout, format_turkish_clock, sample_foreground_window_and_keyboard,
    trigger_show_desktop, ActiveWindowMetrics, KeyboardMetrics, WmCommand, WorkspaceProvider,
    WorkspacesSnapshot,
};
use windows::Win32::Foundation::HWND;

#[derive(Debug, Clone, Default)]
pub struct BarSnapshot {
    pub workspaces: WorkspacesSnapshot,
    pub active_window: ActiveWindowMetrics,
    pub media: MediaMetrics,
    pub network: NetworkMetrics,
    pub wifi: WifiSnapshot,
    pub bluetooth: BluetoothSnapshot,
    pub cpu: CpuMetrics,
    pub memory: MemoryMetrics,
    pub battery: BatteryMetrics,
    pub volume: VolumeMetrics,
    pub keyboard: KeyboardMetrics,
    pub clock_text: String,
}

pub struct ProviderHub {
    sys: SystemCollector,
    media: Option<MediaProvider>,
    workspaces: WorkspaceProvider,
    connectivity: ConnectivityProvider,
    pub snapshot: BarSnapshot,
    pub clock_alt_mode: bool,
}

fn layout_uses_media(cfg: &AppConfig) -> bool {
    cfg.layout
        .left
        .iter()
        .chain(cfg.layout.center.iter())
        .chain(cfg.layout.right.iter())
        .any(|m| m.trim().eq_ignore_ascii_case("media"))
}

impl ProviderHub {
    pub fn new(cfg: &AppConfig) -> Self {
        let sys = SystemCollector::new();
        let media = if layout_uses_media(cfg) {
            Some(MediaProvider::spawn())
        } else {
            None
        };
        let workspaces = WorkspaceProvider::spawn(
            cfg.modules.workspaces.wm_mode.clone(),
            cfg.modules.workspaces.glazewm_ws_url.clone(),
        );
        let connectivity = ConnectivityProvider::spawn();

        Self {
            sys,
            media,
            workspaces,
            connectivity,
            snapshot: BarSnapshot::default(),
            clock_alt_mode: false,
        }
    }

    pub fn refresh_all(&mut self, bar_hwnd: HWND, ignore_hwnd: HWND, cfg: &AppConfig) {
        self.snapshot.cpu = self.sys.sample_cpu();
        self.snapshot.memory = self.sys.sample_memory();
        self.snapshot.network = self.sys.sample_network();
        self.snapshot.battery = self.sys.sample_battery();
        self.snapshot.volume = AudioController::sample();
        self.snapshot.wifi = self.connectivity.wifi_snapshot();
        self.snapshot.bluetooth = self.connectivity.bt_snapshot();
        self.snapshot.media = self
            .media
            .as_ref()
            .map(|m| m.snapshot())
            .unwrap_or_default();
        self.snapshot.workspaces = self.workspaces.snapshot();

        self.refresh_fast(bar_hwnd, ignore_hwnd, cfg);
    }

    /// Odaklanan pencere, klavye dili (TR/EN + Caps) ve saat gibi hızlı değişen alanları düşük maliyetle günceller.
    pub fn refresh_fast(&mut self, bar_hwnd: HWND, ignore_hwnd: HWND, cfg: &AppConfig) {
        let prev_hwnd = self.snapshot.active_window.last_valid_hwnd;
        let (win_metrics, kb_metrics) =
            sample_foreground_window_and_keyboard(bar_hwnd, ignore_hwnd, prev_hwnd);
        self.snapshot.active_window = win_metrics;
        self.snapshot.keyboard = kb_metrics;
        self.snapshot.workspaces = self.workspaces.snapshot();
        self.snapshot.wifi = self.connectivity.wifi_snapshot();
        self.snapshot.bluetooth = self.connectivity.bt_snapshot();
        self.snapshot.media = self
            .media
            .as_ref()
            .map(|m| m.snapshot())
            .unwrap_or_default();

        let tpl = if self.clock_alt_mode {
            &cfg.modules.clock.alt_format
        } else {
            &cfg.modules.clock.format
        };
        self.snapshot.clock_text = format_turkish_clock(tpl);
    }

    pub fn on_config_reloaded(&mut self, cfg: &AppConfig) {
        if layout_uses_media(cfg) && self.media.is_none() {
            self.media = Some(MediaProvider::spawn());
        } else if !layout_uses_media(cfg) {
            self.media = None;
            self.snapshot.media = MediaMetrics::default();
        }
        self.workspaces.send(WmCommand::UpdateConfig {
            wm_mode: cfg.modules.workspaces.wm_mode.clone(),
            glazewm_ws_url: cfg.modules.workspaces.glazewm_ws_url.clone(),
        });
    }

    pub fn media_command(&self, cmd: MediaCommand) {
        if let Some(ref m) = self.media {
            m.send(cmd);
        }
    }

    pub fn wm_command(&self, cmd: WmCommand) {
        self.workspaces.send(cmd);
    }

    pub fn connectivity_command(&self, cmd: ConnectivityCommand) {
        self.connectivity.send(cmd);
    }

    pub fn toggle_mute(&mut self) {
        if let Some(v) = AudioController::toggle_mute() {
            self.snapshot.volume = v;
        }
    }

    pub fn adjust_volume(&mut self, delta: i32) {
        if let Some(v) = AudioController::adjust_volume(delta) {
            self.snapshot.volume = v;
        }
    }

    pub fn set_volume_percent(&mut self, pct: u32) {
        if let Some(v) = AudioController::set_volume_percent(pct) {
            self.snapshot.volume = v;
        }
    }

    pub fn set_default_audio_device(&mut self, device_id: &str) {
        if let Some(v) = AudioController::set_default_device(device_id) {
            self.snapshot.volume = v;
        }
    }

    pub fn toggle_keyboard_layout(&self) {
        cycle_keyboard_layout(self.snapshot.active_window.last_valid_hwnd);
    }

    pub fn show_desktop(&self) {
        trigger_show_desktop();
    }

    #[allow(dead_code)]
    pub fn toggle_clock_mode(&mut self, cfg: &AppConfig) {
        self.clock_alt_mode = !self.clock_alt_mode;
        let tpl = if self.clock_alt_mode {
            &cfg.modules.clock.alt_format
        } else {
            &cfg.modules.clock.format
        };
        self.snapshot.clock_text = format_turkish_clock(tpl);
    }
}

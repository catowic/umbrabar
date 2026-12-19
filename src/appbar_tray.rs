use crate::config::AppConfig;
use std::fs;
use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, SHQueryUserNotificationState, ShellExecuteW, Shell_NotifyIconW, ABE_BOTTOM,
    ABE_TOP, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE,
    ABS_AUTOHIDE, APPBARDATA, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
    IsIconic, IsWindowVisible, IsZoomed, LoadIconW, SetWindowPos, ShowWindow, GWL_STYLE, GW_OWNER,
    HWND_NOTOPMOST, HWND_TOPMOST, IDI_APPLICATION, MONITORINFOF_PRIMARY, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOW, SW_SHOWNA, SW_SHOWNORMAL, WM_USER, WS_CAPTION,
};

pub const WM_APPBAR_CALLBACK: u32 = WM_USER + 101;
pub const WM_TRAY_CALLBACK: u32 = WM_USER + 102;

#[derive(Debug, Clone, Copy)]
pub struct BarGeometry {
    pub win_x: i32,
    pub win_y: i32,
    pub phys_w: i32,
    pub phys_h: i32,
    pub dpi: f32,
    pub scale: f32,
}

impl Default for BarGeometry {
    fn default() -> Self {
        Self {
            win_x: 0,
            win_y: 0,
            phys_w: 1280,
            phys_h: 30,
            dpi: 96.0,
            scale: 1.0,
        }
    }
}

#[derive(Default)]
pub struct AppBarController {
    pub registered: bool,
    pub syncing: bool,
}

impl AppBarController {
    pub fn sync_geometry(&mut self, hwnd: HWND, cfg: &AppConfig, visible: bool) -> BarGeometry {
        let dpi = query_window_dpi(hwnd);
        let scale = (dpi / 96.0).max(1.0);
        let (mon_rect, work_rect) = get_target_monitor_rects(cfg.bar.monitor);

        let margin_x_phys = (cfg.bar.margin_x as f32 * scale).round() as i32;
        let margin_y_phys = (cfg.bar.margin_y as f32 * scale).round() as i32;
        let phys_h = (cfg.bar.height as f32 * scale).round().max(18.0) as i32;
        let band_h = (phys_h + margin_y_phys * 2).max(phys_h);
        let is_bottom = cfg.bar.position.eq_ignore_ascii_case("bottom");

        if !visible {
            self.unregister(hwnd);
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            let base = if cfg.bar.reserve_space {
                mon_rect
            } else {
                work_rect
            };
            let phys_w = ((base.right - base.left) - margin_x_phys * 2).max(200);
            let win_x = base.left + margin_x_phys;
            let win_y = if is_bottom {
                base.bottom - margin_y_phys - phys_h
            } else {
                base.top + margin_y_phys
            };
            return BarGeometry {
                win_x,
                win_y,
                phys_w,
                phys_h,
                dpi,
                scale,
            };
        }

        let (band_rect, edge_used) = if cfg.bar.reserve_space {
            self.syncing = true;
            if !self.registered {
                let mut abd = APPBARDATA {
                    cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                    hWnd: hwnd,
                    uCallbackMessage: WM_APPBAR_CALLBACK,
                    ..Default::default()
                };
                unsafe {
                    if SHAppBarMessage(ABM_NEW, &mut abd) != 0 {
                        self.registered = true;
                    }
                }
            }

            let edge = if is_bottom { ABE_BOTTOM } else { ABE_TOP };
            let mut abd = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                hWnd: hwnd,
                uEdge: edge,
                rc: mon_rect,
                ..Default::default()
            };

            unsafe {
                SHAppBarMessage(ABM_QUERYPOS, &mut abd);
                if is_bottom {
                    abd.rc.top = abd.rc.bottom - band_h;
                } else {
                    abd.rc.bottom = abd.rc.top + band_h;
                }
                SHAppBarMessage(ABM_SETPOS, &mut abd);
            }
            self.syncing = false;
            (abd.rc, true)
        } else {
            self.unregister(hwnd);
            (work_rect, false)
        };

        let phys_w = ((band_rect.right - band_rect.left) - margin_x_phys * 2).max(200);
        let win_x = band_rect.left + margin_x_phys;
        let win_y = if edge_used {
            band_rect.top + ((band_rect.bottom - band_rect.top - phys_h) / 2)
        } else if is_bottom {
            band_rect.bottom - margin_y_phys - phys_h
        } else {
            band_rect.top + margin_y_phys
        };

        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNA);
            let z_order = if cfg.bar.always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            let _ = SetWindowPos(
                hwnd,
                z_order,
                win_x,
                win_y,
                phys_w,
                phys_h,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }

        BarGeometry {
            win_x,
            win_y,
            phys_w,
            phys_h,
            dpi,
            scale,
        }
    }

    pub fn unregister(&mut self, hwnd: HWND) {
        if self.registered {
            let mut abd = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                hWnd: hwnd,
                ..Default::default()
            };
            unsafe {
                SHAppBarMessage(ABM_REMOVE, &mut abd);
            }
            self.registered = false;
        }
    }
}

pub struct TaskbarController {
    original_state: usize,
    modified: bool,
    hidden_windows: bool,
}

impl TaskbarController {
    pub fn new() -> Self {
        let orig = Self::get_taskbar_appbar_state();
        Self {
            original_state: orig,
            modified: false,
            hidden_windows: false,
        }
    }

    fn find_primary_tray() -> Option<HWND> {
        let cls = to_wide("Shell_TrayWnd");
        unsafe {
            FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null())
                .ok()
                .filter(|h| !h.0.is_null())
        }
    }

    fn find_secondary_tray() -> Option<HWND> {
        let cls = to_wide("Shell_SecondaryTrayWnd");
        unsafe {
            FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null())
                .ok()
                .filter(|h| !h.0.is_null())
        }
    }

    fn get_taskbar_appbar_state() -> usize {
        let Some(tray) = Self::find_primary_tray() else {
            return 0;
        };
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: tray,
            ..Default::default()
        };
        unsafe { SHAppBarMessage(ABM_GETSTATE, &mut abd) }
    }

    fn set_taskbar_autohide(enable: bool) {
        let Some(tray) = Self::find_primary_tray() else {
            return;
        };
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: tray,
            lParam: LPARAM(if enable { ABS_AUTOHIDE as isize } else { 0 }),
            ..Default::default()
        };
        unsafe {
            SHAppBarMessage(ABM_SETSTATE, &mut abd);
        }
    }

    fn set_tray_visibility(show: bool) {
        let cmd = if show { SW_SHOW } else { SW_HIDE };
        unsafe {
            if let Some(primary) = Self::find_primary_tray() {
                let _ = ShowWindow(primary, cmd);
            }
            if let Some(secondary) = Self::find_secondary_tray() {
                let _ = ShowWindow(secondary, cmd);
            }
        }
    }

    pub fn apply_mode(&mut self, mode: &str) {
        match mode.trim().to_ascii_lowercase().as_str() {
            "auto_hide" | "autohide" => {
                if self.hidden_windows {
                    Self::set_tray_visibility(true);
                    self.hidden_windows = false;
                }
                Self::set_taskbar_autohide(true);
                self.modified = true;
            }
            "hidden" | "hide" => {
                Self::set_taskbar_autohide(true);
                Self::set_tray_visibility(false);
                self.modified = true;
                self.hidden_windows = true;
            }
            _ => {
                if self.modified {
                    self.restore();
                }
            }
        }
    }

    pub fn restore(&mut self) {
        if self.hidden_windows {
            Self::set_tray_visibility(true);
            self.hidden_windows = false;
        }
        if self.modified {
            let orig_autohide = (self.original_state & (ABS_AUTOHIDE as usize)) != 0;
            Self::set_taskbar_autohide(orig_autohide);
            self.modified = false;
        }
    }
}

impl Drop for TaskbarController {
    fn drop(&mut self) {
        self.restore();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowPresentationState {
    NormalBar,
    ClockOnly,
    HiddenFullscreen,
}

pub fn query_window_presentation_state(
    bar_hwnd: HWND,
    flyout_hwnd: HWND,
    last_valid_hwnd: isize,
    cfg: &AppConfig,
) -> WindowPresentationState {
    unsafe {
        if cfg.bar.hide_on_fullscreen {
            if let Ok(quns) = SHQueryUserNotificationState() {
                if quns == QUNS_RUNNING_D3D_FULL_SCREEN || quns == QUNS_PRESENTATION_MODE {
                    return WindowPresentationState::HiddenFullscreen;
                }
            }
        }

        let fg = GetForegroundWindow();
        let target = if fg.0.is_null()
            || fg == bar_hwnd
            || (!flyout_hwnd.0.is_null() && fg == flyout_hwnd)
        {
            HWND(last_valid_hwnd as *mut core::ffi::c_void)
        } else {
            fg
        };

        if target.0.is_null() || !IsWindowVisible(target).as_bool() || IsIconic(target).as_bool() {
            return WindowPresentationState::NormalBar;
        }

        let mut class_buf = [0u16; 128];
        let class_len = GetClassNameW(target, &mut class_buf) as usize;
        let class_name = String::from_utf16_lossy(&class_buf[..class_len]);
        if matches!(
            class_name.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "XamlExplorerHostIslandWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "MultitaskingViewFrame"
        ) {
            return WindowPresentationState::NormalBar;
        }

        let (target_mon_rect, _) = get_target_monitor_rects(cfg.bar.monitor);

        let fg_mon = MonitorFromWindow(target, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(fg_mon, &mut mi).as_bool() {
            return WindowPresentationState::NormalBar;
        }

        if mi.rcMonitor.left != target_mon_rect.left
            || mi.rcMonitor.top != target_mon_rect.top
            || mi.rcMonitor.right != target_mon_rect.right
            || mi.rcMonitor.bottom != target_mon_rect.bottom
        {
            return WindowPresentationState::NormalBar;
        }

        let mut wr = RECT::default();
        if GetWindowRect(target, &mut wr).is_err() {
            return WindowPresentationState::NormalBar;
        }

        let style = GetWindowLongW(target, GWL_STYLE) as u32;
        let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
        let is_zoomed = IsZoomed(target).as_bool();

        let covers_full_monitor = wr.left <= mi.rcMonitor.left
            && wr.top <= mi.rcMonitor.top
            && wr.right >= mi.rcMonitor.right
            && wr.bottom >= mi.rcMonitor.bottom;

        let is_normal_maximized_overhang =
            is_zoomed && has_caption && (wr.top < mi.rcMonitor.top || wr.left < mi.rcMonitor.left);

        if covers_full_monitor && !is_normal_maximized_overhang {
            if cfg.bar.hide_on_fullscreen {
                return WindowPresentationState::HiddenFullscreen;
            } else if !cfg.bar.reserve_space && cfg.bar.clock_only_when_maximized {
                return WindowPresentationState::ClockOnly;
            }
        }

        if !cfg.bar.reserve_space && cfg.bar.clock_only_when_maximized {
            let fills_work_area = wr.left <= mi.rcWork.left + 2
                && wr.top <= mi.rcWork.top + 2
                && wr.right >= mi.rcWork.right - 2
                && wr.bottom >= mi.rcWork.bottom - 2;

            let owner_zoomed = GetWindow(target, GW_OWNER)
                .ok()
                .filter(|h| !h.0.is_null() && IsWindowVisible(*h).as_bool())
                .map(|h| IsZoomed(h).as_bool())
                .unwrap_or(false);

            if is_zoomed || fills_work_area || owner_zoomed {
                return WindowPresentationState::ClockOnly;
            }
        }

        WindowPresentationState::NormalBar
    }
}

const RUN_REG_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_REG_VALUE: &str = "UmbraBar";
const LEGACY_RUN_REG_VALUE: &str = "zebar-rs";

pub fn is_startup_enabled() -> bool {
    let subkey_w = to_wide(RUN_REG_SUBKEY);
    let val_w = to_wide(RUN_REG_VALUE);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let mut dtype = REG_VALUE_TYPE::default();
        let mut size: u32 = 0;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut dtype),
            None,
            Some(&mut size),
        )
        .is_ok()
            && size > 2;
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn set_startup_enabled(enable: bool, config_path: &Path) -> bool {
    let subkey_w = to_wide(RUN_REG_SUBKEY);
    let val_w = to_wide(RUN_REG_VALUE);
    let legacy_w = to_wide(LEGACY_RUN_REG_VALUE);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_READ | KEY_SET_VALUE,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }

        // Eski zebar-rs başlangıç kaydı kalmışsa temizle
        let _ = RegDeleteValueW(hkey, PCWSTR(legacy_w.as_ptr()));

        let ok = if enable {
            let Ok(exe) = std::env::current_exe() else {
                let _ = RegCloseKey(hkey);
                return false;
            };
            let exe_clean = strip_unc_prefix(&exe);
            let cfg_abs =
                fs::canonicalize(config_path).unwrap_or_else(|_| config_path.to_path_buf());
            let cfg_clean = strip_unc_prefix(&cfg_abs);

            let cmd = format!("\"{}\" --config \"{}\"", exe_clean, cfg_clean);
            let cmd_w = to_wide(&cmd);
            let bytes = std::slice::from_raw_parts(
                cmd_w.as_ptr() as *const u8,
                cmd_w.len() * std::mem::size_of::<u16>(),
            );
            RegSetValueExW(hkey, PCWSTR(val_w.as_ptr()), 0, REG_SZ, Some(bytes)).is_ok()
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
            true
        };

        let _ = RegCloseKey(hkey);
        ok
    }
}

fn strip_unc_prefix(p: &Path) -> String {
    let s = p.to_string_lossy();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

fn query_window_dpi(hwnd: HWND) -> f32 {
    unsafe {
        let d = if !hwnd.0.is_null() {
            GetDpiForWindow(hwnd)
        } else {
            0
        };
        let dpi = if d > 0 { d } else { GetDpiForSystem() };
        if dpi > 0 {
            dpi as f32
        } else {
            96.0
        }
    }
}

struct MonitorEntry {
    is_primary: bool,
    mon_rect: RECT,
    work_rect: RECT,
}

unsafe extern "system" fn monitor_enum_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _lprc: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<MonitorEntry>);
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(hmon, &mut mi).as_bool() {
        let is_primary = (mi.dwFlags & MONITORINFOF_PRIMARY) != 0;
        list.push(MonitorEntry {
            is_primary,
            mon_rect: mi.rcMonitor,
            work_rect: mi.rcWork,
        });
    }
    BOOL(1)
}

pub fn get_target_monitor_rects(index: usize) -> (RECT, RECT) {
    let mut monitors: Vec<MonitorEntry> = Vec::new();
    unsafe {
        let ptr = &mut monitors as *mut Vec<MonitorEntry>;
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(monitor_enum_proc),
            LPARAM(ptr as isize),
        );
    }

    monitors.sort_by_key(|m| !m.is_primary);

    if let Some(m) = monitors.get(index).or_else(|| monitors.first()) {
        (m.mon_rect, m.work_rect)
    } else {
        let fallback = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        (fallback, fallback)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    ToggleVisibility,
    ToggleLayoutMode,
    TogglePosition,
    ToggleReserveSpace,
    ToggleFullscreenHide,
    ToggleMaximizedClockOnly,
    ToggleRunAtStartup,
    SetTaskbarMode(&'static str),
    SelectTheme(&'static str),
    OpenConfig,
    ReloadConfig,
    Exit,
}

pub fn load_embedded_app_icon() -> windows::Win32::UI::WindowsAndMessaging::HICON {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        //的资源 ID = 1 (assets/umbrabar.rc içinde tanımlı özel UmbraBar ikonu)
        LoadIconW(hinst, PCWSTR(1usize as *const u16))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default()
    }
}

pub struct TrayManager {
    added: bool,
}

impl TrayManager {
    pub fn new(hwnd: HWND) -> Self {
        let mut mgr = Self { added: false };
        mgr.add_icon(hwnd);
        mgr
    }

    fn add_icon(&mut self, hwnd: HWND) {
        unsafe {
            let icon = load_embedded_app_icon();
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_TRAY_CALLBACK,
                hIcon: icon,
                ..Default::default()
            };

            let tip = "UmbraBar — Saf Native Rust Durum Çubuğu";
            for (dst, src) in nid.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
                *dst = src;
            }

            if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                self.added = true;
            }
        }
    }

    pub fn remove(&mut self, hwnd: HWND) {
        if self.added {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                ..Default::default()
            };
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.added = false;
        }
    }
}

pub fn open_config_in_editor(path: &Path) {
    let op = to_wide("open");
    let file = to_wide(&path.to_string_lossy());
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            PCWSTR(op.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

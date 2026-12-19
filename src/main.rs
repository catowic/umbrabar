#![windows_subsystem = "windows"]

mod appbar_tray;
mod config;
mod providers;
mod ui;

use appbar_tray::{
    get_target_monitor_rects, is_startup_enabled, load_embedded_app_icon, open_config_in_editor,
    query_window_presentation_state, set_startup_enabled, AppBarController, BarGeometry,
    MenuAction, TaskbarController, TrayManager, WindowPresentationState, WM_APPBAR_CALLBACK,
    WM_TRAY_CALLBACK,
};
use chrono::Timelike;
use config::ConfigManager;
use providers::audio_media::MediaCommand;
use providers::connectivity::{open_uri, ConnectivityCommand};
use providers::window_wm::WmCommand;
use providers::ProviderHub;
use ui::flyout::{
    build_flyout_scene, FlyoutAction, FlyoutKind, FlyoutScene, FlyoutViewState,
};
use ui::layout::{build_scene, HitAction, RectF, SceneLayout};
use ui::renderer::D2DRenderer;

use std::cell::RefCell;
use std::fs;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::Shell::ABN_POSCHANGED;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
    GetMessageW, KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetCursor,
    SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW,
    CS_VREDRAW, CW_USEDEFAULT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, MA_NOACTIVATE, MSG,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP, WM_SETTINGCHANGE,
    WM_TIMER, WM_USER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

const WINDOW_CLASS_NAME: &str = "UmbraBarNativeWindowClass";
const FLYOUT_CLASS_NAME: &str = "UmbraBarFlyoutWindowClass";
const TIMER_FAST_ID: usize = 1;
const TIMER_METRICS_ID: usize = 2;
const WM_IPC_TOGGLE: u32 = WM_USER + 110;
const WM_IPC_RELOAD: u32 = WM_USER + 111;

struct AppState {
    hwnd: HWND,
    flyout_hwnd: HWND,
    cfg_mgr: ConfigManager,
    providers: ProviderHub,
    appbar: AppBarController,
    taskbar: TaskbarController,
    tray: TrayManager,
    renderer: D2DRenderer,
    flyout_renderer: D2DRenderer,
    geometry: BarGeometry,
    scene: SceneLayout,
    flyout_state: FlyoutViewState,
    flyout_scene: FlyoutScene,
    flyout_win_x: i32,
    flyout_win_y: i32,
    flyout_phys_w: i32,
    flyout_phys_h: i32,
    flyout_tracking_leave: bool,
    last_flyout_sec: u32,
    user_visible: bool,
    presentation_state: WindowPresentationState,
    hovered_hit_id: Option<usize>,
    tracking_mouse_leave: bool,
    current_metrics_interval_ms: u32,
}

impl AppState {
    #[inline]
    fn is_effectively_visible(&self) -> bool {
        self.user_visible && self.presentation_state != WindowPresentationState::HiddenFullscreen
    }

    fn sync_and_redraw(&mut self) {
        let vis = self.is_effectively_visible();
        if !vis
            && self.flyout_state.open.is_some()
            && self.flyout_state.open != Some(FlyoutKind::Settings)
        {
            self.close_flyout();
        }
        self.geometry = self
            .appbar
            .sync_geometry(self.hwnd, &self.cfg_mgr.config, vis);
        if vis {
            self.redraw();
        }
        if self.flyout_state.open.is_some() {
            self.redraw_flyout(false);
        }
    }

    fn redraw(&mut self) {
        if !self.is_effectively_visible() {
            return;
        }
        let palette = self.cfg_mgr.config.palette();
        let dip_w = self.geometry.phys_w as f32 / self.geometry.scale;
        let dip_h = self.geometry.phys_h as f32 / self.geometry.scale;
        let clock_only = self.presentation_state == WindowPresentationState::ClockOnly;

        self.scene = build_scene(
            &self.cfg_mgr.config,
            &palette,
            &self.providers.snapshot,
            &self.renderer,
            dip_w,
            dip_h,
            self.hovered_hit_id,
            clock_only,
            self.flyout_state.open,
        );

        self.renderer.render_and_present(
            self.hwnd,
            self.geometry.win_x,
            self.geometry.win_y,
            self.geometry.phys_w,
            self.geometry.phys_h,
            self.geometry.dpi,
            &self.scene,
        );
    }

    fn toggle_flyout(&mut self, kind: FlyoutKind, pill_rect: RectF) {
        if self.flyout_state.open == Some(kind) {
            self.close_flyout();
            return;
        }

        self.flyout_state.open = Some(kind);
        self.flyout_state.settings_screen_anchor = None;
        self.flyout_state.bar_user_visible = self.user_visible;
        self.flyout_state.hovered_id = None;
        self.flyout_state.dragging_volume = false;
        self.flyout_state.anchor_center_dip_x = pill_rect.x + pill_rect.w * 0.5;

        match kind {
            FlyoutKind::Calendar => {
                self.flyout_state.reset_calendar_to_today();
            }
            FlyoutKind::Wifi | FlyoutKind::Bluetooth => {
                self.providers
                    .connectivity_command(ConnectivityCommand::RefreshNow);
            }
            FlyoutKind::Volume => {
                self.providers
                    .refresh_all(self.hwnd, self.flyout_hwnd, &self.cfg_mgr.config);
            }
            FlyoutKind::Settings => {}
        }

        self.redraw();
        self.redraw_flyout(true);
    }

    fn open_settings_flyout(&mut self, from_tray: bool) {
        if self.flyout_state.open == Some(FlyoutKind::Settings) {
            self.close_flyout();
            return;
        }
        let mut pt = POINT::default();
        let _ = unsafe { GetCursorPos(&mut pt) };

        self.flyout_state.open = Some(FlyoutKind::Settings);
        self.flyout_state.settings_screen_anchor = Some((pt.x, pt.y, from_tray));
        self.flyout_state.bar_user_visible = self.user_visible;
        self.flyout_state.hovered_id = None;
        self.flyout_state.dragging_volume = false;

        self.redraw();
        self.redraw_flyout(true);
    }

    fn close_flyout(&mut self) {
        if self.flyout_state.open.take().is_some() {
            self.flyout_state.hovered_id = None;
            if self.flyout_state.dragging_volume {
                self.flyout_state.dragging_volume = false;
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
            unsafe {
                let _ = ShowWindow(self.flyout_hwnd, SW_HIDE);
            }
            self.redraw();
        }
    }

    fn redraw_flyout(&mut self, activate: bool) {
        let Some(kind) = self.flyout_state.open else {
            return;
        };
        if !self.is_effectively_visible() && kind != FlyoutKind::Settings {
            return;
        }

        self.flyout_state.bar_user_visible = self.user_visible;
        let palette = self.cfg_mgr.config.palette();
        self.flyout_scene = build_flyout_scene(
            kind,
            &self.flyout_state,
            &self.cfg_mgr.config,
            &palette,
            &self.providers.snapshot,
            &self.flyout_renderer,
        );
        self.flyout_state.slider_track_x = self.flyout_scene.slider_track_x;
        self.flyout_state.slider_track_w = self.flyout_scene.slider_track_w;

        let scale = self.geometry.scale;
        let fw = (self.flyout_scene.width_dip * scale).round().max(120.0) as i32;
        let fh = (self.flyout_scene.height_dip * scale).round().max(80.0) as i32;

        let (mon_rect, work_rect) = get_target_monitor_rects(self.cfg_mgr.config.bar.monitor);
        let gap_phys = (6.0 * scale).round() as i32;
        let is_bottom = self
            .cfg_mgr
            .config
            .bar
            .position
            .eq_ignore_ascii_case("bottom");

        let (fx, fy) = if kind == FlyoutKind::Settings {
            let (sx, sy, from_tray) =
                self.flyout_state
                    .settings_screen_anchor
                    .unwrap_or((self.geometry.win_x + 200, self.geometry.win_y + 30, false));
            let min_x = mon_rect.left + 8;
            let max_x = (mon_rect.right - fw - 8).max(min_x);
            let calc_x = (sx - fw / 2).clamp(min_x, max_x);

            let calc_y = if from_tray {
                let min_y = mon_rect.top + 8;
                let max_y = (work_rect.bottom - fh - 8).max(min_y);
                (sy - fh - 10).clamp(min_y, max_y)
            } else if is_bottom {
                self.geometry.win_y - fh - gap_phys
            } else {
                self.geometry.win_y + self.geometry.phys_h + gap_phys
            };
            (calc_x, calc_y)
        } else {
            let anchor_screen_x = self.geometry.win_x
                + (self.flyout_state.anchor_center_dip_x * scale).round() as i32;
            let min_x = work_rect.left + 8;
            let max_x = (work_rect.right - fw - 8).max(min_x);
            let calc_x = (anchor_screen_x - fw / 2).clamp(min_x, max_x);
            let calc_y = if is_bottom {
                self.geometry.win_y - fh - gap_phys
            } else {
                self.geometry.win_y + self.geometry.phys_h + gap_phys
            };
            (calc_x, calc_y)
        };

        self.flyout_win_x = fx;
        self.flyout_win_y = fy;
        self.flyout_phys_w = fw;
        self.flyout_phys_h = fh;

        self.flyout_renderer.render_and_present(
            self.flyout_hwnd,
            fx,
            fy,
            fw,
            fh,
            self.geometry.dpi,
            &self.flyout_scene.render_scene,
        );

        unsafe {
            if activate {
                let _ = ShowWindow(self.flyout_hwnd, SW_SHOW);
                let _ = SetWindowPos(
                    self.flyout_hwnd,
                    HWND_TOPMOST,
                    fx,
                    fy,
                    fw,
                    fh,
                    SWP_NOMOVE | SWP_NOSIZE,
                );
                let _ = SetForegroundWindow(self.flyout_hwnd);
            } else {
                let _ = SetWindowPos(
                    self.flyout_hwnd,
                    HWND_TOPMOST,
                    fx,
                    fy,
                    fw,
                    fh,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        }
    }

    fn apply_config_update(&mut self) {
        self.renderer.update_fonts(&self.cfg_mgr.config.font);
        self.flyout_renderer.update_fonts(&self.cfg_mgr.config.font);
        self.providers.on_config_reloaded(&self.cfg_mgr.config);
        self.taskbar
            .apply_mode(&self.cfg_mgr.config.bar.taskbar_mode);
        if self.cfg_mgr.config.bar.run_at_startup && !is_startup_enabled() {
            let _ = set_startup_enabled(true, &self.cfg_mgr.path);
        }
        self.presentation_state = query_window_presentation_state(
            self.hwnd,
            self.flyout_hwnd,
            self.providers.snapshot.active_window.last_valid_hwnd,
            &self.cfg_mgr.config,
        );

        let next_ms = self.cfg_mgr.config.bar.refresh_ms.clamp(250, 10_000);
        if next_ms != self.current_metrics_interval_ms {
            self.current_metrics_interval_ms = next_ms;
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_METRICS_ID, next_ms, None);
            }
        }

        self.providers
            .refresh_all(self.hwnd, self.flyout_hwnd, &self.cfg_mgr.config);
        self.sync_and_redraw();
    }

    fn hit_test(&self, phys_x: i32, phys_y: i32) -> Option<(usize, RectF, HitAction)> {
        let dip_x = phys_x as f32 / self.geometry.scale;
        let dip_y = phys_y as f32 / self.geometry.scale;
        for region in self.scene.hit_regions.iter().rev() {
            if region.rect.contains(dip_x, dip_y) {
                return Some((region.id, region.rect, region.action.clone()));
            }
        }
        None
    }

    fn flyout_hit_test(&self, phys_x: i32, phys_y: i32) -> Option<(usize, FlyoutAction)> {
        let dip_x = phys_x as f32 / self.geometry.scale;
        let dip_y = phys_y as f32 / self.geometry.scale;
        for region in self.flyout_scene.hits.iter().rev() {
            if region.rect.contains(dip_x, dip_y) {
                return Some((region.id, region.action.clone()));
            }
        }
        None
    }

    fn handle_left_click(&mut self, phys_x: i32, phys_y: i32) {
        let Some((_, rect, action)) = self.hit_test(phys_x, phys_y) else {
            self.close_flyout();
            return;
        };

        match action {
            HitAction::ToggleFlyout(kind) => {
                self.toggle_flyout(kind, rect);
            }
            HitAction::FocusWorkspace(id) => {
                self.close_flyout();
                self.providers.wm_command(WmCommand::FocusWorkspace(id));
            }
            HitAction::OpenTaskView => {
                self.close_flyout();
                self.providers.wm_command(WmCommand::OpenTaskView);
            }
            HitAction::CreateWindowsDesktop => {
                self.close_flyout();
                self.providers.wm_command(WmCommand::CreateWindowsDesktop);
            }
            HitAction::MediaPrev => {
                self.providers.media_command(MediaCommand::Previous);
            }
            HitAction::MediaPlayPause => {
                self.providers.media_command(MediaCommand::PlayPause);
                self.providers.snapshot.media.is_playing =
                    !self.providers.snapshot.media.is_playing;
                self.redraw();
            }
            HitAction::MediaNext => {
                self.providers.media_command(MediaCommand::Next);
            }
            HitAction::ToggleKeyboardLayout => {
                self.providers.toggle_keyboard_layout();
            }
            HitAction::ShowDesktop => {
                self.close_flyout();
                self.providers.show_desktop();
            }
        }
    }

    fn handle_middle_click(&mut self, phys_x: i32, phys_y: i32) {
        if let Some((_, _, HitAction::ToggleFlyout(FlyoutKind::Volume))) =
            self.hit_test(phys_x, phys_y)
        {
            self.providers.toggle_mute();
            self.redraw();
            if self.flyout_state.open == Some(FlyoutKind::Volume) {
                self.redraw_flyout(false);
            }
        }
    }

    fn handle_mouse_wheel(&mut self, phys_x: i32, phys_y: i32, wheel_delta: i16) {
        if let Some((_, _, HitAction::ToggleFlyout(FlyoutKind::Volume))) =
            self.hit_test(phys_x, phys_y)
        {
            let step = self.cfg_mgr.config.modules.volume.step.clamp(1, 25);
            let delta = if wheel_delta > 0 { step } else { -step };
            self.providers.adjust_volume(delta);
            self.redraw();
            if self.flyout_state.open == Some(FlyoutKind::Volume) {
                self.redraw_flyout(false);
            }
        }
    }

    fn update_volume_from_flyout_x(&mut self, phys_x: i32) {
        let dip_x = phys_x as f32 / self.geometry.scale;
        let track_w = self.flyout_state.slider_track_w.max(1.0);
        let ratio = ((dip_x - self.flyout_state.slider_track_x) / track_w).clamp(0.0, 1.0);
        let pct = (ratio * 100.0).round() as u32;
        if pct != self.providers.snapshot.volume.percent || self.providers.snapshot.volume.muted {
            self.providers.set_volume_percent(pct);
            self.redraw();
            self.redraw_flyout(false);
        }
    }

    fn handle_flyout_click(&mut self, phys_x: i32, phys_y: i32) {
        let Some((_, action)) = self.flyout_hit_test(phys_x, phys_y) else {
            return;
        };

        match action {
            FlyoutAction::CalendarPrevMonth => {
                self.flyout_state.shift_month(-1);
                self.redraw_flyout(false);
            }
            FlyoutAction::CalendarNextMonth => {
                self.flyout_state.shift_month(1);
                self.redraw_flyout(false);
            }
            FlyoutAction::CalendarToday => {
                self.flyout_state.reset_calendar_to_today();
                self.redraw_flyout(false);
            }
            FlyoutAction::VolumeToggleMute => {
                self.providers.toggle_mute();
                self.redraw();
                self.redraw_flyout(false);
            }
            FlyoutAction::VolumeSetPercent(pct) => {
                self.providers.set_volume_percent(pct);
                self.redraw();
                self.redraw_flyout(false);
            }
            FlyoutAction::VolumeStep(delta) => {
                self.providers.adjust_volume(delta);
                self.redraw();
                self.redraw_flyout(false);
            }
            FlyoutAction::VolumeSliderDrag => {
                self.flyout_state.dragging_volume = true;
                unsafe {
                    SetCapture(self.flyout_hwnd);
                }
                self.update_volume_from_flyout_x(phys_x);
            }
            FlyoutAction::SelectAudioDevice(dev_id) => {
                self.providers.set_default_audio_device(&dev_id);
                self.redraw();
                self.redraw_flyout(false);
            }
            FlyoutAction::OpenSoundSettings => {
                self.close_flyout();
                open_uri("ms-settings:sound");
            }
            FlyoutAction::OpenVolumeMixer => {
                self.close_flyout();
                open_uri("ms-settings:apps-volume");
            }
            FlyoutAction::ToggleBluetoothRadio(enable) => {
                self.providers.snapshot.bluetooth.radio_enabled = enable;
                if !enable {
                    self.providers.snapshot.bluetooth.connected_count = 0;
                }
                self.providers
                    .connectivity_command(ConnectivityCommand::SetBluetoothEnabled(enable));
                self.redraw();
                self.redraw_flyout(false);
            }
            FlyoutAction::RefreshBluetooth => {
                self.providers
                    .connectivity_command(ConnectivityCommand::RefreshNow);
            }
            FlyoutAction::OpenBluetoothSettings => {
                self.close_flyout();
                open_uri("ms-settings:bluetooth");
            }
            FlyoutAction::ToggleWifiRadio(enable) => {
                self.providers.snapshot.wifi.radio_enabled = enable;
                self.providers
                    .connectivity_command(ConnectivityCommand::SetWifiEnabled(enable));
                self.redraw();
                self.redraw_flyout(false);
            }
            FlyoutAction::ScanWifi => {
                self.providers
                    .connectivity_command(ConnectivityCommand::ScanWifi);
            }
            FlyoutAction::ConnectWifi { ssid, profile_name } => {
                let needs_password_ui = profile_name.is_empty();
                self.providers
                    .connectivity_command(ConnectivityCommand::ConnectWifi { ssid, profile_name });
                if needs_password_ui {
                    self.close_flyout();
                }
            }
            FlyoutAction::DisconnectWifi => {
                self.providers.snapshot.wifi.connected_ssid = None;
                self.providers
                    .connectivity_command(ConnectivityCommand::DisconnectWifi);
                self.redraw_flyout(false);
            }
            FlyoutAction::OpenWifiSettings => {
                self.close_flyout();
                open_uri("ms-settings:network-wifi");
            }
            FlyoutAction::Menu(menu_action) => {
                self.execute_menu_action(menu_action);
            }
        }
    }

    fn is_cursor_inside_bar(&self) -> bool {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt).is_err() } {
            return false;
        }
        pt.x >= self.geometry.win_x
            && pt.x <= (self.geometry.win_x + self.geometry.phys_w)
            && pt.y >= self.geometry.win_y
            && pt.y <= (self.geometry.win_y + self.geometry.phys_h)
    }

    fn execute_menu_action(&mut self, action: MenuAction) {
        match action {
            MenuAction::ToggleVisibility => {
                self.user_visible = !self.user_visible;
                self.sync_and_redraw();
            }
            MenuAction::ToggleLayoutMode => {
                let is_bar = self
                    .cfg_mgr
                    .config
                    .bar
                    .layout_mode
                    .eq_ignore_ascii_case("bar");
                let next = if is_bar { "island" } else { "bar" };
                self.cfg_mgr.config.bar.layout_mode = next.to_string();
                self.cfg_mgr
                    .update_key_in_file("layout_mode", &format!("\"{}\"", next));
                self.redraw();
                self.redraw_flyout(false);
            }
            MenuAction::TogglePosition => {
                let is_bottom = self
                    .cfg_mgr
                    .config
                    .bar
                    .position
                    .eq_ignore_ascii_case("bottom");
                let next = if is_bottom { "top" } else { "bottom" };
                self.cfg_mgr.config.bar.position = next.to_string();
                self.cfg_mgr
                    .update_key_in_file("position", &format!("\"{}\"", next));
                self.sync_and_redraw();
            }
            MenuAction::ToggleReserveSpace => {
                let next = !self.cfg_mgr.config.bar.reserve_space;
                self.cfg_mgr.config.bar.reserve_space = next;
                self.cfg_mgr
                    .update_key_in_file("reserve_space", if next { "true" } else { "false" });
                self.presentation_state = query_window_presentation_state(
                    self.hwnd,
                    self.flyout_hwnd,
                    self.providers.snapshot.active_window.last_valid_hwnd,
                    &self.cfg_mgr.config,
                );
                self.sync_and_redraw();
            }
            MenuAction::ToggleFullscreenHide => {
                let next = !self.cfg_mgr.config.bar.hide_on_fullscreen;
                self.cfg_mgr.config.bar.hide_on_fullscreen = next;
                self.cfg_mgr
                    .update_key_in_file("hide_on_fullscreen", if next { "true" } else { "false" });
                self.presentation_state = query_window_presentation_state(
                    self.hwnd,
                    self.flyout_hwnd,
                    self.providers.snapshot.active_window.last_valid_hwnd,
                    &self.cfg_mgr.config,
                );
                self.sync_and_redraw();
            }
            MenuAction::ToggleMaximizedClockOnly => {
                let next = !self.cfg_mgr.config.bar.clock_only_when_maximized;
                self.cfg_mgr.config.bar.clock_only_when_maximized = next;
                self.cfg_mgr.update_key_in_file(
                    "clock_only_when_maximized",
                    if next { "true" } else { "false" },
                );
                self.presentation_state = query_window_presentation_state(
                    self.hwnd,
                    self.flyout_hwnd,
                    self.providers.snapshot.active_window.last_valid_hwnd,
                    &self.cfg_mgr.config,
                );
                self.redraw();
                self.redraw_flyout(false);
            }
            MenuAction::ToggleRunAtStartup => {
                let next = !is_startup_enabled();
                if set_startup_enabled(next, &self.cfg_mgr.path) {
                    self.cfg_mgr.config.bar.run_at_startup = next;
                    self.cfg_mgr
                        .update_key_in_file("run_at_startup", if next { "true" } else { "false" });
                }
                self.redraw_flyout(false);
            }
            MenuAction::SetTaskbarMode(mode) => {
                self.cfg_mgr.config.bar.taskbar_mode = mode.to_string();
                self.cfg_mgr
                    .update_key_in_file("taskbar_mode", &format!("\"{}\"", mode));
                self.taskbar.apply_mode(mode);
                self.sync_and_redraw();
            }
            MenuAction::SelectTheme(preset) => {
                self.cfg_mgr.set_theme_preset(preset);
                self.redraw();
                self.redraw_flyout(false);
            }
            MenuAction::OpenConfig => {
                self.close_flyout();
                open_config_in_editor(&self.cfg_mgr.path);
            }
            MenuAction::ReloadConfig => {
                if self.cfg_mgr.force_reload() {
                    self.apply_config_update();
                }
            }
            MenuAction::Exit => unsafe {
                self.close_flyout();
                let _ = DestroyWindow(self.hwnd);
            },
        }
    }

    fn cleanup(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_FAST_ID);
            let _ = KillTimer(self.hwnd, TIMER_METRICS_ID);
            if !self.flyout_hwnd.0.is_null() {
                let _ = DestroyWindow(self.flyout_hwnd);
                self.flyout_hwnd = HWND::default();
            }
        }
        self.appbar.unregister(self.hwnd);
        self.taskbar.restore();
        self.tray.remove(self.hwnd);
    }
}

thread_local! {
    static APP_STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

fn run_cli_snapshot_dump(out_path: &str) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let cfg_mgr = ConfigManager::load_or_create();
    let mut hub = ProviderHub::new(&cfg_mgr.config);
    std::thread::sleep(Duration::from_millis(450));
    hub.refresh_all(HWND::default(), HWND::default(), &cfg_mgr.config);

    let s = &hub.snapshot;
    let report = format!(
        "config_path: {}\n\
         wm_backend: {:?}\n\
         workspaces_count: {}\n\
         active_window: {} ({})\n\
         cpu_pct: {:.1}%\n\
         memory: {:.2} / {:.2} GB ({:.1}%)\n\
         network: {:?} down={:.0} B/s up={:.0} B/s\n\
         wifi: radio={} ssid={:?} networks={}\n\
         bluetooth: adapter={} radio={} connected={} paired={}\n\
         battery: present={} charging={} pct={}%\n\
         volume: avail={} muted={} pct={}% dev='{}' outputs={}\n\
         clock: {}\n",
        cfg_mgr.path.display(),
        s.workspaces.backend,
        s.workspaces.items.len(),
        s.active_window.title,
        s.active_window.process_name,
        s.cpu.usage_pct,
        s.memory.used_gb,
        s.memory.total_gb,
        s.memory.usage_pct,
        s.network.kind,
        s.network.down_bytes_per_sec,
        s.network.up_bytes_per_sec,
        s.wifi.radio_enabled,
        s.wifi.connected_ssid,
        s.wifi.networks.len(),
        s.bluetooth.has_adapter,
        s.bluetooth.radio_enabled,
        s.bluetooth.connected_count,
        s.bluetooth.devices.len(),
        s.battery.has_battery,
        s.battery.is_charging,
        s.battery.percent,
        s.volume.available,
        s.volume.muted,
        s.volume.percent,
        s.volume.active_device_name,
        s.volume.devices.len(),
        s.clock_text,
    );
    let _ = fs::write(out_path, report);
    unsafe {
        CoUninitialize();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    for i in 0..args.len() {
        if args[i] == "--dump-snapshot" && i + 1 < args.len() {
            run_cli_snapshot_dump(&args[i + 1]);
            return;
        }
    }

    for arg in args.iter().skip(1) {
        if arg == "--enable-startup" {
            let mut cfg_mgr = ConfigManager::load_or_create();
            if set_startup_enabled(true, &cfg_mgr.path) {
                cfg_mgr.update_key_in_file("run_at_startup", "true");
            }
            return;
        } else if arg == "--disable-startup" {
            let mut cfg_mgr = ConfigManager::load_or_create();
            if set_startup_enabled(false, &cfg_mgr.path) {
                cfg_mgr.update_key_in_file("run_at_startup", "false");
            }
            return;
        }
    }

    let class_w: Vec<u16> = WINDOW_CLASS_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let flyout_class_w: Vec<u16> = FLYOUT_CLASS_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    for arg in args.iter().skip(1) {
        let ipc_msg = match arg.as_str() {
            "--quit" | "--exit" => Some(WM_CLOSE),
            "--toggle" => Some(WM_IPC_TOGGLE),
            "--reload" => Some(WM_IPC_RELOAD),
            _ => None,
        };
        if let Some(m) = ipc_msg {
            unsafe {
                if let Ok(existing) = FindWindowW(PCWSTR(class_w.as_ptr()), PCWSTR::null()) {
                    if !existing.0.is_null() {
                        let _ = PostMessageW(existing, m, WPARAM(0), LPARAM(0));
                    }
                }
            }
            return;
        }
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    unsafe {
        if let Ok(existing) = FindWindowW(PCWSTR(class_w.as_ptr()), PCWSTR::null()) {
            if !existing.0.is_null() {
                CoUninitialize();
                return;
            }
        }
    }

    let cfg_mgr = ConfigManager::load_or_create();
    if cfg_mgr.config.bar.run_at_startup && !is_startup_enabled() {
        let _ = set_startup_enabled(true, &cfg_mgr.path);
    }

    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();

        let app_icon = load_embedded_app_icon();

        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hIcon: app_icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(class_w.as_ptr()),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            CoUninitialize();
            return;
        }

        let flyout_wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(flyout_wnd_proc),
            hInstance: hinstance.into(),
            hIcon: app_icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(flyout_class_w.as_ptr()),
            ..Default::default()
        };
        if RegisterClassW(&flyout_wc) == 0 {
            CoUninitialize();
            return;
        }

        let title_w: Vec<u16> = "UmbraBar\0".encode_utf16().collect();
        let ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;

        let Ok(hwnd) = CreateWindowExW(
            ex_style,
            PCWSTR(class_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_POPUP,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            30,
            HWND::default(),
            None,
            hinstance,
            None,
        ) else {
            CoUninitialize();
            return;
        };

        let flyout_title_w: Vec<u16> = "UmbraBar-Flyout\0".encode_utf16().collect();
        let Ok(flyout_hwnd) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            PCWSTR(flyout_class_w.as_ptr()),
            PCWSTR(flyout_title_w.as_ptr()),
            WS_POPUP,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            320,
            300,
            HWND::default(),
            None,
            hinstance,
            None,
        ) else {
            let _ = DestroyWindow(hwnd);
            CoUninitialize();
            return;
        };

        let mut taskbar = TaskbarController::new();
        taskbar.apply_mode(&cfg_mgr.config.bar.taskbar_mode);

        let mut providers = ProviderHub::new(&cfg_mgr.config);
        providers.refresh_all(hwnd, flyout_hwnd, &cfg_mgr.config);

        let pres_state = query_window_presentation_state(
            hwnd,
            flyout_hwnd,
            providers.snapshot.active_window.last_valid_hwnd,
            &cfg_mgr.config,
        );

        let mut appbar = AppBarController::default();
        let geometry = appbar.sync_geometry(
            hwnd,
            &cfg_mgr.config,
            pres_state != WindowPresentationState::HiddenFullscreen,
        );

        let Ok(renderer) = D2DRenderer::new(&cfg_mgr.config.font, geometry.dpi) else {
            appbar.unregister(hwnd);
            taskbar.restore();
            let _ = DestroyWindow(flyout_hwnd);
            let _ = DestroyWindow(hwnd);
            CoUninitialize();
            return;
        };

        let Ok(flyout_renderer) = D2DRenderer::new(&cfg_mgr.config.font, geometry.dpi) else {
            appbar.unregister(hwnd);
            taskbar.restore();
            let _ = DestroyWindow(flyout_hwnd);
            let _ = DestroyWindow(hwnd);
            CoUninitialize();
            return;
        };

        let tray = TrayManager::new(hwnd);
        let metrics_ms = cfg_mgr.config.bar.refresh_ms.clamp(250, 10_000);

        let mut state = AppState {
            hwnd,
            flyout_hwnd,
            cfg_mgr,
            providers,
            appbar,
            taskbar,
            tray,
            renderer,
            flyout_renderer,
            geometry,
            scene: SceneLayout::default(),
            flyout_state: FlyoutViewState::default(),
            flyout_scene: FlyoutScene::default(),
            flyout_win_x: 0,
            flyout_win_y: 0,
            flyout_phys_w: 320,
            flyout_phys_h: 300,
            flyout_tracking_leave: false,
            last_flyout_sec: 99,
            user_visible: true,
            presentation_state: pres_state,
            hovered_hit_id: None,
            tracking_mouse_leave: false,
            current_metrics_interval_ms: metrics_ms,
        };
        state.redraw();

        APP_STATE.with(|cell| {
            *cell.borrow_mut() = Some(state);
        });

        let _ = SetTimer(hwnd, TIMER_FAST_ID, 250, None);
        let _ = SetTimer(hwnd, TIMER_METRICS_ID, metrics_ms, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        APP_STATE.with(|cell| {
            if let Some(mut st) = cell.borrow_mut().take() {
                st.cleanup();
            }
        });

        CoUninitialize();
    }
}

#[inline]
fn get_x_lparam(lp: LPARAM) -> i32 {
    (lp.0 & 0xFFFF) as i16 as i32
}

#[inline]
fn get_y_lparam(lp: LPARAM) -> i32 {
    ((lp.0 >> 16) & 0xFFFF) as i16 as i32
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),

        WM_TIMER => {
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                let Some(st) = opt.as_mut() else {
                    return;
                };

                if wparam.0 == TIMER_FAST_ID {
                    if st.cfg_mgr.check_hot_reload() {
                        st.apply_config_update();
                        return;
                    }

                    let prev_vis = st.is_effectively_visible();
                    let next_pres = query_window_presentation_state(
                        st.hwnd,
                        st.flyout_hwnd,
                        st.providers.snapshot.active_window.last_valid_hwnd,
                        &st.cfg_mgr.config,
                    );
                    let mut pres_changed = false;
                    if next_pres != st.presentation_state {
                        st.presentation_state = next_pres;
                        pres_changed = true;
                        if next_pres == WindowPresentationState::HiddenFullscreen {
                            st.close_flyout();
                        }
                        let now_vis = st.is_effectively_visible();
                        if now_vis != prev_vis {
                            st.sync_and_redraw();
                            return;
                        }
                    }

                    if !st.is_effectively_visible() {
                        return;
                    }

                    let prev_title = st.providers.snapshot.active_window.title.clone();
                    let prev_proc = st.providers.snapshot.active_window.process_name.clone();
                    let prev_kb = st.providers.snapshot.keyboard.layout_code.clone();
                    let prev_caps = st.providers.snapshot.keyboard.caps_lock;
                    let prev_clock = st.providers.snapshot.clock_text.clone();
                    let prev_media_title = st.providers.snapshot.media.title.clone();
                    let prev_media_play = st.providers.snapshot.media.is_playing;
                    let prev_media_has = st.providers.snapshot.media.has_session;
                    let prev_bt_on = st.providers.snapshot.bluetooth.radio_enabled;
                    let prev_bt_cnt = st.providers.snapshot.bluetooth.connected_count;
                    let prev_wifi_on = st.providers.snapshot.wifi.radio_enabled;
                    let prev_wifi_cnt = st.providers.snapshot.wifi.networks.len();
                    let prev_wifi_ssid = st.providers.snapshot.wifi.connected_ssid.clone();
                    let prev_ws_len = st.providers.snapshot.workspaces.items.len();
                    let prev_ws_focus = st
                        .providers
                        .snapshot
                        .workspaces
                        .items
                        .iter()
                        .position(|w| w.focused);

                    st.providers
                        .refresh_fast(st.hwnd, st.flyout_hwnd, &st.cfg_mgr.config);

                    let cur_ws_focus = st
                        .providers
                        .snapshot
                        .workspaces
                        .items
                        .iter()
                        .position(|w| w.focused);

                    let bt_changed = prev_bt_on != st.providers.snapshot.bluetooth.radio_enabled
                        || prev_bt_cnt != st.providers.snapshot.bluetooth.connected_count;
                    let wifi_changed = prev_wifi_on != st.providers.snapshot.wifi.radio_enabled
                        || prev_wifi_cnt != st.providers.snapshot.wifi.networks.len()
                        || prev_wifi_ssid != st.providers.snapshot.wifi.connected_ssid;

                    let changed = prev_title != st.providers.snapshot.active_window.title
                        || prev_proc != st.providers.snapshot.active_window.process_name
                        || prev_kb != st.providers.snapshot.keyboard.layout_code
                        || prev_caps != st.providers.snapshot.keyboard.caps_lock
                        || prev_clock != st.providers.snapshot.clock_text
                        || prev_media_title != st.providers.snapshot.media.title
                        || prev_media_play != st.providers.snapshot.media.is_playing
                        || prev_media_has != st.providers.snapshot.media.has_session
                        || prev_ws_len != st.providers.snapshot.workspaces.items.len()
                        || prev_ws_focus != cur_ws_focus
                        || bt_changed;

                    if changed || pres_changed {
                        st.redraw();
                    }

                    // Açık olan açılır paneli canlı güncelle (Takvimde saniye, Wi-Fi/Bluetooth değişimi)
                    match st.flyout_state.open {
                        Some(FlyoutKind::Calendar) => {
                            let sec = chrono::Local::now().second();
                            if sec != st.last_flyout_sec {
                                st.last_flyout_sec = sec;
                                st.redraw_flyout(false);
                            }
                        }
                        Some(FlyoutKind::Wifi) if wifi_changed => {
                            st.redraw_flyout(false);
                        }
                        Some(FlyoutKind::Bluetooth) if bt_changed => {
                            st.redraw_flyout(false);
                        }
                        _ => {}
                    }
                } else if wparam.0 == TIMER_METRICS_ID {
                    if st.is_effectively_visible() {
                        st.providers
                            .refresh_all(st.hwnd, st.flyout_hwnd, &st.cfg_mgr.config);
                        st.redraw();
                        if matches!(
                            st.flyout_state.open,
                            Some(FlyoutKind::Wifi | FlyoutKind::Bluetooth | FlyoutKind::Volume)
                        ) && !st.flyout_state.dragging_volume
                        {
                            st.redraw_flyout(false);
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_MOUSEMOVE => {
            let x = get_x_lparam(lparam);
            let y = get_y_lparam(lparam);

            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                let Some(st) = opt.as_mut() else {
                    return;
                };

                if !st.tracking_mouse_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    if TrackMouseEvent(&mut tme).is_ok() {
                        st.tracking_mouse_leave = true;
                    }
                }

                let next_hover = st.hit_test(x, y).map(|(id, _, _)| id);
                let cursor_id = if next_hover.is_some() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                if let Ok(cur) = LoadCursorW(None, cursor_id) {
                    let _ = SetCursor(cur);
                }

                if next_hover != st.hovered_hit_id {
                    st.hovered_hit_id = next_hover;
                    st.redraw();
                }
            });
            LRESULT(0)
        }

        WM_MOUSELEAVE => {
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                let Some(st) = opt.as_mut() else {
                    return;
                };
                st.tracking_mouse_leave = false;
                if st.hovered_hit_id.take().is_some() {
                    st.redraw();
                }
            });
            LRESULT(0)
        }

        WM_LBUTTONDOWN => {
            let x = get_x_lparam(lparam);
            let y = get_y_lparam(lparam);
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                if let Some(st) = opt.as_mut() {
                    st.handle_left_click(x, y);
                }
            });
            LRESULT(0)
        }

        WM_MBUTTONDOWN => {
            let x = get_x_lparam(lparam);
            let y = get_y_lparam(lparam);
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                if let Some(st) = opt.as_mut() {
                    st.handle_middle_click(x, y);
                }
            });
            LRESULT(0)
        }

        WM_RBUTTONUP => {
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                if let Some(st) = opt.as_mut() {
                    st.open_settings_flyout(false);
                }
            });
            LRESULT(0)
        }

        WM_MOUSEWHEEL => {
            let screen_x = get_x_lparam(lparam);
            let screen_y = get_y_lparam(lparam);
            let wheel_delta = ((wparam.0 >> 16) & 0xFFFF) as i16;

            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                if let Some(st) = opt.as_mut() {
                    let client_x = screen_x - st.geometry.win_x;
                    let client_y = screen_y - st.geometry.win_y;
                    st.handle_mouse_wheel(client_x, client_y, wheel_delta);
                }
            });
            LRESULT(0)
        }

        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                if let Some(st) = opt.as_mut() {
                    if !st.appbar.syncing {
                        st.sync_and_redraw();
                    }
                }
            });
            LRESULT(0)
        }

        WM_APPBAR_CALLBACK => {
            if wparam.0 as u32 == ABN_POSCHANGED {
                APP_STATE.with(|cell| {
                    let Ok(mut opt) = cell.try_borrow_mut() else {
                        return;
                    };
                    if let Some(st) = opt.as_mut() {
                        if !st.appbar.syncing {
                            st.sync_and_redraw();
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_TRAY_CALLBACK => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_RBUTTONUP {
                APP_STATE.with(|cell| {
                    let Ok(mut opt) = cell.try_borrow_mut() else {
                        return;
                    };
                    if let Some(st) = opt.as_mut() {
                        st.open_settings_flyout(true);
                    }
                });
            } else if event == WM_LBUTTONUP {
                APP_STATE.with(|cell| {
                    let Ok(mut opt) = cell.try_borrow_mut() else {
                        return;
                    };
                    if let Some(st) = opt.as_mut() {
                        st.user_visible = !st.user_visible;
                        st.sync_and_redraw();
                    }
                });
            }
            LRESULT(0)
        }

        WM_IPC_TOGGLE => {
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                if let Some(st) = opt.as_mut() {
                    st.user_visible = !st.user_visible;
                    st.sync_and_redraw();
                }
            });
            LRESULT(0)
        }

        WM_IPC_RELOAD => {
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                if let Some(st) = opt.as_mut() {
                    if st.cfg_mgr.force_reload() {
                        st.apply_config_update();
                    }
                }
            });
            LRESULT(0)
        }

        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }

        WM_DESTROY => {
            APP_STATE.with(|cell| {
                if let Some(mut st) = cell.borrow_mut().take() {
                    st.cleanup();
                }
            });
            PostQuitMessage(0);
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn flyout_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ACTIVATE => {
            let state = (wparam.0 & 0xFFFF) as u32;
            if state == WA_INACTIVE {
                APP_STATE.with(|cell| {
                    let Ok(mut opt) = cell.try_borrow_mut() else {
                        return;
                    };
                    if let Some(st) = opt.as_mut() {
                        // Kullanıcı üst bardaki bir modüle tıkladıysa bar kendi tıklama işleyicisinde yönetir;
                        // dışarıdaki herhangi bir uygulamaya veya masaüstüne tıkladıysa açılır paneli kapat!
                        if !st.is_cursor_inside_bar() {
                            st.close_flyout();
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize {
                APP_STATE.with(|cell| {
                    let Ok(mut opt) = cell.try_borrow_mut() else {
                        return;
                    };
                    if let Some(st) = opt.as_mut() {
                        st.close_flyout();
                    }
                });
            }
            LRESULT(0)
        }

        WM_MOUSEMOVE => {
            let x = get_x_lparam(lparam);
            let y = get_y_lparam(lparam);

            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                let Some(st) = opt.as_mut() else {
                    return;
                };

                if st.flyout_state.dragging_volume {
                    st.update_volume_from_flyout_x(x);
                    return;
                }

                if !st.flyout_tracking_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    if TrackMouseEvent(&mut tme).is_ok() {
                        st.flyout_tracking_leave = true;
                    }
                }

                let next_hover = st.flyout_hit_test(x, y).map(|(id, _)| id);
                let cursor_id = if next_hover.is_some() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                if let Ok(cur) = LoadCursorW(None, cursor_id) {
                    let _ = SetCursor(cur);
                }

                if next_hover != st.flyout_state.hovered_id {
                    st.flyout_state.hovered_id = next_hover;
                    st.redraw_flyout(false);
                }
            });
            LRESULT(0)
        }

        WM_MOUSELEAVE => {
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                let Some(st) = opt.as_mut() else {
                    return;
                };
                st.flyout_tracking_leave = false;
                if st.flyout_state.hovered_id.take().is_some() {
                    st.redraw_flyout(false);
                }
            });
            LRESULT(0)
        }

        WM_LBUTTONDOWN => {
            let x = get_x_lparam(lparam);
            let y = get_y_lparam(lparam);
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                if let Some(st) = opt.as_mut() {
                    st.handle_flyout_click(x, y);
                }
            });
            LRESULT(0)
        }

        WM_LBUTTONUP => {
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                if let Some(st) = opt.as_mut() {
                    if st.flyout_state.dragging_volume {
                        st.flyout_state.dragging_volume = false;
                        let _ = ReleaseCapture();
                    }
                }
            });
            LRESULT(0)
        }

        WM_MOUSEWHEEL => {
            let wheel_delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            APP_STATE.with(|cell| {
                let Ok(mut opt) = cell.try_borrow_mut() else {
                    return;
                };
                let Some(st) = opt.as_mut() else {
                    return;
                };
                match st.flyout_state.open {
                    Some(FlyoutKind::Volume) => {
                        let step = st.cfg_mgr.config.modules.volume.step.clamp(1, 25);
                        let delta = if wheel_delta > 0 { step } else { -step };
                        st.providers.adjust_volume(delta);
                        st.redraw();
                        st.redraw_flyout(false);
                    }
                    Some(FlyoutKind::Calendar) => {
                        st.flyout_state
                            .shift_month(if wheel_delta > 0 { -1 } else { 1 });
                        st.redraw_flyout(false);
                    }
                    _ => {}
                }
            });
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

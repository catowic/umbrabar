use chrono::{Datelike, Local, Timelike, Weekday};
use serde_json::Value;
use std::net::{SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL, VK_D, VK_LEFT, VK_LWIN, VK_RIGHT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, PostMessageW,
    WM_INPUTLANGCHANGEREQUEST,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WmBackendKind {
    GlazeWm,
    Komorebi,
    Windows,
}

impl WmBackendKind {
    pub fn badge_label(&self) -> &'static str {
        match self {
            WmBackendKind::GlazeWm => "GLAZE",
            WmBackendKind::Komorebi => "KOMO",
            WmBackendKind::Windows => "WIN",
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorkspaceItem {
    pub id: String,
    pub label: String,
    pub focused: bool,
    pub active_on_monitor: bool,
}

#[derive(Debug, Clone)]
pub struct WorkspacesSnapshot {
    pub backend: WmBackendKind,
    pub items: Vec<WorkspaceItem>,
    pub layout_hint: Option<String>,
}

impl Default for WorkspacesSnapshot {
    fn default() -> Self {
        Self {
            backend: WmBackendKind::Windows,
            items: vec![WorkspaceItem {
                id: "0".to_string(),
                label: "1".to_string(),
                focused: true,
                active_on_monitor: true,
            }],
            layout_hint: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum WmCommand {
    FocusWorkspace(String),
    CreateWindowsDesktop,
    OpenTaskView,
    UpdateConfig {
        wm_mode: String,
        glazewm_ws_url: String,
    },
}

pub struct WorkspaceProvider {
    state: Arc<Mutex<WorkspacesSnapshot>>,
    cmd_tx: Sender<WmCommand>,
}

impl WorkspaceProvider {
    pub fn spawn(wm_mode: String, glazewm_ws_url: String) -> Self {
        let initial = sample_windows_virtual_desktops();
        let state = Arc::new(Mutex::new(initial));
        let state_clone = Arc::clone(&state);
        let (cmd_tx, cmd_rx) = mpsc::channel::<WmCommand>();

        thread::Builder::new()
            .name("zebar-wm-worker".to_string())
            .spawn(move || Self::worker_loop(state_clone, cmd_rx, wm_mode, glazewm_ws_url))
            .ok();

        Self { state, cmd_tx }
    }

    pub fn snapshot(&self) -> WorkspacesSnapshot {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn send(&self, cmd: WmCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    fn worker_loop(
        state: Arc<Mutex<WorkspacesSnapshot>>,
        cmd_rx: Receiver<WmCommand>,
        mut wm_mode: String,
        mut glazewm_ws_url: String,
    ) {
        loop {
            // Bekleyen komutları işle
            while let Ok(cmd) = cmd_rx.try_recv() {
                Self::handle_command(cmd, &state, &mut wm_mode, &mut glazewm_ws_url);
            }

            let target_backend = resolve_backend(&wm_mode, &glazewm_ws_url);

            if target_backend == WmBackendKind::GlazeWm {
                // GlazeWM aktifken canlı WebSocket oturumunu çalıştır!
                Self::run_glazewm_session(&state, &cmd_rx, &mut wm_mode, &mut glazewm_ws_url);
                continue;
            }

            let snap = match target_backend {
                WmBackendKind::Komorebi => {
                    query_komorebi_workspaces().unwrap_or_else(sample_windows_virtual_desktops)
                }
                _ => sample_windows_virtual_desktops(),
            };

            if let Ok(mut guard) = state.lock() {
                *guard = snap;
            }

            match cmd_rx.recv_timeout(Duration::from_millis(650)) {
                Ok(cmd) => {
                    Self::handle_command(cmd, &state, &mut wm_mode, &mut glazewm_ws_url);
                    thread::sleep(Duration::from_millis(50));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn handle_command(
        cmd: WmCommand,
        state: &Arc<Mutex<WorkspacesSnapshot>>,
        wm_mode: &mut String,
        glazewm_ws_url: &mut String,
    ) {
        match cmd {
            WmCommand::UpdateConfig {
                wm_mode: m,
                glazewm_ws_url: u,
            } => {
                *wm_mode = m;
                *glazewm_ws_url = u;
            }
            WmCommand::OpenTaskView => {
                send_win_key_combo(&[VK_LWIN, VK_TAB]);
            }
            WmCommand::CreateWindowsDesktop => {
                send_win_key_combo(&[VK_CONTROL, VK_LWIN, VK_D]);
            }
            WmCommand::FocusWorkspace(target_id) => {
                let backend = state
                    .lock()
                    .map(|s| s.backend.clone())
                    .unwrap_or(WmBackendKind::Windows);
                match backend {
                    WmBackendKind::GlazeWm => {
                        let _ = Command::new("glazewm")
                            .args(["command", "focus", "--workspace", &target_id])
                            .creation_flags(CREATE_NO_WINDOW)
                            .spawn();
                    }
                    WmBackendKind::Komorebi => {
                        let _ = Command::new("komorebic")
                            .args(["focus-workspace", &target_id])
                            .creation_flags(CREATE_NO_WINDOW)
                            .spawn();
                    }
                    WmBackendKind::Windows => {
                        if let Ok(target_idx) = target_id.parse::< usize >() {
                            switch_windows_virtual_desktop(target_idx);
                        }
                    }
                }
            }
        }
    }

    fn run_glazewm_session(
        state: &Arc<Mutex<WorkspacesSnapshot>>,
        cmd_rx: &Receiver<WmCommand>,
        wm_mode: &mut String,
        glazewm_ws_url: &mut String,
    ) {
        let addr_str = glazewm_ws_url
            .trim_start_matches("ws://")
            .trim_end_matches('/');
        let Ok(sock_addr) = addr_str.parse::<SocketAddr>() else {
            thread::sleep(Duration::from_millis(1000));
            return;
        };

        let Ok(mut stream) = TcpStream::connect_timeout(&sock_addr, Duration::from_millis(150))
        else {
            thread::sleep(Duration::from_millis(800));
            return;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));

        if !perform_local_ws_handshake(&mut stream, addr_str) {
            thread::sleep(Duration::from_millis(800));
            return;
        }

        let mut ws = tungstenite::WebSocket::from_raw_socket(
            stream,
            tungstenite::protocol::Role::Client,
            None,
        );

        let _ = ws.send(tungstenite::Message::Text("query workspaces".into()));
        let _ = ws.send(tungstenite::Message::Text(
            "sub -e workspace_activated workspace_deactivated workspace_updated focus_changed tiling_direction_changed".into(),
        ));

        loop {
            // Kullanıcı tıklamalarını anında WebSocket üzerinden ilet
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    WmCommand::FocusWorkspace(name) => {
                        let msg = format!("command focus --workspace {}", name);
                        let _ = ws.send(tungstenite::Message::Text(msg));
                        let _ = ws.send(tungstenite::Message::Text("query workspaces".into()));
                    }
                    WmCommand::UpdateConfig {
                        wm_mode: m,
                        glazewm_ws_url: u,
                    } => {
                        let changed = *wm_mode != m || *glazewm_ws_url != u;
                        *wm_mode = m;
                        *glazewm_ws_url = u;
                        if changed {
                            return;
                        }
                    }
                    other => Self::handle_command(other, state, wm_mode, glazewm_ws_url),
                }
            }

            match ws.read() {
                Ok(tungstenite::Message::Text(txt)) => {
                    if let Ok(json) = serde_json::from_str::<Value>(&txt) {
                        let msg_type = json
                            .get("messageType")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        if msg_type == "event_subscription" {
                            // Olay geldiğinde güncel workspace listesini sorgula
                            let _ =
                                ws.send(tungstenite::Message::Text("query workspaces".into()));
                        } else if let Some(snap) = parse_glazewm_response(&json) {
                            if let Ok(mut guard) = state.lock() {
                                *guard = snap;
                            }
                        }
                    }
                }
                Ok(tungstenite::Message::Ping(p)) => {
                    let _ = ws.send(tungstenite::Message::Pong(p));
                }
                Ok(tungstenite::Message::Close(_)) => break,
                Ok(_) => {}
                Err(tungstenite::Error::Io(ref io_err))
                    if io_err.kind() == std::io::ErrorKind::WouldBlock
                        || io_err.kind() == std::io::ErrorKind::TimedOut => {}
                Err(_) => break,
            }
        }
    }
}

fn perform_local_ws_handshake(stream: &mut TcpStream, host: &str) -> bool {
    use std::io::{Read, Write};
    let req = format!(
        "GET / HTTP/1.1\r\n\
         Host: {}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n",
        host
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }

    // Sonraki WebSocket frame baytlarını tüketmemek için başlık sonuna (\r\n\r\n) kadar 1'er bayt oku
    let mut header = Vec::with_capacity(256);
    let mut byte = [0u8; 1];
    while header.len() < 4096 {
        match stream.read(&mut byte) {
            Ok(1) => {
                header.push(byte[0]);
                if header.ends_with(b"\r\n\r\n") {
                    let text = String::from_utf8_lossy(&header);
                    return text.starts_with("HTTP/1.1 101") || text.contains(" 101 ");
                }
            }
            _ => return false,
        }
    }
    false
}

fn parse_glazewm_response(json: &Value) -> Option<WorkspacesSnapshot> {
    let ws_arr = json
        .get("data")
        .and_then(|d| d.get("workspaces"))
        .and_then(|w| w.as_array())?;

    let mut items = Vec::with_capacity(ws_arr.len());
    for w in ws_arr {
        let name = w.get("name").and_then(|v| v.as_str())?.to_string();
        let display = w
            .get("displayName")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&name)
            .to_string();
        let focused = w
            .get("hasFocus")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let displayed = w
            .get("isDisplayed")
            .and_then(|v| v.as_bool())
            .unwrap_or(focused);

        items.push(WorkspaceItem {
            id: name,
            label: display,
            focused,
            active_on_monitor: displayed,
        });
    }

    if items.is_empty() {
        return None;
    }

    Some(WorkspacesSnapshot {
        backend: WmBackendKind::GlazeWm,
        items,
        layout_hint: None,
    })
}

fn resolve_backend(wm_mode: &str, glazewm_ws_url: &str) -> WmBackendKind {
    match wm_mode.to_ascii_lowercase().as_str() {
        "glazewm" => WmBackendKind::GlazeWm,
        "komorebi" => WmBackendKind::Komorebi,
        "windows" => WmBackendKind::Windows,
        _ => {
            let (has_glaze, has_komo) = detect_running_wms();
            if has_glaze || probe_glazewm_port(glazewm_ws_url) {
                WmBackendKind::GlazeWm
            } else if has_komo {
                WmBackendKind::Komorebi
            } else {
                WmBackendKind::Windows
            }
        }
    }
}

fn probe_glazewm_port(ws_url: &str) -> bool {
    let addr_str = ws_url.trim_start_matches("ws://").trim_end_matches('/');
    if let Ok(addr) = addr_str.parse::<SocketAddr>() {
        TcpStream::connect_timeout(&addr, Duration::from_millis(35)).is_ok()
    } else {
        false
    }
}

fn detect_running_wms() -> (bool, bool) {
    let mut glaze = false;
    let mut komo = false;

    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return (false, false);
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if exe.eq_ignore_ascii_case("glazewm.exe") {
                    glaze = true;
                } else if exe.eq_ignore_ascii_case("komorebi.exe") {
                    komo = true;
                }
                if glaze && komo {
                    break;
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }

    (glaze, komo)
}

fn query_komorebi_workspaces() -> Option<WorkspacesSnapshot> {
    let out = Command::new("komorebic")
        .arg("state")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }

    let json: Value = serde_json::from_slice(&out.stdout).ok()?;
    let monitor = json
        .get("monitors")?
        .get("elements")?
        .as_array()?
        .first()?;
    let ws_obj = monitor.get("workspaces")?;
    let focused_idx = ws_obj.get("focused").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let elements = ws_obj.get("elements")?.as_array()?;

    let mut items = Vec::with_capacity(elements.len());
    let mut layout_hint = None;

    for (idx, el) in elements.iter().enumerate() {
        let label = el
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| (idx + 1).to_string());
        let is_focused = idx == focused_idx;
        if is_focused {
            layout_hint = el
                .get("layout")
                .and_then(|l| l.get("Default"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_uppercase());
        }
        items.push(WorkspaceItem {
            id: idx.to_string(),
            label,
            focused: is_focused,
            active_on_monitor: is_focused,
        });
    }

    if items.is_empty() {
        return None;
    }

    Some(WorkspacesSnapshot {
        backend: WmBackendKind::Komorebi,
        items,
        layout_hint,
    })
}

fn read_reg_bytes(subkey: &str, value_name: &str) -> Option<Vec<u8>> {
    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let val_w: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();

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
            return None;
        }

        let mut data_type = REG_VALUE_TYPE::default();
        let mut size: u32 = 0;
        let query_len = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut data_type),
            None,
            Some(&mut size),
        );

        if query_len.is_err() || size == 0 {
            let _ = RegCloseKey(hkey);
            return None;
        }

        let mut buf = vec![0u8; size as usize];
        let res = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut data_type),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);

        if res.is_ok() {
            buf.truncate(size as usize);
            Some(buf)
        } else {
            None
        }
    }
}

fn format_guid_bytes(b: &[u8]) -> Option<String> {
    if b.len() != 16 {
        return None;
    }
    let d1 = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let d2 = u16::from_le_bytes([b[4], b[5]]);
    let d3 = u16::from_le_bytes([b[6], b[7]]);
    Some(format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        d1, d2, d3, b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    ))
}

fn read_desktop_custom_name(guid_bytes: &[u8]) -> Option<String> {
    let guid_str = format_guid_bytes(guid_bytes)?;
    let subkey = format!(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops\Desktops\{}",
        guid_str
    );
    let raw = read_reg_bytes(&subkey, "Name")?;
    if raw.len() < 2 {
        return None;
    }
    let u16s: Vec<u16> = raw
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&ch| ch != 0)
        .collect();
    let s = String::from_utf16_lossy(&u16s).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn sample_windows_virtual_desktops() -> WorkspacesSnapshot {
    let base_key = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
    let ids_raw = read_reg_bytes(base_key, "VirtualDesktopIDs").unwrap_or_default();
    let cur_raw = read_reg_bytes(base_key, "CurrentVirtualDesktop").unwrap_or_default();

    let count = ids_raw.len() / 16;
    if count == 0 {
        return WorkspacesSnapshot::default();
    }

    let mut current_idx = 0usize;
    if cur_raw.len() == 16 {
        for i in 0..count {
            if &ids_raw[i * 16..(i + 1) * 16] == cur_raw.as_slice() {
                current_idx = i;
                break;
            }
        }
    }

    let mut items = Vec::with_capacity(count);
    for i in 0..count {
        let guid_slice = &ids_raw[i * 16..(i + 1) * 16];
        let label = read_desktop_custom_name(guid_slice).unwrap_or_else(|| (i + 1).to_string());
        items.push(WorkspaceItem {
            id: i.to_string(),
            label,
            focused: i == current_idx,
            active_on_monitor: i == current_idx,
        });
    }

    WorkspacesSnapshot {
        backend: WmBackendKind::Windows,
        items,
        layout_hint: None,
    }
}

fn switch_windows_virtual_desktop(target_idx: usize) {
    let snap = sample_windows_virtual_desktops();
    let cur_idx = snap
        .items
        .iter()
        .position(|w| w.focused)
        .unwrap_or(0);

    if target_idx == cur_idx || target_idx >= snap.items.len() {
        return;
    }

    if target_idx > cur_idx {
        for _ in 0..(target_idx - cur_idx) {
            send_win_key_combo(&[VK_CONTROL, VK_LWIN, VK_RIGHT]);
            thread::sleep(Duration::from_millis(35));
        }
    } else {
        for _ in 0..(cur_idx - target_idx) {
            send_win_key_combo(&[VK_CONTROL, VK_LWIN, VK_LEFT]);
            thread::sleep(Duration::from_millis(35));
        }
    }
}

fn send_win_key_combo(keys: &[VIRTUAL_KEY]) {
    let mut inputs = Vec::with_capacity(keys.len() * 2);
    for &vk in keys {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    ..Default::default()
                },
            },
        });
    }
    for &vk in keys.iter().rev() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        });
    }

    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Windows "Masaüstünü Göster" (Win + D) geçişini tetikler.
pub fn trigger_show_desktop() {
    send_win_key_combo(&[VK_LWIN, VK_D]);
}

#[derive(Debug, Clone, Default)]
pub struct ActiveWindowMetrics {
    pub title: String,
    pub process_name: String,
    pub last_valid_hwnd: isize,
}

#[derive(Debug, Clone)]
pub struct KeyboardMetrics {
    pub layout_code: String,
    pub caps_lock: bool,
}

impl Default for KeyboardMetrics {
    fn default() -> Self {
        Self {
            layout_code: "TR".to_string(),
            caps_lock: false,
        }
    }
}

pub fn sample_foreground_window_and_keyboard(
    bar_hwnd: HWND,
    flyout_hwnd: HWND,
    prev_valid_hwnd: isize,
) -> (ActiveWindowMetrics, KeyboardMetrics) {
    unsafe {
        let fg = GetForegroundWindow();
        let target_hwnd = if fg.0.is_null() || fg == bar_hwnd || (!flyout_hwnd.0.is_null() && fg == flyout_hwnd) {
            HWND(prev_valid_hwnd as *mut core::ffi::c_void)
        } else {
            fg
        };

        // Caps Lock durumu
        let caps_lock = (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0;

        // Klavye dili: Ön plan pencere iş parçacığının aktif HKL düzenini oku
        let tid = if !target_hwnd.0.is_null() {
            GetWindowThreadProcessId(target_hwnd, None)
        } else {
            0
        };
        let hkl = GetKeyboardLayout(tid);
        let lang_id = (hkl.0 as usize) & 0xFFFF;
        let device_id = ((hkl.0 as usize) >> 16) & 0xFFFF;
        let primary_lang = lang_id & 0x03FF;

        let layout_code = match primary_lang {
            0x1F => {
                if device_id == 0xF014 {
                    "TR-F".to_string()
                } else {
                    "TR".to_string()
                }
            }
            0x09 => "EN".to_string(),
            0x07 => "DE".to_string(),
            0x0C => "FR".to_string(),
            0x19 => "RU".to_string(),
            0x0A => "ES".to_string(),
            0x10 => "IT".to_string(),
            0x11 => "JP".to_string(),
            0x12 => "KO".to_string(),
            0x04 => "ZH".to_string(),
            0x01 => "AR".to_string(),
            0x13 => "NL".to_string(),
            0x15 => "PL".to_string(),
            0x22 => "UA".to_string(),
            _ => format!("{:02X}", primary_lang),
        };

        let kb = KeyboardMetrics {
            layout_code,
            caps_lock,
        };

        if target_hwnd.0.is_null() {
            return (ActiveWindowMetrics::default(), kb);
        }

        // Masaüstü kabuk sınıflarını filtrele
        let mut class_buf = [0u16; 128];
        let class_len = GetClassNameW(target_hwnd, &mut class_buf) as usize;
        let class_name = String::from_utf16_lossy(&class_buf[..class_len]);
        if matches!(
            class_name.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return (
                ActiveWindowMetrics {
                    title: String::new(),
                    process_name: String::new(),
                    last_valid_hwnd: target_hwnd.0 as isize,
                },
                kb,
            );
        }

        let mut title_buf = [0u16; 512];
        let title_len = GetWindowTextW(target_hwnd, &mut title_buf) as usize;
        let title = String::from_utf16_lossy(&title_buf[..title_len])
            .trim()
            .to_string();

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(target_hwnd, Some(&mut pid));
        let process_name = query_friendly_process_name(pid);

        (
            ActiveWindowMetrics {
                title,
                process_name,
                last_valid_hwnd: target_hwnd.0 as isize,
            },
            kb,
        )
    }
}

pub fn cycle_keyboard_layout(last_valid_hwnd: isize) {
    unsafe {
        let target = if last_valid_hwnd != 0 {
            HWND(last_valid_hwnd as *mut core::ffi::c_void)
        } else {
            GetForegroundWindow()
        };
        if !target.0.is_null() {
            // INPUTLANGCHANGE_FORWARD = 0x0002, HKL_NEXT = 1
            let _ = PostMessageW(
                target,
                WM_INPUTLANGCHANGEREQUEST,
                WPARAM(0x0002),
                LPARAM(1),
            );
        }
    }
}

fn query_friendly_process_name(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);

        if !ok || len == 0 {
            return String::new();
        }

        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let stem = Path::new(&full)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");

        match stem.to_ascii_lowercase().as_str() {
            "code" => "VS Code".to_string(),
            "windowsterminal" => "Terminal".to_string(),
            "powershell" | "pwsh" => "PowerShell".to_string(),
            "cmd" => "CMD".to_string(),
            "explorer" => "Gezgin".to_string(),
            "msedge" => "Edge".to_string(),
            "chrome" => "Chrome".to_string(),
            "firefox" => "Firefox".to_string(),
            "brave" => "Brave".to_string(),
            "opera" => "Opera".to_string(),
            "zen" => "Zen".to_string(),
            "spotify" => "Spotify".to_string(),
            "discord" => "Discord".to_string(),
            "taskmgr" => "Görev Yöneticisi".to_string(),
            "applicationframehost" => String::new(),
            _ => {
                // İlk harfi büyüt
                let mut chars = stem.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            }
        }
    }
}

pub fn format_turkish_clock(template: &str) -> String {
    let now = Local::now();
    let day = format!("{:02}", now.day());
    let year = now.year().to_string();

    let (month_short, month_long) = match now.month() {
        1 => ("Oca", "Ocak"),
        2 => ("Şub", "Şubat"),
        3 => ("Mar", "Mart"),
        4 => ("Nis", "Nisan"),
        5 => ("May", "Mayıs"),
        6 => ("Haz", "Haziran"),
        7 => ("Tem", "Temmuz"),
        8 => ("Ağu", "Ağustos"),
        9 => ("Eyl", "Eylül"),
        10 => ("Eki", "Ekim"),
        11 => ("Kas", "Kasım"),
        12 => ("Ara", "Aralık"),
        _ => ("", ""),
    };

    let (weekday_short, weekday_long) = match now.weekday() {
        Weekday::Mon => ("Pzt", "Pazartesi"),
        Weekday::Tue => ("Sal", "Salı"),
        Weekday::Wed => ("Çar", "Çarşamba"),
        Weekday::Thu => ("Per", "Perşembe"),
        Weekday::Fri => ("Cum", "Cuma"),
        Weekday::Sat => ("Cmt", "Cumartesi"),
        Weekday::Sun => ("Paz", "Pazar"),
    };

    let hm = format!("{:02}:{:02}", now.hour(), now.minute());
    let hms = format!("{:02}:{:02}:{:02}", now.hour(), now.minute(), now.second());

    template
        .replace("{day}", &day)
        .replace("{month_short}", month_short)
        .replace("{month_long}", month_long)
        .replace("{year}", &year)
        .replace("{weekday_short}", weekday_short)
        .replace("{weekday_long}", weekday_long)
        .replace("{hm}", &hm)
        .replace("{hms}", &hms)
}

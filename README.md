<p align="center">
  <img src="assets/logo.png" width="136" alt="UmbraBar Logo" />
</p>

<h1 align="center">UmbraBar</h1>

<p align="center">
  <b>Ultra-lightweight (~8 MB RAM) native Windows 10/11 desktop status bar built in 100% pure Rust (Win32 + Direct2D + DirectWrite) — zero WebView2, zero Electron.</b>
</p>

<p align="center">
  <a href="https://github.com/catowic/umbrabar/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/catowic/umbrabar/build.yml?branch=main&style=flat-square&label=Build" alt="Build Status" /></a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D6?style=flat-square&logo=windows" alt="Windows" />
  <img src="https://img.shields.io/badge/Language-Rust-F74C00?style=flat-square&logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/RAM-~8%20MB-00E5FF?style=flat-square" alt="RAM" />
  <img src="https://img.shields.io/badge/License-MIT-A855F7?style=flat-square" alt="License" />
</p>

<p align="center">
  <b>English</b> · <a href="README.tr.md">🇹🇷 Türkçe Dokümantasyon</a>
</p>

---

## Why UmbraBar?

Most customizable Windows status bars embed Chromium/WebView2 or a full Python + Qt runtime just to draw a 30px bar at the top of your monitor. **UmbraBar** renders directly through Windows `Direct2D`, `DirectWrite`, and 32-bit premultiplied alpha `UpdateLayeredWindow` surfaces.

| Feature | **UmbraBar** | **Zebar** | **YASB** |
| :--- | :--- | :--- | :--- |
| **Engine** | Pure Native Rust (`Win32` + `Direct2D`) | Tauri + WebView2 (Chromium) | Python + PyQt6 |
| **Idle Private RAM** | **~8 MB** | ~150 – 250+ MB | ~75 – 120+ MB |
| **Idle CPU Usage** | **0.0%** | 0.2% – 1.5% | 0.2% – 1.0% |
| **Binary Size** | **~1.1 MB** (single `.exe`) | WebView2 runtime + bundle | Python runtime + Qt DLLs |
| **Built-in Native Flyouts** | **Calendar, Audio + Output Switcher, Wi-Fi, Bluetooth, Theme Settings** | Custom HTML/JS widgets | Widget popups |
| **Click-Through Floating Islands** | **Native per-pixel alpha hit-testing** | Multi-window / CSS | Window regions |
| **Fullscreen Game Auto-Hide** | **Built-in (0.00% overhead while hidden)** | Partial | Built-in |

---

## Highlights

- **Ultra-Low Footprint:** Uses **~8 MB Private RAM** and **0% idle CPU** with crisp Per-Monitor DPI-aware vector rendering.
- **Floating Click-Through Islands (`island`) & Full Bar (`bar`):**
  - In `island` mode, Left, Center, and Right module groups float as rounded pills while the transparent gaps (`alpha = 0`) between them remain **100% click-through** to windows underneath.
  - Dead-center clock layout solver guarantees the center clock never shifts or gets pushed off-center even when window titles or workspace lists grow long.
- **5 Built-in Theme-Matched Interactive Flyouts:**
  - **Calendar Flyout (`Left-click` Clock):** Live digital clock with seconds, month navigation (`‹` / `›` & mouse wheel), and a 6×7 monthly grid.
  - **Audio & Output Switcher Flyout (`Left-click` Volume):** Smooth draggable volume slider, quick percentage presets, mute toggle, and **1-click default playback device switching** (Speakers / Headphones) via native CoreAudio `IPolicyConfig`.
  - **Bluetooth Flyout (`Left-click` Bluetooth):** Native WinRT Radio **1-click Bluetooth ON/OFF toggle** plus paired & connected device list.
  - **Wi-Fi & Network Flyout (`Left-click` Network):** **1-click Wi-Fi ON/OFF toggle**, real-time `↓ / ↑` throughput, live WLAN scanning, and 1-click connect/disconnect for saved profiles.
  - **Live Theme-Colored Settings Menu (`Right-click` Bar or Tray icon):** Replaces the classic white Win32 menu with a Direct2D settings panel rendered in your active theme palette—switch themes, layouts, taskbar mode, AppBar space reservation, and Windows startup on the fly.
- **Smart Window, Maximized & Gaming Behavior:**
  - **Fullscreen Game & Video Auto-Hide (`hide_on_fullscreen = true`):** Completely suspends and hides the bar in DirectX/Vulkan exclusive or borderless fullscreen games, YouTube fullscreen, and `F11` browsers.
  - **Compact Maximized Mode (`clock_only_when_maximized = true`):** When `reserve_space = false` (so your screen work area isn't shrunk), maximizing a window automatically collapses side islands so browser tabs and `- □ ×` window buttons stay unobstructed while keeping **Clock + Show Desktop** accessible. Enabling `reserve_space = true` reserves dedicated AppBar space and keeps all modules visible at all times.
  - **Windows Taskbar Control:** Set the native Windows taskbar to `normal`, `auto_hide`, or `hidden` directly from UmbraBar (cleanly restored automatically when UmbraBar exits).
- **Window Manager Auto-Detection (`wm_mode = "auto"`):**
  - Works out of the box with **GlazeWM** (WebSocket `ws://127.0.0.1:6123`), **Komorebi** (`komorebic`), and standard **Windows 10/11 Virtual Desktops**.
- **Instant Hot-Reload:** Save `config.toml` and watch layout, colors, fonts, and modules update immediately without restarting.

---

## Installation

### Option 1: Standalone Installer (`umbrabar-setup.exe`) — *Recommended*
Download **`umbrabar-setup.exe`** from the [**Releases**](https://github.com/catowic/umbrabar/releases) page and run it. The custom dark-themed native Direct2D installer:
- Installs UmbraBar to `%LOCALAPPDATA%\Programs\UmbraBar` (no administrator privileges required),
- Creates Desktop & Start Menu shortcuts,
- Optionally enables **Launch at Windows startup**,
- Registers a clean uninstaller (`umbrabar-uninstall.exe`) under **Windows Settings → Apps → Installed Apps**.

You can also download **`umbrabar.exe`** directly from Releases for a zero-install portable setup.

### Option 2: Build from Source
Requirements: **Rust (MSVC toolchain)** and **Visual Studio C++ Build Tools (Windows 10/11 SDK)**.

```powershell
git clone https://github.com/catowic/umbrabar.git
cd umbrabar
.\build.ps1
```

This builds both:
- `target\release\umbrabar.exe` (main status bar binary)
- `target\release\umbrabar-setup.exe` (single-file GUI installer with embedded payload)

---

## CLI Controls

```powershell
umbrabar.exe --toggle           # Show / hide the bar
umbrabar.exe --reload           # Force reload config.toml immediately
umbrabar.exe --quit             # Gracefully exit (restores AppBar & Windows taskbar state)
umbrabar.exe --enable-startup   # Register UmbraBar to launch at Windows sign-in
umbrabar.exe --disable-startup  # Remove Windows sign-in startup entry
umbrabar.exe --config path.toml # Launch with a custom configuration file
```

---

## Configuration (`config.toml`)

UmbraBar resolves `config.toml` in the following order:
1. Custom path passed via `--config <path>` (or `-c <path>`)
2. `config.toml` next to `umbrabar.exe` (*Portable mode*)
3. `config.toml` in the current working directory
4. `%USERPROFILE%\.config\umbrabar\config.toml` (auto-created with documented English comments on first launch)

### Built-in Theme Presets
- `catppuccin-mocha` *(default)*
- `tokyo-night`
- `nord`
- `gruvbox-dark`
- `cyberpunk`
- `fluent-light`

Every color token (`bar_bg`, `bar_border`, `pill_bg`, `text_primary`, `accent`, per-module accents, etc.) can also be overridden individually under `[theme.colors]` using `#RRGGBB` or `#RRGGBBAA` hex codes. See [`config.toml`](config.toml) for the full configuration reference.

---

## License

Licensed under the [MIT License](LICENSE).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().trim_start_matches('#');
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::from_u8(r, g, b, 255))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Self::from_u8(r, g, b, a))
            }
            _ => None,
        }
    }

    pub const fn from_u8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedPalette {
    pub bar_bg: Rgba,
    pub bar_border: Rgba,
    pub pill_bg: Rgba,
    pub pill_hover_bg: Rgba,
    pub pill_active_bg: Rgba,
    pub text_primary: Rgba,
    pub text_muted: Rgba,
    pub text_on_accent: Rgba,
    pub accent: Rgba,
    pub accent_workspaces: Rgba,
    pub accent_window: Rgba,
    pub accent_media: Rgba,
    pub accent_network: Rgba,
    pub accent_cpu: Rgba,
    pub accent_memory: Rgba,
    pub accent_battery: Rgba,
    pub accent_volume: Rgba,
    pub accent_keyboard: Rgba,
    pub accent_clock: Rgba,
    pub warning: Rgba,
    pub critical: Rgba,
}

impl ResolvedPalette {
    pub fn from_preset(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "tokyo-night" | "tokyonight" => Self {
                bar_bg: Rgba::from_u8(26, 27, 38, 232),
                bar_border: Rgba::from_u8(65, 72, 104, 150),
                pill_bg: Rgba::from_u8(36, 40, 59, 215),
                pill_hover_bg: Rgba::from_u8(52, 59, 88, 235),
                pill_active_bg: Rgba::from_u8(122, 162, 247, 255),
                text_primary: Rgba::from_u8(192, 202, 245, 255),
                text_muted: Rgba::from_u8(120, 128, 166, 255),
                text_on_accent: Rgba::from_u8(22, 22, 30, 255),
                accent: Rgba::from_u8(122, 162, 247, 255),
                accent_workspaces: Rgba::from_u8(122, 162, 247, 255),
                accent_window: Rgba::from_u8(187, 154, 247, 255),
                accent_media: Rgba::from_u8(158, 206, 106, 255),
                accent_network: Rgba::from_u8(125, 207, 255, 255),
                accent_cpu: Rgba::from_u8(247, 118, 142, 255),
                accent_memory: Rgba::from_u8(224, 175, 104, 255),
                accent_battery: Rgba::from_u8(158, 206, 106, 255),
                accent_volume: Rgba::from_u8(187, 154, 247, 255),
                accent_keyboard: Rgba::from_u8(42, 195, 222, 255),
                accent_clock: Rgba::from_u8(122, 162, 247, 255),
                warning: Rgba::from_u8(224, 175, 104, 255),
                critical: Rgba::from_u8(247, 118, 142, 255),
            },
            "nord" => Self {
                bar_bg: Rgba::from_u8(46, 52, 64, 232),
                bar_border: Rgba::from_u8(76, 86, 106, 165),
                pill_bg: Rgba::from_u8(59, 66, 82, 220),
                pill_hover_bg: Rgba::from_u8(67, 76, 94, 240),
                pill_active_bg: Rgba::from_u8(136, 192, 208, 255),
                text_primary: Rgba::from_u8(236, 239, 244, 255),
                text_muted: Rgba::from_u8(163, 174, 194, 255),
                text_on_accent: Rgba::from_u8(46, 52, 64, 255),
                accent: Rgba::from_u8(136, 192, 208, 255),
                accent_workspaces: Rgba::from_u8(136, 192, 208, 255),
                accent_window: Rgba::from_u8(129, 161, 193, 255),
                accent_media: Rgba::from_u8(163, 190, 140, 255),
                accent_network: Rgba::from_u8(143, 188, 187, 255),
                accent_cpu: Rgba::from_u8(191, 97, 106, 255),
                accent_memory: Rgba::from_u8(235, 203, 139, 255),
                accent_battery: Rgba::from_u8(163, 190, 140, 255),
                accent_volume: Rgba::from_u8(180, 142, 173, 255),
                accent_keyboard: Rgba::from_u8(208, 135, 112, 255),
                accent_clock: Rgba::from_u8(136, 192, 208, 255),
                warning: Rgba::from_u8(235, 203, 139, 255),
                critical: Rgba::from_u8(191, 97, 106, 255),
            },
            "gruvbox-dark" | "gruvbox" => Self {
                bar_bg: Rgba::from_u8(40, 40, 40, 235),
                bar_border: Rgba::from_u8(80, 73, 69, 175),
                pill_bg: Rgba::from_u8(60, 56, 54, 225),
                pill_hover_bg: Rgba::from_u8(80, 73, 69, 240),
                pill_active_bg: Rgba::from_u8(250, 189, 47, 255),
                text_primary: Rgba::from_u8(235, 219, 178, 255),
                text_muted: Rgba::from_u8(168, 153, 132, 255),
                text_on_accent: Rgba::from_u8(40, 40, 40, 255),
                accent: Rgba::from_u8(250, 189, 47, 255),
                accent_workspaces: Rgba::from_u8(250, 189, 47, 255),
                accent_window: Rgba::from_u8(131, 165, 152, 255),
                accent_media: Rgba::from_u8(184, 187, 38, 255),
                accent_network: Rgba::from_u8(142, 192, 124, 255),
                accent_cpu: Rgba::from_u8(254, 128, 25, 255),
                accent_memory: Rgba::from_u8(211, 134, 155, 255),
                accent_battery: Rgba::from_u8(184, 187, 38, 255),
                accent_volume: Rgba::from_u8(131, 165, 152, 255),
                accent_keyboard: Rgba::from_u8(250, 189, 47, 255),
                accent_clock: Rgba::from_u8(254, 128, 25, 255),
                warning: Rgba::from_u8(250, 189, 47, 255),
                critical: Rgba::from_u8(251, 73, 52, 255),
            },
            "cyberpunk" => Self {
                bar_bg: Rgba::from_u8(13, 14, 24, 236),
                bar_border: Rgba::from_u8(0, 240, 255, 120),
                pill_bg: Rgba::from_u8(24, 26, 44, 225),
                pill_hover_bg: Rgba::from_u8(38, 42, 70, 242),
                pill_active_bg: Rgba::from_u8(0, 240, 255, 255),
                text_primary: Rgba::from_u8(235, 245, 255, 255),
                text_muted: Rgba::from_u8(130, 146, 176, 255),
                text_on_accent: Rgba::from_u8(10, 12, 20, 255),
                accent: Rgba::from_u8(0, 240, 255, 255),
                accent_workspaces: Rgba::from_u8(0, 240, 255, 255),
                accent_window: Rgba::from_u8(255, 42, 133, 255),
                accent_media: Rgba::from_u8(57, 255, 20, 255),
                accent_network: Rgba::from_u8(0, 240, 255, 255),
                accent_cpu: Rgba::from_u8(255, 42, 133, 255),
                accent_memory: Rgba::from_u8(252, 238, 10, 255),
                accent_battery: Rgba::from_u8(57, 255, 20, 255),
                accent_volume: Rgba::from_u8(189, 0, 255, 255),
                accent_keyboard: Rgba::from_u8(252, 238, 10, 255),
                accent_clock: Rgba::from_u8(0, 240, 255, 255),
                warning: Rgba::from_u8(252, 238, 10, 255),
                critical: Rgba::from_u8(255, 42, 133, 255),
            },
            "fluent-light" | "light" => Self {
                bar_bg: Rgba::from_u8(244, 246, 250, 236),
                bar_border: Rgba::from_u8(205, 212, 224, 190),
                pill_bg: Rgba::from_u8(255, 255, 255, 225),
                pill_hover_bg: Rgba::from_u8(230, 235, 245, 245),
                pill_active_bg: Rgba::from_u8(0, 103, 192, 255),
                text_primary: Rgba::from_u8(28, 32, 42, 255),
                text_muted: Rgba::from_u8(98, 108, 126, 255),
                text_on_accent: Rgba::from_u8(255, 255, 255, 255),
                accent: Rgba::from_u8(0, 103, 192, 255),
                accent_workspaces: Rgba::from_u8(0, 103, 192, 255),
                accent_window: Rgba::from_u8(88, 86, 214, 255),
                accent_media: Rgba::from_u8(16, 124, 65, 255),
                accent_network: Rgba::from_u8(0, 120, 212, 255),
                accent_cpu: Rgba::from_u8(196, 43, 28, 255),
                accent_memory: Rgba::from_u8(154, 103, 0, 255),
                accent_battery: Rgba::from_u8(16, 124, 65, 255),
                accent_volume: Rgba::from_u8(116, 77, 169, 255),
                accent_keyboard: Rgba::from_u8(0, 103, 192, 255),
                accent_clock: Rgba::from_u8(0, 103, 192, 255),
                warning: Rgba::from_u8(184, 110, 0, 255),
                critical: Rgba::from_u8(196, 43, 28, 255),
            },
            // Default: Catppuccin Mocha
            _ => Self {
                bar_bg: Rgba::from_u8(30, 30, 46, 232),
                bar_border: Rgba::from_u8(88, 91, 112, 140),
                pill_bg: Rgba::from_u8(49, 50, 68, 215),
                pill_hover_bg: Rgba::from_u8(69, 71, 90, 238),
                pill_active_bg: Rgba::from_u8(137, 180, 250, 255),
                text_primary: Rgba::from_u8(205, 214, 244, 255),
                text_muted: Rgba::from_u8(147, 153, 178, 255),
                text_on_accent: Rgba::from_u8(17, 17, 27, 255),
                accent: Rgba::from_u8(137, 180, 250, 255),
                accent_workspaces: Rgba::from_u8(137, 180, 250, 255),
                accent_window: Rgba::from_u8(203, 166, 247, 255),
                accent_media: Rgba::from_u8(166, 227, 161, 255),
                accent_network: Rgba::from_u8(137, 220, 235, 255),
                accent_cpu: Rgba::from_u8(243, 139, 168, 255),
                accent_memory: Rgba::from_u8(250, 179, 135, 255),
                accent_battery: Rgba::from_u8(166, 227, 161, 255),
                accent_volume: Rgba::from_u8(203, 166, 247, 255),
                accent_keyboard: Rgba::from_u8(249, 226, 175, 255),
                accent_clock: Rgba::from_u8(180, 190, 254, 255),
                warning: Rgba::from_u8(249, 226, 175, 255),
                critical: Rgba::from_u8(243, 139, 168, 255),
            },
        }
    }

    pub fn apply_overrides(&mut self, c: &ColorOverrides) {
        let apply = |target: &mut Rgba, opt: &Option<String>| {
            if let Some(hex) = opt {
                if let Some(parsed) = Rgba::from_hex(hex) {
                    *target = parsed;
                }
            }
        };
        apply(&mut self.bar_bg, &c.bar_bg);
        apply(&mut self.bar_border, &c.bar_border);
        apply(&mut self.pill_bg, &c.pill_bg);
        apply(&mut self.pill_hover_bg, &c.pill_hover_bg);
        apply(&mut self.pill_active_bg, &c.pill_active_bg);
        apply(&mut self.text_primary, &c.text_primary);
        apply(&mut self.text_muted, &c.text_muted);
        apply(&mut self.text_on_accent, &c.text_on_accent);
        apply(&mut self.accent, &c.accent);
        apply(&mut self.accent_workspaces, &c.accent_workspaces);
        apply(&mut self.accent_window, &c.accent_window);
        apply(&mut self.accent_media, &c.accent_media);
        apply(&mut self.accent_network, &c.accent_network);
        apply(&mut self.accent_cpu, &c.accent_cpu);
        apply(&mut self.accent_memory, &c.accent_memory);
        apply(&mut self.accent_battery, &c.accent_battery);
        apply(&mut self.accent_volume, &c.accent_volume);
        apply(&mut self.accent_keyboard, &c.accent_keyboard);
        apply(&mut self.accent_clock, &c.accent_clock);
        apply(&mut self.warning, &c.warning);
        apply(&mut self.critical, &c.critical);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub bar: BarConfig,
    pub font: FontConfig,
    pub layout: LayoutConfig,
    pub theme: ThemeConfig,
    pub modules: ModulesConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            bar: BarConfig::default(),
            font: FontConfig::default(),
            layout: LayoutConfig::default(),
            theme: ThemeConfig::default(),
            modules: ModulesConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn palette(&self) -> ResolvedPalette {
        let mut p = ResolvedPalette::from_preset(&self.theme.preset);
        p.apply_overrides(&self.theme.colors);
        p
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BarConfig {
    /// "top" veya "bottom"
    pub position: String,
    /// "island" (Zebar tarzı 3 yüzen ada, araları tıklanabilir şeffaf) veya "bar" (tek parça çubuk)
    pub layout_mode: String,
    /// Mantıksal piksel yüksekliği (DPI ile otomatik ölçeklenir)
    pub height: u32,
    /// Ekran sol/sağ kenar boşluğu
    pub margin_x: i32,
    /// Ekran üst/alt kenar boşluğu
    pub margin_y: i32,
    /// Ada / Bar köşe yuvarlaklığı
    pub corner_radius: f32,
    /// İç modül hapı (pill) köşe yuvarlaklığı
    pub pill_radius: f32,
    /// Modüller arası boşluk
    pub module_gap: f32,
    /// Ada içi kenar dolgusu
    pub island_padding_x: f32,
    pub island_padding_y: f32,
    /// Modül içi yatay dolgu
    pub pill_padding_x: f32,
    /// Windows AppBar olarak ekran çalışma alanını daralt (varsayılan: false, ekran çözünürlüğünü/alanını değiştirmez)
    pub reserve_space: bool,
    /// Tam ekran oyunlarda ve tam ekran video/programlarda çubuğu otomatik gizle
    pub hide_on_fullscreen: bool,
    /// Pencere büyütüldüğünde (reserve_space = false iken) sekmeleri kapatmamak için sade moda geç
    pub clock_only_when_maximized: bool,
    /// Sade modda (pencereli tam ekran & reserve_space = false) ortada kalacak modüller
    pub maximized_modules: Vec<String>,
    /// Windows açılışında otomatik başlat (HKCU\...\Run kaydı)
    pub run_at_startup: bool,
    /// Windows Görev Çubuğu davranışı: "normal", "auto_hide" veya "hidden"
    pub taskbar_mode: String,
    /// Her zaman üstte tut
    pub always_on_top: bool,
    /// Monitör indeksi (0 = birincil monitör)
    pub monitor: usize,
    /// Sistem metriklerinin yenilenme süresi (ms)
    pub refresh_ms: u32,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            position: "top".to_string(),
            layout_mode: "island".to_string(),
            height: 30,
            margin_x: 8,
            margin_y: 4,
            corner_radius: 9.0,
            pill_radius: 6.5,
            module_gap: 5.0,
            island_padding_x: 5.0,
            island_padding_y: 3.5,
            pill_padding_x: 8.0,
            reserve_space: false,
            hide_on_fullscreen: true,
            clock_only_when_maximized: true,
            maximized_modules: vec!["clock".to_string(), "show_desktop".to_string()],
            run_at_startup: false,
            taskbar_mode: "normal".to_string(),
            always_on_top: true,
            monitor: 0,
            refresh_ms: 1000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FontConfig {
    pub family: String,
    pub mono_family: String,
    pub icon_family: String,
    pub size: f32,
    pub weight: String,
}

impl Default for FontConfig {
    fn default() -> Self {
        Self {
            family: "Segoe UI".to_string(),
            mono_family: "Cascadia Mono".to_string(),
            icon_family: "Segoe Fluent Icons".to_string(),
            size: 12.0,
            weight: "semibold".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutConfig {
    pub left: Vec<String>,
    pub center: Vec<String>,
    pub right: Vec<String>,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            left: vec!["workspaces".to_string(), "active_window".to_string()],
            center: vec!["clock".to_string()],
            right: vec![
                "network".to_string(),
                "bluetooth".to_string(),
                "cpu".to_string(),
                "memory".to_string(),
                "battery".to_string(),
                "volume".to_string(),
                "show_desktop".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    /// "catppuccin-mocha", "tokyo-night", "nord", "gruvbox-dark", "cyberpunk", "fluent-light"
    pub preset: String,
    pub colors: ColorOverrides,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            preset: "catppuccin-mocha".to_string(),
            colors: ColorOverrides::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorOverrides {
    pub bar_bg: Option<String>,
    pub bar_border: Option<String>,
    pub pill_bg: Option<String>,
    pub pill_hover_bg: Option<String>,
    pub pill_active_bg: Option<String>,
    pub text_primary: Option<String>,
    pub text_muted: Option<String>,
    pub text_on_accent: Option<String>,
    pub accent: Option<String>,
    pub accent_workspaces: Option<String>,
    pub accent_window: Option<String>,
    pub accent_media: Option<String>,
    pub accent_network: Option<String>,
    pub accent_cpu: Option<String>,
    pub accent_memory: Option<String>,
    pub accent_battery: Option<String>,
    pub accent_volume: Option<String>,
    pub accent_keyboard: Option<String>,
    pub accent_clock: Option<String>,
    pub warning: Option<String>,
    pub critical: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ModulesConfig {
    pub workspaces: WorkspacesModuleConfig,
    pub active_window: ActiveWindowModuleConfig,
    pub media: MediaModuleConfig,
    pub network: NetworkModuleConfig,
    pub cpu: CpuModuleConfig,
    pub memory: MemoryModuleConfig,
    pub battery: BatteryModuleConfig,
    pub volume: VolumeModuleConfig,
    pub keyboard: KeyboardModuleConfig,
    pub show_desktop: ShowDesktopModuleConfig,
    pub clock: ClockModuleConfig,
}

impl Default for ModulesConfig {
    fn default() -> Self {
        Self {
            workspaces: WorkspacesModuleConfig::default(),
            active_window: ActiveWindowModuleConfig::default(),
            media: MediaModuleConfig::default(),
            network: NetworkModuleConfig::default(),
            cpu: CpuModuleConfig::default(),
            memory: MemoryModuleConfig::default(),
            battery: BatteryModuleConfig::default(),
            volume: VolumeModuleConfig::default(),
            keyboard: KeyboardModuleConfig::default(),
            show_desktop: ShowDesktopModuleConfig::default(),
            clock: ClockModuleConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ShowDesktopModuleConfig {
    /// Boş bırakılırsa sadece masaüstü ikonu gösterilir; metin yazılırsa ikonun yanında gösterilir
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspacesModuleConfig {
    /// "auto", "glazewm", "komorebi", "windows"
    pub wm_mode: String,
    pub glazewm_ws_url: String,
    pub show_wm_badge: bool,
    pub show_task_view_button: bool,
    pub show_new_desktop_button: bool,
}

impl Default for WorkspacesModuleConfig {
    fn default() -> Self {
        Self {
            wm_mode: "auto".to_string(),
            glazewm_ws_url: "ws://127.0.0.1:6123".to_string(),
            show_wm_badge: true,
            show_task_view_button: true,
            show_new_desktop_button: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ActiveWindowModuleConfig {
    pub max_chars: usize,
    pub show_process_name: bool,
    pub empty_text: String,
}

impl Default for ActiveWindowModuleConfig {
    fn default() -> Self {
        Self {
            max_chars: 32,
            show_process_name: true,
            empty_text: "Masaüstü".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaModuleConfig {
    pub max_chars: usize,
    pub hide_when_idle: bool,
    pub show_controls: bool,
}

impl Default for MediaModuleConfig {
    fn default() -> Self {
        Self {
            max_chars: 28,
            hide_when_idle: true,
            show_controls: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkModuleConfig {
    pub show_upload: bool,
    pub hide_when_offline: bool,
}

impl Default for NetworkModuleConfig {
    fn default() -> Self {
        Self {
            show_upload: true,
            hide_when_offline: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CpuModuleConfig {
    pub warn_threshold: f32,
    pub crit_threshold: f32,
}

impl Default for CpuModuleConfig {
    fn default() -> Self {
        Self {
            warn_threshold: 70.0,
            crit_threshold: 90.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryModuleConfig {
    /// "percent", "gb", "both"
    pub format: String,
    pub warn_threshold: f32,
    pub crit_threshold: f32,
}

impl Default for MemoryModuleConfig {
    fn default() -> Self {
        Self {
            format: "both".to_string(),
            warn_threshold: 75.0,
            crit_threshold: 90.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BatteryModuleConfig {
    /// Masaüstü PC'de batarya yoksa otomatik gizle
    pub hide_on_desktop: bool,
}

impl Default for BatteryModuleConfig {
    fn default() -> Self {
        Self {
            hide_on_desktop: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumeModuleConfig {
    /// Fare tekerleği ile ses değişim adımı (%)
    pub step: i32,
}

impl Default for VolumeModuleConfig {
    fn default() -> Self {
        Self { step: 5 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyboardModuleConfig {
    pub show_caps_lock: bool,
}

impl Default for KeyboardModuleConfig {
    fn default() -> Self {
        Self {
            show_caps_lock: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ClockModuleConfig {
    /// Desteklenen belirteçler: {day}, {month_short}, {month_long}, {year}, {weekday_short}, {weekday_long}, {hm}, {hms}
    pub format: String,
    pub alt_format: String,
}

impl Default for ClockModuleConfig {
    fn default() -> Self {
        Self {
            format: "{day} {month_short} {weekday_short}  {hm}".to_string(),
            alt_format: "{day} {month_long} {year} {weekday_long}  {hms}".to_string(),
        }
    }
}

pub const DEFAULT_CONFIG_TOML: &str = r##"# ==============================================================================
# UmbraBar — Pure Native Rust Desktop Status Bar Configuration
# Changes are hot-reloaded automatically as soon as you save this file!
# ==============================================================================

[bar]
position = "top"                              # "top" or "bottom"
layout_mode = "island"                        # "island" (3 floating click-through islands) or "bar" (single full-width bar)
height = 30                                   # Bar height in logical pixels (scales automatically with display DPI)
margin_x = 8                                  # Horizontal screen margin (px)
margin_y = 4                                  # Vertical screen margin (px)
corner_radius = 9.0                           # Island / bar corner radius
pill_radius = 6.5                             # Module pill corner radius
module_gap = 5.0                              # Gap between module pills
island_padding_x = 5.0                        # Horizontal padding inside islands
island_padding_y = 3.5                        # Vertical padding inside islands
pill_padding_x = 8.0                          # Horizontal padding inside module pills
reserve_space = false                         # false = Do not shrink desktop work area; true = Reserve AppBar space & keep all modules visible when maximized
hide_on_fullscreen = true                     # Automatically hide the bar in fullscreen games, videos, and F11 apps
clock_only_when_maximized = true              # Switch to compact mode when a window is maximized while reserve_space = false
maximized_modules = ["clock", "show_desktop"] # Modules kept visible in compact maximized mode
run_at_startup = false                        # true = Launch automatically at Windows sign-in (also toggleable from the right-click menu)
taskbar_mode = "normal"                       # Windows Taskbar behavior: "normal", "auto_hide", or "hidden" (restored automatically on exit)
always_on_top = true                          # Keep the bar always on top
monitor = 0                                   # Monitor index: 0 = Primary monitor, 1 = Secondary monitor, etc.
refresh_ms = 1000                             # System metrics polling interval (milliseconds)

[font]
family = "Segoe UI"
mono_family = "Cascadia Mono"
icon_family = "Segoe Fluent Icons"
size = 12.0
weight = "semibold"                           # "regular", "medium", "semibold", or "bold"

[layout]
# Available modules:
# "workspaces", "active_window", "media", "network", "bluetooth", "cpu", "memory", "battery", "volume", "show_desktop", "keyboard", "clock"
left   = ["workspaces", "active_window"]
center = ["clock"]
right  = ["network", "bluetooth", "cpu", "memory", "battery", "volume", "show_desktop"]

[theme]
# Built-in presets: "catppuccin-mocha", "tokyo-night", "nord", "gruvbox-dark", "cyberpunk", "fluent-light"
preset = "catppuccin-mocha"

[theme.colors]
# Optional custom HEX color overrides (#RRGGBB or #RRGGBBAA):
# bar_bg = "#1E1E2EE8"
# bar_border = "#585B708C"
# pill_bg = "#313244D8"
# text_primary = "#CDD6F4"
# accent = "#89B4FA"

[modules.workspaces]
wm_mode = "auto"                              # "auto" (GlazeWM -> Komorebi -> Windows Virtual Desktops), "glazewm", "komorebi", "windows"
glazewm_ws_url = "ws://127.0.0.1:6123"
show_wm_badge = true
show_task_view_button = true
show_new_desktop_button = true

[modules.active_window]
max_chars = 42
show_process_name = true
empty_text = "Masaüstü"

[modules.media]
max_chars = 28
hide_when_idle = true
show_controls = true

[modules.network]
show_upload = true
hide_when_offline = false

[modules.cpu]
warn_threshold = 70.0
crit_threshold = 90.0

[modules.memory]
format = "both"                               # "percent" (42%), "gb" (13.4G), or "both" (13.4G 42%)
warn_threshold = 75.0
crit_threshold = 90.0

[modules.battery]
hide_on_desktop = true                        # Automatically hide on desktop PCs without a battery

[modules.volume]
step = 5                                      # Mouse wheel volume adjustment step (%)

[modules.show_desktop]
label = ""                                    # Leave empty for a sleek desktop icon, or set custom text

[modules.keyboard]
show_caps_lock = true

[modules.clock]
# Supported tokens: {day}, {month_short}, {month_long}, {year}, {weekday_short}, {weekday_long}, {hm}, {hms}
format = "{day} {month_short} {weekday_short}  {hm}"
alt_format = "{day} {month_long} {year} {weekday_long}  {hms}"
"##;

pub struct ConfigManager {
    pub path: PathBuf,
    pub config: AppConfig,
    last_modified: Option<SystemTime>,
}

impl ConfigManager {
    pub fn load_or_create() -> Self {
        let path = Self::resolve_config_path();
        if !path.exists() {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            // Eski zebar-rs kullanıcı yapılandırması varsa ayarları kaybetmemek için otomatik taşı
            let migrated = std::env::var("USERPROFILE")
                .ok()
                .map(|p| {
                    Path::new(&p)
                        .join(".config")
                        .join("zebar-rs")
                        .join("config.toml")
                })
                .filter(|old| old.exists())
                .and_then(|old| fs::copy(old, &path).ok())
                .is_some();

            if !migrated {
                let _ = fs::write(&path, DEFAULT_CONFIG_TOML);
            }
        }

        let config = Self::read_from_disk(&path).unwrap_or_default();
        let last_modified = fs::metadata(&path).and_then(|m| m.modified()).ok();

        Self {
            path,
            config,
            last_modified,
        }
    }

    pub fn resolve_config_path() -> PathBuf {
        // 1. Komut satırından --config <yol> verildiyse onu kullan
        let args: Vec<String> = std::env::args().collect();
        for i in 0..args.len() {
            if (args[i] == "--config" || args[i] == "-c") && i + 1 < args.len() {
                return PathBuf::from(&args[i + 1]);
            }
        }

        // 2. Çalıştırılabilir dosyanın yanında config.toml varsa taşınabilir (portable) modda çalış
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let portable = dir.join("config.toml");
                if portable.exists() {
                    return portable;
                }
            }
        }

        // 3. Mevcut çalışma dizininde config.toml varsa onu kullan
        let cwd_cfg = PathBuf::from("config.toml");
        if cwd_cfg.exists() {
            if let Ok(abs) = fs::canonicalize(&cwd_cfg) {
                let s = abs.to_string_lossy();
                if let Some(stripped) = s.strip_prefix(r"\\?\") {
                    return PathBuf::from(stripped);
                }
                return abs;
            }
            return cwd_cfg;
        }

        // 4. Varsayılan olarak %USERPROFILE%\.config\umbrabar\config.toml oluştur
        if let Ok(profile) = std::env::var("USERPROFILE") {
            return Path::new(&profile)
                .join(".config")
                .join("umbrabar")
                .join("config.toml");
        }

        PathBuf::from("config.toml")
    }

    fn read_from_disk(path: &Path) -> Result<AppConfig, String> {
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        toml::from_str::<AppConfig>(&raw).map_err(|e| e.to_string())
    }

    /// Dosya değiştiyse yeniden okur ve true döner.
    pub fn check_hot_reload(&mut self) -> bool {
        let current_mtime = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if current_mtime.is_some() && current_mtime != self.last_modified {
            self.last_modified = current_mtime;
            if let Ok(new_cfg) = Self::read_from_disk(&self.path) {
                self.config = new_cfg;
                return true;
            }
        }
        false
    }

    pub fn force_reload(&mut self) -> bool {
        self.last_modified = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if let Ok(new_cfg) = Self::read_from_disk(&self.path) {
            self.config = new_cfg;
            return true;
        }
        false
    }

    /// config.toml içindeki tek bir anahtar = "değer" veya boolean satırını günceller.
    pub fn update_key_in_file(&mut self, key: &str, raw_toml_val: &str) {
        if let Ok(raw) = fs::read_to_string(&self.path) {
            let mut updated = String::with_capacity(raw.len() + 48);
            let mut replaced = false;
            for line in raw.lines() {
                let trimmed = line.trim_start();
                if !replaced
                    && !trimmed.starts_with('#')
                    && trimmed.starts_with(key)
                    && trimmed[key.len()..].trim_start().starts_with('=')
                {
                    updated.push_str(&format!("{} = {}\r\n", key, raw_toml_val));
                    replaced = true;
                } else {
                    updated.push_str(line);
                    updated.push_str("\r\n");
                }
            }
            if replaced {
                let _ = fs::write(&self.path, updated);
                self.last_modified = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
            }
        }
    }

    /// Sistem tepsisinden tema değiştirildiğinde hem hafızadaki ayarı hem config.toml içindeki preset satırını günceller.
    pub fn set_theme_preset(&mut self, preset: &str) {
        self.config.theme.preset = preset.to_string();
        self.update_key_in_file("preset", &format!("\"{}\"", preset));
    }
}

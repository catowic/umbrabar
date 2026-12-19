use chrono::{Datelike, Days, Local, NaiveDate, Timelike, Weekday};

use crate::appbar_tray::{is_startup_enabled, MenuAction};
use crate::config::{AppConfig, ResolvedPalette, Rgba};
use crate::providers::system::{format_speed, NetKind};
use crate::providers::BarSnapshot;
use crate::ui::layout::{DrawPrimitive, FontSlot, RectF, SceneLayout, TextMeasurer};

const ICON_WIFI: &str = "\u{E701}";
const ICON_BLUETOOTH: &str = "\u{E702}";
const ICON_ETHERNET: &str = "\u{E839}";
const ICON_GLOBE: &str = "\u{E774}";
const ICON_LOCK: &str = "\u{E72E}";
const ICON_CHECK: &str = "\u{E73E}";
const ICON_CHEVRON_LEFT: &str = "\u{E76B}";
const ICON_CHEVRON_RIGHT: &str = "\u{E76C}";
const ICON_REFRESH: &str = "\u{E72C}";
const ICON_SETTINGS: &str = "\u{E713}";
const ICON_MUTE: &str = "\u{E74F}";
const ICON_VOL3: &str = "\u{E995}";
const ICON_EDIT: &str = "\u{E70F}";
const ICON_POWER: &str = "\u{E7E8}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlyoutKind {
    Calendar,
    Volume,
    Bluetooth,
    Wifi,
    Settings,
}

#[derive(Debug, Clone)]
pub struct FlyoutViewState {
    pub open: Option<FlyoutKind>,
    pub anchor_center_dip_x: f32,
    pub settings_screen_anchor: Option<(i32, i32, bool)>, // (screen_x, screen_y, from_tray)
    pub bar_user_visible: bool,
    pub cal_year: i32,
    pub cal_month: u32,
    pub hovered_id: Option<usize>,
    pub dragging_volume: bool,
    pub slider_track_x: f32,
    pub slider_track_w: f32,
}

impl Default for FlyoutViewState {
    fn default() -> Self {
        let now = Local::now();
        Self {
            open: None,
            anchor_center_dip_x: 640.0,
            settings_screen_anchor: None,
            bar_user_visible: true,
            cal_year: now.year(),
            cal_month: now.month(),
            hovered_id: None,
            dragging_volume: false,
            slider_track_x: 20.0,
            slider_track_w: 280.0,
        }
    }
}

impl FlyoutViewState {
    pub fn reset_calendar_to_today(&mut self) {
        let now = Local::now();
        self.cal_year = now.year();
        self.cal_month = now.month();
    }

    pub fn shift_month(&mut self, delta: i32) {
        let mut y = self.cal_year;
        let mut m = self.cal_month as i32 + delta;
        while m < 1 {
            m += 12;
            y -= 1;
        }
        while m > 12 {
            m -= 12;
            y += 1;
        }
        self.cal_year = y.clamp(1970, 2100);
        self.cal_month = m as u32;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlyoutAction {
    // Takvim
    CalendarPrevMonth,
    CalendarNextMonth,
    CalendarToday,
    // Ses
    VolumeToggleMute,
    VolumeSetPercent(u32),
    VolumeStep(i32),
    VolumeSliderDrag,
    SelectAudioDevice(String),
    OpenSoundSettings,
    OpenVolumeMixer,
    // Bluetooth
    ToggleBluetoothRadio(bool),
    RefreshBluetooth,
    OpenBluetoothSettings,
    // Wi-Fi
    ToggleWifiRadio(bool),
    ScanWifi,
    ConnectWifi {
        ssid: String,
        profile_name: String,
    },
    DisconnectWifi,
    OpenWifiSettings,
    // Tema Uyumlu Ayarlar Menüsü Eylemleri
    Menu(MenuAction),
}

#[derive(Debug, Clone)]
pub struct FlyoutHitRegion {
    pub id: usize,
    pub rect: RectF,
    pub action: FlyoutAction,
}

#[derive(Debug, Default, Clone)]
pub struct FlyoutScene {
    pub width_dip: f32,
    pub height_dip: f32,
    pub slider_track_x: f32,
    pub slider_track_w: f32,
    pub render_scene: SceneLayout,
    pub hits: Vec<FlyoutHitRegion>,
}

pub fn build_flyout_scene(
    kind: FlyoutKind,
    state: &FlyoutViewState,
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
) -> FlyoutScene {
    match kind {
        FlyoutKind::Calendar => build_calendar_flyout(state, cfg, palette, measurer),
        FlyoutKind::Volume => build_volume_flyout(state, cfg, palette, snap, measurer),
        FlyoutKind::Bluetooth => build_bluetooth_flyout(state, cfg, palette, snap, measurer),
        FlyoutKind::Wifi => build_wifi_flyout(state, cfg, palette, snap, measurer),
        FlyoutKind::Settings => build_settings_flyout(state, cfg, palette),
    }
}

fn turkish_month_name(month: u32) -> &'static str {
    match month {
        1 => "Ocak",
        2 => "Şubat",
        3 => "Mart",
        4 => "Nisan",
        5 => "Mayıs",
        6 => "Haziran",
        7 => "Temmuz",
        8 => "Ağustos",
        9 => "Eylül",
        10 => "Ekim",
        11 => "Kasım",
        12 => "Aralık",
        _ => "",
    }
}

fn turkish_weekday_long(w: Weekday) -> &'static str {
    match w {
        Weekday::Mon => "Pazartesi",
        Weekday::Tue => "Salı",
        Weekday::Wed => "Çarşamba",
        Weekday::Thu => "Perşembe",
        Weekday::Fri => "Cuma",
        Weekday::Sat => "Cumartesi",
        Weekday::Sun => "Pazar",
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let kept: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", kept.trim_end())
    }
}

fn build_calendar_flyout(
    state: &FlyoutViewState,
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    _measurer: &dyn TextMeasurer,
) -> FlyoutScene {
    let w = 304.0;
    let pad = 14.0;
    let mut prims = Vec::new();
    let mut hits = Vec::new();
    let mut next_id = 1usize;

    let now = Local::now();
    let today = now.date_naive();

    // 1. Üst Canlı Saat & Tarih Kartı
    let card_rect = RectF::new(pad, 12.0, w - pad * 2.0, 58.0);
    prims.push(DrawPrimitive::RoundedBox {
        rect: card_rect,
        radius: 9.0,
        fill: palette.pill_bg,
        border: None,
    });

    let time_str = format!(
        "{:02}:{:02}:{:02}",
        now.hour(),
        now.minute(),
        now.second()
    );
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(card_rect.x + 12.0, card_rect.y + 4.0, card_rect.w - 24.0, 28.0),
        text: time_str,
        font: FontSlot::UiLarge,
        color: palette.accent_clock,
        center_x: false,
    });

    let full_date_str = format!(
        "{} {} {}, {}",
        now.day(),
        turkish_month_name(now.month()),
        now.year(),
        turkish_weekday_long(now.weekday())
    );
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(card_rect.x + 12.0, card_rect.y + 32.0, card_rect.w - 24.0, 22.0),
        text: full_date_str,
        font: FontSlot::Ui,
        color: palette.text_muted,
        center_x: false,
    });

    // 2. Ay Gezinme Satırı
    let nav_y = 78.0;
    let nav_h = 26.0;

    // Önceki Ay (<)
    let prev_id = next_id;
    next_id += 1;
    let prev_rect = RectF::new(pad, nav_y, 28.0, nav_h);
    prims.push(DrawPrimitive::RoundedBox {
        rect: prev_rect,
        radius: 6.5,
        fill: if state.hovered_id == Some(prev_id) {
            palette.pill_hover_bg
        } else {
            palette.pill_bg
        },
        border: None,
    });
    prims.push(DrawPrimitive::Text {
        rect: prev_rect,
        text: ICON_CHEVRON_LEFT.to_string(),
        font: FontSlot::Icon,
        color: palette.text_primary,
        center_x: true,
    });
    hits.push(FlyoutHitRegion {
        id: prev_id,
        rect: prev_rect,
        action: FlyoutAction::CalendarPrevMonth,
    });

    // Sonraki Ay (>)
    let next_btn_id = next_id;
    next_id += 1;
    let next_rect = RectF::new(w - pad - 28.0, nav_y, 28.0, nav_h);
    prims.push(DrawPrimitive::RoundedBox {
        rect: next_rect,
        radius: 6.5,
        fill: if state.hovered_id == Some(next_btn_id) {
            palette.pill_hover_bg
        } else {
            palette.pill_bg
        },
        border: None,
    });
    prims.push(DrawPrimitive::Text {
        rect: next_rect,
        text: ICON_CHEVRON_RIGHT.to_string(),
        font: FontSlot::Icon,
        color: palette.text_primary,
        center_x: true,
    });
    hits.push(FlyoutHitRegion {
        id: next_btn_id,
        rect: next_rect,
        action: FlyoutAction::CalendarNextMonth,
    });

    // Ortadaki Ay & Yıl Başlığı (tıklanınca Bugün'e döner)
    let today_id = next_id;
    let title_rect = RectF::new(pad + 34.0, nav_y, w - pad * 2.0 - 68.0, nav_h);
    let is_other_month = state.cal_year != today.year() || state.cal_month != today.month();
    if state.hovered_id == Some(today_id) && is_other_month {
        prims.push(DrawPrimitive::RoundedBox {
            rect: title_rect,
            radius: 6.5,
            fill: palette.pill_hover_bg,
            border: None,
        });
    }
    let month_title = if is_other_month {
        format!("{} {}  (Bugün)", turkish_month_name(state.cal_month), state.cal_year)
    } else {
        format!("{} {}", turkish_month_name(state.cal_month), state.cal_year)
    };
    prims.push(DrawPrimitive::Text {
        rect: title_rect,
        text: month_title,
        font: FontSlot::Ui,
        color: palette.text_primary,
        center_x: true,
    });
    hits.push(FlyoutHitRegion {
        id: today_id,
        rect: title_rect,
        action: FlyoutAction::CalendarToday,
    });

    // 3. Haftanın Günleri Başlığı (Pzt .. Paz)
    let grid_y = 112.0;
    let col_w = (w - pad * 2.0) / 7.0;
    let day_names = ["Pzt", "Sal", "Çar", "Per", "Cum", "Cmt", "Paz"];
    for (i, dname) in day_names.iter().enumerate() {
        let x = pad + (i as f32) * col_w;
        prims.push(DrawPrimitive::Text {
            rect: RectF::new(x, grid_y, col_w, 20.0),
            text: (*dname).to_string(),
            font: FontSlot::Mono,
            color: if i >= 5 {
                palette.accent_clock
            } else {
                palette.text_muted
            },
            center_x: true,
        });
    }

    // 4. 6x7 Gün Hücreleri
    let first_of_month = NaiveDate::from_ymd_opt(state.cal_year, state.cal_month, 1)
        .unwrap_or(today);
    let lead_days = first_of_month.weekday().num_days_from_monday() as u64;
    let grid_start = first_of_month
        .checked_sub_days(Days::new(lead_days))
        .unwrap_or(first_of_month);

    let cells_start_y = 135.0;
    let row_h = 28.0;

    for row in 0..6u64 {
        for col in 0..7u64 {
            let offset = row * 7 + col;
            let cell_date = grid_start
                .checked_add_days(Days::new(offset))
                .unwrap_or(first_of_month);
            let is_cur_month = cell_date.month() == state.cal_month && cell_date.year() == state.cal_year;
            let is_today = cell_date == today;

            let cx = pad + (col as f32) * col_w + 2.0;
            let cy = cells_start_y + (row as f32) * row_h + 1.0;
            let cell_rect = RectF::new(cx, cy, col_w - 4.0, row_h - 2.0);

            if is_today {
                prims.push(DrawPrimitive::RoundedBox {
                    rect: cell_rect,
                    radius: 7.0,
                    fill: palette.pill_active_bg,
                    border: None,
                });
            } else if is_cur_month && col >= 5 {
                prims.push(DrawPrimitive::RoundedBox {
                    rect: cell_rect,
                    radius: 7.0,
                    fill: Rgba::new(1.0, 1.0, 1.0, 0.03),
                    border: None,
                });
            }

            let fg = if is_today {
                palette.text_on_accent
            } else if is_cur_month {
                palette.text_primary
            } else {
                palette.text_muted.with_alpha(0.38)
            };

            prims.push(DrawPrimitive::Text {
                rect: cell_rect,
                text: cell_date.day().to_string(),
                font: FontSlot::Mono,
                color: fg,
                center_x: true,
            });
        }
    }

    let total_h = cells_start_y + 6.0 * row_h + 12.0;
    wrap_flyout_panel(w, total_h, cfg, palette, prims, hits, 0.0, 0.0)
}

fn build_volume_flyout(
    state: &FlyoutViewState,
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    _measurer: &dyn TextMeasurer,
) -> FlyoutScene {
    let w = 324.0;
    let pad = 14.0;
    let mut prims = Vec::new();
    let mut hits = Vec::new();
    let mut next_id = 1usize;

    let vol = &snap.volume;

    // 1. Başlık + Sessize Al / Aç Butonu
    let icon = if vol.muted || vol.percent == 0 {
        ICON_MUTE
    } else {
        ICON_VOL3
    };
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(pad, 12.0, 22.0, 26.0),
        text: icon.to_string(),
        font: FontSlot::Icon,
        color: if vol.muted {
            palette.critical
        } else {
            palette.accent_volume
        },
        center_x: false,
    });
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(pad + 24.0, 12.0, 140.0, 26.0),
        text: "Ses Kontrolü".to_string(),
        font: FontSlot::Ui,
        color: palette.text_primary,
        center_x: false,
    });

    let mute_id = next_id;
    next_id += 1;
    let mute_rect = RectF::new(w - pad - 88.0, 12.0, 88.0, 26.0);
    prims.push(DrawPrimitive::RoundedBox {
        rect: mute_rect,
        radius: 6.5,
        fill: if vol.muted {
            palette.critical.with_alpha(0.25)
        } else if state.hovered_id == Some(mute_id) {
            palette.pill_hover_bg
        } else {
            palette.pill_bg
        },
        border: None,
    });
    prims.push(DrawPrimitive::Text {
        rect: mute_rect,
        text: if vol.muted { "Sesi Aç" } else { "Sessize Al" }.to_string(),
        font: FontSlot::Ui,
        color: if vol.muted {
            palette.critical
        } else {
            palette.text_primary
        },
        center_x: true,
    });
    hits.push(FlyoutHitRegion {
        id: mute_id,
        rect: mute_rect,
        action: FlyoutAction::VolumeToggleMute,
    });

    // 2. Kaydırıcı (Slider) Kartı
    let card_y = 46.0;
    let card_h = 84.0;
    let card_rect = RectF::new(pad, card_y, w - pad * 2.0, card_h);
    prims.push(DrawPrimitive::RoundedBox {
        rect: card_rect,
        radius: 9.0,
        fill: palette.pill_bg,
        border: None,
    });

    let big_pct = if vol.muted {
        format!("{}% (Sessiz)", vol.percent)
    } else {
        format!("{}%", vol.percent)
    };
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(card_rect.x + 12.0, card_y + 6.0, 150.0, 28.0),
        text: big_pct,
        font: FontSlot::UiLarge,
        color: if vol.muted {
            palette.text_muted
        } else {
            palette.accent_volume
        },
        center_x: false,
    });

    let dev_subtitle = if vol.active_device_name.is_empty() {
        "Varsayılan Çıkış".to_string()
    } else {
        truncate_str(&vol.active_device_name, 34)
    };
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(card_rect.x + 12.0, card_y + 34.0, card_rect.w - 24.0, 18.0),
        text: dev_subtitle,
        font: FontSlot::Ui,
        color: palette.text_muted,
        center_x: false,
    });

    // Etkileşimli Sürüklenebilir Ses Çubuğu
    let slider_x = card_rect.x + 14.0;
    let slider_w = card_rect.w - 28.0;
    let slider_y = card_y + 61.0;
    let track_h = 8.0;
    let ratio = (vol.percent as f32 / 100.0).clamp(0.0, 1.0);

    prims.push(DrawPrimitive::ProgressBar {
        rect: RectF::new(slider_x, slider_y, slider_w, track_h),
        radius: 4.0,
        track_color: Rgba::new(1.0, 1.0, 1.0, 0.14),
        fill_color: if vol.muted {
            palette.text_muted
        } else {
            palette.accent_volume
        },
        ratio,
    });

    // Yuvarlak sürgü tutamacı (Thumb)
    let thumb_w = 16.0;
    let thumb_x = (slider_x + slider_w * ratio - thumb_w * 0.5)
        .clamp(slider_x - 2.0, slider_x + slider_w - thumb_w + 2.0);
    prims.push(DrawPrimitive::RoundedBox {
        rect: RectF::new(thumb_x, slider_y - 4.0, thumb_w, track_h + 8.0),
        radius: 8.0,
        fill: palette.text_primary,
        border: Some((palette.bar_bg, 1.5)),
    });

    let slider_id = next_id;
    next_id += 1;
    let slider_hit_rect = RectF::new(slider_x - 6.0, slider_y - 10.0, slider_w + 12.0, 28.0);
    hits.push(FlyoutHitRegion {
        id: slider_id,
        rect: slider_hit_rect,
        action: FlyoutAction::VolumeSliderDrag,
    });

    // 3. Hızlı Yüzde Düğmeleri (-5, %25, %50, %75, %100, +5)
    let presets_y = card_y + card_h + 8.0;
    let presets: &[(&str, FlyoutAction)] = &[
        ("-5", FlyoutAction::VolumeStep(-5)),
        ("25%", FlyoutAction::VolumeSetPercent(25)),
        ("50%", FlyoutAction::VolumeSetPercent(50)),
        ("75%", FlyoutAction::VolumeSetPercent(75)),
        ("100%", FlyoutAction::VolumeSetPercent(100)),
        ("+5", FlyoutAction::VolumeStep(5)),
    ];
    let gap = 5.0;
    let btn_w = (w - pad * 2.0 - gap * (presets.len() as f32 - 1.0)) / (presets.len() as f32);
    for (i, (lbl, act)) in presets.iter().enumerate() {
        let bid = next_id;
        next_id += 1;
        let bx = pad + (i as f32) * (btn_w + gap);
        let brect = RectF::new(bx, presets_y, btn_w, 24.0);
        prims.push(DrawPrimitive::RoundedBox {
            rect: brect,
            radius: 6.0,
            fill: if state.hovered_id == Some(bid) {
                palette.pill_hover_bg
            } else {
                palette.pill_bg
            },
            border: None,
        });
        prims.push(DrawPrimitive::Text {
            rect: brect,
            text: (*lbl).to_string(),
            font: FontSlot::Mono,
            color: palette.text_primary,
            center_x: true,
        });
        hits.push(FlyoutHitRegion {
            id: bid,
            rect: brect,
            action: act.clone(),
        });
    }

    let mut cur_y = presets_y + 34.0;

    // 4. Ses Çıkış Cihazları Listesi (Tıklayarak Varsayılan Cihaz Değiştirme!)
    if !vol.devices.is_empty() {
        prims.push(DrawPrimitive::Text {
            rect: RectF::new(pad, cur_y, w - pad * 2.0, 18.0),
            text: "Çıkış Cihazları".to_string(),
            font: FontSlot::Ui,
            color: palette.text_muted,
            center_x: false,
        });
        cur_y += 22.0;

        for dev in vol.devices.iter().take(5) {
            let did = next_id;
            next_id += 1;
            let drect = RectF::new(pad, cur_y, w - pad * 2.0, 30.0);
            let is_hover = state.hovered_id == Some(did);

            prims.push(DrawPrimitive::RoundedBox {
                rect: drect,
                radius: 7.0,
                fill: if dev.is_default {
                    palette.accent_volume.with_alpha(0.20)
                } else if is_hover {
                    palette.pill_hover_bg
                } else {
                    palette.pill_bg
                },
                border: if dev.is_default {
                    Some((palette.accent_volume.with_alpha(0.65), 1.0))
                } else {
                    None
                },
            });

            if dev.is_default {
                prims.push(DrawPrimitive::Text {
                    rect: RectF::new(drect.x + 9.0, drect.y, 18.0, drect.h),
                    text: ICON_CHECK.to_string(),
                    font: FontSlot::Icon,
                    color: palette.accent_volume,
                    center_x: false,
                });
            }

            let text_x = if dev.is_default {
                drect.x + 28.0
            } else {
                drect.x + 11.0
            };
            prims.push(DrawPrimitive::Text {
                rect: RectF::new(text_x, drect.y, drect.w - (text_x - drect.x) - 8.0, drect.h),
                text: truncate_str(&dev.name, 33),
                font: FontSlot::Ui,
                color: palette.text_primary,
                center_x: false,
            });

            hits.push(FlyoutHitRegion {
                id: did,
                rect: drect,
                action: FlyoutAction::SelectAudioDevice(dev.id.clone()),
            });
            cur_y += 35.0;
        }
    }

    // 5. Alt Ayarlar Düğmeleri
    cur_y += 4.0;
    let half_w = (w - pad * 2.0 - 8.0) * 0.5;

    let set_id = next_id;
    next_id += 1;
    let set_rect = RectF::new(pad, cur_y, half_w, 28.0);
    draw_footer_button(
        &mut prims,
        set_rect,
        ICON_SETTINGS,
        "Ses Ayarları",
        state.hovered_id == Some(set_id),
        palette,
    );
    hits.push(FlyoutHitRegion {
        id: set_id,
        rect: set_rect,
        action: FlyoutAction::OpenSoundSettings,
    });

    let mix_id = next_id;
    let mix_rect = RectF::new(pad + half_w + 8.0, cur_y, half_w, 28.0);
    draw_footer_button(
        &mut prims,
        mix_rect,
        ICON_VOL3,
        "Karıştırıcı",
        state.hovered_id == Some(mix_id),
        palette,
    );
    hits.push(FlyoutHitRegion {
        id: mix_id,
        rect: mix_rect,
        action: FlyoutAction::OpenVolumeMixer,
    });

    let total_h = cur_y + 28.0 + 12.0;
    wrap_flyout_panel(w, total_h, cfg, palette, prims, hits, slider_x, slider_w)
}

fn build_bluetooth_flyout(
    state: &FlyoutViewState,
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    _measurer: &dyn TextMeasurer,
) -> FlyoutScene {
    let w = 324.0;
    let pad = 14.0;
    let mut prims = Vec::new();
    let mut hits = Vec::new();
    let mut next_id = 1usize;

    let bt = &snap.bluetooth;

    // 1. Başlık + Bluetooth Aç / Kapat Anahtarı
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(pad, 12.0, 22.0, 26.0),
        text: ICON_BLUETOOTH.to_string(),
        font: FontSlot::Icon,
        color: if bt.radio_enabled {
            palette.accent
        } else {
            palette.text_muted
        },
        center_x: false,
    });
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(pad + 24.0, 12.0, 150.0, 26.0),
        text: "Bluetooth".to_string(),
        font: FontSlot::Ui,
        color: palette.text_primary,
        center_x: false,
    });

    if bt.has_adapter {
        let tog_id = next_id;
        next_id += 1;
        let tog_rect = RectF::new(w - pad - 76.0, 12.0, 76.0, 26.0);
        prims.push(DrawPrimitive::RoundedBox {
            rect: tog_rect,
            radius: 13.0,
            fill: if bt.radio_enabled {
                palette.pill_active_bg
            } else if state.hovered_id == Some(tog_id) {
                palette.pill_hover_bg
            } else {
                palette.pill_bg
            },
            border: None,
        });
        prims.push(DrawPrimitive::Text {
            rect: tog_rect,
            text: if bt.radio_enabled { "Açık" } else { "Kapalı" }.to_string(),
            font: FontSlot::Ui,
            color: if bt.radio_enabled {
                palette.text_on_accent
            } else {
                palette.text_muted
            },
            center_x: true,
        });
        hits.push(FlyoutHitRegion {
            id: tog_id,
            rect: tog_rect,
            action: FlyoutAction::ToggleBluetoothRadio(!bt.radio_enabled),
        });
    }

    let mut cur_y = 48.0;

    // 2. Durum veya Eşleştirilmiş Cihazlar Listesi
    if !bt.has_adapter {
        draw_empty_notice(
            &mut prims,
            RectF::new(pad, cur_y, w - pad * 2.0, 48.0),
            "Bluetooth adaptörü algılanmadı.",
            palette,
        );
        cur_y += 56.0;
    } else if !bt.radio_enabled {
        draw_empty_notice(
            &mut prims,
            RectF::new(pad, cur_y, w - pad * 2.0, 48.0),
            "Bluetooth şu anda kapalı.",
            palette,
        );
        cur_y += 56.0;
    } else if bt.devices.is_empty() {
        draw_empty_notice(
            &mut prims,
            RectF::new(pad, cur_y, w - pad * 2.0, 48.0),
            "Eşleştirilmiş Bluetooth cihazı yok.",
            palette,
        );
        cur_y += 56.0;
    } else {
        prims.push(DrawPrimitive::Text {
            rect: RectF::new(pad, cur_y, w - pad * 2.0, 18.0),
            text: format!("Cihazlar ({} bağlı)", bt.connected_count),
            font: FontSlot::Ui,
            color: palette.text_muted,
            center_x: false,
        });
        cur_y += 22.0;

        for dev in bt.devices.iter().take(6) {
            let did = next_id;
            next_id += 1;
            let drect = RectF::new(pad, cur_y, w - pad * 2.0, 32.0);
            let is_hover = state.hovered_id == Some(did);

            prims.push(DrawPrimitive::RoundedBox {
                rect: drect,
                radius: 7.5,
                fill: if dev.connected {
                    palette.accent.with_alpha(0.18)
                } else if is_hover {
                    palette.pill_hover_bg
                } else {
                    palette.pill_bg
                },
                border: if dev.connected {
                    Some((palette.accent.with_alpha(0.6), 1.0))
                } else {
                    None
                },
            });

            prims.push(DrawPrimitive::Text {
                rect: RectF::new(drect.x + 10.0, drect.y, 18.0, drect.h),
                text: ICON_BLUETOOTH.to_string(),
                font: FontSlot::Icon,
                color: if dev.connected {
                    palette.accent
                } else {
                    palette.text_muted
                },
                center_x: false,
            });

            prims.push(DrawPrimitive::Text {
                rect: RectF::new(drect.x + 30.0, drect.y, drect.w - 118.0, drect.h),
                text: truncate_str(&dev.name, 22),
                font: FontSlot::Ui,
                color: palette.text_primary,
                center_x: false,
            });

            let status_txt = if dev.connected {
                "Bağlı"
            } else if dev.paired {
                "Eşleşti"
            } else {
                "Bulundu"
            };
            prims.push(DrawPrimitive::Text {
                rect: RectF::new(drect.x + drect.w - 82.0, drect.y, 74.0, drect.h),
                text: status_txt.to_string(),
                font: FontSlot::Mono,
                color: if dev.connected {
                    palette.accent_battery
                } else {
                    palette.text_muted
                },
                center_x: true,
            });

            hits.push(FlyoutHitRegion {
                id: did,
                rect: drect,
                action: FlyoutAction::OpenBluetoothSettings,
            });
            cur_y += 37.0;
        }
    }

    // 3. Alt Satır: Yenile & Bluetooth Ayarları
    cur_y += 4.0;
    let ref_id = next_id;
    next_id += 1;
    let ref_rect = RectF::new(pad, cur_y, 92.0, 28.0);
    draw_footer_button(
        &mut prims,
        ref_rect,
        ICON_REFRESH,
        "Yenile",
        state.hovered_id == Some(ref_id),
        palette,
    );
    hits.push(FlyoutHitRegion {
        id: ref_id,
        rect: ref_rect,
        action: FlyoutAction::RefreshBluetooth,
    });

    let set_id = next_id;
    let set_rect = RectF::new(pad + 100.0, cur_y, w - pad * 2.0 - 100.0, 28.0);
    draw_footer_button(
        &mut prims,
        set_rect,
        ICON_SETTINGS,
        "Bluetooth Ayarları",
        state.hovered_id == Some(set_id),
        palette,
    );
    hits.push(FlyoutHitRegion {
        id: set_id,
        rect: set_rect,
        action: FlyoutAction::OpenBluetoothSettings,
    });

    let total_h = cur_y + 28.0 + 12.0;
    wrap_flyout_panel(w, total_h, cfg, palette, prims, hits, 0.0, 0.0)
}

fn build_wifi_flyout(
    state: &FlyoutViewState,
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    _measurer: &dyn TextMeasurer,
) -> FlyoutScene {
    let w = 338.0;
    let pad = 14.0;
    let mut prims = Vec::new();
    let mut hits = Vec::new();
    let mut next_id = 1usize;

    let wifi = &snap.wifi;
    let net = &snap.network;

    // 1. Başlık + Wi-Fi Radyo Aç / Kapat Anahtarı
    let hdr_icon = match net.kind {
        NetKind::Ethernet => ICON_ETHERNET,
        NetKind::Wifi => ICON_WIFI,
        _ => ICON_GLOBE,
    };
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(pad, 12.0, 22.0, 26.0),
        text: hdr_icon.to_string(),
        font: FontSlot::Icon,
        color: if wifi.radio_enabled {
            palette.accent_network
        } else {
            palette.text_muted
        },
        center_x: false,
    });
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(pad + 24.0, 12.0, 160.0, 26.0),
        text: "Wi-Fi ve Ağ".to_string(),
        font: FontSlot::Ui,
        color: palette.text_primary,
        center_x: false,
    });

    if wifi.has_adapter {
        let tog_id = next_id;
        next_id += 1;
        let tog_rect = RectF::new(w - pad - 76.0, 12.0, 76.0, 26.0);
        prims.push(DrawPrimitive::RoundedBox {
            rect: tog_rect,
            radius: 13.0,
            fill: if wifi.radio_enabled {
                palette.pill_active_bg
            } else if state.hovered_id == Some(tog_id) {
                palette.pill_hover_bg
            } else {
                palette.pill_bg
            },
            border: None,
        });
        prims.push(DrawPrimitive::Text {
            rect: tog_rect,
            text: if wifi.radio_enabled {
                "Açık"
            } else {
                "Kapalı"
            }
            .to_string(),
            font: FontSlot::Ui,
            color: if wifi.radio_enabled {
                palette.text_on_accent
            } else {
                palette.text_muted
            },
            center_x: true,
        });
        hits.push(FlyoutHitRegion {
            id: tog_id,
            rect: tog_rect,
            action: FlyoutAction::ToggleWifiRadio(!wifi.radio_enabled),
        });
    }

    // 2. Anlık Ağ Trafiği & Aktif Bağlantı Kartı
    let status_rect = RectF::new(pad, 46.0, w - pad * 2.0, 48.0);
    prims.push(DrawPrimitive::RoundedBox {
        rect: status_rect,
        radius: 8.5,
        fill: palette.pill_bg,
        border: None,
    });

    let conn_line = if let Some(ref ssid) = wifi.connected_ssid {
        format!("Wi-Fi: {} ({}%)", truncate_str(ssid, 22), wifi.connected_signal)
    } else if net.kind == NetKind::Ethernet {
        "Kablolu Ethernet Bağlı".to_string()
    } else {
        "Ağ Bağlantısı Yok".to_string()
    };

    prims.push(DrawPrimitive::Text {
        rect: RectF::new(status_rect.x + 11.0, status_rect.y + 4.0, status_rect.w - 78.0, 20.0),
        text: conn_line,
        font: FontSlot::Ui,
        color: palette.text_primary,
        center_x: false,
    });

    let traffic_line = format!(
        "↓ {}/sn   ↑ {}/sn",
        format_speed(net.down_bytes_per_sec),
        format_speed(net.up_bytes_per_sec)
    );
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(status_rect.x + 11.0, status_rect.y + 24.0, status_rect.w - 78.0, 20.0),
        text: traffic_line,
        font: FontSlot::Mono,
        color: palette.accent_network,
        center_x: false,
    });

    if wifi.connected_ssid.is_some() {
        let disc_id = next_id;
        next_id += 1;
        let disc_rect = RectF::new(status_rect.x + status_rect.w - 62.0, status_rect.y + 11.0, 52.0, 26.0);
        prims.push(DrawPrimitive::RoundedBox {
            rect: disc_rect,
            radius: 6.0,
            fill: if state.hovered_id == Some(disc_id) {
                palette.critical.with_alpha(0.32)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.06)
            },
            border: None,
        });
        prims.push(DrawPrimitive::Text {
            rect: disc_rect,
            text: "Kes".to_string(),
            font: FontSlot::Ui,
            color: if state.hovered_id == Some(disc_id) {
                palette.critical
            } else {
                palette.text_muted
            },
            center_x: true,
        });
        hits.push(FlyoutHitRegion {
            id: disc_id,
            rect: disc_rect,
            action: FlyoutAction::DisconnectWifi,
        });
    }

    let mut cur_y = 102.0;

    // 3. Kullanılabilir Wi-Fi Ağları Listesi
    if !wifi.radio_enabled {
        draw_empty_notice(
            &mut prims,
            RectF::new(pad, cur_y, w - pad * 2.0, 44.0),
            "Wi-Fi kapalı. Ağları görmek için açın.",
            palette,
        );
        cur_y += 52.0;
    } else if wifi.networks.is_empty() {
        draw_empty_notice(
            &mut prims,
            RectF::new(pad, cur_y, w - pad * 2.0, 44.0),
            "Yakında Wi-Fi ağı bulunamadı.",
            palette,
        );
        cur_y += 52.0;
    } else {
        prims.push(DrawPrimitive::Text {
            rect: RectF::new(pad, cur_y, w - pad * 2.0, 18.0),
            text: "Kullanılabilir Ağlar".to_string(),
            font: FontSlot::Ui,
            color: palette.text_muted,
            center_x: false,
        });
        cur_y += 22.0;

        for item in wifi.networks.iter().take(6) {
            let nid = next_id;
            next_id += 1;
            let nrect = RectF::new(pad, cur_y, w - pad * 2.0, 32.0);
            let is_hover = state.hovered_id == Some(nid);

            prims.push(DrawPrimitive::RoundedBox {
                rect: nrect,
                radius: 7.5,
                fill: if item.connected {
                    palette.accent_network.with_alpha(0.20)
                } else if is_hover {
                    palette.pill_hover_bg
                } else {
                    palette.pill_bg
                },
                border: if item.connected {
                    Some((palette.accent_network.with_alpha(0.65), 1.0))
                } else {
                    None
                },
            });

            prims.push(DrawPrimitive::Text {
                rect: RectF::new(nrect.x + 10.0, nrect.y, 18.0, nrect.h),
                text: ICON_WIFI.to_string(),
                font: FontSlot::Icon,
                color: if item.connected {
                    palette.accent_network
                } else {
                    palette.text_primary
                },
                center_x: false,
            });

            let ssid_display = truncate_str(&item.ssid, 21);
            prims.push(DrawPrimitive::Text {
                rect: RectF::new(nrect.x + 30.0, nrect.y, nrect.w - 134.0, nrect.h),
                text: ssid_display,
                font: FontSlot::Ui,
                color: palette.text_primary,
                center_x: false,
            });

            if item.secured {
                prims.push(DrawPrimitive::Text {
                    rect: RectF::new(nrect.x + nrect.w - 104.0, nrect.y, 16.0, nrect.h),
                    text: ICON_LOCK.to_string(),
                    font: FontSlot::Icon,
                    color: palette.text_muted,
                    center_x: false,
                });
            }

            let right_tag = if item.connected {
                format!("{}% Bağlı", item.signal_quality)
            } else if is_hover {
                "Bağlan".to_string()
            } else if item.saved {
                format!("{}% Kayıtlı", item.signal_quality)
            } else {
                format!("{}%", item.signal_quality)
            };

            prims.push(DrawPrimitive::Text {
                rect: RectF::new(nrect.x + nrect.w - 86.0, nrect.y, 80.0, nrect.h),
                text: right_tag,
                font: FontSlot::Mono,
                color: if item.connected {
                    palette.accent_network
                } else if is_hover {
                    palette.text_primary
                } else {
                    palette.text_muted
                },
                center_x: true,
            });

            if !item.connected {
                hits.push(FlyoutHitRegion {
                    id: nid,
                    rect: nrect,
                    action: FlyoutAction::ConnectWifi {
                        ssid: item.ssid.clone(),
                        profile_name: item.profile_name.clone(),
                    },
                });
            }

            cur_y += 37.0;
        }
    }

    // 4. Alt Düğmeler: Ağları Tara & Ağ Ayarları
    cur_y += 4.0;
    let scan_id = next_id;
    next_id += 1;
    let scan_rect = RectF::new(pad, cur_y, 112.0, 28.0);
    draw_footer_button(
        &mut prims,
        scan_rect,
        ICON_REFRESH,
        "Ağları Tara",
        state.hovered_id == Some(scan_id),
        palette,
    );
    hits.push(FlyoutHitRegion {
        id: scan_id,
        rect: scan_rect,
        action: FlyoutAction::ScanWifi,
    });

    let set_id = next_id;
    let set_rect = RectF::new(pad + 120.0, cur_y, w - pad * 2.0 - 120.0, 28.0);
    draw_footer_button(
        &mut prims,
        set_rect,
        ICON_SETTINGS,
        "Wi-Fi Ayarları",
        state.hovered_id == Some(set_id),
        palette,
    );
    hits.push(FlyoutHitRegion {
        id: set_id,
        rect: set_rect,
        action: FlyoutAction::OpenWifiSettings,
    });

    let total_h = cur_y + 28.0 + 12.0;
    wrap_flyout_panel(w, total_h, cfg, palette, prims, hits, 0.0, 0.0)
}

fn build_settings_flyout(
    state: &FlyoutViewState,
    cfg: &AppConfig,
    palette: &ResolvedPalette,
) -> FlyoutScene {
    let w = 334.0;
    let pad = 14.0;
    let mut prims = Vec::new();
    let mut hits = Vec::new();
    let mut next_id = 1usize;

    // 1. Başlık
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(pad, 12.0, 22.0, 24.0),
        text: ICON_SETTINGS.to_string(),
        font: FontSlot::Icon,
        color: palette.accent,
        center_x: false,
    });
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(pad + 24.0, 12.0, 180.0, 24.0),
        text: "UmbraBar Ayarları".to_string(),
        font: FontSlot::Ui,
        color: palette.text_primary,
        center_x: false,
    });
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(w - pad - 56.0, 12.0, 56.0, 24.0),
        text: "v1.0".to_string(),
        font: FontSlot::Mono,
        color: palette.text_muted,
        center_x: true,
    });

    // 2. Tema Seçici (3x2 Renk Örnekli Düğme Izgarası — Tıklayınca menü de canlı renk değiştirir!)
    let mut cur_y = 42.0;
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(pad, cur_y, w - pad * 2.0, 18.0),
        text: "Tema".to_string(),
        font: FontSlot::Ui,
        color: palette.text_muted,
        center_x: false,
    });
    cur_y += 21.0;

    let themes: &[(&str, &str, Rgba)] = &[
        ("catppuccin-mocha", "Catppuccin", Rgba::from_u8(137, 180, 250, 255)),
        ("tokyo-night", "Tokyo Night", Rgba::from_u8(122, 162, 247, 255)),
        ("nord", "Nord", Rgba::from_u8(136, 192, 208, 255)),
        ("gruvbox-dark", "Gruvbox", Rgba::from_u8(250, 189, 47, 255)),
        ("cyberpunk", "Cyberpunk", Rgba::from_u8(0, 240, 255, 255)),
        ("fluent-light", "Fluent Açık", Rgba::from_u8(0, 103, 192, 255)),
    ];
    let cur_preset = cfg.theme.preset.trim().to_ascii_lowercase();
    let t_gap = 6.0;
    let t_w = (w - pad * 2.0 - t_gap * 2.0) / 3.0;
    let t_h = 27.0;

    for (idx, &(key, label, swatch)) in themes.iter().enumerate() {
        let col = (idx % 3) as f32;
        let row = (idx / 3) as f32;
        let tx = pad + col * (t_w + t_gap);
        let ty = cur_y + row * (t_h + 5.0);
        let trect = RectF::new(tx, ty, t_w, t_h);
        let tid = next_id;
        next_id += 1;

        let active = cur_preset == key;
        let hovered = state.hovered_id == Some(tid);

        prims.push(DrawPrimitive::RoundedBox {
            rect: trect,
            radius: 6.5,
            fill: if active {
                palette.accent.with_alpha(0.22)
            } else if hovered {
                palette.pill_hover_bg
            } else {
                palette.pill_bg
            },
            border: if active {
                Some((palette.accent.with_alpha(0.80), 1.0))
            } else {
                None
            },
        });

        // Renk noktası (swatch)
        prims.push(DrawPrimitive::RoundedBox {
            rect: RectF::new(tx + 7.0, ty + (t_h - 8.0) * 0.5, 8.0, 8.0),
            radius: 4.0,
            fill: swatch,
            border: None,
        });

        prims.push(DrawPrimitive::Text {
            rect: RectF::new(tx + 19.0, ty, t_w - 22.0, t_h),
            text: label.to_string(),
            font: FontSlot::Ui,
            color: palette.text_primary,
            center_x: false,
        });

        hits.push(FlyoutHitRegion {
            id: tid,
            rect: trect,
            action: FlyoutAction::Menu(MenuAction::SelectTheme(key)),
        });
    }

    cur_y += (t_h + 5.0) * 2.0 + 6.0;

    // 3. Görünüm & Davranış Anahtarları
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(pad, cur_y, w - pad * 2.0, 18.0),
        text: "Görünüm ve Davranış".to_string(),
        font: FontSlot::Ui,
        color: palette.text_muted,
        center_x: false,
    });
    cur_y += 21.0;

    let is_island = !cfg.bar.layout_mode.eq_ignore_ascii_case("bar");
    let is_bottom = cfg.bar.position.eq_ignore_ascii_case("bottom");
    let startup_on = is_startup_enabled();

    let rows: &[(&str, &str, bool, MenuAction)] = &[
        (
            "Çubuk Görünürlüğü",
            if state.bar_user_visible { "Görünür" } else { "Gizli" },
            state.bar_user_visible,
            MenuAction::ToggleVisibility,
        ),
        (
            "Çubuk Stili",
            if is_island { "Yüzen Adalar" } else { "Tam Çubuk" },
            is_island,
            MenuAction::ToggleLayoutMode,
        ),
        (
            "Ekran Konumu",
            if is_bottom { "Alt" } else { "Üst" },
            !is_bottom,
            MenuAction::TogglePosition,
        ),
        (
            "Ekran Alanı Ayır (AppBar)",
            if cfg.bar.reserve_space { "Açık" } else { "Kapalı" },
            cfg.bar.reserve_space,
            MenuAction::ToggleReserveSpace,
        ),
        (
            "Büyütülmüş Pencerede Sade Mod",
            if cfg.bar.clock_only_when_maximized { "Açık" } else { "Kapalı" },
            cfg.bar.clock_only_when_maximized,
            MenuAction::ToggleMaximizedClockOnly,
        ),
        (
            "Oyunda / Tam Ekranda Gizle",
            if cfg.bar.hide_on_fullscreen { "Açık" } else { "Kapalı" },
            cfg.bar.hide_on_fullscreen,
            MenuAction::ToggleFullscreenHide,
        ),
        (
            "Windows Açılışında Başlat",
            if startup_on { "Açık" } else { "Kapalı" },
            startup_on,
            MenuAction::ToggleRunAtStartup,
        ),
    ];

    let row_h = 28.0;
    for &(title, status_lbl, is_on, menu_act) in rows {
        let rid = next_id;
        next_id += 1;
        let rrect = RectF::new(pad, cur_y, w - pad * 2.0, row_h);
        let hovered = state.hovered_id == Some(rid);

        prims.push(DrawPrimitive::RoundedBox {
            rect: rrect,
            radius: 6.5,
            fill: if hovered {
                palette.pill_hover_bg
            } else {
                palette.pill_bg
            },
            border: None,
        });

        prims.push(DrawPrimitive::Text {
            rect: RectF::new(rrect.x + 10.0, rrect.y, rrect.w - 102.0, rrect.h),
            text: title.to_string(),
            font: FontSlot::Ui,
            color: palette.text_primary,
            center_x: false,
        });

        let badge_w = 84.0;
        let badge_rect = RectF::new(rrect.x + rrect.w - badge_w - 5.0, rrect.y + 3.5, badge_w, row_h - 7.0);
        prims.push(DrawPrimitive::RoundedBox {
            rect: badge_rect,
            radius: 5.5,
            fill: if is_on {
                palette.accent.with_alpha(0.22)
            } else {
                Rgba::new(1.0, 1.0, 1.0, 0.05)
            },
            border: None,
        });
        prims.push(DrawPrimitive::Text {
            rect: badge_rect,
            text: status_lbl.to_string(),
            font: FontSlot::Mono,
            color: if is_on {
                palette.accent
            } else {
                palette.text_muted
            },
            center_x: true,
        });

        hits.push(FlyoutHitRegion {
            id: rid,
            rect: rrect,
            action: FlyoutAction::Menu(menu_act),
        });
        cur_y += row_h + 4.0;
    }

    // 4. Windows Görev Çubuğu Seçici (3 Parçalı Seçim Düğmesi)
    cur_y += 4.0;
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(pad, cur_y, w - pad * 2.0, 18.0),
        text: "Windows Görev Çubuğu".to_string(),
        font: FontSlot::Ui,
        color: palette.text_muted,
        center_x: false,
    });
    cur_y += 21.0;

    let tb_cur = cfg.bar.taskbar_mode.trim().to_ascii_lowercase();
    let tb_opts: &[(&str, &str)] = &[
        ("normal", "Normal"),
        ("auto_hide", "Oto-Gizle"),
        ("hidden", "Tam Gizle"),
    ];
    let seg_w = (w - pad * 2.0 - 10.0) / 3.0;
    for (i, &(mode_key, lbl)) in tb_opts.iter().enumerate() {
        let sid = next_id;
        next_id += 1;
        let sx = pad + (i as f32) * (seg_w + 5.0);
        let srect = RectF::new(sx, cur_y, seg_w, 26.0);
        let active = (mode_key == "normal" && tb_cur != "auto_hide" && tb_cur != "hidden")
            || tb_cur == mode_key;
        let hovered = state.hovered_id == Some(sid);

        prims.push(DrawPrimitive::RoundedBox {
            rect: srect,
            radius: 6.5,
            fill: if active {
                palette.pill_active_bg
            } else if hovered {
                palette.pill_hover_bg
            } else {
                palette.pill_bg
            },
            border: None,
        });
        prims.push(DrawPrimitive::Text {
            rect: srect,
            text: lbl.to_string(),
            font: FontSlot::Ui,
            color: if active {
                palette.text_on_accent
            } else {
                palette.text_primary
            },
            center_x: true,
        });
        hits.push(FlyoutHitRegion {
            id: sid,
            rect: srect,
            action: FlyoutAction::Menu(MenuAction::SetTaskbarMode(mode_key)),
        });
    }
    cur_y += 34.0;

    // 5. Alt Eylem Çubuğu: config.toml Aç | Yenile | Çıkış
    let btn1_w = 132.0;
    let btn2_w = 82.0;
    let btn3_w = w - pad * 2.0 - btn1_w - btn2_w - 12.0;

    let cfg_id = next_id;
    next_id += 1;
    let cfg_rect = RectF::new(pad, cur_y, btn1_w, 28.0);
    draw_footer_button(
        &mut prims,
        cfg_rect,
        ICON_EDIT,
        "config.toml Aç",
        state.hovered_id == Some(cfg_id),
        palette,
    );
    hits.push(FlyoutHitRegion {
        id: cfg_id,
        rect: cfg_rect,
        action: FlyoutAction::Menu(MenuAction::OpenConfig),
    });

    let rel_id = next_id;
    next_id += 1;
    let rel_rect = RectF::new(pad + btn1_w + 6.0, cur_y, btn2_w, 28.0);
    draw_footer_button(
        &mut prims,
        rel_rect,
        ICON_REFRESH,
        "Yenile",
        state.hovered_id == Some(rel_id),
        palette,
    );
    hits.push(FlyoutHitRegion {
        id: rel_id,
        rect: rel_rect,
        action: FlyoutAction::Menu(MenuAction::ReloadConfig),
    });

    let exit_id = next_id;
    let exit_rect = RectF::new(pad + btn1_w + btn2_w + 12.0, cur_y, btn3_w, 28.0);
    let exit_hover = state.hovered_id == Some(exit_id);
    prims.push(DrawPrimitive::RoundedBox {
        rect: exit_rect,
        radius: 7.0,
        fill: if exit_hover {
            palette.critical.with_alpha(0.32)
        } else {
            palette.critical.with_alpha(0.16)
        },
        border: None,
    });
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(exit_rect.x + 8.0, exit_rect.y, 16.0, exit_rect.h),
        text: ICON_POWER.to_string(),
        font: FontSlot::Icon,
        color: palette.critical,
        center_x: false,
    });
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(exit_rect.x + 25.0, exit_rect.y, exit_rect.w - 28.0, exit_rect.h),
        text: "Çıkış".to_string(),
        font: FontSlot::Ui,
        color: palette.critical,
        center_x: false,
    });
    hits.push(FlyoutHitRegion {
        id: exit_id,
        rect: exit_rect,
        action: FlyoutAction::Menu(MenuAction::Exit),
    });

    let total_h = cur_y + 28.0 + 12.0;
    wrap_flyout_panel(w, total_h, cfg, palette, prims, hits, 0.0, 0.0)
}

fn draw_empty_notice(
    prims: &mut Vec<DrawPrimitive>,
    rect: RectF,
    msg: &str,
    palette: &ResolvedPalette,
) {
    prims.push(DrawPrimitive::RoundedBox {
        rect,
        radius: 8.0,
        fill: palette.pill_bg,
        border: None,
    });
    prims.push(DrawPrimitive::Text {
        rect,
        text: msg.to_string(),
        font: FontSlot::Ui,
        color: palette.text_muted,
        center_x: true,
    });
}

fn draw_footer_button(
    prims: &mut Vec<DrawPrimitive>,
    rect: RectF,
    icon: &str,
    label: &str,
    hovered: bool,
    palette: &ResolvedPalette,
) {
    prims.push(DrawPrimitive::RoundedBox {
        rect,
        radius: 7.0,
        fill: if hovered {
            palette.pill_hover_bg
        } else {
            palette.pill_bg
        },
        border: None,
    });
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(rect.x + 10.0, rect.y, 16.0, rect.h),
        text: icon.to_string(),
        font: FontSlot::Icon,
        color: palette.text_muted,
        center_x: false,
    });
    prims.push(DrawPrimitive::Text {
        rect: RectF::new(rect.x + 28.0, rect.y, rect.w - 34.0, rect.h),
        text: label.to_string(),
        font: FontSlot::Ui,
        color: palette.text_primary,
        center_x: false,
    });
}

#[allow(clippy::too_many_arguments)]
fn wrap_flyout_panel(
    width_dip: f32,
    height_dip: f32,
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    mut primitives: Vec<DrawPrimitive>,
    hits: Vec<FlyoutHitRegion>,
    slider_track_x: f32,
    slider_track_w: f32,
) -> FlyoutScene {
    // Panel ana gövdesi (hafif daha opak cam efekti + ince çerçeve)
    let panel_bg = Rgba::new(
        palette.bar_bg.r,
        palette.bar_bg.g,
        palette.bar_bg.b,
        palette.bar_bg.a.max(0.95),
    );
    primitives.insert(
        0,
        DrawPrimitive::RoundedBox {
            rect: RectF::new(0.5, 0.5, width_dip - 1.0, height_dip - 1.0),
            radius: (cfg.bar.corner_radius + 2.5).max(10.0),
            fill: panel_bg,
            border: Some((palette.bar_border, 1.0)),
        },
    );

    FlyoutScene {
        width_dip,
        height_dip,
        slider_track_x,
        slider_track_w,
        render_scene: SceneLayout {
            primitives,
            hit_regions: Vec::new(),
        },
        hits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyMeasurer;
    impl TextMeasurer for DummyMeasurer {
        fn measure(&self, text: &str, _font: FontSlot) -> (f32, f32) {
            (text.chars().count() as f32 * 7.5, 14.0)
        }
    }

    #[test]
    fn all_four_flyout_panels_build_cleanly() {
        let cfg = AppConfig::default();
        let pal = cfg.palette();
        let snap = BarSnapshot::default();
        let st = FlyoutViewState::default();
        let m = DummyMeasurer;

        for kind in [
            FlyoutKind::Calendar,
            FlyoutKind::Volume,
            FlyoutKind::Bluetooth,
            FlyoutKind::Wifi,
            FlyoutKind::Settings,
        ] {
            let scene = build_flyout_scene(kind, &st, &cfg, &pal, &snap, &m);
            assert!(scene.width_dip >= 280.0);
            assert!(scene.height_dip >= 120.0);
            assert!(!scene.render_scene.primitives.is_empty());
            assert!(!scene.hits.is_empty());
        }
    }
}

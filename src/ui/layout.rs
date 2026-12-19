use crate::config::{AppConfig, ResolvedPalette, Rgba};
use crate::providers::system::{format_speed, NetKind};
use crate::providers::window_wm::WmBackendKind;
use crate::providers::BarSnapshot;
use crate::ui::flyout::FlyoutKind;

#[derive(Debug, Clone, Copy, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= (self.x + self.w) && py >= self.y && py <= (self.y + self.h)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitAction {
    FocusWorkspace(String),
    OpenTaskView,
    CreateWindowsDesktop,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    ToggleKeyboardLayout,
    ShowDesktop,
    ToggleFlyout(FlyoutKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontSlot {
    Ui,
    UiLarge,
    Mono,
    Icon,
}

#[derive(Debug, Clone)]
pub enum DrawPrimitive {
    RoundedBox {
        rect: RectF,
        radius: f32,
        fill: Rgba,
        border: Option<(Rgba, f32)>,
    },
    ProgressBar {
        rect: RectF,
        radius: f32,
        track_color: Rgba,
        fill_color: Rgba,
        ratio: f32,
    },
    Text {
        rect: RectF,
        text: String,
        font: FontSlot,
        color: Rgba,
        center_x: bool,
    },
}

#[derive(Debug, Clone)]
pub struct HitRegion {
    pub id: usize,
    pub rect: RectF,
    pub action: HitAction,
}

#[derive(Debug, Default, Clone)]
pub struct SceneLayout {
    pub primitives: Vec<DrawPrimitive>,
    pub hit_regions: Vec<HitRegion>,
}

pub trait TextMeasurer {
    fn measure(&self, text: &str, font: FontSlot) -> (f32, f32);
}

// Segoe Fluent Icons / Segoe MDL2 Assets kod noktaları
const ICON_WIFI: &str = "\u{E701}";
const ICON_BLUETOOTH: &str = "\u{E702}";
const ICON_ETHERNET: &str = "\u{E839}";
const ICON_GLOBE: &str = "\u{E774}";
const ICON_CPU: &str = "\u{E950}";
const ICON_MEMORY: &str = "\u{E957}";
const ICON_MUSIC: &str = "\u{E8D6}";
const ICON_PREV: &str = "\u{E892}";
const ICON_PLAY: &str = "\u{E768}";
const ICON_PAUSE: &str = "\u{E769}";
const ICON_NEXT: &str = "\u{E893}";
const ICON_MUTE: &str = "\u{E74F}";
const ICON_VOL0: &str = "\u{E992}";
const ICON_VOL1: &str = "\u{E993}";
const ICON_VOL2: &str = "\u{E994}";
const ICON_VOL3: &str = "\u{E995}";
const ICON_BATTERY_FULL: &str = "\u{EBAA}";
const ICON_BATTERY_MID: &str = "\u{EBA5}";
const ICON_BATTERY_LOW: &str = "\u{EBA2}";
const ICON_BATTERY_CHARGING: &str = "\u{EBB3}";
const ICON_KEYBOARD: &str = "\u{E765}";
const ICON_SHOW_DESKTOP: &str = "\u{E7F4}";
const ICON_CLOCK: &str = "\u{E787}";
const ICON_WINDOW: &str = "\u{E737}";
const ICON_TASKVIEW: &str = "\u{E7C4}";
const ICON_PLUS: &str = "\u{E710}";

#[derive(Clone)]
struct BuiltModule {
    width: f32,
    primitives: Vec<DrawPrimitive>,
    hits: Vec<(RectF, HitAction)>,
}

impl BuiltModule {
    fn translate(&mut self, dx: f32, dy: f32) {
        for p in &mut self.primitives {
            match p {
                DrawPrimitive::RoundedBox { rect, .. }
                | DrawPrimitive::ProgressBar { rect, .. }
                | DrawPrimitive::Text { rect, .. } => {
                    rect.x += dx;
                    rect.y += dy;
                }
            }
        }
        for (rect, _) in &mut self.hits {
            rect.x += dx;
            rect.y += dy;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_scene(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    bar_width_dip: f32,
    bar_height_dip: f32,
    hovered_hit_id: Option<usize>,
    clock_only: bool,
    open_flyout: Option<FlyoutKind>,
) -> SceneLayout {
    let pill_h = (bar_height_dip - cfg.bar.island_padding_y * 2.0).max(18.0);
    let island_mode = !cfg.bar.layout_mode.eq_ignore_ascii_case("bar");
    let island_gap = 10.0;

    let mut hit_counter: usize = 1;

    // Pencere büyütülmüşse ve reserve_space kapalıysa (clock_only / sade mod):
    // Yalnızca `maximized_modules` (varsayılan: Saat + Masaüstünü Göster) tam ortada yüzen ada olarak çizilir;
    // sol sekmeler ve sağ üst - □ X tuşları %100 açık ve tıklanabilir kalır!
    if clock_only {
        let compact_names = if cfg.bar.maximized_modules.is_empty() {
            &cfg.layout.center
        } else {
            &cfg.bar.maximized_modules
        };
        let max_mods = build_group(
            compact_names,
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            None,
            false,
            hovered_hit_id,
            open_flyout,
            &mut hit_counter,
        );
        let max_w = group_total_width(&max_mods, cfg);
        let max_x = ((bar_width_dip - max_w) * 0.5).max(0.0);

        let mut scene = SceneLayout::default();
        if !max_mods.is_empty() && max_w > 0.0 {
            emit_island_or_group(
                &mut scene,
                max_mods,
                max_x,
                max_w,
                bar_height_dip,
                pill_h,
                true, // Bar modunda olsa bile yanları kapatmamak için yüzen ada olarak çiz
                cfg,
                palette,
            );
        }
        return scene;
    }

    // 1. Önce merkez grubunu (saat/takvim) tam genişlikte oluştur — HER ZAMAN TAM ORTADA durur!
    let center_mods = build_group(
        &cfg.layout.center,
        cfg,
        palette,
        snap,
        measurer,
        pill_h,
        None,
        false,
        hovered_hit_id,
        open_flyout,
        &mut hit_counter,
    );
    let center_w = group_total_width(&center_mods, cfg);

    // Saat/merkez adası ekranın tam matematiksel ortasına sabitlenir
    let center_x = if center_w > 0.0 {
        ((bar_width_dip - center_w) * 0.5).max(0.0)
    } else {
        bar_width_dip * 0.5
    };

    // 2. Sağ grubun tam ortadaki saate çarpmaması için kesin piksel sınırı
    let max_right_w = if center_w > 0.0 {
        (bar_width_dip - (center_x + center_w + island_gap)).max(0.0)
    } else {
        (bar_width_dip * 0.55).max(0.0)
    };

    let right_hit_checkpoint = hit_counter;
    let mut right_mods = build_group(
        &cfg.layout.right,
        cfg,
        palette,
        snap,
        measurer,
        pill_h,
        Some(max_right_w),
        false,
        hovered_hit_id,
        open_flyout,
        &mut hit_counter,
    );
    let mut right_w = group_total_width(&right_mods, cfg);

    // Küçük/yüksek DPI ekranlarda sağ grup tam ortadaki saate yaklaşırsa otomatik kompakt moda geç
    if right_w > max_right_w && max_right_w > 0.0 {
        hit_counter = right_hit_checkpoint;
        right_mods = build_group(
            &cfg.layout.right,
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            Some(max_right_w),
            true,
            hovered_hit_id,
            open_flyout,
            &mut hit_counter,
        );
        right_w = group_total_width(&right_mods, cfg);
    }
    let right_x = (bar_width_dip - right_w).max(0.0);

    // 3. Sol grubun (workspaces + active_window) kesin piksel tavanı: tam ortadaki saate island_gap kadar yaklaşabilir
    let max_left_w = if center_w > 0.0 {
        (center_x - island_gap).max(0.0)
    } else if right_w > 0.0 {
        (right_x - island_gap).max(0.0)
    } else {
        bar_width_dip
    };

    let left_mods = build_group(
        &cfg.layout.left,
        cfg,
        palette,
        snap,
        measurer,
        pill_h,
        Some(max_left_w),
        false,
        hovered_hit_id,
        open_flyout,
        &mut hit_counter,
    );
    let left_w = group_total_width(&left_mods, cfg);

    let mut scene = SceneLayout::default();

    // "bar" modundaysa tek parça arka plan çiz
    if !island_mode {
        scene.primitives.push(DrawPrimitive::RoundedBox {
            rect: RectF::new(
                0.5,
                0.5,
                (bar_width_dip - 1.0).max(1.0),
                (bar_height_dip - 1.0).max(1.0),
            ),
            radius: cfg.bar.corner_radius,
            fill: palette.bar_bg,
            border: Some((palette.bar_border, 1.0)),
        });
    }

    // 1. Sol Ada / Grup
    if !left_mods.is_empty() && left_w > 0.0 {
        emit_island_or_group(
            &mut scene,
            left_mods,
            0.0,
            left_w,
            bar_height_dip,
            pill_h,
            island_mode,
            cfg,
            palette,
        );
    }

    // 2. Sağ Ada / Grup
    if !right_mods.is_empty() && right_w > 0.0 {
        emit_island_or_group(
            &mut scene,
            right_mods,
            right_x,
            right_w,
            bar_height_dip,
            pill_h,
            island_mode,
            cfg,
            palette,
        );
    }

    // 3. Merkez Ada / Grup (en son çizilir, hiçbir koşulda üstü kapanmaz)
    if !center_mods.is_empty() && center_w > 0.0 {
        emit_island_or_group(
            &mut scene,
            center_mods,
            center_x,
            center_w,
            bar_height_dip,
            pill_h,
            island_mode,
            cfg,
            palette,
        );
    }

    scene
}

#[allow(clippy::too_many_arguments)]
fn emit_island_or_group(
    scene: &mut SceneLayout,
    mods: Vec<(usize, BuiltModule)>,
    island_x: f32,
    island_w: f32,
    bar_h: f32,
    pill_h: f32,
    island_mode: bool,
    cfg: &AppConfig,
    palette: &ResolvedPalette,
) {
    if island_mode {
        scene.primitives.push(DrawPrimitive::RoundedBox {
            rect: RectF::new(
                island_x + 0.5,
                0.5,
                (island_w - 1.0).max(1.0),
                (bar_h - 1.0).max(1.0),
            ),
            radius: cfg.bar.corner_radius,
            fill: palette.bar_bg,
            border: Some((palette.bar_border, 1.0)),
        });
    }

    let mut cursor_x = island_x + cfg.bar.island_padding_x;
    let pill_y = (bar_h - pill_h) * 0.5;

    for (base_hit_id, mut m) in mods {
        m.translate(cursor_x, pill_y);
        scene.primitives.extend(m.primitives);
        for (idx, (rect, action)) in m.hits.into_iter().enumerate() {
            scene.hit_regions.push(HitRegion {
                id: base_hit_id + idx,
                rect,
                action,
            });
        }
        cursor_x += m.width + cfg.bar.module_gap;
    }
}

fn group_total_width_indexed(mods: &[(usize, BuiltModule)], cfg: &AppConfig) -> f32 {
    if mods.is_empty() {
        return 0.0;
    }
    let inner: f32 = mods.iter().map(|(_, m)| m.width).sum::<f32>()
        + cfg.bar.module_gap * (mods.len().saturating_sub(1) as f32);
    inner + cfg.bar.island_padding_x * 2.0
}

fn is_elastic_module(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "active_window" | "media"
    )
}

#[allow(clippy::too_many_arguments)]
fn build_group(
    names: &[String],
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    max_group_w: Option<f32>,
    compact: bool,
    hovered_hit_id: Option<usize>,
    open_flyout: Option<FlyoutKind>,
    hit_counter: &mut usize,
) -> Vec<(usize, BuiltModule)> {
    // Her modüle kararlı bir başlangıç hit_id aralığı ayır (16 slot/modül fazlasıyla yeterli)
    let mut slots: Vec<Option<(usize, BuiltModule)>> = vec![None; names.len()];
    let mut base_ids: Vec<usize> = Vec::with_capacity(names.len());
    for _ in names {
        base_ids.push(*hit_counter);
        *hit_counter += 24;
    }

    // 1. Geçiş: Sabit genişlikli modülleri (workspaces, cpu, ram, clock vb.) önce oluştur
    let mut fixed_sum_w = 0.0f32;
    let mut fixed_count = 0usize;
    let mut elastic_indices = Vec::new();

    for (idx, name) in names.iter().enumerate() {
        if is_elastic_module(name) {
            elastic_indices.push(idx);
            continue;
        }
        if let Some(m) = build_single_module(
            name,
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            None,
            compact,
            hovered_hit_id,
            open_flyout,
            base_ids[idx],
        ) {
            fixed_sum_w += m.width;
            fixed_count += 1;
            slots[idx] = Some((base_ids[idx], m));
        }
    }

    // 2. Geçiş: Esnek metin modüllerine (active_window, media) kalan gerçek piksel bütçesini dağıt
    let mut elastic_used_w = 0.0f32;
    let mut elastic_built_count = 0usize;
    let total_elastic = elastic_indices.len();

    for (e_pos, idx) in elastic_indices.into_iter().enumerate() {
        let remaining_elastic = (total_elastic - e_pos).max(1) as f32;
        let budget = max_group_w.map(|max_w| {
            let active_so_far = fixed_count + elastic_built_count;
            let gaps_w = if active_so_far > 0 {
                cfg.bar.module_gap * (active_so_far as f32)
            } else {
                0.0
            };
            let used_inner = fixed_sum_w + elastic_used_w + gaps_w;
            let avail_inner = (max_w - cfg.bar.island_padding_x * 2.0 - used_inner).max(0.0);
            avail_inner / remaining_elastic
        });

        if let Some(m) = build_single_module(
            &names[idx],
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            budget,
            compact,
            hovered_hit_id,
            open_flyout,
            base_ids[idx],
        ) {
            elastic_used_w += m.width;
            elastic_built_count += 1;
            slots[idx] = Some((base_ids[idx], m));
        }
    }

    slots.into_iter().flatten().collect()
}

fn group_total_width(mods: &[(usize, BuiltModule)], cfg: &AppConfig) -> f32 {
    group_total_width_indexed(mods, cfg)
}

#[allow(clippy::too_many_arguments)]
fn build_single_module(
    name: &str,
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    max_width_budget: Option<f32>,
    compact: bool,
    hovered_hit_id: Option<usize>,
    open_flyout: Option<FlyoutKind>,
    base_hit_id: usize,
) -> Option<BuiltModule> {
    match name.trim().to_ascii_lowercase().as_str() {
        "workspaces" => Some(build_workspaces_module(
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            hovered_hit_id,
            base_hit_id,
        )),
        "active_window" => build_active_window_module(
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            max_width_budget,
        ),
        "media" => build_media_module(
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            max_width_budget,
            hovered_hit_id,
            base_hit_id,
        ),
        "network" | "wifi" => build_network_module(
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            compact,
            hovered_hit_id == Some(base_hit_id),
            open_flyout == Some(FlyoutKind::Wifi),
        ),
        "bluetooth" | "bt" => Some(build_bluetooth_module(
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            hovered_hit_id == Some(base_hit_id),
            open_flyout == Some(FlyoutKind::Bluetooth),
        )),
        "cpu" => Some(build_cpu_module(cfg, palette, snap, measurer, pill_h, compact)),
        "memory" => Some(build_memory_module(cfg, palette, snap, measurer, pill_h, compact)),
        "battery" => build_battery_module(cfg, palette, snap, measurer, pill_h),
        "volume" => Some(build_volume_module(
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            hovered_hit_id == Some(base_hit_id),
            open_flyout == Some(FlyoutKind::Volume),
        )),
        "keyboard" => Some(build_keyboard_module(
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            hovered_hit_id == Some(base_hit_id),
        )),
        "show_desktop" | "desktop" => Some(build_show_desktop_module(
            cfg,
            palette,
            measurer,
            pill_h,
            hovered_hit_id == Some(base_hit_id),
        )),
        "clock" => Some(build_clock_module(
            cfg,
            palette,
            snap,
            measurer,
            pill_h,
            hovered_hit_id == Some(base_hit_id),
            open_flyout == Some(FlyoutKind::Calendar),
        )),
        _ => None,
    }
}

fn build_workspaces_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    hovered_hit_id: Option<usize>,
    base_hit_id: usize,
) -> BuiltModule {
    let mut primitives = Vec::new();
    let mut hits = Vec::new();
    let pad_x = 5.0;
    let inner_gap = 4.0;
    let item_h = (pill_h - 4.0).max(16.0);
    let item_y = (pill_h - item_h) * 0.5;
    let mut cx = pad_x;
    let mut local_hit_idx = 0usize;

    let ws_cfg = &cfg.modules.workspaces;
    let ws = &snap.workspaces;

    // 1. Windows modunda Görev Görünümü (Win+Tab) veya Tiling WM rozeti
    if ws.backend == WmBackendKind::Windows && ws_cfg.show_task_view_button {
        let btn_w = 22.0;
        let is_hover = hovered_hit_id == Some(base_hit_id + local_hit_idx);
        let rect = RectF::new(cx, item_y, btn_w, item_h);
        if is_hover {
            primitives.push(DrawPrimitive::RoundedBox {
                rect,
                radius: (cfg.bar.pill_radius - 1.5).max(4.0),
                fill: palette.pill_hover_bg,
                border: None,
            });
        }
        primitives.push(DrawPrimitive::Text {
            rect,
            text: ICON_TASKVIEW.to_string(),
            font: FontSlot::Icon,
            color: palette.accent_workspaces,
            center_x: true,
        });
        hits.push((rect, HitAction::OpenTaskView));
        local_hit_idx += 1;
        cx += btn_w + inner_gap;
    } else if ws_cfg.show_wm_badge && ws.backend != WmBackendKind::Windows {
        let badge = if let Some(ref hint) = ws.layout_hint {
            format!("{} {}", ws.backend.badge_label(), hint)
        } else {
            ws.backend.badge_label().to_string()
        };
        let (tw, _) = measurer.measure(&badge, FontSlot::Mono);
        let bw = tw + 10.0;
        let rect = RectF::new(cx, item_y, bw, item_h);
        primitives.push(DrawPrimitive::RoundedBox {
            rect,
            radius: (cfg.bar.pill_radius - 1.5).max(4.0),
            fill: palette.accent_workspaces.with_alpha(0.18),
            border: None,
        });
        primitives.push(DrawPrimitive::Text {
            rect,
            text: badge,
            font: FontSlot::Mono,
            color: palette.accent_workspaces,
            center_x: true,
        });
        cx += bw + inner_gap;
    }

    // 2. Çalışma alanı düğmeleri
    for item in &ws.items {
        let (tw, _) = measurer.measure(&item.label, FontSlot::Mono);
        let min_w = if item.focused { 26.0 } else { 22.0 };
        let bw = (tw + 12.0).max(min_w);
        let rect = RectF::new(cx, item_y, bw, item_h);
        let is_hover = hovered_hit_id == Some(base_hit_id + local_hit_idx);

        let (bg, fg) = if item.focused {
            (palette.pill_active_bg, palette.text_on_accent)
        } else if is_hover {
            (palette.pill_hover_bg, palette.text_primary)
        } else if item.active_on_monitor {
            (
                palette.accent_workspaces.with_alpha(0.22),
                palette.text_primary,
            )
        } else {
            (Rgba::new(1.0, 1.0, 1.0, 0.04), palette.text_muted)
        };

        primitives.push(DrawPrimitive::RoundedBox {
            rect,
            radius: (cfg.bar.pill_radius - 1.5).max(4.0),
            fill: bg,
            border: None,
        });
        primitives.push(DrawPrimitive::Text {
            rect,
            text: item.label.clone(),
            font: FontSlot::Mono,
            color: fg,
            center_x: true,
        });

        hits.push((rect, HitAction::FocusWorkspace(item.id.clone())));
        local_hit_idx += 1;
        cx += bw + inner_gap;
    }

    // 3. Windows modunda yeni sanal masaüstü (+) düğmesi
    if ws.backend == WmBackendKind::Windows && ws_cfg.show_new_desktop_button {
        let bw = 20.0;
        let rect = RectF::new(cx, item_y, bw, item_h);
        let is_hover = hovered_hit_id == Some(base_hit_id + local_hit_idx);
        if is_hover {
            primitives.push(DrawPrimitive::RoundedBox {
                rect,
                radius: (cfg.bar.pill_radius - 1.5).max(4.0),
                fill: palette.pill_hover_bg,
                border: None,
            });
        }
        primitives.push(DrawPrimitive::Text {
            rect,
            text: ICON_PLUS.to_string(),
            font: FontSlot::Icon,
            color: if is_hover {
                palette.text_primary
            } else {
                palette.text_muted
            },
            center_x: true,
        });
        hits.push((rect, HitAction::CreateWindowsDesktop));
        cx += bw + inner_gap;
    }

    let total_w = (cx - inner_gap + pad_x).max(28.0);
    // Dış kapsül arka planını en alta ekle
    primitives.insert(
        0,
        DrawPrimitive::RoundedBox {
            rect: RectF::new(0.0, 0.0, total_w, pill_h),
            radius: cfg.bar.pill_radius,
            fill: palette.pill_bg,
            border: None,
        },
    );

    BuiltModule {
        width: total_w,
        primitives,
        hits,
    }
}

fn fit_text_to_pixel_budget(
    raw: &str,
    max_chars: usize,
    max_px: Option<f32>,
    measurer: &dyn TextMeasurer,
    font: FontSlot,
) -> String {
    if max_chars == 0 || raw.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = raw.chars().collect();
    let mut limit = chars.len().min(max_chars);

    let make_candidate = |lim: usize| -> String {
        if lim >= chars.len() {
            raw.to_string()
        } else if lim <= 1 {
            "…".to_string()
        } else {
            let kept: String = chars[..lim - 1].iter().collect();
            format!("{}…", kept.trim_end())
        }
    };

    let mut candidate = make_candidate(limit);
    if let Some(budget_px) = max_px {
        while limit > 1 && measurer.measure(&candidate, font).0 > budget_px {
            limit -= 1;
            candidate = make_candidate(limit);
        }
        if measurer.measure(&candidate, font).0 > budget_px {
            return String::new();
        }
    }
    candidate
}

fn build_active_window_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    max_width_budget: Option<f32>,
) -> Option<BuiltModule> {
    let aw_cfg = &cfg.modules.active_window;
    let pad = cfg.bar.pill_padding_x;
    let (icon_w, _) = measurer.measure(ICON_WINDOW, FontSlot::Icon);
    let (dot_w, _) = measurer.measure("·", FontSlot::Ui);

    // Kalan bütçe ikon + en az birkaç karakter için bile yetmiyorsa modülü gizle
    if let Some(b) = max_width_budget {
        if b < pad * 2.0 + icon_w + 22.0 {
            return None;
        }
    }

    let raw_title = if snap.active_window.title.is_empty() {
        aw_cfg.empty_text.clone()
    } else {
        snap.active_window.title.clone()
    };

    let mut proc_prefix = if aw_cfg.show_process_name
        && !snap.active_window.process_name.is_empty()
        && !snap.active_window.title.is_empty()
    {
        Some(snap.active_window.process_name.clone())
    } else {
        None
    };

    let calc_proc_extra = |p_opt: &Option<String>| -> f32 {
        p_opt
            .as_ref()
            .map(|p| measurer.measure(p, FontSlot::Ui).0 + 5.0 + dot_w + 5.0)
            .unwrap_or(0.0)
    };

    // Eğer bütçe dar ise ve uygulama adı tek başına bütçeyi boğuyorsa uygulama adı önekini kaldır
    if let Some(b) = max_width_budget {
        let base_overhead = pad * 2.0 + icon_w + 7.0 + calc_proc_extra(&proc_prefix);
        if b - base_overhead < 42.0 {
            proc_prefix = None;
        }
    }

    let title_budget_px = max_width_budget.map(|b| {
        (b - pad * 2.0 - icon_w - 7.0 - calc_proc_extra(&proc_prefix)).max(0.0)
    });

    let title = fit_text_to_pixel_budget(
        &raw_title,
        aw_cfg.max_chars,
        title_budget_px,
        measurer,
        FontSlot::Ui,
    );

    if title.is_empty() && proc_prefix.is_none() {
        return None;
    }

    let (title_w, _) = measurer.measure(&title, FontSlot::Ui);
    let mut cx = pad;
    let mut primitives = Vec::new();

    primitives.push(DrawPrimitive::Text {
        rect: RectF::new(cx, 0.0, icon_w + 2.0, pill_h),
        text: ICON_WINDOW.to_string(),
        font: FontSlot::Icon,
        color: palette.accent_window,
        center_x: false,
    });
    cx += icon_w + 7.0;

    if let Some(proc_name) = proc_prefix {
        let (pw, _) = measurer.measure(&proc_name, FontSlot::Ui);
        primitives.push(DrawPrimitive::Text {
            rect: RectF::new(cx, 0.0, pw + 2.0, pill_h),
            text: proc_name,
            font: FontSlot::Ui,
            color: palette.accent_window,
            center_x: false,
        });
        cx += pw + 5.0;

        primitives.push(DrawPrimitive::Text {
            rect: RectF::new(cx, 0.0, dot_w + 2.0, pill_h),
            text: "·".to_string(),
            font: FontSlot::Ui,
            color: palette.text_muted,
            center_x: false,
        });
        cx += dot_w + 5.0;
    }

    if !title.is_empty() {
        primitives.push(DrawPrimitive::Text {
            rect: RectF::new(cx, 0.0, title_w + 6.0, pill_h),
            text: title,
            font: FontSlot::Ui,
            color: palette.text_primary,
            center_x: false,
        });
        cx += title_w + pad;
    } else {
        cx += pad - 4.0;
    }

    primitives.insert(
        0,
        DrawPrimitive::RoundedBox {
            rect: RectF::new(0.0, 0.0, cx, pill_h),
            radius: cfg.bar.pill_radius,
            fill: palette.pill_bg,
            border: None,
        },
    );

    Some(BuiltModule {
        width: cx,
        primitives,
        hits: Vec::new(),
    })
}

#[allow(clippy::too_many_arguments)]
fn build_media_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    max_width_budget: Option<f32>,
    hovered_hit_id: Option<usize>,
    base_hit_id: usize,
) -> Option<BuiltModule> {
    let m_cfg = &cfg.modules.media;
    let media = &snap.media;

    if !media.has_session && m_cfg.hide_when_idle {
        return None;
    }

    let raw_track = if !media.has_session {
        "Medya Yok".to_string()
    } else if !media.artist.is_empty() && !media.title.is_empty() {
        format!("{} - {}", media.artist, media.title)
    } else if !media.title.is_empty() {
        media.title.clone()
    } else {
        media.artist.clone()
    };

    let pad = cfg.bar.pill_padding_x;
    let (icon_w, _) = measurer.measure(ICON_MUSIC, FontSlot::Icon);
    let controls_w = if m_cfg.show_controls && media.has_session {
        20.0 * 3.0 + 2.0 * 3.0 + 4.0
    } else {
        0.0
    };

    if let Some(b) = max_width_budget {
        if b < pad * 2.0 + icon_w + controls_w {
            return None;
        }
    }

    let track_budget_px = max_width_budget.map(|b| {
        (b - pad * 2.0 - icon_w - 7.0 - controls_w - 4.0).max(0.0)
    });

    let track_label = fit_text_to_pixel_budget(
        &raw_track,
        m_cfg.max_chars,
        track_budget_px,
        measurer,
        FontSlot::Ui,
    );

    let mut cx = pad;
    let mut primitives = Vec::new();
    let mut hits = Vec::new();

    primitives.push(DrawPrimitive::Text {
        rect: RectF::new(cx, 0.0, icon_w + 2.0, pill_h),
        text: ICON_MUSIC.to_string(),
        font: FontSlot::Icon,
        color: palette.accent_media,
        center_x: false,
    });
    cx += icon_w + 7.0;

    if !track_label.is_empty() {
        let (tw, _) = measurer.measure(&track_label, FontSlot::Ui);
        primitives.push(DrawPrimitive::Text {
            rect: RectF::new(cx, 0.0, tw + 6.0, pill_h),
            text: track_label,
            font: FontSlot::Ui,
            color: if media.has_session {
                palette.text_primary
            } else {
                palette.text_muted
            },
            center_x: false,
        });
        cx += tw + 8.0;
    }

    if m_cfg.show_controls && media.has_session {
        let btn_h = (pill_h - 4.0).max(16.0);
        let btn_y = (pill_h - btn_h) * 0.5;
        let btn_w = 20.0;
        let controls = [
            (ICON_PREV, HitAction::MediaPrev, false),
            (
                if media.is_playing {
                    ICON_PAUSE
                } else {
                    ICON_PLAY
                },
                HitAction::MediaPlayPause,
                true,
            ),
            (ICON_NEXT, HitAction::MediaNext, false),
        ];

        for (idx, (ic, action, is_primary)) in controls.into_iter().enumerate() {
            let rect = RectF::new(cx, btn_y, btn_w, btn_h);
            let is_hover = hovered_hit_id == Some(base_hit_id + idx);
            if is_hover || is_primary {
                let bg = if is_hover {
                    palette.pill_hover_bg
                } else {
                    palette.accent_media.with_alpha(0.18)
                };
                primitives.push(DrawPrimitive::RoundedBox {
                    rect,
                    radius: 4.5,
                    fill: bg,
                    border: None,
                });
            }
            primitives.push(DrawPrimitive::Text {
                rect,
                text: ic.to_string(),
                font: FontSlot::Icon,
                color: if is_primary {
                    palette.accent_media
                } else {
                    palette.text_primary
                },
                center_x: true,
            });
            hits.push((rect, action));
            cx += btn_w + 2.0;
        }
        cx += pad - 4.0;
    } else {
        cx += pad - 2.0;
    }

    primitives.insert(
        0,
        DrawPrimitive::RoundedBox {
            rect: RectF::new(0.0, 0.0, cx, pill_h),
            radius: cfg.bar.pill_radius,
            fill: palette.pill_bg,
            border: None,
        },
    );

    Some(BuiltModule {
        width: cx,
        primitives,
        hits,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_network_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    compact: bool,
    is_hovered: bool,
    is_open: bool,
) -> Option<BuiltModule> {
    let n_cfg = &cfg.modules.network;
    let net = &snap.network;

    if net.kind == NetKind::Offline && n_cfg.hide_when_offline {
        return None;
    }

    let (icon, icon_color) = match net.kind {
        NetKind::Wifi => (ICON_WIFI, palette.accent_network),
        NetKind::Ethernet => (ICON_ETHERNET, palette.accent_network),
        NetKind::Other => (ICON_GLOBE, palette.accent_network),
        NetKind::Offline => (ICON_GLOBE, palette.text_muted),
    };

    let text = if net.kind == NetKind::Offline {
        "Çevrimdışı".to_string()
    } else if n_cfg.show_upload && !compact {
        format!(
            "↓{} ↑{}",
            format_speed(net.down_bytes_per_sec),
            format_speed(net.up_bytes_per_sec)
        )
    } else {
        format!("↓{}", format_speed(net.down_bytes_per_sec))
    };

    let pad = cfg.bar.pill_padding_x;
    let (iw, _) = measurer.measure(icon, FontSlot::Icon);
    let (tw, _) = measurer.measure(&text, FontSlot::Mono);
    let total_w = pad + iw + 6.0 + tw + pad;
    let rect = RectF::new(0.0, 0.0, total_w, pill_h);

    let primitives = vec![
        DrawPrimitive::RoundedBox {
            rect,
            radius: cfg.bar.pill_radius,
            fill: if is_open || is_hovered {
                palette.pill_hover_bg
            } else {
                palette.pill_bg
            },
            border: if is_open {
                Some((palette.accent_network.with_alpha(0.75), 1.0))
            } else {
                None
            },
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad, 0.0, iw + 2.0, pill_h),
            text: icon.to_string(),
            font: FontSlot::Icon,
            color: icon_color,
            center_x: false,
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad + iw + 6.0, 0.0, tw + 4.0, pill_h),
            text,
            font: FontSlot::Mono,
            color: if net.kind == NetKind::Offline {
                palette.text_muted
            } else {
                palette.text_primary
            },
            center_x: false,
        },
    ];

    Some(BuiltModule {
        width: total_w,
        primitives,
        hits: vec![(rect, HitAction::ToggleFlyout(FlyoutKind::Wifi))],
    })
}

fn build_bluetooth_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    is_hovered: bool,
    is_open: bool,
) -> BuiltModule {
    let bt = &snap.bluetooth;
    let pad = cfg.bar.pill_padding_x;
    let (iw, _) = measurer.measure(ICON_BLUETOOTH, FontSlot::Icon);

    let icon_color = if bt.radio_enabled && bt.connected_count > 0 {
        palette.accent
    } else if bt.radio_enabled {
        palette.text_primary
    } else {
        palette.text_muted
    };

    if bt.radio_enabled && bt.connected_count > 0 {
        let count_lbl = bt.connected_count.to_string();
        let (tw, _) = measurer.measure(&count_lbl, FontSlot::Mono);
        let total_w = pad + iw + 4.5 + tw + pad;
        let rect = RectF::new(0.0, 0.0, total_w, pill_h);
        let primitives = vec![
            DrawPrimitive::RoundedBox {
                rect,
                radius: cfg.bar.pill_radius,
                fill: if is_open || is_hovered {
                    palette.pill_hover_bg
                } else {
                    palette.pill_bg
                },
                border: if is_open {
                    Some((palette.accent.with_alpha(0.75), 1.0))
                } else {
                    None
                },
            },
            DrawPrimitive::Text {
                rect: RectF::new(pad, 0.0, iw + 2.0, pill_h),
                text: ICON_BLUETOOTH.to_string(),
                font: FontSlot::Icon,
                color: icon_color,
                center_x: false,
            },
            DrawPrimitive::Text {
                rect: RectF::new(pad + iw + 4.5, 0.0, tw + 4.0, pill_h),
                text: count_lbl,
                font: FontSlot::Mono,
                color: palette.text_primary,
                center_x: false,
            },
        ];
        BuiltModule {
            width: total_w,
            primitives,
            hits: vec![(rect, HitAction::ToggleFlyout(FlyoutKind::Bluetooth))],
        }
    } else {
        let total_w = (iw + pad * 2.0).max(pill_h + 3.0);
        let rect = RectF::new(0.0, 0.0, total_w, pill_h);
        let primitives = vec![
            DrawPrimitive::RoundedBox {
                rect,
                radius: cfg.bar.pill_radius,
                fill: if is_open || is_hovered {
                    palette.pill_hover_bg
                } else {
                    palette.pill_bg
                },
                border: if is_open {
                    Some((palette.accent.with_alpha(0.75), 1.0))
                } else {
                    None
                },
            },
            DrawPrimitive::Text {
                rect,
                text: ICON_BLUETOOTH.to_string(),
                font: FontSlot::Icon,
                color: icon_color,
                center_x: true,
            },
        ];
        BuiltModule {
            width: total_w,
            primitives,
            hits: vec![(rect, HitAction::ToggleFlyout(FlyoutKind::Bluetooth))],
        }
    }
}

fn build_cpu_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    compact: bool,
) -> BuiltModule {
    let pct = snap.cpu.usage_pct;
    let color = if pct >= cfg.modules.cpu.crit_threshold {
        palette.critical
    } else if pct >= cfg.modules.cpu.warn_threshold {
        palette.warning
    } else {
        palette.accent_cpu
    };

    let label = format!("{:>2.0}%", pct);
    build_metric_with_meter(
        ICON_CPU,
        &label,
        pct / 100.0,
        color,
        cfg,
        palette,
        measurer,
        pill_h,
        !compact,
    )
}

fn build_memory_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    compact: bool,
) -> BuiltModule {
    let mem = &snap.memory;
    let color = if mem.usage_pct >= cfg.modules.memory.crit_threshold {
        palette.critical
    } else if mem.usage_pct >= cfg.modules.memory.warn_threshold {
        palette.warning
    } else {
        palette.accent_memory
    };

    let label = if compact {
        format!("{:.1}G", mem.used_gb)
    } else {
        match cfg.modules.memory.format.to_ascii_lowercase().as_str() {
            "percent" => format!("{:.0}%", mem.usage_pct),
            "gb" => format!("{:.1}G", mem.used_gb),
            _ => format!("{:.1}G {:.0}%", mem.used_gb, mem.usage_pct),
        }
    };

    build_metric_with_meter(
        ICON_MEMORY,
        &label,
        mem.usage_pct / 100.0,
        color,
        cfg,
        palette,
        measurer,
        pill_h,
        !compact,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_metric_with_meter(
    icon: &str,
    label: &str,
    ratio: f32,
    accent_color: Rgba,
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    show_meter: bool,
) -> BuiltModule {
    let pad = cfg.bar.pill_padding_x;
    let (iw, _) = measurer.measure(icon, FontSlot::Icon);
    let (tw, _) = measurer.measure(label, FontSlot::Mono);
    let bar_w = 18.0;
    let bar_h = 4.0;
    let meter_extra = if show_meter { 6.0 + bar_w } else { 0.0 };
    let total_w = pad + iw + 6.0 + tw + meter_extra + pad;

    let mut primitives = vec![
        DrawPrimitive::RoundedBox {
            rect: RectF::new(0.0, 0.0, total_w, pill_h),
            radius: cfg.bar.pill_radius,
            fill: palette.pill_bg,
            border: None,
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad, 0.0, iw + 2.0, pill_h),
            text: icon.to_string(),
            font: FontSlot::Icon,
            color: accent_color,
            center_x: false,
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad + iw + 6.0, 0.0, tw + 4.0, pill_h),
            text: label.to_string(),
            font: FontSlot::Mono,
            color: palette.text_primary,
            center_x: false,
        },
    ];

    if show_meter {
        primitives.push(DrawPrimitive::ProgressBar {
            rect: RectF::new(
                pad + iw + 6.0 + tw + 6.0,
                (pill_h - bar_h) * 0.5,
                bar_w,
                bar_h,
            ),
            radius: 2.0,
            track_color: Rgba::new(1.0, 1.0, 1.0, 0.12),
            fill_color: accent_color,
            ratio: ratio.clamp(0.0, 1.0),
        });
    }

    BuiltModule {
        width: total_w,
        primitives,
        hits: Vec::new(),
    }
}

fn build_battery_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
) -> Option<BuiltModule> {
    let bat = &snap.battery;
    if !bat.has_battery && cfg.modules.battery.hide_on_desktop {
        return None;
    }

    let (icon, color, label) = if !bat.has_battery {
        (ICON_BATTERY_CHARGING, palette.accent_battery, "AC".to_string())
    } else {
        let ic = if bat.is_charging {
            ICON_BATTERY_CHARGING
        } else if bat.percent >= 75 {
            ICON_BATTERY_FULL
        } else if bat.percent >= 30 {
            ICON_BATTERY_MID
        } else {
            ICON_BATTERY_LOW
        };

        let col = if !bat.is_charging && bat.percent <= 15 {
            palette.critical
        } else if !bat.is_charging && bat.percent <= 30 {
            palette.warning
        } else {
            palette.accent_battery
        };

        (ic, col, format!("{}%", bat.percent))
    };

    let pad = cfg.bar.pill_padding_x;
    let (iw, _) = measurer.measure(icon, FontSlot::Icon);
    let (tw, _) = measurer.measure(&label, FontSlot::Mono);
    let total_w = pad + iw + 6.0 + tw + pad;

    let primitives = vec![
        DrawPrimitive::RoundedBox {
            rect: RectF::new(0.0, 0.0, total_w, pill_h),
            radius: cfg.bar.pill_radius,
            fill: palette.pill_bg,
            border: None,
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad, 0.0, iw + 2.0, pill_h),
            text: icon.to_string(),
            font: FontSlot::Icon,
            color,
            center_x: false,
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad + iw + 6.0, 0.0, tw + 4.0, pill_h),
            text: label,
            font: FontSlot::Mono,
            color: palette.text_primary,
            center_x: false,
        },
    ];

    Some(BuiltModule {
        width: total_w,
        primitives,
        hits: Vec::new(),
    })
}

fn build_volume_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    is_hovered: bool,
    is_open: bool,
) -> BuiltModule {
    let vol = &snap.volume;
    let (icon, color) = if !vol.available || vol.muted {
        (ICON_MUTE, palette.critical)
    } else if vol.percent == 0 {
        (ICON_VOL0, palette.text_muted)
    } else if vol.percent < 34 {
        (ICON_VOL1, palette.accent_volume)
    } else if vol.percent < 67 {
        (ICON_VOL2, palette.accent_volume)
    } else {
        (ICON_VOL3, palette.accent_volume)
    };

    let label = if !vol.available {
        "--".to_string()
    } else if vol.muted {
        "Sessiz".to_string()
    } else {
        format!("{}%", vol.percent)
    };

    let pad = cfg.bar.pill_padding_x;
    let (iw, _) = measurer.measure(icon, FontSlot::Icon);
    let (tw, _) = measurer.measure(&label, FontSlot::Mono);
    let total_w = pad + iw + 6.0 + tw + pad;
    let rect = RectF::new(0.0, 0.0, total_w, pill_h);

    let primitives = vec![
        DrawPrimitive::RoundedBox {
            rect,
            radius: cfg.bar.pill_radius,
            fill: if is_open || is_hovered {
                palette.pill_hover_bg
            } else {
                palette.pill_bg
            },
            border: if is_open {
                Some((palette.accent_volume.with_alpha(0.75), 1.0))
            } else {
                None
            },
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad, 0.0, iw + 2.0, pill_h),
            text: icon.to_string(),
            font: FontSlot::Icon,
            color,
            center_x: false,
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad + iw + 6.0, 0.0, tw + 4.0, pill_h),
            text: label,
            font: FontSlot::Mono,
            color: if vol.muted {
                palette.text_muted
            } else {
                palette.text_primary
            },
            center_x: false,
        },
    ];

    BuiltModule {
        width: total_w,
        primitives,
        hits: vec![(rect, HitAction::ToggleFlyout(FlyoutKind::Volume))],
    }
}

fn build_keyboard_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    is_hovered: bool,
) -> BuiltModule {
    let kb = &snap.keyboard;
    let pad = cfg.bar.pill_padding_x;
    let (iw, _) = measurer.measure(ICON_KEYBOARD, FontSlot::Icon);
    let (tw, _) = measurer.measure(&kb.layout_code, FontSlot::Mono);

    let show_caps = cfg.modules.keyboard.show_caps_lock && kb.caps_lock;
    let caps_w = if show_caps {
        measurer.measure("A", FontSlot::Mono).0 + 10.0 + 5.0
    } else {
        0.0
    };

    let total_w = pad + iw + 6.0 + tw + caps_w + pad;
    let rect = RectF::new(0.0, 0.0, total_w, pill_h);

    let mut primitives = vec![
        DrawPrimitive::RoundedBox {
            rect,
            radius: cfg.bar.pill_radius,
            fill: if is_hovered {
                palette.pill_hover_bg
            } else {
                palette.pill_bg
            },
            border: None,
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad, 0.0, iw + 2.0, pill_h),
            text: ICON_KEYBOARD.to_string(),
            font: FontSlot::Icon,
            color: palette.accent_keyboard,
            center_x: false,
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad + iw + 6.0, 0.0, tw + 4.0, pill_h),
            text: kb.layout_code.clone(),
            font: FontSlot::Mono,
            color: palette.text_primary,
            center_x: false,
        },
    ];

    if show_caps {
        let badge_h = (pill_h - 6.0).max(14.0);
        let badge_w = caps_w - 5.0;
        let bx = pad + iw + 6.0 + tw + 5.0;
        let by = (pill_h - badge_h) * 0.5;
        let b_rect = RectF::new(bx, by, badge_w, badge_h);
        primitives.push(DrawPrimitive::RoundedBox {
            rect: b_rect,
            radius: 4.0,
            fill: palette.warning.with_alpha(0.25),
            border: None,
        });
        primitives.push(DrawPrimitive::Text {
            rect: b_rect,
            text: "A".to_string(),
            font: FontSlot::Mono,
            color: palette.warning,
            center_x: true,
        });
    }

    BuiltModule {
        width: total_w,
        primitives,
        hits: vec![(rect, HitAction::ToggleKeyboardLayout)],
    }
}

fn build_show_desktop_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    is_hovered: bool,
) -> BuiltModule {
    let pad = cfg.bar.pill_padding_x;
    let label = cfg.modules.show_desktop.label.trim();
    let (iw, _) = measurer.measure(ICON_SHOW_DESKTOP, FontSlot::Icon);

    if label.is_empty() {
        let total_w = (iw + pad * 2.0).max(pill_h + 4.0);
        let rect = RectF::new(0.0, 0.0, total_w, pill_h);
        let primitives = vec![
            DrawPrimitive::RoundedBox {
                rect,
                radius: cfg.bar.pill_radius,
                fill: if is_hovered {
                    palette.pill_hover_bg
                } else {
                    palette.pill_bg
                },
                border: None,
            },
            DrawPrimitive::Text {
                rect,
                text: ICON_SHOW_DESKTOP.to_string(),
                font: FontSlot::Icon,
                color: if is_hovered {
                    palette.text_primary
                } else {
                    palette.accent
                },
                center_x: true,
            },
        ];
        BuiltModule {
            width: total_w,
            primitives,
            hits: vec![(rect, HitAction::ShowDesktop)],
        }
    } else {
        let (tw, _) = measurer.measure(label, FontSlot::Ui);
        let total_w = pad + iw + 6.0 + tw + pad;
        let rect = RectF::new(0.0, 0.0, total_w, pill_h);
        let primitives = vec![
            DrawPrimitive::RoundedBox {
                rect,
                radius: cfg.bar.pill_radius,
                fill: if is_hovered {
                    palette.pill_hover_bg
                } else {
                    palette.pill_bg
                },
                border: None,
            },
            DrawPrimitive::Text {
                rect: RectF::new(pad, 0.0, iw + 2.0, pill_h),
                text: ICON_SHOW_DESKTOP.to_string(),
                font: FontSlot::Icon,
                color: palette.accent,
                center_x: false,
            },
            DrawPrimitive::Text {
                rect: RectF::new(pad + iw + 6.0, 0.0, tw + 4.0, pill_h),
                text: label.to_string(),
                font: FontSlot::Ui,
                color: palette.text_primary,
                center_x: false,
            },
        ];
        BuiltModule {
            width: total_w,
            primitives,
            hits: vec![(rect, HitAction::ShowDesktop)],
        }
    }
}

fn build_clock_module(
    cfg: &AppConfig,
    palette: &ResolvedPalette,
    snap: &BarSnapshot,
    measurer: &dyn TextMeasurer,
    pill_h: f32,
    is_hovered: bool,
    is_open: bool,
) -> BuiltModule {
    let pad = cfg.bar.pill_padding_x;
    let (iw, _) = measurer.measure(ICON_CLOCK, FontSlot::Icon);
    let (tw, _) = measurer.measure(&snap.clock_text, FontSlot::Ui);
    let total_w = pad + iw + 6.5 + tw + 2.0 + pad;
    let rect = RectF::new(0.0, 0.0, total_w, pill_h);

    let primitives = vec![
        DrawPrimitive::RoundedBox {
            rect,
            radius: cfg.bar.pill_radius,
            fill: if is_open || is_hovered {
                palette.pill_hover_bg
            } else {
                palette.pill_bg
            },
            border: if is_open {
                Some((palette.accent_clock.with_alpha(0.75), 1.0))
            } else {
                None
            },
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad, 0.0, iw + 4.0, pill_h),
            text: ICON_CLOCK.to_string(),
            font: FontSlot::Icon,
            color: palette.accent_clock,
            center_x: false,
        },
        DrawPrimitive::Text {
            rect: RectF::new(pad + iw + 6.5, 0.0, tw + 4.0, pill_h),
            text: snap.clock_text.clone(),
            font: FontSlot::Ui,
            color: palette.text_primary,
            center_x: false,
        },
    ];

    BuiltModule {
        width: total_w,
        primitives,
        hits: vec![(rect, HitAction::ToggleFlyout(FlyoutKind::Calendar))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::window_wm::WorkspaceItem;

    struct MockMeasurer;
    impl TextMeasurer for MockMeasurer {
        fn measure(&self, text: &str, font: FontSlot) -> (f32, f32) {
            let per_char = match font {
                FontSlot::Icon => 14.0,
                FontSlot::Mono => 7.5,
                FontSlot::Ui => 7.8,
                FontSlot::UiLarge => 11.0,
            };
            (text.chars().count() as f32 * per_char, 14.0)
        }
    }

    #[test]
    fn long_active_window_never_pushes_or_overlaps_clock() {
        let cfg = AppConfig::default();
        let palette = cfg.palette();
        let measurer = MockMeasurer;

        for &bar_w in &[1024.0_f32, 1260.0, 1516.0, 1900.0] {
            let mut snap_short = BarSnapshot::default();
            snap_short.clock_text = "15 Ara Sal  17:31".to_string();
            snap_short.active_window.title = "Masaüstü".to_string();
            snap_short.media.has_session = true;
            snap_short.media.is_playing = true;
            snap_short.media.artist = "Daft Punk".to_string();
            snap_short.media.title = "Giorgio by Moroder (Official Audio)".to_string();
            snap_short.workspaces.items = (1..=4)
                .map(|i| WorkspaceItem {
                    id: i.to_string(),
                    label: i.to_string(),
                    focused: i == 1,
                    active_on_monitor: i == 1,
                })
                .collect();

            let scene_short = build_scene(
                &cfg,
                &palette,
                &snap_short,
                &measurer,
                bar_w,
                30.0,
                None,
                false,
                None,
            );

            let mut snap_long = snap_short.clone();
            snap_long.active_window.process_name = "Visual Studio Code".to_string();
            snap_long.active_window.title = "Çok Uzun Bir Pencere Başlığı — layout.rs — zebar-rs — Antigravity — 1234567890 ABCDEFGHIJKLMNOPQRSTUVWXYZ".to_string();

            let scene_long = build_scene(
                &cfg,
                &palette,
                &snap_long,
                &measurer,
                bar_w,
                30.0,
                None,
                false,
                None,
            );
            let scene_max_clock_only = build_scene(
                &cfg,
                &palette,
                &snap_long,
                &measurer,
                bar_w,
                30.0,
                None,
                true,
                None,
            );

            // Ada dış kutularını topla (sırasıyla: Sol, Sağ, Merkez)
            let extract_islands = |sc: &SceneLayout| -> Vec<RectF> {
                sc.primitives
                    .iter()
                    .filter_map(|p| match p {
                        DrawPrimitive::RoundedBox {
                            rect,
                            border: Some(_),
                            ..
                        } => Some(*rect),
                        _ => None,
                    })
                    .collect()
            };

            let islands_short = extract_islands(&scene_short);
            let islands_long = extract_islands(&scene_long);
            let islands_clock_only = extract_islands(&scene_max_clock_only);
            assert_eq!(islands_short.len(), 3);
            assert_eq!(islands_long.len(), 3);
            assert_eq!(islands_clock_only.len(), 1);
            // Sade modda (Saat + Masaüstünü Göster) tek ada yine ekranın tam ortasında olmalı
            let expected_compact_x = (bar_w - (islands_clock_only[0].w + 1.0)) * 0.5 + 0.5;
            assert!((islands_clock_only[0].x - expected_compact_x).abs() < 0.5);
            // Sade modda hem Saat tıklaması hem Masaüstünü Göster tıklaması aktif olmalı
            assert!(scene_max_clock_only
                .hit_regions
                .iter()
                .any(|h| h.action == HitAction::ToggleFlyout(FlyoutKind::Calendar)));
            assert!(scene_max_clock_only
                .hit_regions
                .iter()
                .any(|h| h.action == HitAction::ShowDesktop));

            let (left_l, right_l, center_l) = (islands_long[0], islands_long[1], islands_long[2]);
            let center_s = islands_short[2];

            // 1. Saat adası ekranın TAM MATEMATİKSEL ORTASINDA durmalı!
            let expected_center_x = (bar_w - (center_l.w + 1.0)) * 0.5 + 0.5;
            assert!(
                (center_l.x - expected_center_x).abs() < 0.5,
                "Clock not dead-center at width {}: got={} expected={}",
                bar_w,
                center_l.x,
                expected_center_x
            );
            assert!(
                (center_l.x - center_s.x).abs() < 0.01,
                "Clock shifted at width {}: short={} vs long={}",
                bar_w,
                center_s.x,
                center_l.x
            );

            // 2. Sol ada, merkez (saat) adasına çarpmamalı!
            assert!(
                left_l.x + left_l.w <= center_l.x - 8.0,
                "Left island overlapped center at width {}: left_end={} center_x={}",
                bar_w,
                left_l.x + left_l.w,
                center_l.x
            );

            // 3. Merkez (saat) adası, sağ adanın altına girmemeli!
            assert!(
                center_l.x + center_l.w <= right_l.x - 8.0,
                "Center island overlapped right island at width {}: center_end={} right_x={}",
                bar_w,
                center_l.x + center_l.w,
                right_l.x
            );
        }
    }
}

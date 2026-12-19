use crate::config::{FontConfig, Rgba};
use crate::ui::layout::{DrawPrimitive, FontSlot, RectF, SceneLayout, TextMeasurer};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

pub struct D2DRenderer {
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    dc_target: ID2D1DCRenderTarget,

    ui_format: IDWriteTextFormat,
    ui_format_centered: IDWriteTextFormat,
    ui_large_format: IDWriteTextFormat,
    ui_large_format_centered: IDWriteTextFormat,
    mono_format: IDWriteTextFormat,
    mono_format_centered: IDWriteTextFormat,
    icon_format: IDWriteTextFormat,
    icon_format_centered: IDWriteTextFormat,

    mem_dc: HDC,
    dib_bmp: HBITMAP,
    old_bmp: HGDIOBJ,
    surf_w: i32,
    surf_h: i32,
}

impl D2DRenderer {
    pub fn new(font_cfg: &FontConfig, dpi: f32) -> windows::core::Result<Self> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(windows::Win32::Graphics::Direct2D::D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite_factory: IDWriteFactory =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let dc_target = Self::create_dc_target(&d2d_factory, dpi)?;
            let (
                ui_format,
                ui_format_centered,
                ui_large_format,
                ui_large_format_centered,
                mono_format,
                mono_format_centered,
                icon_format,
                icon_format_centered,
            ) = Self::create_text_formats(&dwrite_factory, font_cfg)?;

            Ok(Self {
                d2d_factory,
                dwrite_factory,
                dc_target,
                ui_format,
                ui_format_centered,
                ui_large_format,
                ui_large_format_centered,
                mono_format,
                mono_format_centered,
                icon_format,
                icon_format_centered,
                mem_dc: HDC::default(),
                dib_bmp: HBITMAP::default(),
                old_bmp: HGDIOBJ::default(),
                surf_w: 0,
                surf_h: 0,
            })
        }
    }

    unsafe fn create_dc_target(
        factory: &ID2D1Factory,
        dpi: f32,
    ) -> windows::core::Result<ID2D1DCRenderTarget> {
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi,
            dpiY: dpi,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let rt = factory.CreateDCRenderTarget(&props)?;
        rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        Ok(rt)
    }

    pub fn update_fonts(&mut self, font_cfg: &FontConfig) {
        unsafe {
            if let Ok((ui, ui_c, ui_lg, ui_lg_c, mono, mono_c, ic, ic_c)) =
                Self::create_text_formats(&self.dwrite_factory, font_cfg)
            {
                self.ui_format = ui;
                self.ui_format_centered = ui_c;
                self.ui_large_format = ui_lg;
                self.ui_large_format_centered = ui_lg_c;
                self.mono_format = mono;
                self.mono_format_centered = mono_c;
                self.icon_format = ic;
                self.icon_format_centered = ic_c;
            }
        }
    }

    unsafe fn font_exists(dwrite: &IDWriteFactory, family: &str) -> bool {
        let mut collection: Option<IDWriteFontCollection> = None;
        if dwrite
            .GetSystemFontCollection(&mut collection, false)
            .is_err()
        {
            return false;
        }
        let Some(coll) = collection else {
            return false;
        };
        let fam_w: Vec<u16> = family.encode_utf16().chain(std::iter::once(0)).collect();
        let mut idx = 0u32;
        let mut exists = windows::Win32::Foundation::BOOL(0);
        if coll
            .FindFamilyName(PCWSTR(fam_w.as_ptr()), &mut idx, &mut exists)
            .is_ok()
        {
            exists.as_bool()
        } else {
            false
        }
    }

    #[allow(clippy::type_complexity)]
    unsafe fn create_text_formats(
        dwrite: &IDWriteFactory,
        cfg: &FontConfig,
    ) -> windows::core::Result<(
        IDWriteTextFormat,
        IDWriteTextFormat,
        IDWriteTextFormat,
        IDWriteTextFormat,
        IDWriteTextFormat,
        IDWriteTextFormat,
        IDWriteTextFormat,
        IDWriteTextFormat,
    )> {
        let weight: DWRITE_FONT_WEIGHT = match cfg.weight.to_ascii_lowercase().as_str() {
            "regular" | "normal" => DWRITE_FONT_WEIGHT_REGULAR,
            "medium" => DWRITE_FONT_WEIGHT_MEDIUM,
            "bold" => DWRITE_FONT_WEIGHT_BOLD,
            _ => DWRITE_FONT_WEIGHT_SEMI_BOLD,
        };

        let ui_family = if Self::font_exists(dwrite, &cfg.family) {
            cfg.family.as_str()
        } else {
            "Segoe UI"
        };

        let mono_family = if Self::font_exists(dwrite, &cfg.mono_family) {
            cfg.mono_family.as_str()
        } else {
            "Consolas"
        };

        let icon_family = if Self::font_exists(dwrite, &cfg.icon_family) {
            cfg.icon_family.as_str()
        } else if Self::font_exists(dwrite, "Segoe Fluent Icons") {
            "Segoe Fluent Icons"
        } else {
            "Segoe MDL2 Assets"
        };

        let size = cfg.size.clamp(9.0, 28.0);
        let large_size = size + 6.0;
        let mono_size = (size - 0.5).max(8.5);
        let icon_size = size + 0.5;

        let ui = Self::make_format(dwrite, ui_family, weight, size, false)?;
        let ui_c = Self::make_format(dwrite, ui_family, weight, size, true)?;
        let ui_lg = Self::make_format(dwrite, ui_family, DWRITE_FONT_WEIGHT_BOLD, large_size, false)?;
        let ui_lg_c = Self::make_format(dwrite, ui_family, DWRITE_FONT_WEIGHT_BOLD, large_size, true)?;
        let mono = Self::make_format(dwrite, mono_family, weight, mono_size, false)?;
        let mono_c = Self::make_format(dwrite, mono_family, weight, mono_size, true)?;
        let ic = Self::make_format(
            dwrite,
            icon_family,
            DWRITE_FONT_WEIGHT_REGULAR,
            icon_size,
            false,
        )?;
        let ic_c = Self::make_format(
            dwrite,
            icon_family,
            DWRITE_FONT_WEIGHT_REGULAR,
            icon_size,
            true,
        )?;

        Ok((ui, ui_c, ui_lg, ui_lg_c, mono, mono_c, ic, ic_c))
    }

    unsafe fn make_format(
        dwrite: &IDWriteFactory,
        family: &str,
        weight: DWRITE_FONT_WEIGHT,
        size: f32,
        centered: bool,
    ) -> windows::core::Result<IDWriteTextFormat> {
        let fam_w: Vec<u16> = family.encode_utf16().chain(std::iter::once(0)).collect();
        let locale_w: Vec<u16> = "tr-TR\0".encode_utf16().collect();

        let fmt = dwrite.CreateTextFormat(
            PCWSTR(fam_w.as_ptr()),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            PCWSTR(locale_w.as_ptr()),
        )?;

        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        fmt.SetTextAlignment(if centered {
            DWRITE_TEXT_ALIGNMENT_CENTER
        } else {
            DWRITE_TEXT_ALIGNMENT_LEADING
        })?;

        Ok(fmt)
    }

    unsafe fn ensure_surface(&mut self, phys_w: i32, phys_h: i32) -> bool {
        let phys_w = phys_w.max(1);
        let phys_h = phys_h.max(1);

        if !self.mem_dc.is_invalid() && self.surf_w == phys_w && self.surf_h == phys_h {
            return true;
        }

        self.free_surface();

        let screen_dc = GetDC(HWND::default());
        let mem_dc = CreateCompatibleDC(screen_dc);
        ReleaseDC(HWND::default(), screen_dc);

        if mem_dc.is_invalid() {
            return false;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: phys_w,
                biHeight: -phys_h, // Top-down 32-bit ARGB DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem_dc);
            return false;
        };

        let old = SelectObject(mem_dc, dib);
        self.mem_dc = mem_dc;
        self.dib_bmp = dib;
        self.old_bmp = old;
        self.surf_w = phys_w;
        self.surf_h = phys_h;
        true
    }

    unsafe fn free_surface(&mut self) {
        if !self.mem_dc.is_invalid() {
            if !self.old_bmp.is_invalid() {
                SelectObject(self.mem_dc, self.old_bmp);
                self.old_bmp = HGDIOBJ::default();
            }
            if !self.dib_bmp.is_invalid() {
                let _ = DeleteObject(self.dib_bmp);
                self.dib_bmp = HBITMAP::default();
            }
            let _ = DeleteDC(self.mem_dc);
            self.mem_dc = HDC::default();
        }
        self.surf_w = 0;
        self.surf_h = 0;
    }

    #[inline]
    fn to_d2d_color(c: Rgba) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: c.r,
            g: c.g,
            b: c.b,
            a: c.a,
        }
    }

    #[inline]
    fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
        D2D_RECT_F {
            left: r.x,
            top: r.y,
            right: r.x + r.w,
            bottom: r.y + r.h,
        }
    }

    pub fn render_and_present(
        &mut self,
        hwnd: HWND,
        win_x: i32,
        win_y: i32,
        phys_w: i32,
        phys_h: i32,
        dpi: f32,
        scene: &SceneLayout,
    ) {
        unsafe {
            if !self.ensure_surface(phys_w, phys_h) {
                return;
            }

            let bind_rect = RECT {
                left: 0,
                top: 0,
                right: phys_w,
                bottom: phys_h,
            };

            if self.dc_target.BindDC(self.mem_dc, &bind_rect).is_err() {
                if let Ok(new_rt) = Self::create_dc_target(&self.d2d_factory, dpi) {
                    self.dc_target = new_rt;
                    if self.dc_target.BindDC(self.mem_dc, &bind_rect).is_err() {
                        return;
                    }
                } else {
                    return;
                }
            }

            self.dc_target.SetDpi(dpi, dpi);
            self.dc_target.BeginDraw();
            self.dc_target.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let Ok(brush) = self
                .dc_target
                .CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)
            else {
                let _ = self.dc_target.EndDraw(None, None);
                return;
            };

            for prim in &scene.primitives {
                match prim {
                    DrawPrimitive::RoundedBox {
                        rect,
                        radius,
                        fill,
                        border,
                    } => {
                        let rr = D2D1_ROUNDED_RECT {
                            rect: Self::to_d2d_rect(*rect),
                            radiusX: *radius,
                            radiusY: *radius,
                        };
                        brush.SetColor(&Self::to_d2d_color(*fill));
                        self.dc_target.FillRoundedRectangle(&rr, &brush);

                        if let Some((b_col, b_width)) = border {
                            brush.SetColor(&Self::to_d2d_color(*b_col));
                            self.dc_target
                                .DrawRoundedRectangle(&rr, &brush, *b_width, None);
                        }
                    }
                    DrawPrimitive::ProgressBar {
                        rect,
                        radius,
                        track_color,
                        fill_color,
                        ratio,
                    } => {
                        let track_rr = D2D1_ROUNDED_RECT {
                            rect: Self::to_d2d_rect(*rect),
                            radiusX: *radius,
                            radiusY: *radius,
                        };
                        brush.SetColor(&Self::to_d2d_color(*track_color));
                        self.dc_target.FillRoundedRectangle(&track_rr, &brush);

                        let fill_w = (rect.w * ratio.clamp(0.0, 1.0)).max(0.0);
                        if fill_w > 0.5 {
                            let fill_rect = RectF::new(rect.x, rect.y, fill_w, rect.h);
                            let fill_rr = D2D1_ROUNDED_RECT {
                                rect: Self::to_d2d_rect(fill_rect),
                                radiusX: *radius,
                                radiusY: *radius,
                            };
                            brush.SetColor(&Self::to_d2d_color(*fill_color));
                            self.dc_target.FillRoundedRectangle(&fill_rr, &brush);
                        }
                    }
                    DrawPrimitive::Text {
                        rect,
                        text,
                        font,
                        color,
                        center_x,
                    } => {
                        if text.is_empty() {
                            continue;
                        }
                        let fmt = match (font, *center_x) {
                            (FontSlot::Ui, false) => &self.ui_format,
                            (FontSlot::Ui, true) => &self.ui_format_centered,
                            (FontSlot::UiLarge, false) => &self.ui_large_format,
                            (FontSlot::UiLarge, true) => &self.ui_large_format_centered,
                            (FontSlot::Mono, false) => &self.mono_format,
                            (FontSlot::Mono, true) => &self.mono_format_centered,
                            (FontSlot::Icon, false) => &self.icon_format,
                            (FontSlot::Icon, true) => &self.icon_format_centered,
                        };
                        let utf16: Vec<u16> = text.encode_utf16().collect();
                        brush.SetColor(&Self::to_d2d_color(*color));
                        self.dc_target.DrawText(
                            &utf16,
                            fmt,
                            &Self::to_d2d_rect(*rect),
                            &brush,
                            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                }
            }

            if self.dc_target.EndDraw(None, None).is_err() {
                if let Ok(new_rt) = Self::create_dc_target(&self.d2d_factory, dpi) {
                    self.dc_target = new_rt;
                }
                return;
            }

            let pt_dst = POINT { x: win_x, y: win_y };
            let size = SIZE {
                cx: phys_w,
                cy: phys_h,
            };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };

            let _ = UpdateLayeredWindow(
                hwnd,
                HDC::default(),
                Some(&pt_dst),
                Some(&size),
                self.mem_dc,
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }
}

impl Drop for D2DRenderer {
    fn drop(&mut self) {
        unsafe {
            self.free_surface();
        }
    }
}

impl TextMeasurer for D2DRenderer {
    fn measure(&self, text: &str, font: FontSlot) -> (f32, f32) {
        if text.is_empty() {
            return (0.0, 0.0);
        }
        let fmt = match font {
            FontSlot::Ui => &self.ui_format,
            FontSlot::UiLarge => &self.ui_large_format,
            FontSlot::Mono => &self.mono_format,
            FontSlot::Icon => &self.icon_format,
        };
        let utf16: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let Ok(layout) = self
                .dwrite_factory
                .CreateTextLayout(&utf16, fmt, 4000.0, 200.0)
            else {
                return (text.chars().count() as f32 * 7.5, 14.0);
            };
            let mut metrics = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut metrics).is_ok() {
                (metrics.widthIncludingTrailingWhitespace.ceil(), metrics.height.ceil())
            } else {
                (text.chars().count() as f32 * 7.5, 14.0)
            }
        }
    }
}

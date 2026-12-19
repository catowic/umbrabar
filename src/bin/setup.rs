#![windows_subsystem = "windows"]

use std::cell::RefCell;
use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_SZ,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
    GetSystemMetrics, LoadCursorW, LoadIconW, PostMessageW, PostQuitMessage, RegisterClassW,
    SendMessageW, SetCursor, SetForegroundWindow, ShowWindow, TranslateMessage, CS_HREDRAW,
    CS_VREDRAW, HTCAPTION, IDC_ARROW, IDC_HAND, IDI_APPLICATION, MSG, SM_CXSCREEN, SM_CYSCREEN,
    SW_SHOW, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCLBUTTONDOWN,
    WNDCLASSW, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_POPUP,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SETUP_CLASS_NAME: &str = "UmbraBarSetupWizardClass";

#[cfg(feature = "embed-payload")]
const PAYLOAD_EXE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/target/release/umbrabar.exe"
));
#[cfg(not(feature = "embed-payload"))]
const PAYLOAD_EXE: &[u8] = &[];

const PAYLOAD_ICO: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/umbrabar.ico"
));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WizardPage {
    InstallWelcome,
    UninstallConfirm,
    Completed { uninstalled: bool },
    ErrorPage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitId {
    CloseBtn,
    ToggleDesktopShortcut,
    ToggleStartMenuShortcut,
    ToggleStartup,
    ToggleLaunchAfter,
    ToggleDeleteConfig,
    PrimaryInstall,
    SwitchToUninstall,
    ConfirmUninstall,
    FinishAndClose,
}

#[derive(Debug, Clone, Copy)]
struct RectF {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl RectF {
    const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
    fn to_d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a as f32 / 255.0,
    }
}

struct SetupRenderer {
    d2d: ID2D1Factory,
    rt: ID2D1DCRenderTarget,
    fmt_title: IDWriteTextFormat,
    fmt_body: IDWriteTextFormat,
    fmt_body_center: IDWriteTextFormat,
    fmt_mono: IDWriteTextFormat,
    fmt_icon: IDWriteTextFormat,
    mem_dc: HDC,
    dib: HBITMAP,
    old_obj: HGDIOBJ,
    surf_w: i32,
    surf_h: i32,
}

impl SetupRenderer {
    fn new(dpi: f32) -> windows::core::Result<Self> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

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
            let rt = d2d.CreateDCRenderTarget(&props)?;
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let fmt_title = Self::mk_fmt(&dw, "Segoe UI", DWRITE_FONT_WEIGHT_BOLD, 18.0, false)?;
            let fmt_body =
                Self::mk_fmt(&dw, "Segoe UI", DWRITE_FONT_WEIGHT_SEMI_BOLD, 12.5, false)?;
            let fmt_body_center =
                Self::mk_fmt(&dw, "Segoe UI", DWRITE_FONT_WEIGHT_BOLD, 13.0, true)?;
            let fmt_mono =
                Self::mk_fmt(&dw, "Cascadia Mono", DWRITE_FONT_WEIGHT_REGULAR, 11.5, false)?;
            let fmt_icon = Self::mk_fmt(
                &dw,
                "Segoe Fluent Icons",
                DWRITE_FONT_WEIGHT_REGULAR,
                13.5,
                true,
            )?;

            Ok(Self {
                d2d,
                rt,
                fmt_title,
                fmt_body,
                fmt_body_center,
                fmt_mono,
                fmt_icon,
                mem_dc: HDC::default(),
                dib: HBITMAP::default(),
                old_obj: HGDIOBJ::default(),
                surf_w: 0,
                surf_h: 0,
            })
        }
    }

    unsafe fn mk_fmt(
        dw: &IDWriteFactory,
        fam: &str,
        weight: DWRITE_FONT_WEIGHT,
        size: f32,
        center: bool,
    ) -> windows::core::Result<IDWriteTextFormat> {
        let fam_w = to_wide(fam);
        let loc_w = to_wide("tr-TR");
        let f = dw.CreateTextFormat(
            PCWSTR(fam_w.as_ptr()),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            PCWSTR(loc_w.as_ptr()),
        )?;
        f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        f.SetTextAlignment(if center {
            DWRITE_TEXT_ALIGNMENT_CENTER
        } else {
            DWRITE_TEXT_ALIGNMENT_LEADING
        })?;
        Ok(f)
    }

    unsafe fn ensure_surface(&mut self, w: i32, h: i32) -> bool {
        if !self.mem_dc.is_invalid() && self.surf_w == w && self.surf_h == h {
            return true;
        }
        if !self.mem_dc.is_invalid() {
            if !self.old_obj.is_invalid() {
                SelectObject(self.mem_dc, self.old_obj);
            }
            if !self.dib.is_invalid() {
                let _ = DeleteObject(self.dib);
            }
            let _ = DeleteDC(self.mem_dc);
            self.mem_dc = HDC::default();
        }
        let sdc = GetDC(HWND::default());
        let mdc = CreateCompatibleDC(sdc);
        ReleaseDC(HWND::default(), sdc);
        if mdc.is_invalid() {
            return false;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(mdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mdc);
            return false;
        };
        self.old_obj = SelectObject(mdc, bmp);
        self.mem_dc = mdc;
        self.dib = bmp;
        self.surf_w = w;
        self.surf_h = h;
        true
    }
}

impl Drop for SetupRenderer {
    fn drop(&mut self) {
        unsafe {
            if !self.mem_dc.is_invalid() {
                if !self.old_obj.is_invalid() {
                    SelectObject(self.mem_dc, self.old_obj);
                }
                if !self.dib.is_invalid() {
                    let _ = DeleteObject(self.dib);
                }
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }
}

struct WizardState {
    hwnd: HWND,
    renderer: SetupRenderer,
    dpi: f32,
    scale: f32,
    win_x: i32,
    win_y: i32,
    phys_w: i32,
    phys_h: i32,
    dip_w: f32,
    dip_h: f32,
    page: WizardPage,
    install_dir: PathBuf,
    already_installed: bool,
    opt_desktop: bool,
    opt_start_menu: bool,
    opt_startup: bool,
    opt_launch_after: bool,
    opt_delete_config: bool,
    status_msg: String,
    hovered: Option<HitId>,
    hits: Vec<(RectF, HitId)>,
    tracking_leave: bool,
}

impl WizardState {
    fn redraw(&mut self) {
        let w = self.dip_w;
        let h = self.dip_h;
        self.hits.clear();

        let bg_main = rgba(15, 17, 29, 250);
        let border_col = rgba(0, 224, 255, 110);
        let card_bg = rgba(26, 29, 48, 235);
        let card_hover = rgba(38, 43, 70, 245);
        let text_pri = rgba(232, 241, 255, 255);
        let text_mut = rgba(138, 150, 184, 255);
        let cyan = rgba(0, 230, 255, 255);
        let violet = rgba(156, 96, 255, 255);
        let green = rgba(74, 222, 128, 255);
        let red = rgba(248, 113, 113, 255);
        let dark_on_accent = rgba(11, 14, 24, 255);

        unsafe {
            if !self.renderer.ensure_surface(self.phys_w, self.phys_h) {
                return;
            }
            let rc = RECT {
                left: 0,
                top: 0,
                right: self.phys_w,
                bottom: self.phys_h,
            };
            if self.renderer.rt.BindDC(self.renderer.mem_dc, &rc).is_err() {
                let _ = &self.renderer.d2d;
                return;
            }

            self.renderer.rt.SetDpi(self.dpi, self.dpi);
            self.renderer.rt.BeginDraw();
            self.renderer.rt.Clear(Some(&rgba(0, 0, 0, 0)));

            let Ok(brush) = self.renderer.rt.CreateSolidColorBrush(&bg_main, None) else {
                let _ = self.renderer.rt.EndDraw(None, None);
                return;
            };

            let fill_rr = |rect: RectF, rad: f32, col: D2D1_COLOR_F| {
                brush.SetColor(&col);
                self.renderer.rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect.to_d2d(),
                        radiusX: rad,
                        radiusY: rad,
                    },
                    &brush,
                );
            };

            let stroke_rr = |rect: RectF, rad: f32, col: D2D1_COLOR_F, stroke: f32| {
                brush.SetColor(&col);
                self.renderer.rt.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect.to_d2d(),
                        radiusX: rad,
                        radiusY: rad,
                    },
                    &brush,
                    stroke,
                    None,
                );
            };

            let draw_txt = |rect: RectF, txt: &str, fmt: &IDWriteTextFormat, col: D2D1_COLOR_F| {
                let u16s: Vec<u16> = txt.encode_utf16().collect();
                brush.SetColor(&col);
                self.renderer.rt.DrawText(
                    &u16s,
                    fmt,
                    &rect.to_d2d(),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            };

            // 1. Ana Pencere Gövdesi
            let outer = RectF::new(1.0, 1.0, w - 2.0, h - 2.0);
            fill_rr(outer, 14.0, bg_main);
            stroke_rr(outer, 14.0, border_col, 1.2);

            // 2. Sağ Üst Kapat (X) Düğmesi
            let close_rect = RectF::new(w - 42.0, 14.0, 28.0, 28.0);
            if self.hovered == Some(HitId::CloseBtn) {
                fill_rr(close_rect, 7.0, rgba(248, 113, 113, 60));
            }
            draw_txt(
                close_rect,
                "\u{E711}",
                &self.renderer.fmt_icon,
                if self.hovered == Some(HitId::CloseBtn) {
                    red
                } else {
                    text_mut
                },
            );
            self.hits.push((close_rect, HitId::CloseBtn));

            // 3. Özel Vektörel UmbraBar Mini Amblemi (Sol Üst)
            let logo_box = RectF::new(24.0, 20.0, 48.0, 48.0);
            fill_rr(logo_box, 12.0, rgba(22, 25, 44, 255));
            stroke_rr(logo_box, 12.0, cyan, 1.2);
            // 3 yüzen üst ada
            fill_rr(RectF::new(30.0, 28.0, 9.0, 5.0), 2.5, cyan);
            fill_rr(RectF::new(41.5, 28.0, 13.0, 5.0), 2.5, text_pri);
            fill_rr(RectF::new(57.0, 28.0, 9.0, 5.0), 2.5, violet);
            // Alt cam panel simgesi
            fill_rr(RectF::new(30.0, 37.0, 36.0, 23.0), 6.0, rgba(45, 52, 88, 210));
            draw_txt(
                RectF::new(30.0, 37.0, 36.0, 23.0),
                "U",
                &self.renderer.fmt_body_center,
                cyan,
            );

            // Başlık ve Alt Başlık
            let header_title = match self.page {
                WizardPage::UninstallConfirm => "UmbraBar Kaldırma Sihirbazı",
                _ => "UmbraBar Kurulum Sihirbazı",
            };
            draw_txt(
                RectF::new(84.0, 20.0, w - 134.0, 26.0),
                header_title,
                &self.renderer.fmt_title,
                text_pri,
            );
            draw_txt(
                RectF::new(84.0, 46.0, w - 134.0, 20.0),
                "v1.0.0  ·  Saf Native Rust Windows Durum Çubuğu",
                &self.renderer.fmt_mono,
                text_mut,
            );

            let pad = 24.0;

            match self.page {
                WizardPage::InstallWelcome => {
                    // Kurulum dizini kartı
                    let dir_card = RectF::new(pad, 84.0, w - pad * 2.0, 54.0);
                    fill_rr(dir_card, 9.0, card_bg);
                    draw_txt(
                        RectF::new(pad + 14.0, 90.0, dir_card.w - 28.0, 18.0),
                        "Kurulum Klasörü",
                        &self.renderer.fmt_body,
                        cyan,
                    );
                    draw_txt(
                        RectF::new(pad + 14.0, 111.0, dir_card.w - 28.0, 20.0),
                        &self.install_dir.to_string_lossy(),
                        &self.renderer.fmt_mono,
                        text_mut,
                    );

                    // Seçenek onay kutuları
                    let opts: &[(bool, &str, HitId)] = &[
                        (
                            self.opt_desktop,
                            "Masaüstüne UmbraBar kısayolu oluştur",
                            HitId::ToggleDesktopShortcut,
                        ),
                        (
                            self.opt_start_menu,
                            "Başlat Menüsü'ne kısayol ekle",
                            HitId::ToggleStartMenuShortcut,
                        ),
                        (
                            self.opt_startup,
                            "Windows açılışında otomatik başlat",
                            HitId::ToggleStartup,
                        ),
                        (
                            self.opt_launch_after,
                            "Kurulum tamamlanınca UmbraBar'ı başlat",
                            HitId::ToggleLaunchAfter,
                        ),
                    ];

                    let mut cy = 152.0;
                    for &(checked, label, hid) in opts {
                        let row = RectF::new(pad, cy, w - pad * 2.0, 36.0);
                        let is_hov = self.hovered == Some(hid);
                        fill_rr(row, 8.0, if is_hov { card_hover } else { card_bg });

                        let box_r = RectF::new(row.x + 12.0, row.y + 8.0, 20.0, 20.0);
                        if checked {
                            fill_rr(box_r, 5.5, cyan);
                            draw_txt(box_r, "\u{E73E}", &self.renderer.fmt_icon, dark_on_accent);
                        } else {
                            fill_rr(box_r, 5.5, rgba(15, 17, 29, 220));
                            stroke_rr(box_r, 5.5, text_mut, 1.0);
                        }

                        draw_txt(
                            RectF::new(row.x + 42.0, row.y, row.w - 52.0, row.h),
                            label,
                            &self.renderer.fmt_body,
                            text_pri,
                        );
                        self.hits.push((row, hid));
                        cy += 42.0;
                    }

                    // Alt Eylem Düğmeleri
                    let btn_y = h - 62.0;
                    if self.already_installed {
                        let un_w = 136.0;
                        let un_rect = RectF::new(pad, btn_y, un_w, 40.0);
                        let un_hov = self.hovered == Some(HitId::SwitchToUninstall);
                        fill_rr(
                            un_rect,
                            9.0,
                            if un_hov {
                                rgba(248, 113, 113, 65)
                            } else {
                                rgba(248, 113, 113, 35)
                            },
                        );
                        stroke_rr(un_rect, 9.0, red, 1.0);
                        draw_txt(un_rect, "Kaldır", &self.renderer.fmt_body_center, red);
                        self.hits.push((un_rect, HitId::SwitchToUninstall));

                        let in_rect =
                            RectF::new(pad + un_w + 10.0, btn_y, w - pad * 2.0 - un_w - 10.0, 40.0);
                        let in_hov = self.hovered == Some(HitId::PrimaryInstall);
                        fill_rr(
                            in_rect,
                            9.0,
                            if in_hov {
                                rgba(60, 240, 255, 255)
                            } else {
                                cyan
                            },
                        );
                        draw_txt(
                            in_rect,
                            "Güncelle / Yeniden Kur",
                            &self.renderer.fmt_body_center,
                            dark_on_accent,
                        );
                        self.hits.push((in_rect, HitId::PrimaryInstall));
                    } else {
                        let in_rect = RectF::new(pad, btn_y, w - pad * 2.0, 40.0);
                        let in_hov = self.hovered == Some(HitId::PrimaryInstall);
                        fill_rr(
                            in_rect,
                            9.0,
                            if in_hov {
                                rgba(60, 240, 255, 255)
                            } else {
                                cyan
                            },
                        );
                        draw_txt(
                            in_rect,
                            "UmbraBar'ı Şimdi Kur",
                            &self.renderer.fmt_body_center,
                            dark_on_accent,
                        );
                        self.hits.push((in_rect, HitId::PrimaryInstall));
                    }
                }

                WizardPage::UninstallConfirm => {
                    let info_card = RectF::new(pad, 92.0, w - pad * 2.0, 92.0);
                    fill_rr(info_card, 10.0, card_bg);
                    draw_txt(
                        RectF::new(pad + 16.0, 104.0, info_card.w - 32.0, 24.0),
                        "UmbraBar bilgisayarınızdan kaldırılacak.",
                        &self.renderer.fmt_body,
                        text_pri,
                    );
                    draw_txt(
                        RectF::new(pad + 16.0, 134.0, info_card.w - 32.0, 20.0),
                        "Çalışan çubuk kapatılacak ve kısayollar temizlenecektir.",
                        &self.renderer.fmt_mono,
                        text_mut,
                    );

                    let cfg_row = RectF::new(pad, 202.0, w - pad * 2.0, 40.0);
                    let hov = self.hovered == Some(HitId::ToggleDeleteConfig);
                    fill_rr(cfg_row, 8.0, if hov { card_hover } else { card_bg });
                    let box_r = RectF::new(cfg_row.x + 12.0, cfg_row.y + 10.0, 20.0, 20.0);
                    if self.opt_delete_config {
                        fill_rr(box_r, 5.5, red);
                        draw_txt(box_r, "\u{E73E}", &self.renderer.fmt_icon, dark_on_accent);
                    } else {
                        fill_rr(box_r, 5.5, rgba(15, 17, 29, 220));
                        stroke_rr(box_r, 5.5, text_mut, 1.0);
                    }
                    draw_txt(
                        RectF::new(cfg_row.x + 42.0, cfg_row.y, cfg_row.w - 52.0, cfg_row.h),
                        "Kişisel ayar dosyasını da sil (.config\\umbrabar)",
                        &self.renderer.fmt_body,
                        text_pri,
                    );
                    self.hits.push((cfg_row, HitId::ToggleDeleteConfig));

                    let btn_y = h - 62.0;
                    let cancel_rect = RectF::new(pad, btn_y, 130.0, 40.0);
                    fill_rr(
                        cancel_rect,
                        9.0,
                        if self.hovered == Some(HitId::CloseBtn) {
                            card_hover
                        } else {
                            card_bg
                        },
                    );
                    draw_txt(cancel_rect, "İptal", &self.renderer.fmt_body_center, text_pri);
                    self.hits.push((cancel_rect, HitId::CloseBtn));

                    let del_rect =
                        RectF::new(pad + 140.0, btn_y, w - pad * 2.0 - 140.0, 40.0);
                    let del_hov = self.hovered == Some(HitId::ConfirmUninstall);
                    fill_rr(
                        del_rect,
                        9.0,
                        if del_hov {
                            rgba(252, 135, 135, 255)
                        } else {
                            red
                        },
                    );
                    draw_txt(
                        del_rect,
                        "UmbraBar'ı Kaldır",
                        &self.renderer.fmt_body_center,
                        dark_on_accent,
                    );
                    self.hits.push((del_rect, HitId::ConfirmUninstall));
                }

                WizardPage::Completed { uninstalled } => {
                    let card = RectF::new(pad, 100.0, w - pad * 2.0, 150.0);
                    fill_rr(card, 12.0, card_bg);
                    stroke_rr(card, 12.0, green, 1.0);

                    let badge = RectF::new(w * 0.5 - 22.0, 120.0, 44.0, 44.0);
                    fill_rr(badge, 22.0, rgba(74, 222, 128, 45));
                    draw_txt(badge, "\u{E73E}", &self.renderer.fmt_icon, green);

                    let msg_main = if uninstalled {
                        "UmbraBar başarıyla kaldırıldı."
                    } else {
                        "UmbraBar başarıyla kuruldu!"
                    };
                    draw_txt(
                        RectF::new(card.x + 16.0, 174.0, card.w - 32.0, 26.0),
                        msg_main,
                        &self.renderer.fmt_body_center,
                        text_pri,
                    );
                    draw_txt(
                        RectF::new(card.x + 16.0, 204.0, card.w - 32.0, 22.0),
                        &self.status_msg,
                        &self.renderer.fmt_body_center,
                        text_mut,
                    );

                    let btn_rect = RectF::new(pad, h - 62.0, w - pad * 2.0, 40.0);
                    fill_rr(
                        btn_rect,
                        9.0,
                        if self.hovered == Some(HitId::FinishAndClose) {
                            rgba(60, 240, 255, 255)
                        } else {
                            cyan
                        },
                    );
                    draw_txt(
                        btn_rect,
                        "Tamamla",
                        &self.renderer.fmt_body_center,
                        dark_on_accent,
                    );
                    self.hits.push((btn_rect, HitId::FinishAndClose));
                }

                WizardPage::ErrorPage => {
                    let card = RectF::new(pad, 100.0, w - pad * 2.0, 150.0);
                    fill_rr(card, 12.0, card_bg);
                    stroke_rr(card, 12.0, red, 1.0);
                    draw_txt(
                        RectF::new(card.x + 16.0, 128.0, card.w - 32.0, 26.0),
                        "İşlem sırasında bir hata oluştu:",
                        &self.renderer.fmt_body,
                        red,
                    );
                    draw_txt(
                        RectF::new(card.x + 16.0, 162.0, card.w - 32.0, 48.0),
                        &self.status_msg,
                        &self.renderer.fmt_mono,
                        text_pri,
                    );

                    let btn_rect = RectF::new(pad, h - 62.0, w - pad * 2.0, 40.0);
                    fill_rr(btn_rect, 9.0, card_hover);
                    draw_txt(btn_rect, "Kapat", &self.renderer.fmt_body_center, text_pri);
                    self.hits.push((btn_rect, HitId::CloseBtn));
                }
            }

            let _ = self.renderer.rt.EndDraw(None, None);

            let pt_dst = POINT {
                x: self.win_x,
                y: self.win_y,
            };
            let sz = SIZE {
                cx: self.phys_w,
                cy: self.phys_h,
            };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = windows::Win32::UI::WindowsAndMessaging::UpdateLayeredWindow(
                self.hwnd,
                HDC::default(),
                Some(&pt_dst),
                Some(&sz),
                self.renderer.mem_dc,
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                windows::Win32::UI::WindowsAndMessaging::ULW_ALPHA,
            );
        }
    }

    fn hit_test(&self, phys_x: i32, phys_y: i32) -> Option<HitId> {
        let dx = phys_x as f32 / self.scale;
        let dy = phys_y as f32 / self.scale;
        for (r, id) in self.hits.iter().rev() {
            if r.contains(dx, dy) {
                return Some(*id);
            }
        }
        None
    }

    fn run_install(&mut self) {
        stop_running_bar_instances();

        if let Err(e) = fs::create_dir_all(&self.install_dir) {
            self.status_msg = format!("Klasör oluşturulamadı: {}", e);
            self.page = WizardPage::ErrorPage;
            self.redraw();
            return;
        }

        let target_exe = self.install_dir.join("umbrabar.exe");
        let target_ico = self.install_dir.join("umbrabar.ico");
        let target_uninst = self.install_dir.join("umbrabar-uninstall.exe");

        // Gömülü ikili dosya varsa onu yaz, yoksa (geliştirici modu) yanındaki umbrabar.exe'yi kopyala
        let write_res = if !PAYLOAD_EXE.is_empty() {
            fs::write(&target_exe, PAYLOAD_EXE)
        } else if let Ok(cur) = env::current_exe() {
            let sibling = cur.parent().unwrap_or(Path::new(".")).join("umbrabar.exe");
            fs::copy(sibling, &target_exe).map(|_| ())
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "umbrabar.exe bulunamadı",
            ))
        };

        if let Err(e) = write_res {
            self.status_msg = format!("Dosya yazılamadı: {}", e);
            self.page = WizardPage::ErrorPage;
            self.redraw();
            return;
        }

        let _ = fs::write(&target_ico, PAYLOAD_ICO);
        if let Ok(self_exe) = env::current_exe() {
            if self_exe != target_uninst {
                let _ = fs::copy(&self_exe, &target_uninst);
            }
        }

        // Kullanıcı config dizini (%USERPROFILE%\.config\umbrabar\config.toml)
        let cfg_path = user_config_path();
        if !cfg_path.exists() {
            if let Some(p) = cfg_path.parent() {
                let _ = fs::create_dir_all(p);
            }
            if let Some(legacy) = legacy_config_path() {
                if legacy.exists() {
                    let _ = fs::copy(legacy, &cfg_path);
                }
            }
        }

        // Başlat Menüsü Kısayolu
        if self.opt_start_menu {
            if let Some(sm_lnk) = start_menu_shortcut_path() {
                let _ = create_shortcut(&target_exe, &self.install_dir, &sm_lnk);
            }
        }

        // Masaüstü Kısayolu
        if self.opt_desktop {
            if let Some(dt_lnk) = desktop_shortcut_path() {
                let _ = create_shortcut(&target_exe, &self.install_dir, &dt_lnk);
            }
        }

        // Windows Ayarlar -> Yüklü Uygulamalar (Uninstall) kaydı
        register_uninstaller(&self.install_dir, &target_exe, &target_uninst);

        // Windows Başlangıç (Run) kaydı
        update_startup_registry(self.opt_startup, &target_exe, &cfg_path);

        self.status_msg = if self.opt_launch_after {
            "UmbraBar kullanıma hazır ve başlatılıyor.".to_string()
        } else {
            "Başlat Menüsü veya Masaüstü kısayolundan çalıştırabilirsiniz.".to_string()
        };
        self.page = WizardPage::Completed { uninstalled: false };
        self.redraw();
    }

    fn run_uninstall(&mut self) {
        stop_running_bar_instances();

        if let Some(sm_lnk) = start_menu_shortcut_path() {
            let _ = fs::remove_file(sm_lnk);
        }
        if let Some(dt_lnk) = desktop_shortcut_path() {
            let _ = fs::remove_file(dt_lnk);
        }

        update_startup_registry(false, Path::new(""), Path::new(""));
        unregister_uninstaller();

        if self.opt_delete_config {
            if let Some(cfg_dir) = user_config_path().parent() {
                let _ = fs::remove_dir_all(cfg_dir);
            }
        }

        let _ = fs::remove_file(self.install_dir.join("umbrabar.exe"));
        let _ = fs::remove_file(self.install_dir.join("umbrabar.ico"));

        self.status_msg = "Tüm kısayollar ve kayıt defteri girdileri temizlendi.".to_string();
        self.page = WizardPage::Completed { uninstalled: true };
        self.redraw();
    }

    fn finish_and_exit(&self) {
        match self.page {
            WizardPage::Completed { uninstalled: false } => {
                if self.opt_launch_after {
                    let exe = self.install_dir.join("umbrabar.exe");
                    if exe.exists() {
                        let _ = Command::new(&exe)
                            .current_dir(&self.install_dir)
                            .spawn();
                    }
                }
            }
            WizardPage::Completed { uninstalled: true } => {
                // Kaldırıcı kendi klasöründen çalışıyorsa çıkıştan 1 sn sonra kendini temizle
                let uninst = self.install_dir.join("umbrabar-uninstall.exe");
                let dir_str = self.install_dir.to_string_lossy().to_string();
                let uninst_str = uninst.to_string_lossy().to_string();
                let script = format!(
                    "ping 127.0.0.1 -n 2 > nul & del /f /q \"{}\" > nul 2>&1 & rmdir \"{}\" > nul 2>&1",
                    uninst_str, dir_str
                );
                let _ = Command::new("cmd.exe")
                    .args(["/C", &script])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
            }
            _ => {}
        }
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn default_install_dir() -> PathBuf {
    if let Ok(local) = env::var("LOCALAPPDATA") {
        Path::new(&local).join("Programs").join("UmbraBar")
    } else if let Ok(prof) = env::var("USERPROFILE") {
        Path::new(&prof)
            .join("AppData")
            .join("Local")
            .join("Programs")
            .join("UmbraBar")
    } else {
        PathBuf::from(r"C:\UmbraBar")
    }
}

fn user_config_path() -> PathBuf {
    if let Ok(prof) = env::var("USERPROFILE") {
        Path::new(&prof)
            .join(".config")
            .join("umbrabar")
            .join("config.toml")
    } else {
        PathBuf::from("config.toml")
    }
}

fn legacy_config_path() -> Option<PathBuf> {
    env::var("USERPROFILE").ok().map(|p| {
        Path::new(&p)
            .join(".config")
            .join("zebar-rs")
            .join("config.toml")
    })
}

fn start_menu_shortcut_path() -> Option<PathBuf> {
    env::var("APPDATA").ok().map(|app| {
        Path::new(&app)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("UmbraBar.lnk")
    })
}

fn desktop_shortcut_path() -> Option<PathBuf> {
    env::var("USERPROFILE")
        .ok()
        .map(|p| Path::new(&p).join("Desktop").join("UmbraBar.lnk"))
}

fn stop_running_bar_instances() {
    unsafe {
        for cls in ["UmbraBarNativeWindowClass", "ZebarRsNativeWindowClass"] {
            let cls_w = to_wide(cls);
            if let Ok(hwnd) = FindWindowW(PCWSTR(cls_w.as_ptr()), PCWSTR::null()) {
                if !hwnd.0.is_null() {
                    let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
    thread::sleep(Duration::from_millis(450));
}

fn create_shortcut(target_exe: &Path, work_dir: &Path, lnk_path: &Path) -> windows::core::Result<()> {
    if let Some(parent) = lnk_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let exe_w = to_wide(&target_exe.to_string_lossy());
        let dir_w = to_wide(&work_dir.to_string_lossy());
        let desc_w = to_wide("UmbraBar — Saf Native Rust Masaüstü Durum Çubuğu");

        link.SetPath(PCWSTR(exe_w.as_ptr()))?;
        link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()))?;
        link.SetDescription(PCWSTR(desc_w.as_ptr()))?;
        link.SetIconLocation(PCWSTR(exe_w.as_ptr()), 0)?;

        let persist: IPersistFile = link.cast()?;
        let lnk_w = to_wide(&lnk_path.to_string_lossy());
        persist.Save(PCWSTR(lnk_w.as_ptr()), true)?;
    }
    Ok(())
}

fn set_reg_sz(hkey: HKEY, name: &str, value: &str) {
    let name_w = to_wide(name);
    let val_w = to_wide(value);
    unsafe {
        let bytes = std::slice::from_raw_parts(
            val_w.as_ptr() as *const u8,
            val_w.len() * std::mem::size_of::<u16>(),
        );
        let _ = RegSetValueExW(hkey, PCWSTR(name_w.as_ptr()), 0, REG_SZ, Some(bytes));
    }
}

fn set_reg_dword(hkey: HKEY, name: &str, value: u32) {
    let name_w = to_wide(name);
    let bytes = value.to_le_bytes();
    unsafe {
        let _ = RegSetValueExW(hkey, PCWSTR(name_w.as_ptr()), 0, REG_DWORD, Some(&bytes));
    }
}

fn register_uninstaller(install_dir: &Path, target_exe: &Path, uninst_exe: &Path) {
    let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\UmbraBar");
    unsafe {
        let mut hkey = HKEY::default();
        if RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), &mut hkey).is_ok() {
            set_reg_sz(hkey, "DisplayName", "UmbraBar");
            set_reg_sz(hkey, "DisplayVersion", "1.0.0");
            set_reg_sz(hkey, "Publisher", "UmbraBar");
            set_reg_sz(
                hkey,
                "DisplayIcon",
                &format!("{},0", target_exe.to_string_lossy()),
            );
            set_reg_sz(hkey, "InstallLocation", &install_dir.to_string_lossy());
            set_reg_sz(
                hkey,
                "UninstallString",
                &format!("\"{}\" --uninstall", uninst_exe.to_string_lossy()),
            );
            set_reg_dword(hkey, "NoModify", 1);
            set_reg_dword(hkey, "NoRepair", 1);
            set_reg_dword(hkey, "EstimatedSize", 1024);
            let _ = RegCloseKey(hkey);
        }
    }
}

fn unregister_uninstaller() {
    let parent = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall");
    let child = to_wide("UmbraBar");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(parent.as_ptr()),
            0,
            KEY_READ | KEY_SET_VALUE,
            &mut hkey,
        )
        .is_ok()
        {
            let _ = RegDeleteTreeW(hkey, PCWSTR(child.as_ptr()));
            let _ = RegCloseKey(hkey);
        }
    }
}

fn update_startup_registry(enable: bool, target_exe: &Path, cfg_path: &Path) {
    let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let val_name = to_wide("UmbraBar");
    let legacy_name = to_wide("zebar-rs");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ | KEY_SET_VALUE,
            &mut hkey,
        )
        .is_ok()
        {
            let _ = RegDeleteValueW(hkey, PCWSTR(legacy_name.as_ptr()));
            if enable {
                let cmd = format!(
                    "\"{}\" --config \"{}\"",
                    target_exe.to_string_lossy(),
                    cfg_path.to_string_lossy()
                );
                set_reg_sz(hkey, "UmbraBar", &cmd);
            } else {
                let _ = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
            }
            let _ = RegCloseKey(hkey);
        }
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

thread_local! {
    static WIZARD: RefCell<Option<WizardState>> = const { RefCell::new(None) };
}

fn main() {
    let is_uninstall_arg = env::args().any(|a| a == "--uninstall" || a == "/uninstall");

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let dpi = {
            let d = GetDpiForSystem();
            if d > 0 {
                d as f32
            } else {
                96.0
            }
        };
        let scale = (dpi / 96.0).max(1.0);
        let dip_w = 480.0_f32;
        let dip_h = 408.0_f32;
        let phys_w = (dip_w * scale).round() as i32;
        let phys_h = (dip_h * scale).round() as i32;

        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let win_x = ((screen_w - phys_w) / 2).max(20);
        let win_y = ((screen_h - phys_h) / 2).max(20);

        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let app_icon = LoadIconW(hinst, PCWSTR(1usize as *const u16))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default();

        let cls_w = to_wide(SETUP_CLASS_NAME);
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(setup_wnd_proc),
            hInstance: hinst.into(),
            hIcon: app_icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(cls_w.as_ptr()),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            CoUninitialize();
            return;
        }

        let title_w = to_wide("UmbraBar Kurulum Sihirbazı");
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_APPWINDOW,
            PCWSTR(cls_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_POPUP,
            win_x,
            win_y,
            phys_w,
            phys_h,
            HWND::default(),
            None,
            hinst,
            None,
        ) else {
            CoUninitialize();
            return;
        };

        let Ok(renderer) = SetupRenderer::new(dpi) else {
            let _ = DestroyWindow(hwnd);
            CoUninitialize();
            return;
        };

        let install_dir = default_install_dir();
        let already_installed = install_dir.join("umbrabar.exe").exists();

        let mut st = WizardState {
            hwnd,
            renderer,
            dpi,
            scale,
            win_x,
            win_y,
            phys_w,
            phys_h,
            dip_w,
            dip_h,
            page: if is_uninstall_arg {
                WizardPage::UninstallConfirm
            } else {
                WizardPage::InstallWelcome
            },
            install_dir,
            already_installed,
            opt_desktop: true,
            opt_start_menu: true,
            opt_startup: true,
            opt_launch_after: true,
            opt_delete_config: false,
            status_msg: String::new(),
            hovered: None,
            hits: Vec::new(),
            tracking_leave: false,
        };
        st.redraw();

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);

        WIZARD.with(|c| {
            *c.borrow_mut() = Some(st);
        });

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        WIZARD.with(|c| {
            let _ = c.borrow_mut().take();
        });
        CoUninitialize();
    }
}

unsafe extern "system" fn setup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let lx = (lparam.0 & 0xFFFF) as i16 as i32;
    let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;

    match msg {
        WM_MOUSEMOVE => {
            WIZARD.with(|c| {
                let Ok(mut opt) = c.try_borrow_mut() else {
                    return;
                };
                let Some(st) = opt.as_mut() else {
                    return;
                };
                if !st.tracking_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    if TrackMouseEvent(&mut tme).is_ok() {
                        st.tracking_leave = true;
                    }
                }
                let next_hov = st.hit_test(lx, ly);
                let cur_id = if next_hov.is_some() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                if let Ok(cur) = LoadCursorW(None, cur_id) {
                    let _ = SetCursor(cur);
                }
                if next_hov != st.hovered {
                    st.hovered = next_hov;
                    st.redraw();
                }
            });
            LRESULT(0)
        }

        WM_MOUSELEAVE => {
            WIZARD.with(|c| {
                let Ok(mut opt) = c.try_borrow_mut() else {
                    return;
                };
                if let Some(st) = opt.as_mut() {
                    st.tracking_leave = false;
                    if st.hovered.take().is_some() {
                        st.redraw();
                    }
                }
            });
            LRESULT(0)
        }

        WM_LBUTTONDOWN => {
            let mut drag_window = false;
            WIZARD.with(|c| {
                let Ok(mut opt) = c.try_borrow_mut() else {
                    return;
                };
                let Some(st) = opt.as_mut() else {
                    return;
                };

                if let Some(hit) = st.hit_test(lx, ly) {
                    match hit {
                        HitId::CloseBtn => {
                            let _ = DestroyWindow(hwnd);
                        }
                        HitId::ToggleDesktopShortcut => {
                            st.opt_desktop = !st.opt_desktop;
                            st.redraw();
                        }
                        HitId::ToggleStartMenuShortcut => {
                            st.opt_start_menu = !st.opt_start_menu;
                            st.redraw();
                        }
                        HitId::ToggleStartup => {
                            st.opt_startup = !st.opt_startup;
                            st.redraw();
                        }
                        HitId::ToggleLaunchAfter => {
                            st.opt_launch_after = !st.opt_launch_after;
                            st.redraw();
                        }
                        HitId::ToggleDeleteConfig => {
                            st.opt_delete_config = !st.opt_delete_config;
                            st.redraw();
                        }
                        HitId::PrimaryInstall => {
                            st.run_install();
                        }
                        HitId::SwitchToUninstall => {
                            st.page = WizardPage::UninstallConfirm;
                            st.hovered = None;
                            st.redraw();
                        }
                        HitId::ConfirmUninstall => {
                            st.run_uninstall();
                        }
                        HitId::FinishAndClose => {
                            st.finish_and_exit();
                        }
                    }
                } else if (ly as f32 / st.scale) < 76.0 {
                    // Üst başlık alanından tutup pencereyi sürükle
                    drag_window = true;
                }
            });

            if drag_window {
                let _ = ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
                // Sürükleme sonrası güncel pencere koordinatını kaydet
                let mut wr = RECT::default();
                if windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wr).is_ok() {
                    WIZARD.with(|c| {
                        if let Ok(mut opt) = c.try_borrow_mut() {
                            if let Some(st) = opt.as_mut() {
                                st.win_x = wr.left;
                                st.win_y = wr.top;
                            }
                        }
                    });
                }
            }
            LRESULT(0)
        }

        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }

        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

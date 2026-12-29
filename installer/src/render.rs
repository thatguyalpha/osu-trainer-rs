use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS, D2D1_LINE_JOIN_ROUND,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_PRESENT_OPTIONS_IMMEDIATELY,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1LinearGradientBrush,
    ID2D1PathGeometry, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_EXTRA_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows_core::{HSTRING, Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::chrome::{self, ChromeState};

pub const WIN_WIDTH: f32 = 340.0;
pub const BODY_HEIGHT: f32 = 172.0;

const ICON_ICO: &[u8] = include_bytes!("../../assets/oof.ico");

const COL_BG: u32 = 0x262335;
const COL_INPUT_BG: u32 = 0x171019;
const COL_INPUT_BORDER: u32 = 0x463B5E;
const COL_TEXT: u32 = 0xF4F1FA;
const COL_MUTED: u32 = 0xA69AC0;
const COL_PALE_BLUE: u32 = 0xA79AE9;
const COL_PINK: u32 = 0xFF66AA;
const COL_MINT: u32 = 0x72F1B8;
const COL_GHOST_BG: u32 = 0x332C45;
const COL_GHOST_HOVER: u32 = 0x403756;
const COL_GHOST_BORDER: u32 = 0x4E4469;
const COL_RED: u32 = 0xFE4450;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Setup,
    Options,
    Installing,
    Installed,
    UninstallConfirm,
    Uninstalling,
    Uninstalled,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitTarget {
    None,
    OpenOptions,
    CloseOptions,
    BrowseFolder,
    ToggleStartMenu,
    ToggleDesktop,
    BtnInstall,
    BtnDoneClose,
    BtnDoneLaunch,
    ToggleDeleteConfig,
    BtnUninstallCancel,
    BtnUninstallConfirm,
    BtnCloseOnly,
}

pub struct UiState {
    pub screen: Screen,
    pub version: String,
    pub display_path: String,
    pub create_start_menu: bool,
    pub create_desktop: bool,
    pub delete_config: bool,
    pub status_text: String,
    pub error_title: String,
    pub error_message: String,

    pub hover: HitTarget,
    pub active: HitTarget,

    pub target_ratio: f32,
    pub anim_ratio: f32,

    pub done_elapsed: f32,
    pub badge_alpha: f32,
    pub badge_scale: f32,
    pub check_reveal: f32,
}

pub const fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

pub fn pt_in_rect(r: &D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

// Fixed-size 340x172 layout rects shared between renderer & hit testing
pub const OPEN_OPTIONS_RECT: D2D_RECT_F = rect(130.0, 76.0, 210.0, 98.0);
pub const CLOSE_OPTIONS_RECT: D2D_RECT_F = rect(262.0, 11.0, 320.0, 35.0);
pub const BROWSE_ROW_RECT: D2D_RECT_F = rect(20.0, 56.0, 320.0, 86.0);
pub const START_MENU_TOGGLE_RECT: D2D_RECT_F = rect(20.0, 98.0, 320.0, 126.0);
pub const DESKTOP_TOGGLE_RECT: D2D_RECT_F = rect(20.0, 130.0, 320.0, 158.0);
pub const INSTALL_BTN_RECT: D2D_RECT_F = rect(20.0, 110.0, 320.0, 152.0);

pub const DONE_CLOSE_RECT: D2D_RECT_F = rect(20.0, 118.0, 130.0, 154.0);
pub const DONE_LAUNCH_RECT: D2D_RECT_F = rect(140.0, 118.0, 320.0, 154.0);

pub const UNINST_TOGGLE_RECT: D2D_RECT_F = rect(20.0, 76.0, 320.0, 104.0);
pub const UNINST_CANCEL_RECT: D2D_RECT_F = rect(20.0, 118.0, 130.0, 154.0);
pub const UNINST_CONFIRM_RECT: D2D_RECT_F = rect(140.0, 118.0, 320.0, 154.0);
pub const SINGLE_CLOSE_RECT: D2D_RECT_F = rect(20.0, 118.0, 320.0, 154.0);

const fn rgb(hex: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

const fn rgba(hex: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a,
    }
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

pub fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.70158_f32;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

fn identity_matrix() -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: 0.0,
        M32: 0.0,
    }
}

pub struct Renderer {
    hwnd: HWND,
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    app_icon: Option<ID2D1Bitmap>,

    round_stroke: ID2D1StrokeStyle,

    fmt_title: IDWriteTextFormat,
    fmt_title_center: IDWriteTextFormat,
    fmt_ver: IDWriteTextFormat,
    fmt_link: IDWriteTextFormat,
    fmt_label: IDWriteTextFormat,
    fmt_path: IDWriteTextFormat,
    fmt_row: IDWriteTextFormat,
    fmt_meta_l: IDWriteTextFormat,
    fmt_meta_r: IDWriteTextFormat,
    fmt_btn_lg: IDWriteTextFormat,
    fmt_btn: IDWriteTextFormat,
    fmt_err: IDWriteTextFormat,
    fmt_chrome_title: IDWriteTextFormat,
}

impl Renderer {
    pub fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let round_stroke = d2d_factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    ..Default::default()
                },
                None,
            )?;

            let ui = HSTRING::from("Segoe UI");
            let mono = HSTRING::from("Consolas");

            let fmt_title = make_text_format(
                &dwrite_factory,
                &ui,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                16.5,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let fmt_title_center = make_text_format(
                &dwrite_factory,
                &ui,
                DWRITE_FONT_WEIGHT_EXTRA_BOLD,
                16.0,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let fmt_ver = make_text_format(
                &dwrite_factory,
                &mono,
                DWRITE_FONT_WEIGHT_NORMAL,
                10.5,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let fmt_link = make_text_format(
                &dwrite_factory,
                &ui,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                10.5,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let fmt_label = make_text_format(
                &dwrite_factory,
                &ui,
                DWRITE_FONT_WEIGHT_BOLD,
                9.5,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let fmt_path = make_text_format(
                &dwrite_factory,
                &mono,
                DWRITE_FONT_WEIGHT_NORMAL,
                10.5,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let ellipsis = dwrite_factory.CreateEllipsisTrimmingSign(&fmt_path)?;
            fmt_path.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                },
                &ellipsis,
            )?;
            fmt_path.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;

            let fmt_row = make_text_format(
                &dwrite_factory,
                &ui,
                DWRITE_FONT_WEIGHT_NORMAL,
                11.5,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let fmt_meta_l = make_text_format(
                &dwrite_factory,
                &mono,
                DWRITE_FONT_WEIGHT_NORMAL,
                10.5,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let fmt_meta_r = make_text_format(
                &dwrite_factory,
                &mono,
                DWRITE_FONT_WEIGHT_NORMAL,
                10.5,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let fmt_btn_lg = make_text_format(
                &dwrite_factory,
                &ui,
                DWRITE_FONT_WEIGHT_BOLD,
                14.5,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let fmt_btn = make_text_format(
                &dwrite_factory,
                &ui,
                DWRITE_FONT_WEIGHT_BOLD,
                13.0,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?;
            let fmt_err = make_text_format(
                &dwrite_factory,
                &ui,
                DWRITE_FONT_WEIGHT_NORMAL,
                11.0,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            )?;
            fmt_err.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;

            let fmt_chrome_title = chrome::create_title_format(&dwrite_factory)?;

            let mut renderer = Self {
                hwnd,
                d2d_factory,
                dwrite_factory,
                rt: None,
                brush: None,
                app_icon: None,
                round_stroke,
                fmt_title,
                fmt_title_center,
                fmt_ver,
                fmt_link,
                fmt_label,
                fmt_path,
                fmt_row,
                fmt_meta_l,
                fmt_meta_r,
                fmt_btn_lg,
                fmt_btn,
                fmt_err,
                fmt_chrome_title,
            };
            renderer.ensure_render_target()?;
            Ok(renderer)
        }
    }

    pub fn ensure_render_target(&mut self) -> Result<()> {
        if self.rt.is_some() {
            return Ok(());
        }
        unsafe {
            let mut rc = Default::default();
            GetClientRect(self.hwnd, &mut rc)?;
            let width = (rc.right - rc.left).max(1) as u32;
            let height = (rc.bottom - rc.top).max(1) as u32;
            let dpi = GetDpiForWindow(self.hwnd);
            let dpi_f = if dpi > 0 { dpi as f32 } else { 96.0 };

            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: dpi_f,
                dpiY: dpi_f,
                ..Default::default()
            };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U { width, height },
                presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
            };
            let rt = self
                .d2d_factory
                .CreateHwndRenderTarget(&rt_props, &hwnd_props)?;
            let brush = rt.CreateSolidColorBrush(&rgb(0xFFFFFF), None)?;
            self.app_icon = load_app_icon_bitmap(&rt, ICON_ICO);
            self.rt = Some(rt);
            self.brush = Some(brush);
        }
        Ok(())
    }

    pub fn resize(&mut self) {
        if let Some(rt) = &self.rt {
            unsafe {
                let mut rc = Default::default();
                if GetClientRect(self.hwnd, &mut rc).is_ok() {
                    let size = D2D_SIZE_U {
                        width: (rc.right - rc.left).max(1) as u32,
                        height: (rc.bottom - rc.top).max(1) as u32,
                    };
                    let _ = rt.Resize(&size);
                }
            }
        }
    }

    fn measure_text_width(&self, fmt: &IDWriteTextFormat, text: &str) -> f32 {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let Ok(layout) = self
                .dwrite_factory
                .CreateTextLayout(&wide, fmt, 600.0, 80.0)
            else {
                return 0.0;
            };
            let mut metrics = Default::default();
            if layout.GetMetrics(&mut metrics).is_ok() {
                metrics.widthIncludingTrailingWhitespace
            } else {
                0.0
            }
        }
    }

    pub fn paint(&mut self, state: &UiState, chrome_state: &ChromeState) {
        if self.ensure_render_target().is_err() {
            return;
        }
        let Some(rt) = self.rt.clone() else { return };
        let Some(brush) = self.brush.clone() else { return };

        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&identity_matrix());
            rt.Clear(Some(&rgb(COL_BG)));
            rt.SetTransform(&chrome::client_transform());

            match state.screen {
                Screen::Setup => self.draw_setup(&rt, &brush, state),
                Screen::Options => self.draw_options(&rt, &brush, state),
                Screen::Installing => self.draw_installing(&rt, &brush, state),
                Screen::Installed => self.draw_installed(&rt, &brush, state),
                Screen::UninstallConfirm => self.draw_uninstall_confirm(&rt, &brush, state),
                Screen::Uninstalling => self.draw_uninstalling(&rt, &brush, state),
                Screen::Uninstalled => self.draw_uninstalled(&rt, &brush, state),
                Screen::Error => self.draw_error(&rt, &brush, state),
            }

            rt.SetTransform(&identity_matrix());
            chrome::draw_chrome(
                &rt,
                &brush,
                &self.fmt_chrome_title,
                WIN_WIDTH,
                BODY_HEIGHT + chrome::TITLEBAR_HEIGHT,
                chrome_state,
            );

            if rt.EndDraw(None, None).is_err() {
                self.rt = None;
                self.brush = None;
                self.app_icon = None;
            }
        }
    }

    unsafe fn draw_glowing_icon(&self, rt: &ID2D1HwndRenderTarget, cx: f32, cy: f32, size: f32) {
        unsafe {
            // Soft pink radial glow matching Design A mockup
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: rgba(COL_PINK, 0.36),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: rgba(COL_PINK, 0.0),
                },
            ];
            if let Ok(stop_coll) = rt.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) {
                let r = size * 0.72;
                let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: Vector2 { X: cx, Y: cy },
                    gradientOriginOffset: Vector2 { X: 0.0, Y: 0.0 },
                    radiusX: r,
                    radiusY: r,
                };
                if let Ok(grad) = rt.CreateRadialGradientBrush(&props, None, &stop_coll) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: cx, Y: cy },
                            radiusX: r,
                            radiusY: r,
                        },
                        &grad,
                    );
                }
            }

            if let Some(bmp) = &self.app_icon {
                let half = size * 0.5;
                let dst = rect(cx - half, cy - half, cx + half, cy + half);
                rt.DrawBitmap(
                    bmp,
                    Some(&dst),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        }
    }

    unsafe fn draw_brand_centered(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cy: f32,
        title: &str,
        sub: &str,
        icon_sz: f32,
    ) {
        let tw = self.measure_text_width(&self.fmt_title, title);
        let sw = self.measure_text_width(&self.fmt_ver, sub);
        let text_w = tw.max(sw);
        let gap = 12.0;
        let total_w = icon_sz + gap + text_w;
        let start_x = (WIN_WIDTH - total_w) * 0.5;

        unsafe {
            self.draw_glowing_icon(rt, start_x + icon_sz * 0.5, cy, icon_sz);
            let tx = start_x + icon_sz + gap;
            draw_text(
                rt,
                brush,
                &self.fmt_title,
                title,
                rect(tx, cy - 18.0, tx + text_w + 16.0, cy + 4.0),
                rgb(0xFFFFFF),
            );
            draw_text(
                rt,
                brush,
                &self.fmt_ver,
                sub,
                rect(tx, cy + 2.0, tx + text_w + 16.0, cy + 19.0),
                rgb(COL_PALE_BLUE),
            );
        }
    }

    unsafe fn draw_setup(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        state: &UiState,
    ) {
        let ver_str = format!("v{}", state.version);
        unsafe {
            self.draw_brand_centered(rt, brush, 44.0, "osu trainer", &ver_str, 42.0);

            let opt_hov = state.hover == HitTarget::OpenOptions;
            if opt_hov {
                draw_rounded_box(
                    rt,
                    brush,
                    OPEN_OPTIONS_RECT,
                    5.0,
                    rgba(0xFFFFFF, 0.06),
                    rgba(0xFFFFFF, 0.08),
                    1.0,
                );
            }
            let opt_col = if opt_hov { rgb(0xFFFFFF) } else { rgb(0xB4A9CC) };
            draw_text(rt, brush, &self.fmt_link, "Options", rect(136.0, 76.0, 192.0, 98.0), opt_col);
            // Crisp vector right chevron next to "Options"
            brush.SetColor(&opt_col);
            rt.DrawLine(
                Vector2 { X: 187.5, Y: 84.0 },
                Vector2 { X: 191.0, Y: 87.0 },
                brush,
                1.35,
                &self.round_stroke,
            );
            rt.DrawLine(
                Vector2 { X: 191.0, Y: 87.0 },
                Vector2 { X: 187.5, Y: 90.0 },
                brush,
                1.35,
                &self.round_stroke,
            );

            self.draw_gradient_button(
                rt,
                brush,
                INSTALL_BTN_RECT,
                "Install",
                &self.fmt_btn_lg,
                state.hover == HitTarget::BtnInstall,
                state.active == HitTarget::BtnInstall,
            );
        }
    }

    unsafe fn draw_options(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        state: &UiState,
    ) {
        unsafe {
            // Compact in-place Options view (no window resize)
            draw_text(
                rt,
                brush,
                &self.fmt_title,
                "Options",
                rect(20.0, 10.0, 180.0, 34.0),
                rgb(0xFFFFFF),
            );

            let back_hov = state.hover == HitTarget::CloseOptions;
            draw_rounded_box(
                rt,
                brush,
                CLOSE_OPTIONS_RECT,
                5.0,
                if back_hov {
                    rgba(COL_PINK, 0.24)
                } else {
                    rgba(COL_PINK, 0.14)
                },
                rgba(COL_PINK, if back_hov { 0.65 } else { 0.35 }),
                1.0,
            );
            draw_text(
                rt,
                brush,
                &self.fmt_link,
                "Done",
                CLOSE_OPTIONS_RECT,
                rgb(if back_hov { 0xFFD6E9 } else { COL_PINK }),
            );

            // Install folder picker
            draw_text(
                rt,
                brush,
                &self.fmt_label,
                "INSTALL FOLDER",
                rect(21.0, 38.0, 200.0, 54.0),
                rgb(COL_MUTED),
            );
            let browse_hov = state.hover == HitTarget::BrowseFolder;
            draw_rounded_box(
                rt,
                brush,
                BROWSE_ROW_RECT,
                6.0,
                rgb(COL_INPUT_BG),
                rgb(if browse_hov {
                    COL_PALE_BLUE
                } else {
                    COL_INPUT_BORDER
                }),
                1.0,
            );
            draw_text(
                rt,
                brush,
                &self.fmt_path,
                &state.display_path,
                rect(30.0, 56.0, 282.0, 86.0),
                rgb(0xE4DEF2),
            );
            let browse_btn = rect(286.0, 61.0, 314.0, 81.0);
            draw_rounded_box(
                rt,
                brush,
                browse_btn,
                4.0,
                rgb(if browse_hov { 0x453B5E } else { 0x352D4A }),
                rgb(if browse_hov { 0x5E5180 } else { 0x352D4A }),
                1.0,
            );
            draw_text(rt, brush, &self.fmt_link, "…", browse_btn, rgb(0xDDD6EE));

            // Start Menu shortcut toggle (ON by default)
            self.draw_toggle_row(
                rt,
                brush,
                START_MENU_TOGGLE_RECT,
                "Start Menu shortcut",
                state.create_start_menu,
                state.hover == HitTarget::ToggleStartMenu,
            );

            // Desktop shortcut toggle (OFF by default)
            self.draw_toggle_row(
                rt,
                brush,
                DESKTOP_TOGGLE_RECT,
                "Desktop shortcut",
                state.create_desktop,
                state.hover == HitTarget::ToggleDesktop,
            );
        }
    }

    unsafe fn draw_installing(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        state: &UiState,
    ) {
        let ver_str = format!("v{}", state.version);
        unsafe {
            self.draw_brand_centered(rt, brush, 50.0, "Installing…", &ver_str, 42.0);
            self.draw_progress_bar(rt, brush, rect(22.0, 108.0, 318.0, 120.0), state.anim_ratio);
            let pct = (state.anim_ratio.clamp(0.0, 1.0) * 100.0).round() as u32;
            draw_text(
                rt,
                brush,
                &self.fmt_meta_l,
                &state.status_text,
                rect(22.0, 126.0, 260.0, 146.0),
                rgb(0xB4A9CC),
            );
            draw_text(
                rt,
                brush,
                &self.fmt_meta_r,
                &format!("{pct}%"),
                rect(260.0, 126.0, 318.0, 146.0),
                rgb(0xB4A9CC),
            );
        }
    }

    unsafe fn draw_installed(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        state: &UiState,
    ) {
        unsafe {
            self.draw_done_badge(rt, brush, WIN_WIDTH * 0.5, 48.0, state, COL_MINT);
            draw_text(
                rt,
                brush,
                &self.fmt_title_center,
                "Installed",
                rect(20.0, 82.0, 320.0, 108.0),
                rgb(COL_TEXT),
            );
            self.draw_ghost_button(
                rt,
                brush,
                DONE_CLOSE_RECT,
                "Close",
                state.hover == HitTarget::BtnDoneClose,
                state.active == HitTarget::BtnDoneClose,
            );
            self.draw_gradient_button(
                rt,
                brush,
                DONE_LAUNCH_RECT,
                "Launch",
                &self.fmt_btn,
                state.hover == HitTarget::BtnDoneLaunch,
                state.active == HitTarget::BtnDoneLaunch,
            );
        }
    }

    unsafe fn draw_uninstall_confirm(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        state: &UiState,
    ) {
        unsafe {
            self.draw_brand_centered(
                rt,
                brush,
                40.0,
                "Uninstall?",
                "osu trainer",
                36.0,
            );
            self.draw_toggle_row(
                rt,
                brush,
                UNINST_TOGGLE_RECT,
                "Delete config & profiles",
                state.delete_config,
                state.hover == HitTarget::ToggleDeleteConfig,
            );
            self.draw_ghost_button(
                rt,
                brush,
                UNINST_CANCEL_RECT,
                "Cancel",
                state.hover == HitTarget::BtnUninstallCancel,
                state.active == HitTarget::BtnUninstallCancel,
            );
            self.draw_solid_button(
                rt,
                brush,
                UNINST_CONFIRM_RECT,
                "Uninstall",
                COL_RED,
                state.hover == HitTarget::BtnUninstallConfirm,
                state.active == HitTarget::BtnUninstallConfirm,
            );
        }
    }

    unsafe fn draw_uninstalling(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        state: &UiState,
    ) {
        unsafe {
            self.draw_brand_centered(rt, brush, 50.0, "Uninstalling…", "osu trainer", 40.0);
            self.draw_progress_bar(rt, brush, rect(22.0, 108.0, 318.0, 120.0), state.anim_ratio);
            let pct = (state.anim_ratio.clamp(0.0, 1.0) * 100.0).round() as u32;
            draw_text(
                rt,
                brush,
                &self.fmt_meta_l,
                "Removing files…",
                rect(22.0, 126.0, 260.0, 146.0),
                rgb(0xB4A9CC),
            );
            draw_text(
                rt,
                brush,
                &self.fmt_meta_r,
                &format!("{pct}%"),
                rect(260.0, 126.0, 318.0, 146.0),
                rgb(0xB4A9CC),
            );
        }
    }

    unsafe fn draw_uninstalled(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        state: &UiState,
    ) {
        unsafe {
            self.draw_done_badge(rt, brush, WIN_WIDTH * 0.5, 48.0, state, COL_MINT);
            draw_text(
                rt,
                brush,
                &self.fmt_title_center,
                "Uninstalled",
                rect(20.0, 82.0, 320.0, 108.0),
                rgb(COL_TEXT),
            );
            self.draw_ghost_button(
                rt,
                brush,
                SINGLE_CLOSE_RECT,
                "Close",
                state.hover == HitTarget::BtnCloseOnly,
                state.active == HitTarget::BtnCloseOnly,
            );
        }
    }

    unsafe fn draw_error(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        state: &UiState,
    ) {
        unsafe {
            draw_text(
                rt,
                brush,
                &self.fmt_title_center,
                &state.error_title,
                rect(20.0, 22.0, 320.0, 50.0),
                rgb(COL_RED),
            );
            draw_text(
                rt,
                brush,
                &self.fmt_err,
                &state.error_message,
                rect(24.0, 54.0, 316.0, 108.0),
                rgb(0xD8D0E8),
            );
            self.draw_ghost_button(
                rt,
                brush,
                SINGLE_CLOSE_RECT,
                "Close",
                state.hover == HitTarget::BtnCloseOnly,
                state.active == HitTarget::BtnCloseOnly,
            );
        }
    }

    unsafe fn draw_toggle_row(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        row: D2D_RECT_F,
        label: &str,
        on: bool,
        hovered: bool,
    ) {
        unsafe {
            if hovered {
                draw_rounded_box(rt, brush, row, 5.0, rgba(0xFFFFFF, 0.04), rgba(0xFFFFFF, 0.06), 1.0);
            }
            draw_text(
                rt,
                brush,
                &self.fmt_row,
                label,
                rect(row.left + 2.0, row.top, row.right - 46.0, row.bottom),
                rgb(if hovered { 0xFFFFFF } else { 0xDFD8EF }),
            );

            let pill_w = 34.0;
            let pill_h = 18.0;
            let px = row.right - pill_w - 2.0;
            let py = (row.top + row.bottom - pill_h) * 0.5;
            let pill = rect(px, py, px + pill_w, py + pill_h);
            let bg = if on { rgb(COL_PINK) } else { rgb(0x3F3556) };
            let border = if on { rgb(COL_PINK) } else { rgb(0x5A4D78) };
            draw_rounded_box(rt, brush, pill, pill_h * 0.5, bg, border, 1.0);

            let knob_r = 6.5;
            let kx = if on {
                px + pill_w - knob_r - 2.5
            } else {
                px + knob_r + 2.5
            };
            let ky = py + pill_h * 0.5;
            brush.SetColor(&rgb(if on { 0xFFFFFF } else { 0xB4A9CC }));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: kx, Y: ky },
                    radiusX: knob_r,
                    radiusY: knob_r,
                },
                brush,
            );
        }
    }

    unsafe fn draw_progress_bar(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        bar: D2D_RECT_F,
        ratio: f32,
    ) {
        let r = (bar.bottom - bar.top) * 0.5;
        unsafe {
            draw_rounded_box(rt, brush, bar, r, rgb(0x1B1626), rgb(0x3F3556), 1.0);
            let pct = ratio.clamp(0.0, 1.0);
            let w = ((bar.right - bar.left) * pct).max(if pct > 0.01 { bar.bottom - bar.top } else { 0.0 });
            if w > 0.5 {
                let fill = rect(bar.left, bar.top, bar.left + w, bar.bottom);
                if let Some(grad) = create_linear_gradient(rt, fill, COL_PALE_BLUE, COL_PINK) {
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: fill,
                            radiusX: r,
                            radiusY: r,
                        },
                        &grad,
                    );
                } else {
                    brush.SetColor(&rgb(COL_PALE_BLUE));
                    rt.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: fill,
                            radiusX: r,
                            radiusY: r,
                        },
                        brush,
                    );
                }
            }
        }
    }

    unsafe fn draw_done_badge(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        state: &UiState,
        color_hex: u32,
    ) {
        let r = 22.0 * state.badge_scale;
        let alpha = state.badge_alpha.clamp(0.0, 1.0);
        unsafe {
            brush.SetColor(&rgba(color_hex, 0.16 * alpha));
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r,
                    radiusY: r,
                },
                brush,
            );
            brush.SetColor(&rgba(color_hex, alpha));
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r,
                    radiusY: r,
                },
                brush,
                2.5,
                None,
            );

            // Animated checkmark stroke reveal
            let reveal = state.check_reveal.clamp(0.0, 1.0);
            if reveal > 0.01 {
                let s = state.badge_scale;
                let p0 = Vector2 {
                    X: cx - 8.5 * s,
                    Y: cy + 0.5 * s,
                };
                let p1 = Vector2 {
                    X: cx - 2.0 * s,
                    Y: cy + 7.0 * s,
                };
                let p2 = Vector2 {
                    X: cx + 9.5 * s,
                    Y: cy - 6.0 * s,
                };
                let d1 = ((p1.X - p0.X).powi(2) + (p1.Y - p0.Y).powi(2)).sqrt();
                let d2 = ((p2.X - p1.X).powi(2) + (p2.Y - p1.Y).powi(2)).sqrt();
                let target = (d1 + d2) * reveal;

                if target <= d1 {
                    let t = if d1 > 0.0 { target / d1 } else { 1.0 };
                    let end = Vector2 {
                        X: p0.X + (p1.X - p0.X) * t,
                        Y: p0.Y + (p1.Y - p0.Y) * t,
                    };
                    rt.DrawLine(p0, end, brush, 3.0, &self.round_stroke);
                } else {
                    rt.DrawLine(p0, p1, brush, 3.0, &self.round_stroke);
                    let t = if d2 > 0.0 {
                        ((target - d1) / d2).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    let end = Vector2 {
                        X: p1.X + (p2.X - p1.X) * t,
                        Y: p1.Y + (p2.Y - p1.Y) * t,
                    };
                    rt.DrawLine(p1, end, brush, 3.0, &self.round_stroke);
                }
            }
        }
    }

    unsafe fn draw_gradient_button(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        btn: D2D_RECT_F,
        label: &str,
        fmt: &IDWriteTextFormat,
        hovered: bool,
        pressed: bool,
    ) {
        let (c0, c1) = if pressed {
            (0x7046CC, 0xB83276)
        } else if hovered {
            (0x9C72FF, 0xEE5BA0)
        } else {
            (0x8B5CF6, 0xD9468F)
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: btn,
            radiusX: 7.0,
            radiusY: 7.0,
        };
        unsafe {
            if let Some(grad) = create_linear_gradient(rt, btn, c0, c1) {
                rt.FillRoundedRectangle(&rr, &grad);
            } else {
                brush.SetColor(&rgb(c0));
                rt.FillRoundedRectangle(&rr, brush);
            }

            // Clipped translucent geometric triangle facets (osu-trainer signature look)
            if let Ok(clip_geom) = self.d2d_factory.CreateRoundedRectangleGeometry(&rr) {
                let mask_geom: windows::Win32::Graphics::Direct2D::ID2D1Geometry =
                    clip_geom.cast().unwrap();
                let layer_params = D2D1_LAYER_PARAMETERS {
                    contentBounds: btn,
                    geometricMask: std::mem::ManuallyDrop::new(Some(mask_geom)),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: identity_matrix(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS_NONE,
                };
                rt.PushLayer(&layer_params, None);
                let _ = std::mem::ManuallyDrop::into_inner(layer_params.geometricMask);
                let w = btn.right - btn.left;
                let h = btn.bottom - btn.top;
                let tris = [
                    (
                        (btn.left + w * 0.14, btn.bottom + 2.0),
                        (btn.left + w * 0.28, btn.top - 4.0),
                        (btn.left + w * 0.42, btn.bottom + 2.0),
                        0.11_f32,
                    ),
                    (
                        (btn.left + w * 0.54, btn.bottom + 4.0),
                        (btn.left + w * 0.69, btn.top - 8.0),
                        (btn.left + w * 0.84, btn.bottom + 4.0),
                        0.08_f32,
                    ),
                    (
                        (btn.left + w * 0.02, btn.top + h * 0.2),
                        (btn.left + w * 0.16, btn.bottom + 2.0),
                        (btn.left - w * 0.04, btn.bottom + 2.0),
                        0.07_f32,
                    ),
                ];
                for (p0, p1, p2, a) in tris {
                    if let Ok(tri) = create_triangle(&self.d2d_factory, p0, p1, p2) {
                        brush.SetColor(&rgba(0xFFFFFF, a));
                        rt.FillGeometry(&tri, brush, None);
                    }
                }
                rt.PopLayer();
            }

            brush.SetColor(&rgba(0xFFFFFF, if hovered { 0.30 } else { 0.18 }));
            rt.DrawRoundedRectangle(&rr, brush, 1.0, None);
            draw_text(rt, brush, fmt, label, btn, rgb(0xFFFFFF));
        }
    }

    unsafe fn draw_ghost_button(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        btn: D2D_RECT_F,
        label: &str,
        hovered: bool,
        pressed: bool,
    ) {
        let bg = if pressed {
            rgb(0x2A233A)
        } else if hovered {
            rgb(COL_GHOST_HOVER)
        } else {
            rgb(COL_GHOST_BG)
        };
        unsafe {
            draw_rounded_box(rt, brush, btn, 7.0, bg, rgb(COL_GHOST_BORDER), 1.0);
            draw_text(rt, brush, &self.fmt_btn, label, btn, rgb(0xDCD4EF));
        }
    }

    unsafe fn draw_solid_button(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        btn: D2D_RECT_F,
        label: &str,
        color_hex: u32,
        hovered: bool,
        pressed: bool,
    ) {
        let col = if pressed {
            rgb(0xC92D38)
        } else if hovered {
            rgb(0xFF5D68)
        } else {
            rgb(color_hex)
        };
        unsafe {
            draw_rounded_box(rt, brush, btn, 7.0, col, col, 1.0);
            draw_text(rt, brush, &self.fmt_btn, label, btn, rgb(0xFFFFFF));
        }
    }
}

unsafe fn create_triangle(
    factory: &ID2D1Factory,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
) -> Result<ID2D1PathGeometry> {
    unsafe {
        let geom = factory.CreatePathGeometry()?;
        let sink = geom.Open()?;
        sink.BeginFigure(Vector2 { X: p0.0, Y: p0.1 }, D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(Vector2 { X: p1.0, Y: p1.1 });
        sink.AddLine(Vector2 { X: p2.0, Y: p2.1 });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(geom)
    }
}

unsafe fn create_linear_gradient(
    rt: &ID2D1HwndRenderTarget,
    rect_f: D2D_RECT_F,
    c0: u32,
    c1: u32,
) -> Option<ID2D1LinearGradientBrush> {
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: rgb(c0),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: rgb(c1),
        },
    ];
    unsafe {
        let coll = rt
            .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            .ok()?;
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 {
                X: rect_f.left,
                Y: rect_f.top,
            },
            endPoint: Vector2 {
                X: rect_f.right,
                Y: rect_f.bottom,
            },
        };
        rt.CreateLinearGradientBrush(&props, None, &coll).ok()
    }
}

unsafe fn make_text_format(
    dwrite: &IDWriteFactory,
    family: &HSTRING,
    weight: DWRITE_FONT_WEIGHT,
    size: f32,
    halign: DWRITE_TEXT_ALIGNMENT,
    valign: DWRITE_PARAGRAPH_ALIGNMENT,
) -> Result<IDWriteTextFormat> {
    unsafe {
        let fmt = dwrite.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("en-US"),
        )?;
        let _ = fmt.SetTextAlignment(halign);
        let _ = fmt.SetParagraphAlignment(valign);
        Ok(fmt)
    }
}

unsafe fn draw_rounded_box(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect_f: D2D_RECT_F,
    radius: f32,
    fill: D2D1_COLOR_F,
    border: D2D1_COLOR_F,
    stroke_w: f32,
) {
    let rr = D2D1_ROUNDED_RECT {
        rect: rect_f,
        radiusX: radius,
        radiusY: radius,
    };
    unsafe {
        brush.SetColor(&fill);
        rt.FillRoundedRectangle(&rr, brush);
        brush.SetColor(&border);
        rt.DrawRoundedRectangle(&rr, brush, stroke_w, None);
    }
}

unsafe fn draw_text(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    fmt: &IDWriteTextFormat,
    text: &str,
    target: D2D_RECT_F,
    color: D2D1_COLOR_F,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        brush.SetColor(&color);
        rt.DrawText(
            &wide,
            fmt,
            &target,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

unsafe fn load_app_icon_bitmap(rt: &ID2D1HwndRenderTarget, ico_bytes: &[u8]) -> Option<ID2D1Bitmap> {
    unsafe {
        let stream = SHCreateMemStream(Some(ico_bytes))?;
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let decoder = wic
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame_count = decoder.GetFrameCount().ok()?;
        let mut best_frame = None;
        let mut best_w = 0u32;
        for i in 0..frame_count {
            if let Ok(frame) = decoder.GetFrame(i) {
                let (mut w, mut h) = (0u32, 0u32);
                if frame.GetSize(&mut w, &mut h).is_ok() && w >= best_w {
                    best_w = w;
                    best_frame = Some(frame);
                }
            }
        }
        let frame = best_frame?;
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        rt.CreateBitmapFromWicBitmap(&conv, None).ok()
    }
}

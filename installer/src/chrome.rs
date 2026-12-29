use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ROUNDED_RECT, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteFactory,
    IDWriteTextFormat,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_COLOR_NONE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, HTCAPTION, HTCLIENT, PostMessageW, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WM_CLOSE, WM_NCACTIVATE, WM_NCCALCSIZE,
    WM_NCPAINT,
};
use windows_core::w;
use windows_numerics::{Matrix3x2, Vector2};

pub const TITLEBAR_HEIGHT: f32 = 28.0;
pub const CLOSE_BTN_WIDTH: f32 = 34.0;
pub const TITLEBAR_BG: u32 = 0x241B2F;
pub const BORDER_COLOR: u32 = 0x4C4163;

const TITLE_COLOR_ACTIVE: u32 = 0xDFD8EF;
const TITLE_COLOR_INACTIVE: u32 = 0x8F85A6;
const CLOSE_HOVER_BG: u32 = 0xE81123;
const CLOSE_PRESS_BG: u32 = 0x8B0A14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeHit {
    None,
    Close,
}

pub struct ChromeState {
    pub hover: ChromeHit,
    pub active: ChromeHit,
    pub is_active: bool,
    pub rounded_corners: bool,
    pub title: String,
    pub close_enabled: bool,
    pub tracking_leave: bool,
}

impl ChromeState {
    pub fn new(title: impl Into<String>, rounded_corners: bool) -> Self {
        Self {
            hover: ChromeHit::None,
            active: ChromeHit::None,
            is_active: true,
            rounded_corners,
            title: title.into(),
            close_enabled: true,
            tracking_leave: false,
        }
    }

    pub fn hit_test(raw_x: f32, raw_y: f32, win_w: f32) -> ChromeHit {
        if raw_y < 0.0 || raw_y >= TITLEBAR_HEIGHT || raw_x < 0.0 || raw_x >= win_w {
            return ChromeHit::None;
        }
        if raw_x >= win_w - CLOSE_BTN_WIDTH {
            ChromeHit::Close
        } else {
            ChromeHit::None
        }
    }

    pub fn handle_mouse_move(
        &mut self,
        hwnd: HWND,
        raw_x: f32,
        raw_y: f32,
        win_w: f32,
    ) -> (bool, bool) {
        let hit = if self.close_enabled {
            Self::hit_test(raw_x, raw_y, win_w)
        } else {
            ChromeHit::None
        };
        if hit != ChromeHit::None || self.active != ChromeHit::None {
            if !self.tracking_leave {
                unsafe {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                }
                self.tracking_leave = true;
            }
            let changed = self.hover != hit;
            self.hover = hit;
            return (true, changed);
        }
        let changed = self.hover != ChromeHit::None;
        self.hover = ChromeHit::None;
        (false, changed)
    }

    pub fn handle_mouse_leave(&mut self) -> bool {
        self.tracking_leave = false;
        let changed = self.hover != ChromeHit::None;
        self.hover = ChromeHit::None;
        changed
    }

    pub fn handle_nc_mouse_move(&mut self) -> bool {
        let changed = self.hover != ChromeHit::None;
        self.hover = ChromeHit::None;
        changed
    }

    pub fn handle_lbutton_down(
        &mut self,
        hwnd: HWND,
        raw_x: f32,
        raw_y: f32,
        win_w: f32,
    ) -> bool {
        if !self.close_enabled {
            return false;
        }
        let hit = Self::hit_test(raw_x, raw_y, win_w);
        if hit == ChromeHit::None {
            return false;
        }
        self.active = hit;
        self.hover = hit;
        unsafe {
            SetCapture(hwnd);
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        true
    }

    pub fn handle_lbutton_up(
        &mut self,
        hwnd: HWND,
        raw_x: f32,
        raw_y: f32,
        win_w: f32,
    ) -> (bool, Option<ChromeHit>) {
        if self.active == ChromeHit::None {
            return (false, None);
        }
        let pressed = self.active;
        self.active = ChromeHit::None;
        unsafe {
            let _ = ReleaseCapture();
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        let hit = Self::hit_test(raw_x, raw_y, win_w);
        let fired = if self.close_enabled && hit == pressed {
            Some(pressed)
        } else {
            None
        };
        (true, fired)
    }

    pub fn handle_capture_changed(&mut self) -> bool {
        let changed = self.active != ChromeHit::None;
        self.active = ChromeHit::None;
        changed
    }
}

pub fn execute_action(hwnd: HWND, hit: ChromeHit) {
    if hit == ChromeHit::Close {
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

pub unsafe fn handle_pre_init_nc_message(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    _lparam: LPARAM,
) -> Option<LRESULT> {
    match msg {
        WM_NCCALCSIZE if wparam.0 != 0 => Some(LRESULT(0)),
        WM_NCPAINT => Some(LRESULT(0)),
        WM_NCACTIVATE => Some(unsafe { DefWindowProcW(hwnd, msg, wparam, LPARAM(-1)) }),
        _ => None,
    }
}

pub unsafe fn handle_nchittest(hwnd: HWND, lparam: LPARAM, win_w: f32) -> Option<LRESULT> {
    let sx = (lparam.0 & 0xFFFF) as i16 as i32;
    let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    let mut pt = POINT { x: sx, y: sy };
    if unsafe { !ScreenToClient(hwnd, &mut pt).as_bool() } {
        return None;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
    let dx = pt.x as f32 / scale;
    let dy = pt.y as f32 / scale;
    if dy >= 0.0 && dy < TITLEBAR_HEIGHT && dx >= 0.0 && dx < win_w {
        if dx >= win_w - CLOSE_BTN_WIDTH {
            Some(LRESULT(HTCLIENT as isize))
        } else {
            Some(LRESULT(HTCAPTION as isize))
        }
    } else {
        None
    }
}

pub unsafe fn apply_window_frame(hwnd: HWND) -> bool {
    let dark: i32 = 1;
    let cap: u32 = 0x002F1B24; // COLORREF BGR for #241B2F
    let round: i32 = DWMWCP_ROUND.0;
    let border_none: u32 = DWMWA_COLOR_NONE;

    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as _,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &cap as *const _ as _,
            std::mem::size_of::<u32>() as u32,
        );
        let rounded_corners = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &round as *const _ as _,
            std::mem::size_of::<i32>() as u32,
        )
        .is_ok();
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_none as *const _ as _,
            std::mem::size_of::<u32>() as u32,
        );

        let margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 0,
            cyBottomHeight: 1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );

        rounded_corners
    }
}

pub fn client_transform() -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: 0.0,
        M32: TITLEBAR_HEIGHT,
    }
}

pub fn create_title_format(dwrite: &IDWriteFactory) -> windows_core::Result<IDWriteTextFormat> {
    unsafe {
        let fmt = dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            11.0,
            w!("en-US"),
        )?;
        let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
        let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        Ok(fmt)
    }
}

pub unsafe fn draw_chrome(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    title_fmt: &IDWriteTextFormat,
    win_w: f32,
    win_h: f32,
    state: &ChromeState,
) {
    unsafe {
        brush.SetColor(&rgb(TITLEBAR_BG));
        rt.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: win_w,
                bottom: TITLEBAR_HEIGHT,
            },
            brush,
        );

        let title_col = if state.is_active {
            TITLE_COLOR_ACTIVE
        } else {
            TITLE_COLOR_INACTIVE
        };
        let title_rect = D2D_RECT_F {
            left: 11.0,
            top: 0.0,
            right: (win_w - CLOSE_BTN_WIDTH - 6.0).max(11.0),
            bottom: TITLEBAR_HEIGHT,
        };
        let wide: Vec<u16> = state.title.encode_utf16().collect();
        brush.SetColor(&rgb(title_col));
        rt.DrawText(
            &wide,
            title_fmt,
            &title_rect,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );

        let close_left = win_w - CLOSE_BTN_WIDTH;
        let close_right = win_w;
        let close_hovered = state.close_enabled && state.hover == ChromeHit::Close;
        let close_pressed = state.close_enabled && state.active == ChromeHit::Close && close_hovered;
        if close_pressed || close_hovered {
            brush.SetColor(&rgb(if close_pressed {
                CLOSE_PRESS_BG
            } else {
                CLOSE_HOVER_BG
            }));
            if state.rounded_corners {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: close_left,
                            top: 1.0,
                            right: close_right - 1.0,
                            bottom: TITLEBAR_HEIGHT,
                        },
                        radiusX: 7.0,
                        radiusY: 7.0,
                    },
                    brush,
                );
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: close_left,
                        top: 1.0,
                        right: close_left + 10.0,
                        bottom: TITLEBAR_HEIGHT,
                    },
                    brush,
                );
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: close_left,
                        top: 10.0,
                        right: close_right - 1.0,
                        bottom: TITLEBAR_HEIGHT,
                    },
                    brush,
                );
            } else {
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: close_left,
                        top: 1.0,
                        right: close_right - 1.0,
                        bottom: TITLEBAR_HEIGHT,
                    },
                    brush,
                );
            }
        }

        let close_fg = if !state.close_enabled {
            0x6D6382
        } else if close_hovered || close_pressed {
            0xFFFFFF
        } else if state.is_active {
            0xD6CEE8
        } else {
            0x8F85A6
        };
        let cx = (close_left + close_right) * 0.5;
        let cy = TITLEBAR_HEIGHT * 0.5;
        brush.SetColor(&rgb(close_fg));
        rt.DrawLine(
            Vector2 {
                X: cx - 4.0,
                Y: cy - 4.0,
            },
            Vector2 {
                X: cx + 4.0,
                Y: cy + 4.0,
            },
            brush,
            1.25,
            None,
        );
        rt.DrawLine(
            Vector2 {
                X: cx + 4.0,
                Y: cy - 4.0,
            },
            Vector2 {
                X: cx - 4.0,
                Y: cy + 4.0,
            },
            brush,
            1.25,
            None,
        );

        // Outer 1px border
        brush.SetColor(&rgb(BORDER_COLOR));
        let border_rect = D2D_RECT_F {
            left: 0.5,
            top: 0.5,
            right: win_w - 0.5,
            bottom: win_h - 0.5,
        };
        if state.rounded_corners {
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: border_rect,
                    radiusX: 7.5,
                    radiusY: 7.5,
                },
                brush,
                1.0,
                None,
            );
        } else {
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            rt.DrawRectangle(&border_rect, brush, 1.0, None);
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }
}

const fn rgb(hex: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

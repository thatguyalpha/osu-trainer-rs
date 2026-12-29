#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod chrome;
mod payload;
mod render;

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, GetMonitorInfoW, HBRUSH, InvalidateRect,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, PAINTSTRUCT, UpdateWindow,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateIconFromResourceEx, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, HICON,
    ICON_BIG, ICON_SMALL, IDC_ARROW, IDC_HAND, LR_DEFAULTCOLOR, LoadCursorW, MSG, PM_REMOVE,
    PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW, SW_SHOW, SendMessageW,
    SetCursor, SetWindowLongPtrW, ShowWindow, TranslateMessage, WM_ACTIVATE, WM_APP,
    WM_CAPTURECHANGED, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCACTIVATE, WM_NCHITTEST, WM_NCMOUSEMOVE, WM_PAINT, WM_QUIT, WM_SETCURSOR,
    WM_SETICON, WM_SIZE, WNDCLASSEXW, WS_CAPTION, WS_EX_APPWINDOW, WS_MINIMIZEBOX, WS_OVERLAPPED,
    WS_SYSMENU,
};
use windows_core::w;

use render::{
    BROWSE_ROW_RECT, CLOSE_OPTIONS_RECT, DESKTOP_TOGGLE_RECT, DONE_CLOSE_RECT, DONE_LAUNCH_RECT,
    HitTarget, INSTALL_BTN_RECT, OPEN_OPTIONS_RECT, Renderer, SINGLE_CLOSE_RECT,
    START_MENU_TOGGLE_RECT, Screen, UNINST_CANCEL_RECT, UNINST_CONFIRM_RECT, UNINST_TOGGLE_RECT,
    UiState, WIN_WIDTH, ease_in_out_cubic, ease_out_back, ease_out_cubic, pt_in_rect,
};

const ICON_ICO: &[u8] = include_bytes!("../../assets/oof.ico");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const WM_APP_EVENT: u32 = WM_APP + 1;

#[derive(Debug, PartialEq, Eq)]
enum LaunchMode {
    InstallGui,
    InstallSilent { relaunch: bool },
    UninstallGui,
    Pack {
        src_exe: PathBuf,
        out_setup_exe: PathBuf,
    },
}

enum WorkerEvent {
    Progress { ratio: f32, status: &'static str },
    FolderPicked(Option<PathBuf>),
    InstallDone,
    InstallError(String),
    UninstallDone,
    UninstallError(String),
}

struct AppController {
    hwnd: HWND,
    bg_brush: HBRUSH,
    icon_small: Option<HICON>,
    icon_big: Option<HICON>,
    renderer: Renderer,
    state: UiState,
    inst_dir: PathBuf,
    setup_exe: PathBuf,
    self_delete_on_exit: bool,
    folder_picker_open: bool,
    event_rx: Receiver<WorkerEvent>,
    event_tx: mpsc::Sender<WorkerEvent>,
    tracking_mouse: bool,
    chrome: chrome::ChromeState,
    last_tick: Instant,
}

fn parse_launch_mode(args: &[String], exe_name: &str) -> LaunchMode {
    let mut silent = false;
    let mut relaunch = true;
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--pack" {
            if let (Some(src), Some(out)) = (args.get(i + 1), args.get(i + 2)) {
                return LaunchMode::Pack {
                    src_exe: PathBuf::from(src),
                    out_setup_exe: PathBuf::from(out),
                };
            }
        } else if a.eq_ignore_ascii_case("/S") || a.eq_ignore_ascii_case("--silent") {
            silent = true;
        } else if a.eq_ignore_ascii_case("/NORELAUNCH") || a.eq_ignore_ascii_case("--no-relaunch") {
            relaunch = false;
        } else if a.eq_ignore_ascii_case("--uninstall") || a.eq_ignore_ascii_case("/uninstall") {
            return LaunchMode::UninstallGui;
        }
        i += 1;
    }

    if silent {
        return LaunchMode::InstallSilent { relaunch };
    }
    if exe_name.eq_ignore_ascii_case("uninstall.exe") {
        return LaunchMode::UninstallGui;
    }
    LaunchMode::InstallGui
}

fn perform_install<F>(
    setup_exe: &PathBuf,
    inst_dir: &PathBuf,
    create_start_menu: bool,
    create_desktop: bool,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(f32, &'static str),
{
    let exe_dest = inst_dir.join("osu-trainer.exe");
    let uninst_dest = inst_dir.join("uninstall.exe");

    on_progress(0.03, "Preparing…");
    std::fs::create_dir_all(inst_dir)
        .map_err(|e| format!("Failed creating install folder: {e}"))?;
    actions::wait_and_delete_old_exe(&exe_dest);

    payload::extract_payload(setup_exe, &exe_dest, |written, raw_len| {
        let frac = if raw_len > 0 {
            written as f32 / raw_len as f32
        } else {
            1.0
        };
        on_progress(0.04 + frac * 0.78, "Extracting exe…");
    })?;

    on_progress(0.86, "Writing uninstaller…");
    payload::write_stub_to(setup_exe, &uninst_dest)?;

    if create_start_menu {
        on_progress(0.92, "Creating shortcuts…");
        if let Some(lnk) = actions::start_menu_shortcut_path() {
            actions::create_shortcut(&lnk, &exe_dest, inst_dir)?;
        }
    }
    if create_desktop {
        if let Some(lnk) = actions::desktop_shortcut_path() {
            actions::create_shortcut(&lnk, &exe_dest, inst_dir)?;
        }
    }

    on_progress(0.96, "Registering app…");
    actions::register_hkcu(inst_dir, VERSION)?;

    on_progress(1.0, "Done");
    Ok(())
}

impl AppController {
    fn request_repaint(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn hit_test(&self, x: f32, y: f32) -> HitTarget {
        match self.state.screen {
            Screen::Setup => {
                if pt_in_rect(&OPEN_OPTIONS_RECT, x, y) {
                    HitTarget::OpenOptions
                } else if pt_in_rect(&INSTALL_BTN_RECT, x, y) {
                    HitTarget::BtnInstall
                } else {
                    HitTarget::None
                }
            }
            Screen::Options => {
                if pt_in_rect(&CLOSE_OPTIONS_RECT, x, y) {
                    HitTarget::CloseOptions
                } else if pt_in_rect(&BROWSE_ROW_RECT, x, y) {
                    HitTarget::BrowseFolder
                } else if pt_in_rect(&START_MENU_TOGGLE_RECT, x, y) {
                    HitTarget::ToggleStartMenu
                } else if pt_in_rect(&DESKTOP_TOGGLE_RECT, x, y) {
                    HitTarget::ToggleDesktop
                } else {
                    HitTarget::None
                }
            }
            Screen::Installed => {
                if pt_in_rect(&DONE_CLOSE_RECT, x, y) {
                    HitTarget::BtnDoneClose
                } else if pt_in_rect(&DONE_LAUNCH_RECT, x, y) {
                    HitTarget::BtnDoneLaunch
                } else {
                    HitTarget::None
                }
            }
            Screen::UninstallConfirm => {
                if pt_in_rect(&UNINST_TOGGLE_RECT, x, y) {
                    HitTarget::ToggleDeleteConfig
                } else if pt_in_rect(&UNINST_CANCEL_RECT, x, y) {
                    HitTarget::BtnUninstallCancel
                } else if pt_in_rect(&UNINST_CONFIRM_RECT, x, y) {
                    HitTarget::BtnUninstallConfirm
                } else {
                    HitTarget::None
                }
            }
            Screen::Uninstalled | Screen::Error => {
                if pt_in_rect(&SINGLE_CLOSE_RECT, x, y) {
                    HitTarget::BtnCloseOnly
                } else {
                    HitTarget::None
                }
            }
            Screen::Installing | Screen::Uninstalling => HitTarget::None,
        }
    }

    fn needs_anim(&self) -> bool {
        matches!(self.state.screen, Screen::Installing | Screen::Uninstalling)
            || (self.state.target_ratio - self.state.anim_ratio).abs() > 0.002
            || (matches!(self.state.screen, Screen::Installed | Screen::Uninstalled)
                && self.state.done_elapsed < 0.52)
    }

    fn paint_now(&mut self) {
        self.renderer.paint(&self.state, &self.chrome);
    }

    fn tick_animations(&mut self) {
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_tick = now;

        let lerp = 1.0 - (-dt * 18.0).exp();
        self.state.anim_ratio += (self.state.target_ratio - self.state.anim_ratio) * lerp;
        if (self.state.target_ratio - self.state.anim_ratio).abs() < 0.002 {
            self.state.anim_ratio = self.state.target_ratio;
        }

        if matches!(self.state.screen, Screen::Installed | Screen::Uninstalled) {
            self.state.done_elapsed += dt;
            let e = self.state.done_elapsed;
            self.state.badge_alpha = ease_out_cubic((e / 0.22).clamp(0.0, 1.0));
            self.state.badge_scale = 0.78 + 0.22 * ease_out_back((e / 0.34).clamp(0.0, 1.0));
            self.state.check_reveal = ease_in_out_cubic(((e - 0.06) / 0.38).clamp(0.0, 1.0));
        }

        self.paint_now();
    }

    fn drain_events(&mut self) {
        let mut changed = false;
        while let Ok(evt) = self.event_rx.try_recv() {
            changed = true;
            match evt {
                WorkerEvent::Progress { ratio, status } => {
                    self.state.target_ratio = ratio.clamp(0.0, 1.0);
                    self.state.status_text = status.to_string();
                }
                WorkerEvent::FolderPicked(picked_opt) => {
                    self.folder_picker_open = false;
                    if let Some(picked) = picked_opt {
                        let normalized = actions::normalize_picked_install_dir(&picked);
                        self.state.display_path = actions::display_path(&normalized);
                        self.inst_dir = normalized;
                    }
                }
                WorkerEvent::InstallDone => {
                    self.state.target_ratio = 1.0;
                    self.state.anim_ratio = 1.0;
                    self.state.screen = Screen::Installed;
                    self.chrome.close_enabled = true;
                    self.state.hover = HitTarget::None;
                    self.state.active = HitTarget::None;
                    self.state.done_elapsed = 0.0;
                    self.state.badge_alpha = 0.0;
                    self.state.badge_scale = 0.78;
                    self.state.check_reveal = 0.0;
                    self.last_tick = Instant::now();
                }
                WorkerEvent::InstallError(msg) => {
                    self.state.screen = Screen::Error;
                    self.chrome.close_enabled = true;
                    self.state.error_title = "Install failed".to_string();
                    self.state.error_message = msg;
                    self.state.hover = HitTarget::None;
                    self.state.active = HitTarget::None;
                }
                WorkerEvent::UninstallDone => {
                    self.self_delete_on_exit = true;
                    self.state.screen = Screen::Uninstalled;
                    self.chrome.close_enabled = true;
                    self.state.hover = HitTarget::None;
                    self.state.active = HitTarget::None;
                    self.state.done_elapsed = 0.0;
                    self.state.badge_alpha = 0.0;
                    self.state.badge_scale = 0.78;
                    self.state.check_reveal = 0.0;
                    self.last_tick = Instant::now();
                }
                WorkerEvent::UninstallError(msg) => {
                    self.state.screen = Screen::Error;
                    self.chrome.close_enabled = true;
                    self.state.error_title = "Uninstall failed".to_string();
                    self.state.error_message = msg;
                    self.state.hover = HitTarget::None;
                    self.state.active = HitTarget::None;
                }
            }
        }
        if changed {
            self.request_repaint();
        }
    }

    fn start_install(&mut self) {
        self.state.screen = Screen::Installing;
        self.chrome.close_enabled = false;
        self.state.status_text = "Preparing…".to_string();
        self.state.hover = HitTarget::None;
        self.state.active = HitTarget::None;
        self.state.target_ratio = 0.0;
        self.state.anim_ratio = 0.0;
        self.last_tick = Instant::now();
        self.request_repaint();

        let tx = self.event_tx.clone();
        let hwnd_raw = self.hwnd.0 as isize;
        let setup_exe = self.setup_exe.clone();
        let inst_dir = self.inst_dir.clone();
        let start_menu = self.state.create_start_menu;
        let desktop = self.state.create_desktop;

        std::thread::spawn(move || {
            let res = perform_install(&setup_exe, &inst_dir, start_menu, desktop, |ratio, status| {
                let _ = tx.send(WorkerEvent::Progress { ratio, status });
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut _)),
                        WM_APP_EVENT,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            });
            match res {
                Ok(()) => {
                    let _ = tx.send(WorkerEvent::InstallDone);
                }
                Err(msg) => {
                    let _ = tx.send(WorkerEvent::InstallError(msg));
                }
            }
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut _)),
                    WM_APP_EVENT,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
    }

    fn start_uninstall(&mut self) {
        self.state.screen = Screen::Uninstalling;
        self.chrome.close_enabled = false;
        self.state.hover = HitTarget::None;
        self.state.active = HitTarget::None;
        self.state.target_ratio = 0.0;
        self.state.anim_ratio = 0.0;
        self.last_tick = Instant::now();
        self.request_repaint();

        let tx = self.event_tx.clone();
        let hwnd_raw = self.hwnd.0 as isize;
        let inst_dir = self.inst_dir.clone();
        let delete_config = self.state.delete_config;

        std::thread::spawn(move || {
            let res = actions::uninstall_hkcu_and_files(&inst_dir, delete_config, |ratio| {
                let _ = tx.send(WorkerEvent::Progress {
                    ratio,
                    status: "Removing files…",
                });
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut _)),
                        WM_APP_EVENT,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            });
            match res {
                Ok(()) => {
                    let _ = tx.send(WorkerEvent::UninstallDone);
                }
                Err(msg) => {
                    let _ = tx.send(WorkerEvent::UninstallError(msg));
                }
            }
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut _)),
                    WM_APP_EVENT,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
    }

    fn handle_click(&mut self, target: HitTarget) -> bool {
        match target {
            HitTarget::OpenOptions => {
                self.state.screen = Screen::Options;
                self.state.hover = HitTarget::None;
                self.request_repaint();
                false
            }
            HitTarget::CloseOptions => {
                self.state.screen = Screen::Setup;
                self.state.hover = HitTarget::None;
                self.request_repaint();
                false
            }
            HitTarget::BrowseFolder => {
                if !self.folder_picker_open {
                    self.folder_picker_open = true;
                    let start_dir = self.inst_dir.clone();
                    let tx = self.event_tx.clone();
                    let hwnd_raw = self.hwnd.0 as isize;
                    std::thread::spawn(move || {
                        let picked = rfd::FileDialog::new()
                            .set_directory(&start_dir)
                            .set_title("Choose install folder")
                            .pick_folder();
                        let _ = tx.send(WorkerEvent::FolderPicked(picked));
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(hwnd_raw as *mut _)),
                                WM_APP_EVENT,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    });
                }
                false
            }
            HitTarget::ToggleStartMenu => {
                self.state.create_start_menu = !self.state.create_start_menu;
                self.request_repaint();
                false
            }
            HitTarget::ToggleDesktop => {
                self.state.create_desktop = !self.state.create_desktop;
                self.request_repaint();
                false
            }
            HitTarget::BtnInstall => {
                self.start_install();
                false
            }
            HitTarget::BtnDoneLaunch => {
                let exe = self.inst_dir.join("osu-trainer.exe");
                if let Err(err) = actions::launch_app(&exe) {
                    self.state.screen = Screen::Error;
                    self.state.error_title = "Launch failed".to_string();
                    self.state.error_message = err;
                    self.request_repaint();
                    return false;
                }
                true
            }
            HitTarget::ToggleDeleteConfig => {
                self.state.delete_config = !self.state.delete_config;
                self.request_repaint();
                false
            }
            HitTarget::BtnUninstallConfirm => {
                self.start_uninstall();
                false
            }
            HitTarget::BtnDoneClose
            | HitTarget::BtnUninstallCancel
            | HitTarget::BtnCloseOnly => true,
            HitTarget::None => false,
        }
    }
}

fn load_ico_pair(bytes: &[u8]) -> (Option<HICON>, Option<HICON>) {
    if bytes.len() < 6 {
        return (None, None);
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let mut best_16: Option<(usize, usize, u16)> = None;
    let mut best_32: Option<(usize, usize, u16)> = None;
    for i in 0..count {
        let off = 6 + i * 16;
        if off + 16 > bytes.len() {
            break;
        }
        let w = if bytes[off] == 0 {
            256
        } else {
            bytes[off] as i32
        };
        let bpp = u16::from_le_bytes([bytes[off + 6], bytes[off + 7]]);
        let size =
            u32::from_le_bytes([bytes[off + 8], bytes[off + 9], bytes[off + 10], bytes[off + 11]])
                as usize;
        let data_off = u32::from_le_bytes([
            bytes[off + 12],
            bytes[off + 13],
            bytes[off + 14],
            bytes[off + 15],
        ]) as usize;
        if data_off + size > bytes.len() {
            continue;
        }
        if w == 16 && best_16.is_none_or(|(_, _, b)| bpp >= b) {
            best_16 = Some((data_off, size, bpp));
        }
        if w == 32 && best_32.is_none_or(|(_, _, b)| bpp >= b) {
            best_32 = Some((data_off, size, bpp));
        }
    }
    let create = |entry: Option<(usize, usize, u16)>, sz: i32| -> Option<HICON> {
        let (off, len, _) = entry?;
        unsafe {
            CreateIconFromResourceEx(
                &bytes[off..off + len],
                true,
                0x0003_0000,
                sz,
                sz,
                LR_DEFAULTCOLOR,
            )
            .ok()
        }
    };
    (create(best_16, 16), create(best_32, 32))
}

fn px_to_dip(hwnd: HWND, px: i32) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
    px as f32 / scale
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if let Some(res) = chrome::handle_pre_init_nc_message(hwnd, umsg, wparam, lparam) {
            if umsg == WM_NCACTIVATE {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut RefCell<AppController>;
                if !ptr.is_null() {
                    if let Ok(mut ctrl) = (*ptr).try_borrow_mut() {
                        ctrl.chrome.is_active = wparam.0 != 0;
                        ctrl.request_repaint();
                    }
                }
            }
            return res;
        }

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut RefCell<AppController>;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, umsg, wparam, lparam);
        }
        let cell = &*ptr;

        match umsg {
            WM_NCHITTEST => {
                if let Some(res) = chrome::handle_nchittest(hwnd, lparam, WIN_WIDTH) {
                    return res;
                }
                DefWindowProcW(hwnd, umsg, wparam, lparam)
            }
            WM_ACTIVATE => {
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    ctrl.chrome.is_active = (wparam.0 & 0xFFFF) != 0;
                    ctrl.request_repaint();
                }
                LRESULT(0)
            }
            WM_NCMOUSEMOVE => {
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    if ctrl.chrome.handle_nc_mouse_move() {
                        ctrl.request_repaint();
                    }
                }
                DefWindowProcW(hwnd, umsg, wparam, lparam)
            }
            WM_CAPTURECHANGED => {
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    if ctrl.chrome.handle_capture_changed() {
                        ctrl.request_repaint();
                    }
                }
                DefWindowProcW(hwnd, umsg, wparam, lparam)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let _ = BeginPaint(hwnd, &mut ps);
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    ctrl.paint_now();
                }
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_SIZE => {
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    ctrl.renderer.resize();
                    ctrl.request_repaint();
                }
                LRESULT(0)
            }
            WM_SETCURSOR => {
                if (lparam.0 & 0xFFFF) as u32 == 1 {
                    let show_hand = cell.try_borrow().is_ok_and(|c| {
                        c.chrome.hover == chrome::ChromeHit::None && c.state.hover != HitTarget::None
                    });
                    let cursor_id = if show_hand { IDC_HAND } else { IDC_ARROW };
                    if let Ok(cursor) = LoadCursorW(None, cursor_id) {
                        SetCursor(Some(cursor));
                    }
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, umsg, wparam, lparam)
            }
            WM_MOUSEMOVE => {
                let raw_x = px_to_dip(hwnd, (lparam.0 & 0xFFFF) as i16 as i32);
                let raw_y = px_to_dip(hwnd, ((lparam.0 >> 16) & 0xFFFF) as i16 as i32);
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    if !ctrl.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                        ctrl.tracking_mouse = true;
                    }
                    let (consumed, chrome_changed) =
                        ctrl.chrome.handle_mouse_move(hwnd, raw_x, raw_y, WIN_WIDTH);
                    if consumed || raw_y < chrome::TITLEBAR_HEIGHT {
                        let inner_changed = ctrl.state.hover != HitTarget::None;
                        ctrl.state.hover = HitTarget::None;
                        if chrome_changed || inner_changed {
                            ctrl.request_repaint();
                        }
                    } else {
                        let hit = ctrl.hit_test(raw_x, raw_y - chrome::TITLEBAR_HEIGHT);
                        if chrome_changed || hit != ctrl.state.hover {
                            ctrl.state.hover = hit;
                            ctrl.request_repaint();
                        }
                    }
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    ctrl.tracking_mouse = false;
                    let mut repaint = ctrl.chrome.handle_mouse_leave();
                    if ctrl.state.hover != HitTarget::None {
                        ctrl.state.hover = HitTarget::None;
                        repaint = true;
                    }
                    if repaint {
                        ctrl.request_repaint();
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let raw_x = px_to_dip(hwnd, (lparam.0 & 0xFFFF) as i16 as i32);
                let raw_y = px_to_dip(hwnd, ((lparam.0 >> 16) & 0xFFFF) as i16 as i32);
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    if ctrl
                        .chrome
                        .handle_lbutton_down(hwnd, raw_x, raw_y, WIN_WIDTH)
                        || raw_y < chrome::TITLEBAR_HEIGHT
                    {
                        return LRESULT(0);
                    }
                    let hit = ctrl.hit_test(raw_x, raw_y - chrome::TITLEBAR_HEIGHT);
                    if hit != HitTarget::None {
                        ctrl.state.active = hit;
                        SetCapture(hwnd);
                        ctrl.request_repaint();
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let raw_x = px_to_dip(hwnd, (lparam.0 & 0xFFFF) as i16 as i32);
                let raw_y = px_to_dip(hwnd, ((lparam.0 >> 16) & 0xFFFF) as i16 as i32);
                let chrome_action = if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    let (consumed, action) =
                        ctrl.chrome.handle_lbutton_up(hwnd, raw_x, raw_y, WIN_WIDTH);
                    if consumed { Some(action) } else { None }
                } else {
                    None
                };
                if let Some(action) = chrome_action {
                    if let Some(hit) = action {
                        chrome::execute_action(hwnd, hit);
                    }
                    return LRESULT(0);
                }
                let clicked = if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    let active = ctrl.state.active;
                    ctrl.state.active = HitTarget::None;
                    let _ = ReleaseCapture();
                    let hit = if raw_y >= chrome::TITLEBAR_HEIGHT {
                        ctrl.hit_test(raw_x, raw_y - chrome::TITLEBAR_HEIGHT)
                    } else {
                        HitTarget::None
                    };
                    ctrl.request_repaint();
                    if active != HitTarget::None && active == hit {
                        Some(active)
                    } else {
                        None
                    }
                } else {
                    None
                };
                let should_destroy = if let Some(target) = clicked {
                    if let Ok(mut ctrl) = cell.try_borrow_mut() {
                        ctrl.handle_click(target)
                    } else {
                        false
                    }
                } else {
                    false
                };
                if should_destroy {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_APP_EVENT => {
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    ctrl.drain_events();
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let busy = cell.try_borrow().is_ok_and(|c| {
                    matches!(c.state.screen, Screen::Installing | Screen::Uninstalling)
                });
                if busy {
                    return LRESULT(0);
                }
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, umsg, wparam, lparam),
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let current_exe =
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("osu-trainer-setup.exe"));
    let exe_name = current_exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");

    match parse_launch_mode(&args, exe_name) {
        LaunchMode::Pack {
            src_exe,
            out_setup_exe,
        } => {
            match payload::pack_installer(&current_exe, &src_exe, &out_setup_exe) {
                Ok((stub_len, comp_len, raw_len)) => {
                    println!(
                        "Packed {} (stub={} B, compressed={} B, raw={} B, total={} B)",
                        out_setup_exe.display(),
                        stub_len,
                        comp_len,
                        raw_len,
                        stub_len + comp_len + payload::TRAILER_LEN
                    );
                }
                Err(err) => {
                    eprintln!("Pack failed: {err}");
                    std::process::exit(1);
                }
            }
        }
        LaunchMode::InstallSilent { relaunch } => {
            let inst_dir = actions::default_install_dir();
            if let Err(err) = perform_install(&current_exe, &inst_dir, true, false, |_, _| {}) {
                eprintln!("Silent install failed: {err}");
                std::process::exit(1);
            }
            if relaunch {
                let exe = inst_dir.join("osu-trainer.exe");
                let _ = actions::launch_app(&exe);
            }
        }
        LaunchMode::InstallGui => run_gui(current_exe, false),
        LaunchMode::UninstallGui => run_gui(current_exe, true),
    }
}

fn run_gui(current_exe: PathBuf, uninstall: bool) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let co_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let inst_dir = if uninstall {
            current_exe
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(actions::default_install_dir)
        } else {
            actions::default_install_dir()
        };

        let hinstance = GetModuleHandleW(None).unwrap();
        let class_name = w!("OsuTrainerSetupWindowClass");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let sys_dpi = GetDpiForSystem();
        let scale = if sys_dpi > 0 { sys_dpi as f32 / 96.0 } else { 1.0 };
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let ex_style = WS_EX_APPWINDOW;
        let win_w = (WIN_WIDTH * scale).round() as i32;
        let win_h = ((render::BODY_HEIGHT + chrome::TITLEBAR_HEIGHT) * scale).round() as i32;

        let mut x = CW_USEDEFAULT;
        let mut y = CW_USEDEFAULT;
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut mi).as_bool() {
            x = mi.rcWork.left + ((mi.rcWork.right - mi.rcWork.left) - win_w) / 2;
            y = mi.rcWork.top + ((mi.rcWork.bottom - mi.rcWork.top) - win_h) / 2;
        }

        let title = if uninstall {
            w!("osu trainer uninstall")
        } else {
            w!("osu trainer setup")
        };

        let bg_brush = CreateSolidBrush(COLORREF(0x00352326));
        let hwnd = CreateWindowExW(
            ex_style,
            class_name,
            title,
            style,
            x,
            y,
            win_w,
            win_h,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .expect("Failed to create installer window");

        let rounded_corners = chrome::apply_window_frame(hwnd);

        let (icon_small, icon_big) = load_ico_pair(ICON_ICO);
        if let Some(ic) = icon_small {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(ic.0 as isize)),
            );
        }
        if let Some(ic) = icon_big {
            SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(ic.0 as isize)),
            );
        }

        let renderer = Renderer::new(hwnd).expect("Failed to initialize Direct2D");
        let (event_tx, event_rx) = mpsc::channel();
        let initial_screen = if uninstall {
            Screen::UninstallConfirm
        } else {
            Screen::Setup
        };
        let state = UiState {
            screen: initial_screen,
            version: VERSION.to_string(),
            display_path: actions::display_path(&inst_dir),
            create_start_menu: true,
            create_desktop: false,
            delete_config: false,
            status_text: "Preparing…".to_string(),
            error_title: String::new(),
            error_message: String::new(),
            hover: HitTarget::None,
            active: HitTarget::None,
            target_ratio: 0.0,
            anim_ratio: 0.0,
            done_elapsed: 0.0,
            badge_alpha: 0.0,
            badge_scale: 1.0,
            check_reveal: 0.0,
        };

        let controller = Box::new(RefCell::new(AppController {
            hwnd,
            bg_brush,
            icon_small,
            icon_big,
            renderer,
            state,
            inst_dir,
            setup_exe: current_exe,
            self_delete_on_exit: false,
            folder_picker_open: false,
            event_rx,
            event_tx,
            tracking_mouse: false,
            chrome: chrome::ChromeState::new(
                if uninstall {
                    "osu trainer uninstall"
                } else {
                    "osu trainer setup"
                },
                rounded_corners,
            ),
            last_tick: Instant::now(),
        }));
        let ctrl_ptr = Box::into_raw(controller);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctrl_ptr as isize);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);

        let mut msg = MSG::default();
        'main_loop: loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'main_loop;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut RefCell<AppController>;
            if ptr.is_null() {
                break;
            }
            let animating = if let Ok(mut ctrl) = (*ptr).try_borrow_mut() {
                ctrl.drain_events();
                if ctrl.needs_anim() {
                    ctrl.tick_animations();
                    true
                } else {
                    false
                }
            } else {
                false
            };

            if animating {
                let t0 = Instant::now();
                let ok = DwmFlush().is_ok();
                if !ok || t0.elapsed() < Duration::from_micros(1500) {
                    std::thread::sleep(Duration::from_millis(4));
                }
            } else if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                break;
            } else {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        let ctrl = Box::from_raw(ctrl_ptr).into_inner();
        if let Some(ic) = ctrl.icon_small {
            let _ = DestroyIcon(ic);
        }
        if let Some(ic) = ctrl.icon_big {
            let _ = DestroyIcon(ic);
        }
        let _ = DeleteObject(ctrl.bg_brush.into());
        if ctrl.self_delete_on_exit {
            actions::schedule_self_delete(&ctrl.setup_exe, &ctrl.inst_dir);
        }

        if co_hr.is_ok() {
            CoUninitialize();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_launch_modes() {
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_launch_mode(&s(&["setup.exe"]), "osu-trainer-rs_1.8.2_x64-setup.exe"),
            LaunchMode::InstallGui
        );
        assert_eq!(
            parse_launch_mode(&s(&["setup.exe", "/S"]), "osu-trainer-rs_1.8.2_x64-setup.exe"),
            LaunchMode::InstallSilent { relaunch: true }
        );
        assert_eq!(
            parse_launch_mode(
                &s(&["setup.exe", "/S", "/NORELAUNCH"]),
                "osu-trainer-rs_1.8.2_x64-setup.exe"
            ),
            LaunchMode::InstallSilent { relaunch: false }
        );
        assert_eq!(
            parse_launch_mode(&s(&["uninstall.exe"]), "uninstall.exe"),
            LaunchMode::UninstallGui
        );
        assert_eq!(
            parse_launch_mode(&s(&["setup.exe", "--uninstall"]), "setup.exe"),
            LaunchMode::UninstallGui
        );
        assert_eq!(
            parse_launch_mode(&s(&["stub.exe", "--pack", "a.exe", "out.exe"]), "stub.exe"),
            LaunchMode::Pack {
                src_exe: PathBuf::from("a.exe"),
                out_setup_exe: PathBuf::from("out.exe"),
            }
        );
    }
}

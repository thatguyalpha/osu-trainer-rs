#[cfg(windows)]
const HOTKEY_WAV: &[u8] = include_bytes!("../assets/hotkey.wav");

#[cfg(windows)]
mod platform {
    use super::HOTKEY_WAV;
    use crate::types::{HotkeyEvent, HotkeyVk};
    use crossbeam_channel::{Receiver, Sender};
    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::thread::{self, JoinHandle};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE,
        PeekMessageW, PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
        WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
    };

    const WM_SET_HOOK_ACTIVE: u32 = WM_APP + 1;

    struct HookContext {
        tx: Sender<HotkeyEvent>,
        keys: Arc<[AtomicU32; 5]>,
        hook: HHOOK,
    }

    thread_local! {
        static HOOK_CTX: RefCell<Option<HookContext>> = const { RefCell::new(None) };
    }

    pub fn play_hotkey_sound() {
        unsafe {
            PlaySoundW(
                HOTKEY_WAV.as_ptr() as *const u16,
                std::ptr::null_mut(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }

    /// Global low-level keyboard hook running on a dedicated Win32 message-loop thread.
    pub struct GlobalHotkeys {
        thread_id: u32,
        keys: Arc<[AtomicU32; 5]>,
        active: AtomicBool,
        handle: Option<JoinHandle<()>>,
    }

    impl GlobalHotkeys {
        pub fn start() -> (Self, Receiver<HotkeyEvent>) {
            let (tx, rx) = crossbeam_channel::bounded(16);
            let (ready_tx, ready_rx) = crossbeam_channel::bounded(1);
            let keys = Arc::new([
                AtomicU32::new(b'X' as u32),
                AtomicU32::new(b'A' as u32),
                AtomicU32::new(b'S' as u32),
                AtomicU32::new(b'D' as u32),
                AtomicU32::new(b'F' as u32),
            ]);

            let keys_thread = Arc::clone(&keys);
            let handle = thread::Builder::new()
                .name("osu-trainer-hotkeys".to_string())
                .spawn(move || hook_thread_main(tx, keys_thread, ready_tx))
                .expect("failed to spawn osu-trainer-hotkeys thread");

            let thread_id = ready_rx
                .recv()
                .expect("hotkey hook thread failed to initialize");

            (
                Self {
                    thread_id,
                    keys,
                    active: AtomicBool::new(false),
                    handle: Some(handle),
                },
                rx,
            )
        }

        pub fn set_hotkeys(&self, keys: [HotkeyVk; 5]) {
            for (slot, vk) in self.keys.iter().zip(keys.iter()) {
                slot.store(vk.0, Ordering::Release);
            }
        }

        pub fn set_active(&self, active: bool) {
            let was_active = self.active.swap(active, Ordering::AcqRel);
            if was_active != active {
                unsafe {
                    PostThreadMessageW(self.thread_id, WM_SET_HOOK_ACTIVE, active as WPARAM, 0);
                }
            }
        }
    }

    impl Drop for GlobalHotkeys {
        fn drop(&mut self) {
            unsafe {
                PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
            }
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn hook_thread_main(
        tx: Sender<HotkeyEvent>,
        keys: Arc<[AtomicU32; 5]>,
        ready_tx: Sender<u32>,
    ) {
        // Ensure the thread message queue exists before advertising the thread ID.
        let mut msg = MSG::default();
        unsafe {
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        }

        HOOK_CTX.with(|cell| {
            *cell.borrow_mut() = Some(HookContext {
                tx,
                keys,
                hook: std::ptr::null_mut(),
            });
        });

        let tid = unsafe { GetCurrentThreadId() };
        let _ = ready_tx.send(tid);

        loop {
            let ret = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
            if ret <= 0 {
                break;
            }
            if msg.hwnd.is_null() && msg.message == WM_SET_HOOK_ACTIVE {
                let should_hook = msg.wParam != 0;
                sync_hook(should_hook);
                continue;
            }
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        sync_hook(false);
        HOOK_CTX.with(|cell| {
            *cell.borrow_mut() = None;
        });
    }

    fn sync_hook(enable: bool) {
        HOOK_CTX.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(ctx) = borrow.as_mut() else {
                return;
            };
            if enable && ctx.hook.is_null() {
                let hmod = unsafe { GetModuleHandleW(std::ptr::null()) };
                ctx.hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), hmod, 0) };
            } else if !enable && !ctx.hook.is_null() {
                unsafe {
                    UnhookWindowsHookEx(ctx.hook);
                }
                ctx.hook = std::ptr::null_mut();
            }
        });
    }

    fn is_key_down(vk: u16) -> bool {
        (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
    }

    unsafe extern "system" fn keyboard_hook_proc(
        n_code: i32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        let mut hook_handle: HHOOK = std::ptr::null_mut();

        if n_code >= 0 {
            let msg = w_param as u32;
            if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                let kb = unsafe { &*(l_param as *const KBDLLHOOKSTRUCT) };
                let vk = kb.vkCode;
                let ctrl = is_key_down(VK_CONTROL);
                let shift = is_key_down(VK_SHIFT);
                let alt = is_key_down(VK_MENU);

                HOOK_CTX.with(|cell| {
                    if let Some(ctx) = cell.borrow().as_ref() {
                        hook_handle = ctx.hook;
                        if ctrl && shift && !alt && vk == ctx.keys[0].load(Ordering::Acquire) {
                            let _ = ctx.tx.try_send(HotkeyEvent::CreateMap);
                        } else if alt && shift && !ctrl {
                            for i in 1..=4 {
                                if vk == ctx.keys[i].load(Ordering::Acquire) {
                                    let _ = ctx.tx.try_send(HotkeyEvent::RunProfile(i - 1));
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        }

        unsafe { CallNextHookEx(hook_handle, n_code, w_param, l_param) }
    }
}

#[cfg(not(windows))]
mod platform {
    use crate::types::{HotkeyEvent, HotkeyVk};
    use crossbeam_channel::Receiver;

    pub fn play_hotkey_sound() {}

    pub struct GlobalHotkeys;

    impl GlobalHotkeys {
        pub fn start() -> (Self, Receiver<HotkeyEvent>) {
            let (_tx, rx) = crossbeam_channel::bounded(1);
            (Self, rx)
        }

        pub fn set_hotkeys(&self, _keys: [HotkeyVk; 5]) {}

        pub fn set_active(&self, _active: bool) {}
    }
}

pub use platform::{GlobalHotkeys, play_hotkey_sound};

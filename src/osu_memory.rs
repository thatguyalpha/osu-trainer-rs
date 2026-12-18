/// Game state reported by osu! stable's internal status field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OsuStatus {
    #[default]
    NotRunning,
    MainMenu,
    EditingMap,
    Playing,
    SongSelect,
    MultiplayerRooms,
    MultiplayerRoom,
    MultiplayerSongSelect,
    Other(i32),
}

#[allow(dead_code)]
impl OsuStatus {
    pub fn from_i32(value: i32) -> Self {
        match value {
            -1 => Self::NotRunning,
            0 => Self::MainMenu,
            1 => Self::EditingMap,
            2 => Self::Playing,
            5 => Self::SongSelect,
            11 => Self::MultiplayerRooms,
            12 => Self::MultiplayerRoom,
            13 => Self::MultiplayerSongSelect,
            other => Self::Other(other),
        }
    }

    pub fn as_i32(self) -> i32 {
        match self {
            Self::NotRunning => -1,
            Self::MainMenu => 0,
            Self::EditingMap => 1,
            Self::Playing => 2,
            Self::SongSelect => 5,
            Self::MultiplayerRooms => 11,
            Self::MultiplayerRoom => 12,
            Self::MultiplayerSongSelect => 13,
            Self::Other(v) => v,
        }
    }

    pub fn is_song_select_screen(&self) -> bool {
        matches!(
            self,
            Self::SongSelect | Self::MultiplayerRoom | Self::MultiplayerSongSelect
        )
    }
}

/// Point-in-time snapshot of osu! process and selected beatmap state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OsuSnapshot {
    pub running: bool,
    pub exe_songs_folder: Option<String>,
    pub status: OsuStatus,
    pub beatmap_path: Option<(String, String)>,
}

/// Update message delivered by [`OsuWatcher`] whenever observed state changes.
pub type OsuUpdate = OsuSnapshot;

/// Finds the first offset of `pattern` in `haystack`.
#[allow(dead_code)]
fn find_pattern(haystack: &[u8], pattern: &[u8]) -> Option<usize> {
    if pattern.is_empty() || haystack.len() < pattern.len() {
        return None;
    }
    let first = pattern[0];
    let limit = haystack.len() - pattern.len() + 1;
    let mut i = 0;
    while i < limit {
        if haystack[i] == first && &haystack[i..i + pattern.len()] == pattern {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(windows)]
mod platform {
    use super::{OsuSnapshot, OsuStatus, OsuUpdate, find_pattern};
    use crossbeam_channel::Sender;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
        PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
        PAGE_WRITECOPY, VirtualQueryEx,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
        QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    // Documented public AOB signatures for 32-bit osu! stable.
    const BASE_PATTERN: &[u8] = &[0xF8, 0x01, 0x74, 0x04, 0x83, 0x65];
    const STATUS_PATTERN: &[u8] = &[0x48, 0x83, 0xF8, 0x04, 0x73, 0x1E];

    const BASE_BEATMAP_OFFSET: u32 = 0x0C;
    const STATUS_PTR_OFFSET: u32 = 0x04;
    const BEATMAP_FOLDER_OFFSET: u32 = 0x78;
    const BEATMAP_FILENAME_OFFSET: u32 = 0x90;

    const MAX_CSHARP_STRING_LEN: i32 = 4096;
    const SCAN_CHUNK_SIZE: usize = 1024 * 1024;
    const WARMUP_DURATION: Duration = Duration::from_secs(5);
    const RESCAN_COOLDOWN: Duration = Duration::from_secs(2);
    const SLOW_POLL_INTERVAL: Duration = Duration::from_millis(500);
    const FAST_POLL_INTERVAL: Duration = Duration::from_millis(20);
    const MAX_OSU_ADDR: usize = u32::MAX as usize;

    pub fn open_shell_path(path: &Path) -> Result<(), String> {
        let verb: Vec<u16> = "open\0".encode_utf16().collect();
        let wide_path: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                wide_path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };

        let code = result as isize;
        if code > 32 {
            Ok(())
        } else {
            Err(format!("ShellExecuteW failed with code {code}"))
        }
    }

    pub struct OsuMemoryReader {
        pid: Option<u32>,
        // Stored as isize (0 = none) so the reader is Send without raw pointers.
        process_handle: isize,
        exe_songs_folder: Option<String>,
        base_addr: Option<u32>,
        status_ptr: Option<u32>,
        // None = initial startup check; Some(false) = not running / warming up; Some(true) = ready.
        game_loaded: Option<bool>,
        warmup_started: Option<Instant>,
        last_scan_attempt: Option<Instant>,
        last_process_name_buf: Vec<u16>,
    }

    impl Default for OsuMemoryReader {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Drop for OsuMemoryReader {
        fn drop(&mut self) {
            self.detach();
        }
    }

    #[allow(dead_code)]
    impl OsuMemoryReader {
        pub fn new() -> Self {
            Self {
                pid: None,
                process_handle: 0,
                exe_songs_folder: None,
                base_addr: None,
                status_ptr: None,
                game_loaded: None,
                warmup_started: None,
                last_scan_attempt: None,
                last_process_name_buf: vec![0u16; 1024],
            }
        }

        pub fn is_game_loaded(&self) -> bool {
            self.game_loaded == Some(true)
        }

        pub fn songs_folder(&self) -> Option<&str> {
            self.exe_songs_folder.as_deref()
        }

        pub fn pid(&self) -> Option<u32> {
            self.pid
        }

        /// Refreshes process attachment, warmup state, Songs folder detection, and osu! status.
        pub fn poll_process_and_status(&mut self) -> (bool, Option<String>, OsuStatus) {
            let found_pid = find_osu_pid();
            let Some(pid) = found_pid else {
                self.detach();
                self.game_loaded = Some(false);
                self.warmup_started = None;
                return (false, None, OsuStatus::NotRunning);
            };

            if self.pid != Some(pid) {
                self.detach();
                if !self.attach(pid) {
                    return (true, self.exe_songs_folder.clone(), OsuStatus::NotRunning);
                }
            }

            // 5-second posedge warmup when osu! transitions from not running -> running.
            // If osu! was already running when we started (game_loaded == None), become ready immediately.
            match self.game_loaded {
                None => {
                    self.game_loaded = Some(true);
                    self.warmup_started = None;
                }
                Some(false) => {
                    let started = *self.warmup_started.get_or_insert_with(Instant::now);
                    if started.elapsed() >= WARMUP_DURATION {
                        self.game_loaded = Some(true);
                        self.warmup_started = None;
                    } else {
                        return (true, self.exe_songs_folder.clone(), OsuStatus::NotRunning);
                    }
                }
                Some(true) => {}
            }

            if self.exe_songs_folder.is_none() {
                self.exe_songs_folder = self.detect_songs_folder();
            }

            if self.base_addr.is_none() || self.status_ptr.is_none() {
                let can_scan = self
                    .last_scan_attempt
                    .is_none_or(|t| t.elapsed() >= RESCAN_COOLDOWN);
                if can_scan {
                    self.last_scan_attempt = Some(Instant::now());
                    self.scan_signatures();
                }
            }

            let status = self.read_status().unwrap_or(OsuStatus::NotRunning);
            (true, self.exe_songs_folder.clone(), status)
        }

        /// Reads the currently selected beatmap `(folder_name, osu_file_name)` using cached pointers.
        pub fn read_current_beatmap(&mut self) -> Option<(String, String)> {
            if !self.is_game_loaded() {
                return None;
            }
            let base = self.base_addr?;
            let field_ptr_addr = base.checked_sub(BASE_BEATMAP_OFFSET)?;
            let Some(field_ptr) = self.read_u32(field_ptr_addr) else {
                // Base signature pointer became invalid; force a re-scan on the next slow tick.
                self.base_addr = None;
                return None;
            };
            if field_ptr == 0 {
                return None;
            }
            let obj_ptr = self.read_u32(field_ptr)?;
            if obj_ptr == 0 {
                return None;
            }

            let folder_ptr = self.read_u32(obj_ptr.checked_add(BEATMAP_FOLDER_OFFSET)?)?;
            let file_ptr = self.read_u32(obj_ptr.checked_add(BEATMAP_FILENAME_OFFSET)?)?;

            let folder = self.read_csharp_string(folder_ptr)?;
            let filename = self.read_csharp_string(file_ptr)?;

            let folder_trimmed = folder.trim_end();
            if folder_trimmed.is_empty() || filename.trim().is_empty() {
                return None;
            }
            if has_invalid_path_chars(folder_trimmed) || has_invalid_path_chars(&filename) {
                return None;
            }

            Some((folder_trimmed.to_string(), filename))
        }

        fn handle(&self) -> HANDLE {
            self.process_handle as HANDLE
        }

        fn attach(&mut self, pid: u32) -> bool {
            let handle =
                unsafe { OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, 0, pid) };
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                return false;
            }
            self.pid = Some(pid);
            self.process_handle = handle as isize;
            self.base_addr = None;
            self.status_ptr = None;
            self.last_scan_attempt = None;
            self.exe_songs_folder = self.detect_songs_folder();
            true
        }

        fn detach(&mut self) {
            if self.process_handle != 0 {
                unsafe {
                    CloseHandle(self.handle());
                }
                self.process_handle = 0;
            }
            self.pid = None;
            self.base_addr = None;
            self.status_ptr = None;
            self.last_scan_attempt = None;
        }

        fn detect_songs_folder(&mut self) -> Option<String> {
            if self.process_handle == 0 {
                return None;
            }
            let handle = self.handle();
            loop {
                let mut len = self.last_process_name_buf.len() as u32;
                let ok = unsafe {
                    QueryFullProcessImageNameW(
                        handle,
                        PROCESS_NAME_WIN32,
                        self.last_process_name_buf.as_mut_ptr(),
                        &mut len,
                    )
                };
                if ok != 0 {
                    let exe_path = String::from_utf16_lossy(&self.last_process_name_buf[..len as usize]);
                    let parent = Path::new(&exe_path).parent()?;
                    return Some(parent.join("Songs").to_string_lossy().into_owned());
                }
                if self.last_process_name_buf.len() >= 32768 {
                    return None;
                }
                self.last_process_name_buf
                    .resize(self.last_process_name_buf.len() * 2, 0);
            }
        }

        fn read_status(&mut self) -> Option<OsuStatus> {
            let status_ptr = self.status_ptr?;
            let Some(raw_status) = self.read_i32(status_ptr) else {
                // Status pointer became invalid; force a re-scan on the next slow tick.
                self.status_ptr = None;
                return None;
            };
            Some(OsuStatus::from_i32(raw_status))
        }

        fn scan_signatures(&mut self) {
            if self.process_handle == 0 {
                return;
            }
            let mut need_base = self.base_addr.is_none();
            let mut need_status = self.status_ptr.is_none();
            if !need_base && !need_status {
                return;
            }

            let overlap = BASE_PATTERN.len().max(STATUS_PATTERN.len()) - 1;
            let mut buffer = vec![0u8; SCAN_CHUNK_SIZE + overlap];
            let mut addr: usize = 0;

            while addr <= MAX_OSU_ADDR && (need_base || need_status) {
                let mut mbi = MEMORY_BASIC_INFORMATION::default();
                let queried = unsafe {
                    VirtualQueryEx(
                        self.handle(),
                        addr as *const c_void,
                        &mut mbi,
                        std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                    )
                };
                if queried == 0 {
                    break;
                }

                let region_base = mbi.BaseAddress as usize;
                let region_size = mbi.RegionSize;
                if region_size == 0 {
                    break;
                }
                let Some(next_addr) = region_base.checked_add(region_size) else {
                    break;
                };

                if region_base > MAX_OSU_ADDR {
                    break;
                }

                let readable = mbi.State == MEM_COMMIT
                    && (mbi.Protect & PAGE_GUARD) == 0
                    && (mbi.Protect & PAGE_NOACCESS) == 0
                    && is_readable_protect(mbi.Protect);

                if readable {
                    let region_end = next_addr.min(MAX_OSU_ADDR + 1);
                    let mut chunk_start = region_base;
                    let mut carry = 0usize;

                    while chunk_start < region_end && (need_base || need_status) {
                        let remaining = region_end - chunk_start;
                        let to_read = remaining.min(SCAN_CHUNK_SIZE);
                        let read_slice = &mut buffer[carry..carry + to_read];

                        let Some(bytes_read) = self.read_bytes_into(chunk_start, read_slice) else {
                            break;
                        };
                        if bytes_read == 0 {
                            break;
                        }

                        let valid_len = carry + bytes_read;
                        let window = &buffer[..valid_len];
                        let window_base = chunk_start - carry;

                        if need_base {
                            let mut search_from = 0usize;
                            while let Some(rel) = find_pattern(&window[search_from..], BASE_PATTERN)
                            {
                                let hit = window_base + search_from + rel;
                                if let Ok(hit32) = u32::try_from(hit)
                                    && let Some(field_ptr_addr) =
                                        hit32.checked_sub(BASE_BEATMAP_OFFSET)
                                    && let Some(field_ptr) = self.read_u32(field_ptr_addr)
                                    && field_ptr != 0
                                    && self.read_u32(field_ptr).is_some()
                                {
                                    self.base_addr = Some(hit32);
                                    need_base = false;
                                    break;
                                }
                                search_from += rel + 1;
                            }
                        }

                        if need_status {
                            let mut search_from = 0usize;
                            while let Some(rel) =
                                find_pattern(&window[search_from..], STATUS_PATTERN)
                            {
                                let hit = window_base + search_from + rel;
                                if let Ok(hit32) = u32::try_from(hit)
                                    && let Some(ptr_addr) = hit32.checked_sub(STATUS_PTR_OFFSET)
                                    && let Some(ptr) = self.read_u32(ptr_addr)
                                    && ptr != 0
                                    && let Some(val) = self.read_i32(ptr)
                                    && (-1..=100).contains(&val)
                                {
                                    self.status_ptr = Some(ptr);
                                    need_status = false;
                                    break;
                                }
                                search_from += rel + 1;
                            }
                        }

                        carry = valid_len.min(overlap);
                        if carry > 0 {
                            buffer.copy_within(valid_len - carry..valid_len, 0);
                        }
                        chunk_start += bytes_read;
                    }
                }

                addr = next_addr;
            }
        }

        fn read_bytes_into(&self, addr: usize, dst: &mut [u8]) -> Option<usize> {
            let mut bytes_read: usize = 0;
            let ok = unsafe {
                ReadProcessMemory(
                    self.handle(),
                    addr as *const c_void,
                    dst.as_mut_ptr() as *mut c_void,
                    dst.len(),
                    &mut bytes_read,
                )
            };
            if ok != 0 { Some(bytes_read) } else { None }
        }

        fn read_bytes(&self, addr: u32, len: usize) -> Option<Vec<u8>> {
            if addr == 0 || len == 0 {
                return None;
            }
            let mut buf = vec![0u8; len];
            let read = self.read_bytes_into(addr as usize, &mut buf)?;
            if read == len { Some(buf) } else { None }
        }

        fn read_u32(&self, addr: u32) -> Option<u32> {
            if addr == 0 {
                return None;
            }
            let mut buf = [0u8; 4];
            let read = self.read_bytes_into(addr as usize, &mut buf)?;
            if read == 4 {
                Some(u32::from_le_bytes(buf))
            } else {
                None
            }
        }

        fn read_i32(&self, addr: u32) -> Option<i32> {
            if addr == 0 {
                return None;
            }
            let mut buf = [0u8; 4];
            let read = self.read_bytes_into(addr as usize, &mut buf)?;
            if read == 4 {
                Some(i32::from_le_bytes(buf))
            } else {
                None
            }
        }

        /// Reads a 32-bit .NET `System.String` object:
        /// `[method_table: u32][length_chars: i32][utf16_chars...]`
        fn read_csharp_string(&self, addr: u32) -> Option<String> {
            if addr == 0 {
                return None;
            }
            let len_addr = addr.checked_add(4)?;
            let len = self.read_i32(len_addr)?;
            if !(0..=MAX_CSHARP_STRING_LEN).contains(&len) {
                return None;
            }
            if len == 0 {
                return Some(String::new());
            }
            let chars_addr = addr.checked_add(8)?;
            let byte_len = (len as usize).checked_mul(2)?;
            let raw = self.read_bytes(chars_addr, byte_len)?;
            let units: Vec<u16> = raw
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let text = String::from_utf16_lossy(&units);
            if text.contains('\0') {
                return None;
            }
            Some(text)
        }
    }

    fn is_readable_protect(protect: u32) -> bool {
        let base = protect & 0xFF;
        matches!(
            base,
            PAGE_READONLY
                | PAGE_READWRITE
                | PAGE_WRITECOPY
                | PAGE_EXECUTE_READ
                | PAGE_EXECUTE_READWRITE
                | PAGE_EXECUTE_WRITECOPY
        )
    }

    fn has_invalid_path_chars(s: &str) -> bool {
        s.chars()
            .any(|c| matches!(c, '\0'..='\x1F' | '"' | '<' | '>' | '|'))
    }

    fn find_osu_pid() -> Option<u32> {
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return None;
        }

        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        let mut found = None;
        let mut ok = unsafe { Process32FirstW(snap, &mut entry) };
        while ok != 0 {
            let end = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
            if name.eq_ignore_ascii_case("osu!.exe") {
                found = Some(entry.th32ProcessID);
                break;
            }
            ok = unsafe { Process32NextW(snap, &mut entry) };
        }

        unsafe {
            CloseHandle(snap);
        }
        found
    }

    /// Background watcher polling osu! process/status every 500ms and selected beatmap every 20ms.
    pub struct OsuWatcher {
        stop: Arc<AtomicBool>,
        enabled: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }

    #[allow(dead_code)]
    impl OsuWatcher {
        pub fn start() -> (Self, crossbeam_channel::Receiver<OsuUpdate>) {
            let (tx, rx) = crossbeam_channel::bounded(64);
            let stop = Arc::new(AtomicBool::new(false));
            let enabled = Arc::new(AtomicBool::new(true));

            let stop_thread = Arc::clone(&stop);
            let enabled_thread = Arc::clone(&enabled);
            let handle = thread::Builder::new()
                .name("osu-memory-watcher".to_string())
                .spawn(move || watcher_loop(tx, stop_thread, enabled_thread))
                .expect("failed to spawn osu-memory-watcher thread");

            (
                Self {
                    stop,
                    enabled,
                    handle: Some(handle),
                },
                rx,
            )
        }

        pub fn set_enabled(&self, enabled: bool) {
            self.enabled.store(enabled, Ordering::Release);
        }

        pub fn is_enabled(&self) -> bool {
            self.enabled.load(Ordering::Acquire)
        }
    }

    impl Drop for OsuWatcher {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn watcher_loop(
        tx: Sender<OsuUpdate>,
        stop: Arc<AtomicBool>,
        enabled: Arc<AtomicBool>,
    ) {
        let mut reader = OsuMemoryReader::new();
        let mut last_sent = OsuSnapshot::default();
        let mut current = OsuSnapshot::default();
        let mut last_slow_poll = Instant::now() - SLOW_POLL_INTERVAL;

        while !stop.load(Ordering::Acquire) {
            let now = Instant::now();
            if now.duration_since(last_slow_poll) >= SLOW_POLL_INTERVAL {
                last_slow_poll = now;
                let (running, exe_songs_folder, status) = reader.poll_process_and_status();
                current.running = running;
                current.exe_songs_folder = exe_songs_folder;
                current.status = status;
                if !running {
                    current.beatmap_path = None;
                }
            }

            let should_read_beatmap = current.running
                && reader.is_game_loaded()
                && current.status.is_song_select_screen()
                && enabled.load(Ordering::Acquire);

            if should_read_beatmap {
                if let Some(beatmap) = reader.read_current_beatmap() {
                    current.beatmap_path = Some(beatmap);
                }
            }

            if current != last_sent {
                let _ = tx.try_send(current.clone());
                last_sent = current.clone();
            }

            let sleep_dur = if should_read_beatmap {
                FAST_POLL_INTERVAL
            } else {
                // Keep shutdown responsive while idle.
                let elapsed = last_slow_poll.elapsed();
                SLOW_POLL_INTERVAL
                    .saturating_sub(elapsed)
                    .min(Duration::from_millis(50))
            };
            thread::sleep(sleep_dur);
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{OsuStatus, OsuUpdate};
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    pub fn open_shell_path(_path: &Path) -> Result<(), String> {
        Err("open_shell_path is only supported on Windows".to_string())
    }

    #[derive(Default)]
    pub struct OsuMemoryReader;

    #[allow(dead_code)]
    impl OsuMemoryReader {
        pub fn new() -> Self {
            Self
        }

        pub fn poll_process_and_status(&mut self) -> (bool, Option<String>, OsuStatus) {
            (false, None, OsuStatus::NotRunning)
        }

        pub fn read_current_beatmap(&mut self) -> Option<(String, String)> {
            None
        }

        pub fn is_game_loaded(&self) -> bool {
            false
        }

        pub fn songs_folder(&self) -> Option<&str> {
            None
        }

        pub fn pid(&self) -> Option<u32> {
            None
        }
    }

    pub struct OsuWatcher {
        enabled: Arc<AtomicBool>,
    }

    #[allow(dead_code)]
    impl OsuWatcher {
        pub fn start() -> (Self, crossbeam_channel::Receiver<OsuUpdate>) {
            let (_tx, rx) = crossbeam_channel::bounded(1);
            (
                Self {
                    enabled: Arc::new(AtomicBool::new(true)),
                },
                rx,
            )
        }

        pub fn set_enabled(&self, enabled: bool) {
            self.enabled.store(enabled, Ordering::Release);
        }

        pub fn is_enabled(&self) -> bool {
            self.enabled.load(Ordering::Acquire)
        }
    }
}

#[allow(unused_imports)]
pub use platform::{OsuMemoryReader, OsuWatcher, open_shell_path};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_song_select_screens() {
        assert!(OsuStatus::SongSelect.is_song_select_screen());
        assert!(OsuStatus::MultiplayerRoom.is_song_select_screen());
        assert!(OsuStatus::MultiplayerSongSelect.is_song_select_screen());

        assert!(!OsuStatus::NotRunning.is_song_select_screen());
        assert!(!OsuStatus::MainMenu.is_song_select_screen());
        assert!(!OsuStatus::EditingMap.is_song_select_screen());
        assert!(!OsuStatus::Playing.is_song_select_screen());
        assert!(!OsuStatus::MultiplayerRooms.is_song_select_screen());
        assert!(!OsuStatus::Other(42).is_song_select_screen());
    }

    #[test]
    fn status_round_trip() {
        let cases = [
            (-1, OsuStatus::NotRunning),
            (0, OsuStatus::MainMenu),
            (1, OsuStatus::EditingMap),
            (2, OsuStatus::Playing),
            (5, OsuStatus::SongSelect),
            (11, OsuStatus::MultiplayerRooms),
            (12, OsuStatus::MultiplayerRoom),
            (13, OsuStatus::MultiplayerSongSelect),
            (99, OsuStatus::Other(99)),
        ];
        for (raw, expected) in cases {
            assert_eq!(OsuStatus::from_i32(raw), expected);
            assert_eq!(expected.as_i32(), raw);
        }
    }

    #[test]
    fn aob_find_pattern_matches_exact_positions() {
        let base_pat = [0xF8, 0x01, 0x74, 0x04, 0x83, 0x65];
        let status_pat = [0x48, 0x83, 0xF8, 0x04, 0x73, 0x1E];

        let mut data = vec![0x90u8; 32];
        data[7..13].copy_from_slice(&base_pat);
        data[26..32].copy_from_slice(&status_pat);

        assert_eq!(find_pattern(&data, &base_pat), Some(7));
        assert_eq!(find_pattern(&data, &status_pat), Some(26));
        assert_eq!(find_pattern(&data, &[0xDE, 0xAD, 0xBE, 0xEF]), None);
        assert_eq!(find_pattern(&data, &[]), None);
        assert_eq!(find_pattern(&[0xF8, 0x01], &base_pat), None);
    }

    #[test]
    fn aob_find_pattern_handles_partial_prefix_retry() {
        let pat = [0xF8, 0x01, 0x74, 0x04, 0x83, 0x65];
        let data = [0xF8, 0x01, 0xF8, 0x01, 0x74, 0x04, 0x83, 0x65];
        assert_eq!(find_pattern(&data, &pat), Some(2));
    }
}

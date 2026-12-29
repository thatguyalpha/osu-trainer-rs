use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
    REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows_core::{HSTRING, Interface, PCWSTR};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const APP_FOLDER_NAME: &str = "osu-trainer-rs";
const APP_EXE_NAME: &str = "osu-trainer.exe";
const SHORTCUT_NAME: &str = "osu trainer.lnk";

const INSTALL_REG_KEY: &str = r"Software\osu-trainer-rs";
const UNINSTALL_REG_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\osu-trainer-rs";

pub fn default_install_dir() -> PathBuf {
    if let Some(existing) = reg_read_string(HKEY_CURRENT_USER, INSTALL_REG_KEY, Some("InstallDir"))
    {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    fallback_install_dir()
}

pub fn fallback_install_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join(APP_FOLDER_NAME);
    }
    PathBuf::from(r"C:\osu-trainer-rs")
}

pub fn config_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join(APP_FOLDER_NAME).join("config"))
}

pub fn start_menu_shortcut_path() -> Option<PathBuf> {
    let app_data = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(app_data)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join(SHORTCUT_NAME),
    )
}

pub fn desktop_shortcut_path() -> Option<PathBuf> {
    let user_profile = std::env::var_os("USERPROFILE")?;
    Some(PathBuf::from(user_profile).join("Desktop").join(SHORTCUT_NAME))
}

pub fn display_path(path: &Path) -> String {
    let raw = path.to_string_lossy().to_string();
    for var in ["LOCALAPPDATA", "APPDATA", "USERPROFILE"] {
        if let Some(val) = std::env::var_os(var) {
            let val_s = val.to_string_lossy();
            let prefix = val_s.trim_end_matches(['\\', '/']);
            if raw.len() >= prefix.len()
                && raw[..prefix.len()].eq_ignore_ascii_case(prefix)
                && (raw.len() == prefix.len()
                    || matches!(raw.as_bytes()[prefix.len()], b'\\' | b'/'))
            {
                return format!("%{var}%{}", &raw[prefix.len()..]);
            }
        }
    }
    raw
}

pub fn normalize_picked_install_dir(picked: &Path) -> PathBuf {
    let already_named = picked
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(APP_FOLDER_NAME));
    if already_named {
        return picked.to_path_buf();
    }
    let is_empty = fs::read_dir(picked)
        .map(|mut it| it.next().is_none())
        .unwrap_or(true);
    if is_empty {
        picked.to_path_buf()
    } else {
        picked.join(APP_FOLDER_NAME)
    }
}

pub fn wait_and_delete_old_exe(exe_path: &Path) {
    if !exe_path.exists() {
        return;
    }
    for _ in 0..25 {
        if !exe_path.exists() || fs::remove_file(exe_path).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

pub fn create_shortcut(lnk_path: &Path, target_exe: &Path, work_dir: &Path) -> Result<(), String> {
    if let Some(parent) = lnk_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating shortcut folder: {e}"))?;
    }

    unsafe {
        let co_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = co_hr.is_ok();
        let res = (|| -> Result<(), String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("Failed creating ShellLink COM object: {e}"))?;
            let target_w = HSTRING::from(target_exe.as_os_str());
            let work_w = HSTRING::from(work_dir.as_os_str());
            let desc_w = HSTRING::from("osu trainer");
            link.SetPath(&target_w)
                .map_err(|e| format!("SetPath failed: {e}"))?;
            link.SetWorkingDirectory(&work_w)
                .map_err(|e| format!("SetWorkingDirectory failed: {e}"))?;
            link.SetDescription(&desc_w)
                .map_err(|e| format!("SetDescription failed: {e}"))?;
            link.SetIconLocation(&target_w, 0)
                .map_err(|e| format!("SetIconLocation failed: {e}"))?;

            let persist: IPersistFile = link
                .cast()
                .map_err(|e| format!("QueryInterface IPersistFile failed: {e}"))?;
            let lnk_w = HSTRING::from(lnk_path.as_os_str());
            persist
                .Save(&lnk_w, true)
                .map_err(|e| format!("Saving shortcut failed: {e}"))?;
            Ok(())
        })();
        if should_uninit {
            CoUninitialize();
        }
        res
    }
}

pub fn register_hkcu(inst_dir: &Path, version: &str) -> Result<(), String> {
    let exe_path = inst_dir.join(APP_EXE_NAME);
    let uninst_path = inst_dir.join("uninstall.exe");
    let exe_str = exe_path.to_string_lossy().to_string();
    let inst_str = inst_dir.to_string_lossy().to_string();
    let uninst_cmd = format!("\"{}\"", uninst_path.to_string_lossy());

    reg_write_sz(HKEY_CURRENT_USER, INSTALL_REG_KEY, Some("InstallDir"), &inst_str)?;
    reg_write_sz(
        HKEY_CURRENT_USER,
        UNINSTALL_REG_KEY,
        Some("DisplayName"),
        "osu trainer",
    )?;
    reg_write_sz(
        HKEY_CURRENT_USER,
        UNINSTALL_REG_KEY,
        Some("DisplayVersion"),
        version,
    )?;
    reg_write_sz(
        HKEY_CURRENT_USER,
        UNINSTALL_REG_KEY,
        Some("Publisher"),
        "osu-trainer-rs",
    )?;
    reg_write_sz(
        HKEY_CURRENT_USER,
        UNINSTALL_REG_KEY,
        Some("InstallLocation"),
        &inst_str,
    )?;
    reg_write_sz(
        HKEY_CURRENT_USER,
        UNINSTALL_REG_KEY,
        Some("UninstallString"),
        &uninst_cmd,
    )?;
    reg_write_sz(
        HKEY_CURRENT_USER,
        UNINSTALL_REG_KEY,
        Some("DisplayIcon"),
        &exe_str,
    )?;
    reg_write_dword(HKEY_CURRENT_USER, UNINSTALL_REG_KEY, Some("NoModify"), 1)?;
    reg_write_dword(HKEY_CURRENT_USER, UNINSTALL_REG_KEY, Some("NoRepair"), 1)?;
    Ok(())
}

pub fn uninstall_hkcu_and_files<F>(
    inst_dir: &Path,
    delete_config: bool,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(f32),
{
    on_progress(0.20);
    let exe_path = inst_dir.join(APP_EXE_NAME);
    wait_and_delete_old_exe(&exe_path);
    if exe_path.exists() {
        return Err("osu-trainer.exe is still running. Close it and try again.".to_string());
    }

    on_progress(0.55);
    if let Some(lnk) = start_menu_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }
    if let Some(lnk) = desktop_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }

    on_progress(0.75);
    reg_delete_tree(HKEY_CURRENT_USER, UNINSTALL_REG_KEY);
    reg_delete_tree(HKEY_CURRENT_USER, INSTALL_REG_KEY);

    if delete_config {
        let inst_cfg = inst_dir.join("config");
        if inst_cfg.exists() {
            let _ = fs::remove_dir_all(&inst_cfg);
        }
        if let Some(default_cfg) = config_dir() {
            if default_cfg.exists() {
                let _ = fs::remove_dir_all(&default_cfg);
            }
        }
    }

    on_progress(1.0);
    Ok(())
}

/// Schedules hidden self-removal of `uninstall.exe` and removes the install dir if empty.
pub fn schedule_self_delete(uninst_exe: &Path, inst_dir: &Path) {
    let u = uninst_exe.to_string_lossy().replace('"', "");
    let d = inst_dir.to_string_lossy().replace('"', "");
    let script = format!("ping -n 2 127.0.0.1 >nul & del /f /q \"{u}\" & rmdir \"{d}\"");
    let _ = Command::new("cmd.exe")
        .args(["/d", "/c", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

pub fn launch_app(exe_path: &Path) -> Result<(), String> {
    let child = Command::new(exe_path)
        .spawn()
        .map_err(|e| format!("Failed launching osu-trainer.exe: {e}"))?;
    unsafe {
        let _ = AllowSetForegroundWindow(child.id());
    }
    Ok(())
}

fn reg_read_string(hive: HKEY, subkey: &str, value_name: Option<&str>) -> Option<String> {
    unsafe {
        let mut hkey = HKEY::default();
        let sub_w = HSTRING::from(subkey);
        if RegOpenKeyExW(hive, &sub_w, Some(0), KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return None;
        }
        let val_w = value_name.map(HSTRING::from);
        let name_ptr = val_w
            .as_ref()
            .map(|s| PCWSTR::from_raw(s.as_ptr()))
            .unwrap_or(PCWSTR::null());
        let mut data_len = 0u32;
        let mut val_type = REG_VALUE_TYPE(0);
        let res = if RegQueryValueExW(
            hkey,
            name_ptr,
            None,
            Some(&mut val_type),
            None,
            Some(&mut data_len),
        ) == ERROR_SUCCESS
            && data_len >= 2
            && val_type == REG_SZ
        {
            let mut buf = vec![0u8; data_len as usize];
            if RegQueryValueExW(
                hkey,
                name_ptr,
                None,
                Some(&mut val_type),
                Some(buf.as_mut_ptr()),
                Some(&mut data_len),
            ) == ERROR_SUCCESS
            {
                let u16s: Vec<u16> = buf[..data_len as usize]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let end = u16s.iter().position(|&c| c == 0).unwrap_or(u16s.len());
                Some(String::from_utf16_lossy(&u16s[..end]))
            } else {
                None
            }
        } else {
            None
        };
        let _ = RegCloseKey(hkey);
        res
    }
}

fn reg_write_sz(
    hive: HKEY,
    subkey: &str,
    value_name: Option<&str>,
    data: &str,
) -> Result<(), String> {
    unsafe {
        let mut hkey = HKEY::default();
        let sub_w = HSTRING::from(subkey);
        let status = RegCreateKeyExW(
            hive,
            &sub_w,
            Some(0),
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        );
        if status != ERROR_SUCCESS {
            return Err(format!("RegCreateKeyExW({subkey}) failed: {}", status.0));
        }
        let val_w = value_name.map(HSTRING::from);
        let name_ptr = val_w
            .as_ref()
            .map(|s| PCWSTR::from_raw(s.as_ptr()))
            .unwrap_or(PCWSTR::null());
        let wide: Vec<u16> = data.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
        let set_status = RegSetValueExW(hkey, name_ptr, Some(0), REG_SZ, Some(bytes));
        let _ = RegCloseKey(hkey);
        if set_status != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW({subkey}) failed: {}", set_status.0));
        }
        Ok(())
    }
}

fn reg_write_dword(
    hive: HKEY,
    subkey: &str,
    value_name: Option<&str>,
    data: u32,
) -> Result<(), String> {
    unsafe {
        let mut hkey = HKEY::default();
        let sub_w = HSTRING::from(subkey);
        let status = RegCreateKeyExW(
            hive,
            &sub_w,
            Some(0),
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        );
        if status != ERROR_SUCCESS {
            return Err(format!("RegCreateKeyExW({subkey}) failed: {}", status.0));
        }
        let val_w = value_name.map(HSTRING::from);
        let name_ptr = val_w
            .as_ref()
            .map(|s| PCWSTR::from_raw(s.as_ptr()))
            .unwrap_or(PCWSTR::null());
        let bytes = data.to_le_bytes();
        let set_status = RegSetValueExW(hkey, name_ptr, Some(0), REG_DWORD, Some(&bytes));
        let _ = RegCloseKey(hkey);
        if set_status != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW({subkey}) failed: {}", set_status.0));
        }
        Ok(())
    }
}

fn reg_delete_tree(hive: HKEY, subkey: &str) {
    unsafe {
        let sub_w = HSTRING::from(subkey);
        let _ = RegDeleteTreeW(hive, &sub_w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_display_path_localappdata() {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let p = PathBuf::from(local).join("osu-trainer-rs");
            assert_eq!(display_path(&p), r"%LOCALAPPDATA%\osu-trainer-rs");
        }
    }

    #[test]
    fn test_normalize_picked_install_dir() {
        let dir = std::env::temp_dir().join(format!("ot_pick_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(normalize_picked_install_dir(&dir), dir);

        fs::write(dir.join("marker.txt"), b"x").unwrap();
        assert_eq!(normalize_picked_install_dir(&dir), dir.join("osu-trainer-rs"));

        let named = dir.join("osu-trainer-rs");
        fs::create_dir_all(&named).unwrap();
        fs::write(named.join("a.txt"), b"x").unwrap();
        assert_eq!(normalize_picked_install_dir(&named), named);
        let _ = fs::remove_dir_all(&dir);
    }
}

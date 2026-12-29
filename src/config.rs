use crate::types::{AppSettings, UnusedMp3Entry, UserProfile, format_decimal_trim};
use chrono::{DateTime, Local};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "osu-trainer-settings.json";
pub const USER_PROFILES_FILE: &str = "userprofiles.txt";
pub const MP3_MANIFEST_FILE: &str = "modified_mp3_list.txt";
pub const APP_FOLDER_NAME: &str = "osu-trainer-rs";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Shared config dir for both Installed and Portable modes:
/// `%LOCALAPPDATA%\osu-trainer-rs\config\`
pub fn config_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join(APP_FOLDER_NAME).join("config");
    }
    exe_dir().join("config")
}

/// Temp directory for transient `.mp3` / `.osz` exports:
/// `%TEMP%\osu-trainer-rs\`
pub fn temp_work_dir() -> PathBuf {
    std::env::temp_dir().join(APP_FOLDER_NAME)
}

/// Removes stale temporary `.mp3` / `.osz` exports from previous sessions.
pub fn cleanup_temp_work_dir() {
    let dir = temp_work_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let _ = fs::remove_file(path);
        }
    }
}

/// One-time migration copying legacy settings/profiles from `exe_dir()`
/// into `%LOCALAPPDATA%\osu-trainer-rs\config\` when not yet present there.
pub fn migrate_legacy_config_if_needed(from_dir: &Path, to_dir: &Path) {
    if from_dir == to_dir {
        return;
    }
    let _ = fs::create_dir_all(to_dir);
    for file_name in [SETTINGS_FILE, USER_PROFILES_FILE] {
        let src = from_dir.join(file_name);
        let dst = to_dir.join(file_name);
        if src.is_file() && !dst.exists() {
            let _ = fs::copy(&src, &dst);
        }
    }
}

pub fn load_settings(base_dir: &Path) -> AppSettings {
    let path = base_dir.join(SETTINGS_FILE);
    match fs::read_to_string(&path) {
        Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
        Err(_) => AppSettings::default(),
    }
}

pub fn save_settings(base_dir: &Path, settings: &AppSettings) -> Result<(), String> {
    let _ = fs::create_dir_all(base_dir);
    let path = base_dir.join(SETTINGS_FILE);
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("Failed to save settings: {e}"))
}

pub fn default_profiles() -> [UserProfile; 4] {
    [
        UserProfile::new("Profile 1"),
        UserProfile::new("Profile 2"),
        UserProfile::new("Profile 3"),
        UserProfile::new("Profile 4"),
    ]
}

/// Exact 17-lines-per-profile compatibility with C# `userprofiles.txt`.
pub fn load_profiles(base_dir: &Path) -> [UserProfile; 4] {
    let path = base_dir.join(USER_PROFILES_FILE);
    let Ok(content) = fs::read_to_string(&path) else {
        return default_profiles();
    };
    let lines: Vec<&str> = content.lines().collect();
    if lines.len() < 4 * 17 {
        return default_profiles();
    }

    let mut profiles = default_profiles();
    for (i, profile) in profiles.iter_mut().enumerate() {
        let offset = i * 17;
        let parse_bool = |s: &str| s.trim().eq_ignore_ascii_case("true");
        let parse_f64 = |s: &str| s.trim().parse::<f64>();
        let parse_i32 = |s: &str| s.trim().parse::<i32>();

        let (Ok(hp), Ok(cs), Ok(ar), Ok(od), Ok(bpm), Ok(mult)) = (
            parse_f64(lines[offset + 5]),
            parse_f64(lines[offset + 6]),
            parse_f64(lines[offset + 7]),
            parse_f64(lines[offset + 8]),
            parse_i32(lines[offset + 15]),
            parse_f64(lines[offset + 16]),
        ) else {
            return default_profiles();
        };

        profile.name = lines[offset].to_string();
        profile.hp_is_locked = parse_bool(lines[offset + 1]);
        profile.cs_is_locked = parse_bool(lines[offset + 2]);
        profile.ar_is_locked = parse_bool(lines[offset + 3]);
        profile.od_is_locked = parse_bool(lines[offset + 4]);
        profile.locked_hp = hp;
        profile.locked_cs = cs;
        profile.locked_ar = ar;
        profile.locked_od = od;
        profile.scale_ar = parse_bool(lines[offset + 9]);
        profile.scale_od = parse_bool(lines[offset + 10]);
        profile.force_hardrock_circlesize = parse_bool(lines[offset + 11]);
        profile.change_pitch = parse_bool(lines[offset + 12]);
        profile.no_spinners = parse_bool(lines[offset + 13]);
        profile.bpm_is_locked = parse_bool(lines[offset + 14]);
        profile.locked_bpm = bpm;
        profile.bpm_multiplier = mult;
    }

    profiles
}

pub fn save_profiles(base_dir: &Path, profiles: &[UserProfile; 4]) -> Result<(), String> {
    let _ = fs::create_dir_all(base_dir);
    let path = base_dir.join(USER_PROFILES_FILE);
    let mut out = String::with_capacity(512);
    let bool_str = |b: bool| if b { "True" } else { "False" };
    for p in profiles {
        out.push_str(&p.name);
        out.push_str("\r\n");
        for line in [
            bool_str(p.hp_is_locked).to_string(),
            bool_str(p.cs_is_locked).to_string(),
            bool_str(p.ar_is_locked).to_string(),
            bool_str(p.od_is_locked).to_string(),
            format_decimal_trim(p.locked_hp, 4),
            format_decimal_trim(p.locked_cs, 4),
            format_decimal_trim(p.locked_ar, 4),
            format_decimal_trim(p.locked_od, 4),
            bool_str(p.scale_ar).to_string(),
            bool_str(p.scale_od).to_string(),
            bool_str(p.force_hardrock_circlesize).to_string(),
            bool_str(p.change_pitch).to_string(),
            bool_str(p.no_spinners).to_string(),
            bool_str(p.bpm_is_locked).to_string(),
            p.locked_bpm.to_string(),
            format_decimal_trim(p.bpm_multiplier, 6),
        ] {
            out.push_str(&line);
            out.push_str("\r\n");
        }
    }
    fs::write(&path, out).map_err(|e| format!("Unable to save profiles.\n\n{e}"))
}

pub fn read_version_string() -> String {
    APP_VERSION.to_string()
}

pub fn mp3_manifest_path(songs_folder: &str) -> PathBuf {
    let path = Path::new(songs_folder).join(MP3_MANIFEST_FILE);
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::OpenOptions::new().create(true).write(true).open(&path);
    }
    path
}

pub fn append_mp3_manifest(
    songs_folder: &str,
    mp3_relative_path: &str,
    osu_full_path: &str,
) -> Result<(), String> {
    use std::io::Write;
    let path = mp3_manifest_path(songs_folder);
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("Failed to update MP3 manifest: {e}"))?;
    writeln!(file, "{mp3_relative_path} | {osu_full_path}")
        .map_err(|e| format!("Failed to write MP3 manifest entry: {e}"))
}

pub fn get_unused_mp3s(songs_folder: &str) -> Vec<UnusedMp3Entry> {
    let manifest_path = mp3_manifest_path(songs_folder);
    let Ok(content) = fs::read_to_string(&manifest_path) else {
        return Vec::new();
    };

    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for line in content.lines() {
        let Some((mp3, osu)) = line.split_once(" | ") else {
            continue;
        };
        let mp3 = mp3.trim();
        let osu = osu.trim();
        if mp3.is_empty() {
            continue;
        }
        let entry = map.entry(mp3.to_string()).or_insert_with(|| {
            order.push(mp3.to_string());
            Vec::new()
        });
        entry.push(osu.to_string());
    }

    let mut results = Vec::new();
    let base = Path::new(songs_folder);
    for rel in order {
        let osu_files = &map[&rel];
        let any_osu_exists = osu_files.iter().any(|p| Path::new(p).exists());
        if any_osu_exists {
            continue;
        }
        let full = base.join(&rel);
        let Ok(meta) = fs::metadata(&full) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let created_date = meta
            .created()
            .ok()
            .map(|t| {
                let dt: DateTime<Local> = t.into();
                dt.format("%-m/%-d/%Y").to_string()
            })
            .unwrap_or_default();
        results.push(UnusedMp3Entry {
            relative_path: rel,
            full_path: full,
            created_date,
            size_bytes: meta.len(),
        });
    }
    results
}

pub fn clean_up_manifest_file(songs_folder: &str) {
    let manifest_path = mp3_manifest_path(songs_folder);
    let Ok(content) = fs::read_to_string(&manifest_path) else {
        return;
    };
    let base = Path::new(songs_folder);
    let kept: Vec<&str> = content
        .lines()
        .filter(|line| {
            let Some((rel, _)) = line.split_once(" | ") else {
                return false;
            };
            let rel = rel.trim();
            !rel.is_empty() && base.join(rel).exists()
        })
        .collect();
    let mut out = kept.join("\r\n");
    if !out.is_empty() {
        out.push_str("\r\n");
    }
    let _ = fs::write(&manifest_path, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_round_trip() {
        let dir = std::env::temp_dir().join(format!("osu_trainer_cfg_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let mut profiles = default_profiles();
        profiles[0].name = "DT 1.3x".to_string();
        profiles[0].bpm_multiplier = 1.3;
        profiles[0].ar_is_locked = true;
        profiles[0].locked_ar = 9.7;
        profiles[0].change_pitch = true;
        profiles[2].bpm_is_locked = true;
        profiles[2].locked_bpm = 240;

        save_profiles(&dir, &profiles).unwrap();
        let loaded = load_profiles(&dir);
        assert_eq!(profiles, loaded);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrate_legacy_config_copies_only_missing() {
        let root = std::env::temp_dir().join(format!("osu_trainer_mig_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let old = root.join("old");
        let new = root.join("new");
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&new).unwrap();
        fs::write(old.join(SETTINGS_FILE), r#"{"songs_folder":"legacy"}"#).unwrap();
        fs::write(old.join(USER_PROFILES_FILE), "legacy-profiles").unwrap();
        fs::write(new.join(USER_PROFILES_FILE), "keep-existing").unwrap();

        migrate_legacy_config_if_needed(&old, &new);

        assert_eq!(
            fs::read_to_string(new.join(SETTINGS_FILE)).unwrap(),
            r#"{"songs_folder":"legacy"}"#
        );
        assert_eq!(
            fs::read_to_string(new.join(USER_PROFILES_FILE)).unwrap(),
            "keep-existing"
        );
        let _ = fs::remove_dir_all(&root);
    }
}

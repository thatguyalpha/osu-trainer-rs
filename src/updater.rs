use crossbeam_channel::{Receiver, Sender, unbounded};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/thatguyalpha/osu-trainer-rs/releases/latest";
const STARTUP_CHECK_DELAY: Duration = Duration::from_secs(2);
const POLL_INTERVAL: Duration = Duration::from_secs(2 * 60 * 60);
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const HTTP_API_TIMEOUT: Duration = Duration::from_secs(30);
const HTTP_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    Installed,
    Portable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    Downloading,
    Downloaded,
    Error,
}

#[derive(Debug, Clone)]
pub struct UpdateStatePayload {
    #[allow(dead_code)]
    pub mode: InstallMode,
    pub status: UpdateStatus,
    pub available_version: Option<String>,
    pub download_percent: Option<u8>,
    pub error_message: Option<String>,
    staged_path: Option<PathBuf>,
}

impl UpdateStatePayload {
    fn idle(mode: InstallMode) -> Self {
        Self {
            mode,
            status: UpdateStatus::Idle,
            available_version: None,
            download_percent: None,
            error_message: None,
            staged_path: None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct GitHubReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<GitHubReleaseAsset>,
}

#[derive(Debug, Clone)]
struct FoundUpdate {
    version: String,
    url: String,
    expected_sha256: Option<String>,
}

pub struct Updater {
    enabled: Arc<AtomicBool>,
    mode: InstallMode,
    current_state: UpdateStatePayload,
}

impl Updater {
    pub fn start(enabled: bool) -> (Self, Receiver<UpdateStatePayload>) {
        let mode = detect_install_mode();
        let enabled_flag = Arc::new(AtomicBool::new(enabled));
        let (tx, rx) = unbounded();
        let initial = UpdateStatePayload::idle(mode);

        if cfg!(not(debug_assertions)) {
            let flag = enabled_flag.clone();
            let current_version = env!("CARGO_PKG_VERSION").to_string();
            thread::spawn(move || {
                thread::sleep(STARTUP_CHECK_DELAY);
                loop {
                    if flag.load(Ordering::Relaxed) {
                        if let Some(staged_done) =
                            check_and_auto_download(mode, &current_version, &tx)
                        {
                            // Keep waiting on this downloaded update until the user restarts or exits.
                            let _ = staged_done;
                            return;
                        }
                    }
                    thread::sleep(POLL_INTERVAL);
                }
            });
        }

        (
            Self {
                enabled: enabled_flag,
                mode,
                current_state: initial,
            },
            rx,
        )
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn state(&self) -> &UpdateStatePayload {
        &self.current_state
    }

    pub fn apply_event(&mut self, payload: UpdateStatePayload) {
        self.current_state = payload;
    }

    /// Launches the downloaded installer (`/S`) or swaps the portable exe in place directly.
    /// Returns `Ok(())` when the app should exit immediately.
    pub fn apply_and_restart(&mut self) -> Result<(), String> {
        if self.current_state.status != UpdateStatus::Downloaded {
            return Err("No downloaded update is ready to install.".to_string());
        }
        let Some(staged_path) = self.current_state.staged_path.clone() else {
            return Err("Missing downloaded update file.".to_string());
        };

        let res = match self.mode {
            InstallMode::Installed => {
                if !staged_path.exists() {
                    return Err("Downloaded installer is no longer present.".to_string());
                }
                match std::process::Command::new(&staged_path).arg("/S").spawn() {
                    Ok(child) => {
                        allow_set_foreground(child.id());
                        Ok(())
                    }
                    Err(e) => Err(format!("Failed to start installer: {e}")),
                }
            }
            InstallMode::Portable => replace_and_relaunch_portable(&staged_path),
        };

        if let Err(ref msg) = res {
            self.current_state.status = UpdateStatus::Error;
            self.current_state.error_message = Some(msg.clone());
        }
        res
    }
}

pub fn detect_install_mode() -> InstallMode {
    match std::env::current_exe() {
        Ok(exe) if is_installed_exe_path(&exe) => InstallMode::Installed,
        _ => InstallMode::Portable,
    }
}

pub fn is_installed_exe_path(exe_path: &Path) -> bool {
    exe_path
        .parent()
        .map(|dir| dir.join("uninstall.exe").exists())
        .unwrap_or(false)
}

fn portable_artifact_paths(exe_path: &Path) -> Option<(PathBuf, PathBuf)> {
    let file_name = exe_path.file_name()?.to_string_lossy();
    let parent = exe_path.parent()?;
    Some((
        parent.join(format!("{file_name}.new")),
        parent.join(format!("{file_name}.old")),
    ))
}

pub fn cleanup_portable_update_artifacts() {
    if let Ok(exe_path) = std::env::current_exe() {
        if is_installed_exe_path(&exe_path) {
            return;
        }
        if let Some((new_path, old_path)) = portable_artifact_paths(&exe_path) {
            let _ = std::fs::remove_file(&new_path);
            for _ in 0..10 {
                if !old_path.exists() || std::fs::remove_file(&old_path).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

#[cfg(windows)]
fn allow_set_foreground(pid: u32) {
    unsafe {
        let _ = windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid);
    }
}

#[cfg(not(windows))]
fn allow_set_foreground(_pid: u32) {}

fn user_agent() -> &'static str {
    concat!("osu-trainer-rs/", env!("CARGO_PKG_VERSION"))
}

fn make_agent(timeout: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_connect(Some(HTTP_CONNECT_TIMEOUT))
        .timeout_global(Some(timeout))
        .user_agent(user_agent())
        .build();
    config.into()
}

/// Checks for a newer GitHub release and immediately downloads + SHA-256 verifies it.
/// Returns `Some(staged_path)` when a download finishes cleanly.
fn check_and_auto_download(
    mode: InstallMode,
    current_version: &str,
    tx: &Sender<UpdateStatePayload>,
) -> Option<PathBuf> {
    let _ = tx.send(UpdateStatePayload {
        mode,
        status: UpdateStatus::Checking,
        available_version: None,
        download_percent: None,
        error_message: None,
        staged_path: None,
    });

    let found = match check_manifest(mode, current_version) {
        Ok(Some(f)) => f,
        Ok(None) | Err(_) => {
            let _ = tx.send(UpdateStatePayload::idle(mode));
            return None;
        }
    };

    let _ = tx.send(UpdateStatePayload {
        mode,
        status: UpdateStatus::Downloading,
        available_version: Some(found.version.clone()),
        download_percent: Some(0),
        error_message: None,
        staged_path: None,
    });

    let dest = match mode {
        InstallMode::Installed => std::env::temp_dir().join("osu-trainer-update-setup.exe"),
        InstallMode::Portable => {
            let Ok(exe_path) = std::env::current_exe() else {
                let _ = tx.send(UpdateStatePayload::idle(mode));
                return None;
            };
            let Some((new_path, _)) = portable_artifact_paths(&exe_path) else {
                let _ = tx.send(UpdateStatePayload::idle(mode));
                return None;
            };
            new_path
        }
    };

    match download_verified_file(
        &found.url,
        &dest,
        found.expected_sha256.as_deref(),
        mode,
        &found.version,
        tx,
    ) {
        Ok(()) => {
            let _ = tx.send(UpdateStatePayload {
                mode,
                status: UpdateStatus::Downloaded,
                available_version: Some(found.version),
                download_percent: Some(100),
                error_message: None,
                staged_path: Some(dest.clone()),
            });
            Some(dest)
        }
        Err(_) => {
            let _ = tx.send(UpdateStatePayload::idle(mode));
            None
        }
    }
}

fn check_manifest(mode: InstallMode, current_version: &str) -> Result<Option<FoundUpdate>, String> {
    let agent = make_agent(HTTP_API_TIMEOUT);
    let mut resp = agent
        .get(LATEST_RELEASE_API_URL)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Update check failed: {e}"))?;

    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("Failed reading release metadata: {e}"))?;
    let release: GitHubRelease =
        serde_json::from_str(&body).map_err(|e| format!("Invalid release metadata: {e}"))?;
    select_update_from_release(mode, current_version, &release)
}

fn download_verified_file(
    url: &str,
    dest: &Path,
    expected_sha256: Option<&str>,
    mode: InstallMode,
    version: &str,
    tx: &Sender<UpdateStatePayload>,
) -> Result<(), String> {
    let agent = make_agent(HTTP_DOWNLOAD_TIMEOUT);
    let mut resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    let total_len = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&n| n > 0);

    let _ = std::fs::remove_file(dest);
    let mut file =
        std::fs::File::create(dest).map_err(|e| format!("Failed creating staging file: {e}"))?;

    let mut hasher = Sha256::new();
    let mut reader = resp.body_mut().as_reader();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_pct: u8 = 0;

    let stream_res: Result<(), String> = (|| {
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("Download interrupted: {e}"))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("Failed writing update file: {e}"))?;
            hasher.update(&buf[..n]);
            downloaded += n as u64;

            if let Some(total) = total_len {
                let pct = ((downloaded.saturating_mul(100)) / total).min(100) as u8;
                if pct != last_pct {
                    last_pct = pct;
                    let _ = tx.send(UpdateStatePayload {
                        mode,
                        status: UpdateStatus::Downloading,
                        available_version: Some(version.to_string()),
                        download_percent: Some(pct),
                        error_message: None,
                        staged_path: None,
                    });
                }
            }
        }
        file.flush()
            .map_err(|e| format!("Failed flushing update file: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("Failed syncing update file: {e}"))?;
        Ok(())
    })();

    drop(file);
    if let Err(err) = stream_res {
        let _ = std::fs::remove_file(dest);
        return Err(err);
    }

    if let Some(expected_sha) = expected_sha256 {
        let actual_sha = format_sha256_hex(&hasher.finalize());
        if actual_sha != expected_sha {
            let _ = std::fs::remove_file(dest);
            return Err("Downloaded file failed SHA-256 verification.".to_string());
        }
    }

    Ok(())
}

fn replace_and_relaunch_portable(staged_path: &Path) -> Result<(), String> {
    if !staged_path.exists() {
        return Err("Staged executable no longer exists.".to_string());
    }
    let exe_path =
        std::env::current_exe().map_err(|e| format!("Failed to locate executable: {e}"))?;
    let (_, old_path) = portable_artifact_paths(&exe_path)
        .ok_or_else(|| "Failed to resolve backup executable path.".to_string())?;

    if old_path.exists() {
        let _ = std::fs::remove_file(&old_path);
    }

    std::fs::rename(&exe_path, &old_path)
        .map_err(|e| format!("Failed to move running executable: {e}"))?;

    if let Err(e) = std::fs::rename(staged_path, &exe_path) {
        let _ = std::fs::rename(&old_path, &exe_path);
        return Err(format!("Failed to place updated executable: {e}"));
    }

    match std::process::Command::new(&exe_path).spawn() {
        Ok(child) => {
            allow_set_foreground(child.id());
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::rename(&exe_path, staged_path);
            let _ = std::fs::rename(&old_path, &exe_path);
            Err(format!("Failed to launch updated executable: {e}"))
        }
    }
}

pub fn parse_remote_version(raw: &str) -> Result<semver::Version, String> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    semver::Version::parse(trimmed).map_err(|e| format!("Invalid version '{raw}': {e}"))
}

pub fn is_newer_version(current: &str, remote: &str) -> Result<Option<String>, String> {
    let cur = parse_remote_version(current)?;
    let rem = parse_remote_version(remote)?;
    if rem > cur {
        Ok(Some(rem.to_string()))
    } else {
        Ok(None)
    }
}

pub fn parse_sha256_digest(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix("sha256:").unwrap_or(trimmed);
    if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

fn format_sha256_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn select_update_from_release(
    mode: InstallMode,
    current_version: &str,
    release: &GitHubRelease,
) -> Result<Option<FoundUpdate>, String> {
    let Some(ver) = is_newer_version(current_version, &release.tag_name)? else {
        return Ok(None);
    };

    let asset = match mode {
        InstallMode::Installed => release
            .assets
            .iter()
            .find(|a| a.name.ends_with("-setup.exe"))
            .ok_or_else(|| "Missing Windows installer asset in release".to_string())?,
        InstallMode::Portable => release
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("osu-trainer-rs.exe"))
            .ok_or_else(|| "Missing osu-trainer-rs.exe asset in release".to_string())?,
    };

    Ok(Some(FoundUpdate {
        version: ver,
        url: asset.browser_download_url.clone(),
        expected_sha256: asset.digest.as_deref().and_then(parse_sha256_digest),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_newer_version() {
        assert_eq!(
            is_newer_version("1.8.1", "1.8.2").unwrap(),
            Some("1.8.2".to_string())
        );
        assert_eq!(
            is_newer_version("1.8.1", "v1.9.0").unwrap(),
            Some("1.9.0".to_string())
        );
        assert_eq!(is_newer_version("1.8.1", "1.8.1").unwrap(), None);
        assert_eq!(is_newer_version("1.9.0", "1.8.9").unwrap(), None);
    }

    #[test]
    fn test_parse_sha256_digest() {
        let hash = "a".repeat(64);
        assert_eq!(
            parse_sha256_digest(&format!("sha256:{hash}")),
            Some(hash.clone())
        );
        assert_eq!(
            parse_sha256_digest(&format!("  {} \r\n", hash.to_uppercase())),
            Some(hash)
        );
        assert_eq!(parse_sha256_digest("not-a-hash"), None);
    }

    #[test]
    fn test_select_update_from_release() {
        let release = GitHubRelease {
            tag_name: "v1.8.2".to_string(),
            assets: vec![
                GitHubReleaseAsset {
                    name: "osu-trainer-rs.exe".to_string(),
                    browser_download_url: "https://example.com/osu-trainer-rs.exe".to_string(),
                    digest: Some(format!("sha256:{}", "b".repeat(64))),
                },
                GitHubReleaseAsset {
                    name: "osu-trainer-rs_1.8.2_x64-setup.exe".to_string(),
                    browser_download_url: "https://example.com/setup.exe".to_string(),
                    digest: Some(format!("sha256:{}", "c".repeat(64))),
                },
            ],
        };

        let installed = select_update_from_release(InstallMode::Installed, "1.8.1", &release)
            .unwrap()
            .unwrap();
        assert_eq!(installed.version, "1.8.2");
        assert_eq!(installed.url, "https://example.com/setup.exe");
        assert_eq!(installed.expected_sha256, Some("c".repeat(64)));

        let portable = select_update_from_release(InstallMode::Portable, "1.8.1", &release)
            .unwrap()
            .unwrap();
        assert_eq!(portable.version, "1.8.2");
        assert_eq!(portable.url, "https://example.com/osu-trainer-rs.exe");
        assert_eq!(portable.expected_sha256, Some("b".repeat(64)));

        assert!(
            select_update_from_release(InstallMode::Portable, "1.8.2", &release)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn test_is_installed_exe_path() {
        let dir = std::env::temp_dir().join(format!(
            "osu_trainer_updater_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("osu-trainer.exe");
        std::fs::write(&exe, b"stub").unwrap();
        assert!(!is_installed_exe_path(&exe));

        std::fs::write(dir.join("uninstall.exe"), b"stub").unwrap();
        assert!(is_installed_exe_path(&exe));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

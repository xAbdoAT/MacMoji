use crate::storage::save_config;
use crate::AppState;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES_API_URL: &str = "https://api.github.com/repos/xAbdoAT/MacMoji/releases/latest";
pub const AUTO_CHECK_INTERVAL_SECS: u64 = 3600;
pub const OPEN_CHECK_INTERVAL_SECS: u64 = 6 * 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CheckMode {
    ManualForce,
    BackgroundPeriodic,
    BackgroundOnOpen,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateStatus {
    pub current_version: String,
    pub update_available: bool,
    pub latest_version: Option<String>,
    pub latest_tag: Option<String>,
    pub release_notes: Option<String>,
    pub asset_name: Option<String>,
    pub download_url: Option<String>,
    pub asset_sha256: Option<String>,
    pub asset_size_mb: Option<f64>,
    pub checked: bool,
    pub error: Option<String>,
    pub busy: bool,
}

impl Default for AppUpdateStatus {
    fn default() -> Self {
        Self {
            current_version: CURRENT_VERSION.to_string(),
            update_available: false,
            latest_version: None,
            latest_tag: None,
            release_notes: None,
            asset_name: None,
            download_url: None,
            asset_sha256: None,
            asset_size_mb: None,
            checked: false,
            error: None,
            busy: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateProgress {
    pub stage: String, // "downloading" | "verifying" | "installing" | "error"
    pub percent: f64,
    pub downloaded_mb: f64,
    pub total_mb: f64,
    pub message: String,
}

fn emit_progress(
    app: &AppHandle,
    stage: &str,
    percent: f64,
    downloaded_mb: f64,
    total_mb: f64,
    message: impl Into<String>,
) {
    let _ = app.emit(
        "app-update-progress",
        AppUpdateProgress {
            stage: stage.to_string(),
            percent,
            downloaded_mb,
            total_mb,
            message: message.into(),
        },
    );
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

fn is_newer_version(latest_tag: &str, current_version: &str) -> bool {
    match (parse_semver(latest_tag), parse_semver(current_version)) {
        (Some(lat), Some(cur)) => lat > cur,
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstallKind {
    Nsis,
    Msi,
}

fn current_install_kind() -> InstallKind {
    if crate::win_native::detect_msi_install() {
        InstallKind::Msi
    } else {
        InstallKind::Nsis
    }
}

fn pick_installer_asset(assets: &[GhAsset], kind: InstallKind) -> Option<&GhAsset> {
    match kind {
        InstallKind::Msi => assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".msi") && n.contains("x64")
            })
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".msi"))
            }),
        InstallKind::Nsis => assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with("-setup.exe") && n.contains("x64")
            })
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
            }),
    }
}

fn fetch_latest_app_release() -> Result<AppUpdateStatus, (bool, String)> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(format!(
            "MacMoji/{} (https://github.com/xAbdoAT/MacMoji)",
            CURRENT_VERSION
        ))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| (false, format!("Network error: {}", e)))?;

    let resp = client
        .get(RELEASES_API_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| (false, format!("Connection failed: {}", e)))?;

    if resp.status().as_u16() == 404 {
        return Err((true, "No releases published yet".to_string()));
    }
    if !resp.status().is_success() {
        return Err((
            false,
            format!("GitHub API returned status {}", resp.status()),
        ));
    }

    let rel: GhRelease = resp
        .json()
        .map_err(|e| (false, format!("Invalid release metadata: {}", e)))?;

    if rel.prerelease {
        return Ok(AppUpdateStatus {
            checked: true,
            ..Default::default()
        });
    }

    let newer = is_newer_version(&rel.tag_name, CURRENT_VERSION);
    let asset = pick_installer_asset(&rel.assets, current_install_kind());
    let latest_ver = rel.tag_name.trim_start_matches(['v', 'V']).to_string();
    let notes = rel.body.trim().to_string();

    Ok(AppUpdateStatus {
        current_version: CURRENT_VERSION.to_string(),
        update_available: newer && asset.is_some(),
        latest_version: Some(latest_ver),
        latest_tag: Some(rel.tag_name),
        release_notes: if notes.is_empty() { None } else { Some(notes) },
        asset_name: asset.map(|a| a.name.clone()),
        download_url: asset.map(|a| a.browser_download_url.clone()),
        asset_sha256: asset.and_then(|a| {
            a.digest
                .as_deref()
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(|s| s.to_lowercase())
        }),
        asset_size_mb: asset.map(|a| ((a.size as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0),
        checked: true,
        error: None,
        busy: false,
    })
}

pub fn get_cached_status(app: &AppHandle) -> AppUpdateStatus {
    let st = app.state::<AppState>();
    let mut s = st.app_update.lock().unwrap().clone();
    s.busy = st.update_busy.load(std::sync::atomic::Ordering::SeqCst);
    s
}

fn is_check_stale(last_check: u64, already_checked: bool, now: u64) -> bool {
    !already_checked || now.saturating_sub(last_check) >= AUTO_CHECK_INTERVAL_SECS
}

fn is_open_check_due(last_success: u64, now: u64) -> bool {
    last_success == 0 || now.saturating_sub(last_success) > OPEN_CHECK_INTERVAL_SECS
}

fn apply_background_check_error(
    mut prev: AppUpdateStatus,
    not_found: bool,
    busy: bool,
) -> AppUpdateStatus {
    prev.error = None;
    prev.busy = busy;
    if not_found {
        prev.checked = true;
    }
    prev
}

fn should_notify_for_version(
    notify_enabled: bool,
    update_available: bool,
    latest_version: Option<&str>,
    last_notified: Option<&str>,
) -> bool {
    notify_enabled
        && update_available
        && matches!(latest_version, Some(ver) if !ver.is_empty() && last_notified != Some(ver))
}

fn refresh_update_status(
    app: &AppHandle,
    mode: CheckMode,
    allow_os_toast: bool,
) -> AppUpdateStatus {
    let st = app.state::<AppState>();
    if mode != CheckMode::ManualForce {
        let (auto_enabled, last_check, already_checked) = {
            let cfg = st.config.lock().unwrap();
            let cached = st.app_update.lock().unwrap().checked;
            (cfg.auto_check_updates, cfg.last_update_check, cached)
        };
        let now = now_unix_secs();
        let due = match mode {
            CheckMode::ManualForce => true,
            CheckMode::BackgroundPeriodic => is_check_stale(last_check, already_checked, now),
            CheckMode::BackgroundOnOpen => is_open_check_due(last_check, now),
        };
        if !auto_enabled || !due {
            return get_cached_status(app);
        }
    }

    let next_status = match fetch_latest_app_release() {
        Ok(mut s) => {
            s.busy = st.update_busy.load(std::sync::atomic::Ordering::SeqCst);
            let mut cfg = st.config.lock().unwrap();
            cfg.last_update_check = now_unix_secs();
            save_config(&cfg);
            s
        }
        Err((not_found, msg)) => {
            let busy = st.update_busy.load(std::sync::atomic::Ordering::SeqCst);
            if mode == CheckMode::ManualForce {
                AppUpdateStatus {
                    checked: true,
                    error: Some(msg),
                    busy,
                    ..Default::default()
                }
            } else {
                let prev = st.app_update.lock().unwrap().clone();
                apply_background_check_error(prev, not_found, busy)
            }
        }
    };

    {
        let mut guard = st.app_update.lock().unwrap();
        *guard = next_status.clone();
    }

    crate::sync_tray_update_indicator(app);
    let _ = app.emit("app-update-status", next_status.clone());

    let (notify_enabled, app_icon, last_notified) = {
        let cfg = st.config.lock().unwrap();
        (
            cfg.notify_on_update,
            cfg.app_icon.clone(),
            cfg.last_notified_version.clone(),
        )
    };
    if should_notify_for_version(
        notify_enabled,
        next_status.update_available,
        next_status.latest_version.as_deref(),
        last_notified.as_deref(),
    ) {
        if let Some(ver) = next_status.latest_version.as_deref() {
            let _ = app.emit("app-update-available", next_status.clone());
            let notified = if allow_os_toast {
                crate::win_native::show_update_toast_notification(app, ver, &app_icon)
            } else {
                true
            };
            if notified {
                let mut cfg = st.config.lock().unwrap();
                cfg.last_notified_version = Some(ver.to_string());
                save_config(&cfg);
            }
        }
    }

    next_status
}

fn run_check_with_lock(app: &AppHandle, mode: CheckMode) -> AppUpdateStatus {
    let st = app.state::<AppState>();
    if st.update_busy.load(std::sync::atomic::Ordering::SeqCst) {
        return get_cached_status(app);
    }
    let force = mode == CheckMode::ManualForce;
    let _check_guard = if force {
        match st.check_lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        }
    } else if let Ok(g) = st.check_lock.try_lock() {
        g
    } else {
        return get_cached_status(app);
    };

    refresh_update_status(app, mode, !force)
}

pub fn check_for_updates(app: &AppHandle, force: bool) -> AppUpdateStatus {
    let mode = if force {
        CheckMode::ManualForce
    } else {
        CheckMode::BackgroundPeriodic
    };
    run_check_with_lock(app, mode)
}

pub fn maybe_check_updates_on_open(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.update_busy.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let (auto_enabled, last_check) = {
        let cfg = st.config.lock().unwrap();
        (cfg.auto_check_updates, cfg.last_update_check)
    };
    if auto_enabled && is_open_check_due(last_check, now_unix_secs()) {
        let handle = app.clone();
        std::thread::spawn(move || {
            let _ = run_check_with_lock(&handle, CheckMode::BackgroundOnOpen);
        });
    }
}

pub fn download_and_install(app: AppHandle) {
    let st = app.state::<AppState>();
    if st
        .update_busy
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }

    struct BusyReset<'a>(&'a AppHandle);
    impl<'a> Drop for BusyReset<'a> {
        fn drop(&mut self) {
            self.0
                .state::<AppState>()
                .update_busy
                .store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let _reset = BusyReset(&app);

    // Refresh release metadata directly while holding update_busy so cached status never installs an older release
    let mut status = refresh_update_status(&app, CheckMode::ManualForce, false);
    status.busy = true;
    if let Some(err) = &status.error {
        emit_progress(&app, "error", 0.0, 0.0, 0.0, err);
        return;
    }
    if !status.update_available {
        emit_progress(
            &app,
            "error",
            0.0,
            0.0,
            0.0,
            "MacMoji is already up to date",
        );
        return;
    }

    let (Some(url), Some(asset_name), Some(expected_sha)) = (
        status.download_url.clone(),
        status.asset_name.clone(),
        status.asset_sha256.clone(),
    ) else {
        let msg = if status.download_url.is_none() {
            "No compatible installer asset found for this release"
        } else {
            "Release asset is missing SHA-256 checksum — update aborted"
        };
        emit_progress(&app, "error", 0.0, 0.0, 0.0, msg);
        return;
    };

    let client = match reqwest::blocking::Client::builder()
        .user_agent(format!("MacMoji/{}", CURRENT_VERSION))
        .timeout(Duration::from_secs(300))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            emit_progress(&app, "error", 0.0, 0.0, 0.0, format!("Client error: {}", e));
            return;
        }
    };

    let mut resp = match client.get(&url).send() {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            emit_progress(
                &app,
                "error",
                0.0,
                0.0,
                0.0,
                format!("Download HTTP {}", r.status()),
            );
            return;
        }
        Err(e) => {
            emit_progress(
                &app,
                "error",
                0.0,
                0.0,
                0.0,
                format!("Download error: {}", e),
            );
            return;
        }
    };

    let total_bytes = resp.content_length().unwrap_or(2_500_000).max(1);
    let total_mb = total_bytes as f64 / (1024.0 * 1024.0);

    let update_dir = std::env::temp_dir().join("MacMojiUpdate");
    let _ = fs::create_dir_all(&update_dir);
    let part_path = update_dir.join(format!("{}.part", asset_name));
    let final_path = update_dir.join(&asset_name);

    let mut out = match File::create(&part_path) {
        Ok(f) => f,
        Err(e) => {
            emit_progress(
                &app,
                "error",
                0.0,
                0.0,
                total_mb,
                format!("Write error: {}", e),
            );
            return;
        }
    };

    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();

    emit_progress(
        &app,
        "downloading",
        0.0,
        0.0,
        total_mb,
        "Downloading update...",
    );

    loop {
        match resp.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(e) = out.write_all(&buf[..n]) {
                    let _ = fs::remove_file(&part_path);
                    emit_progress(
                        &app,
                        "error",
                        0.0,
                        0.0,
                        total_mb,
                        format!("Write failed: {}", e),
                    );
                    return;
                }
                hasher.update(&buf[..n]);
                downloaded += n as u64;
                if last_emit.elapsed() >= Duration::from_millis(90) {
                    let pct = ((downloaded as f64 / total_bytes as f64) * 100.0).min(99.0);
                    let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
                    emit_progress(
                        &app,
                        "downloading",
                        pct,
                        dl_mb,
                        total_mb,
                        format!("Downloading {:.1} / {:.1} MB", dl_mb, total_mb),
                    );
                    last_emit = Instant::now();
                }
            }
            Err(e) => {
                let _ = fs::remove_file(&part_path);
                emit_progress(
                    &app,
                    "error",
                    0.0,
                    0.0,
                    total_mb,
                    format!("Stream error: {}", e),
                );
                return;
            }
        }
    }
    let _ = out.flush();
    drop(out);

    let computed_sha: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect();

    emit_progress(
        &app,
        "verifying",
        95.0,
        total_mb,
        total_mb,
        "Verifying SHA-256...",
    );
    if !computed_sha.eq_ignore_ascii_case(&expected_sha) {
        let _ = fs::remove_file(&part_path);
        emit_progress(
            &app,
            "error",
            0.0,
            0.0,
            total_mb,
            "Checksum mismatch — download aborted",
        );
        return;
    }

    let _ = fs::remove_file(&final_path);
    if let Err(e) = fs::rename(&part_path, &final_path) {
        emit_progress(
            &app,
            "error",
            0.0,
            total_mb,
            total_mb,
            format!("Failed to prepare installer: {}", e),
        );
        return;
    }

    emit_progress(
        &app,
        "installing",
        100.0,
        total_mb,
        total_mb,
        "Installing update & restarting...",
    );

    if let Err(e) = launch_silent_updater_and_exit(&app, &final_path) {
        emit_progress(&app, "error", 0.0, total_mb, total_mb, e);
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn build_updater_script(installer_path: &Path, current_exe: &Path) -> String {
    let is_msi = installer_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("msi"))
        .unwrap_or(false);

    let install_cmd = if is_msi {
        format!(
            "msiexec /i \"{}\" /passive /norestart",
            installer_path.to_string_lossy()
        )
    } else {
        format!("\"{}\" /S /UPDATE", installer_path.to_string_lossy())
    };

    // Accept both 0 and 3010 (ERROR_SUCCESS_REBOOT_REQUIRED) as successful MSI completion
    format!(
        "@echo off\r\n\
         timeout /t 2 /nobreak >nul\r\n\
         {}\r\n\
         if %ERRORLEVEL% EQU 0 goto relaunch\r\n\
         if %ERRORLEVEL% EQU 3010 goto relaunch\r\n\
         del \"%~f0\" >nul 2>&1\r\n\
         exit /b 1\r\n\
         :relaunch\r\n\
         start \"\" \"{}\"\r\n\
         del \"%~f0\" >nul 2>&1\r\n",
        install_cmd,
        current_exe.to_string_lossy()
    )
}

#[cfg(target_os = "windows")]
fn launch_silent_updater_and_exit(app: &AppHandle, installer_path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let bat_path = installer_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("run_update.cmd");

    let script = build_updater_script(installer_path, &current_exe);
    fs::write(&bat_path, script).map_err(|e| format!("Failed to write updater helper: {}", e))?;

    Command::new("cmd.exe")
        .args(["/C", &bat_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to start installer: {}", e))?;

    crate::win_native::flush_pending_clipboard_restore();
    app.exit(0);
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn launch_silent_updater_and_exit(_app: &AppHandle, _installer_path: &Path) -> Result<(), String> {
    Err("Updates are Windows-only".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_semver_variants() {
        assert_eq!(parse_semver("1.0.0"), Some((1, 0, 0)));
        assert_eq!(parse_semver("v2.3.14"), Some((2, 3, 14)));
        assert_eq!(parse_semver("V1.2-rc1+build"), Some((1, 2, 0)));
        assert_eq!(parse_semver("not-a-version"), None);
    }

    #[test]
    fn compares_versions_accurately() {
        assert!(is_newer_version("v1.0.1", "1.0.0"));
        assert!(is_newer_version("v1.0.10", "1.0.2"));
        assert!(is_newer_version("v2.0.0", "1.9.9"));
        assert!(!is_newer_version("v1.0.0", "1.0.0"));
        assert!(!is_newer_version("v1.0.0", "1.0.1"));
        assert!(!is_newer_version("macos-26", "1.0.0"));
    }

    #[test]
    fn selects_asset_matching_install_kind() {
        let assets = vec![
            GhAsset {
                name: "MacMoji_1.0.1_x64-setup.exe".into(),
                size: 100,
                digest: Some("sha256:aaa".into()),
                browser_download_url: "https://example.invalid/setup.exe".into(),
            },
            GhAsset {
                name: "MacMoji_1.0.1_x64_en-US.msi".into(),
                size: 200,
                digest: Some("sha256:bbb".into()),
                browser_download_url: "https://example.invalid/app.msi".into(),
            },
        ];

        assert_eq!(
            pick_installer_asset(&assets, InstallKind::Nsis).map(|a| a.name.as_str()),
            Some("MacMoji_1.0.1_x64-setup.exe")
        );
        assert_eq!(
            pick_installer_asset(&assets, InstallKind::Msi).map(|a| a.name.as_str()),
            Some("MacMoji_1.0.1_x64_en-US.msi")
        );
    }

    #[test]
    fn updater_script_supports_msi_norestart_and_3010() {
        let msi_script = build_updater_script(
            Path::new(r"C:\Temp\MacMoji_1.0.3_x64_en-US.msi"),
            Path::new(r"C:\Program Files\MacMoji\macmoji.exe"),
        );
        assert!(msi_script.contains("/passive /norestart"));
        assert!(msi_script.contains("EQU 3010 goto relaunch"));
        assert!(msi_script.contains("start \"\" \"C:\\Program Files\\MacMoji\\macmoji.exe\""));

        let nsis_script = build_updater_script(
            Path::new(r"C:\Temp\MacMoji_1.0.3_x64-setup.exe"),
            Path::new(r"C:\Users\Demo\AppData\Local\MacMoji\macmoji.exe"),
        );
        assert!(nsis_script.contains("/S /UPDATE"));
    }

    #[test]
    fn check_staleness_respects_hourly_cadence() {
        let base = 1_700_000_000;
        assert!(is_check_stale(base, false, base + 10));
        assert!(!is_check_stale(base, true, base + 3599));
        assert!(is_check_stale(base, true, base + 3600));
        assert!(is_check_stale(base, true, base + 7200));
    }

    #[test]
    fn open_check_throttles_until_over_six_hours_since_last_success() {
        let base = 1_700_000_000;
        assert!(is_open_check_due(0, base));
        assert!(!is_open_check_due(base, base + 3600));
        assert!(!is_open_check_due(base, base + OPEN_CHECK_INTERVAL_SECS));
        assert!(is_open_check_due(base, base + OPEN_CHECK_INTERVAL_SECS + 1));
        assert!(!is_open_check_due(base + 120, base));
    }

    #[test]
    fn background_errors_stay_silent_and_preserve_prior_state() {
        let prior = AppUpdateStatus {
            update_available: true,
            latest_version: Some("1.0.8".into()),
            checked: true,
            error: Some("Stale manual error".into()),
            ..Default::default()
        };
        let preserved = apply_background_check_error(prior, false, true);
        assert!(preserved.update_available);
        assert_eq!(preserved.latest_version.as_deref(), Some("1.0.8"));
        assert!(preserved.checked);
        assert_eq!(preserved.error, None);
        assert!(preserved.busy);

        let empty = AppUpdateStatus::default();
        let never_checked = apply_background_check_error(empty.clone(), false, false);
        assert!(!never_checked.checked);
        assert_eq!(never_checked.error, None);
        assert!(!never_checked.update_available);

        let not_found = apply_background_check_error(empty, true, false);
        assert!(not_found.checked);
        assert_eq!(not_found.error, None);
    }

    #[test]
    fn notifies_at_most_once_per_version_when_enabled() {
        assert!(should_notify_for_version(true, true, Some("1.0.4"), None));
        assert!(!should_notify_for_version(
            true,
            true,
            Some("1.0.4"),
            Some("1.0.4")
        ));
        assert!(should_notify_for_version(
            true,
            true,
            Some("1.0.5"),
            Some("1.0.4")
        ));
        assert!(!should_notify_for_version(false, true, Some("1.0.5"), None));
        assert!(!should_notify_for_version(true, false, Some("1.0.4"), None));
    }
}

use crate::font_engine::FontEngine;
use crate::storage::{data_dir, save_config};
use crate::win_native;
use crate::AppState;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const RELEASES_API_URL: &str =
    "https://api.github.com/repos/samuelngs/apple-emoji-ttf/releases/latest";
const ASSET_NAME: &str = "AppleColorEmoji-Windows.ttf";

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
    name: String,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontPackStatus {
    pub installed: bool,
    pub system_applied: bool,
    pub installed_tag: Option<String>,
    pub latest_tag: Option<String>,
    pub latest_name: Option<String>,
    pub latest_size_mb: Option<f64>,
    pub update_available: bool,
    pub pending_restart: bool,
    pub busy: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontPackProgress {
    pub stage: String, // "fetching" | "downloading" | "installing" | "indexing" | "done" | "error"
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
        "font-pack-progress",
        FontPackProgress {
            stage: stage.to_string(),
            percent,
            downloaded_mb,
            total_mb,
            message: message.into(),
        },
    );
}

struct LatestAssetInfo {
    tag: String,
    display_name: String,
    size: u64,
    sha256: Option<String>,
    url: String,
}

fn fetch_latest_release() -> Result<LatestAssetInfo, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("MacMoji/1.0 (https://github.com/xAbdoAT/MacMoji)")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("Network init failed: {}", e))?;

    let resp = client
        .get(RELEASES_API_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("GitHub API request failed: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API returned status {}", resp.status()));
    }

    let rel: GhRelease = resp
        .json()
        .map_err(|e| format!("Failed to parse release metadata: {}", e))?;

    let asset = rel
        .assets
        .into_iter()
        .find(|a| a.name.eq_ignore_ascii_case(ASSET_NAME))
        .ok_or_else(|| format!("{} not found in latest release", ASSET_NAME))?;

    let display_name = if rel.name.trim().is_empty() {
        rel.tag_name.clone()
    } else {
        rel.name
    };

    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(|s| s.to_lowercase());

    Ok(LatestAssetInfo {
        tag: rel.tag_name,
        display_name,
        size: asset.size,
        sha256,
        url: asset.browser_download_url,
    })
}

fn compute_file_sha256(path: &Path) -> Option<(u64, String)> {
    let meta = fs::metadata(path).ok()?;
    let size = meta.len();
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
    Some((size, hex))
}

fn active_font_file(app: &AppHandle) -> Option<PathBuf> {
    let state = app.state::<AppState>();
    let font_path = state.font.read().unwrap().font_path.clone();
    if let Some(p) = font_path {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let local = FontEngine::local_font_path();
    if local.is_file() {
        return Some(local);
    }
    let sys = PathBuf::from(r"C:\Windows\Fonts\AppleColorEmoji-Windows.ttf");
    if !win_native::is_font_pending_reboot_delete()
        && win_native::is_system_apple_font_active()
        && sys.is_file()
    {
        return Some(sys);
    }
    None
}

pub fn get_local_status(app: &AppHandle) -> FontPackStatus {
    let state = app.state::<AppState>();
    let has_hd = state.font.read().unwrap().has_hd_font();
    let system_applied = win_native::is_system_apple_font_active();
    let cfg = {
        let mut guard = state.config.lock().unwrap();
        crate::sync_pending_restart(&mut guard);
        guard.clone()
    };
    let busy = state.font_busy.load(std::sync::atomic::Ordering::SeqCst);

    FontPackStatus {
        installed: has_hd || system_applied || FontEngine::local_font_path().is_file(),
        system_applied,
        installed_tag: cfg.installed_font_tag,
        latest_tag: None,
        latest_name: None,
        latest_size_mb: None,
        update_available: false,
        pending_restart: cfg.pending_restart,
        busy,
    }
}

pub fn check_status_with_remote(app: &AppHandle) -> FontPackStatus {
    let mut status = get_local_status(app);
    let Ok(latest) = fetch_latest_release() else {
        return status;
    };

    let size_mb = (latest.size as f64) / (1024.0 * 1024.0);
    let mut update_available = false;

    if status.installed {
        // Compute or reuse cached SHA-256 of the currently installed .ttf file
        let mut local_hash: Option<String> = None;
        if let Some(fpath) = active_font_file(app) {
            let cur_size = fs::metadata(&fpath).map(|m| m.len()).unwrap_or(0);
            let cached = {
                let st = app.state::<AppState>();
                let cfg = st.config.lock().unwrap();
                if cfg.installed_font_size == Some(cur_size) {
                    cfg.installed_font_sha256.clone()
                } else {
                    None
                }
            };
            if let Some(h) = cached {
                local_hash = Some(h);
            } else if let Some((sz, h)) = compute_file_sha256(&fpath) {
                let st = app.state::<AppState>();
                let mut cfg = st.config.lock().unwrap();
                cfg.installed_font_size = Some(sz);
                cfg.installed_font_sha256 = Some(h.clone());
                save_config(&cfg);
                local_hash = Some(h);
            }
        }

        if let (Some(l_sha), Some(r_sha)) = (&local_hash, &latest.sha256) {
            if l_sha.eq_ignore_ascii_case(r_sha) {
                // Exact match with latest release! Stamp tag if missing and suppress update button
                if status.installed_tag.as_deref() != Some(latest.tag.as_str()) {
                    let st = app.state::<AppState>();
                    let mut cfg = st.config.lock().unwrap();
                    cfg.installed_font_tag = Some(latest.tag.clone());
                    save_config(&cfg);
                    status.installed_tag = Some(latest.tag.clone());
                }
                update_available = false;
            } else {
                update_available = true;
            }
        } else {
            // Fallback to tag comparison if GitHub digest is unavailable
            update_available = match &status.installed_tag {
                Some(cur) => cur != &latest.tag,
                None => false,
            };
        }
    }

    status.latest_tag = Some(latest.tag);
    status.latest_name = Some(latest.display_name);
    status.latest_size_mb = Some((size_mb * 10.0).round() / 10.0);
    status.update_available = update_available;
    status
}

pub fn run_install_pack(app: AppHandle) {
    let state = app.state::<AppState>();
    if state
        .font_busy
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }

    struct BusyReset<'a>(&'a AppHandle);
    impl<'a> Drop for BusyReset<'a> {
        fn drop(&mut self) {
            self.0
                .state::<AppState>()
                .font_busy
                .store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
    let _reset = BusyReset(&app);

    emit_progress(
        &app,
        "fetching",
        0.0,
        0.0,
        0.0,
        "Checking latest macOS emoji release...",
    );

    let latest = match fetch_latest_release() {
        Ok(v) => v,
        Err(e) => {
            emit_progress(&app, "error", 0.0, 0.0, 0.0, e);
            return;
        }
    };

    let Some(expected_sha) = latest.sha256.clone() else {
        emit_progress(
            &app,
            "error",
            0.0,
            0.0,
            0.0,
            "Release metadata is missing SHA-256 checksum — install aborted",
        );
        return;
    };

    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let part_path = dir.join("AppleColorEmoji-Windows.ttf.part");
    let final_local = FontEngine::local_font_path();

    let client = match reqwest::blocking::Client::builder()
        .user_agent("MacMoji (https://github.com/xAbdoAT/MacMoji)")
        .timeout(Duration::from_secs(600))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            emit_progress(&app, "error", 0.0, 0.0, 0.0, format!("Client error: {}", e));
            return;
        }
    };

    let mut resp = match client.get(&latest.url).send() {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            emit_progress(
                &app,
                "error",
                0.0,
                0.0,
                0.0,
                format!("Download failed with HTTP {}", r.status()),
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

    let total_bytes = resp.content_length().unwrap_or(latest.size).max(1);
    let total_mb = total_bytes as f64 / (1024.0 * 1024.0);

    let mut out = match File::create(&part_path) {
        Ok(f) => f,
        Err(e) => {
            emit_progress(
                &app,
                "error",
                0.0,
                0.0,
                total_mb,
                format!("Disk write error: {}", e),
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
        format!("Downloading {}...", latest.display_name),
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
                    let pct = ((downloaded as f64 / total_bytes as f64) * 100.0).min(99.5);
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
                    format!("Stream interrupted: {}", e),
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
        90.0,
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
            "SHA-256 checksum mismatch — download discarded",
        );
        return;
    }

    let _ = fs::remove_file(&final_local);
    if let Err(e) = fs::rename(&part_path, &final_local) {
        emit_progress(
            &app,
            "error",
            0.0,
            total_mb,
            total_mb,
            format!("Failed to save font: {}", e),
        );
        return;
    }

    emit_progress(
        &app,
        "installing",
        92.0,
        total_mb,
        total_mb,
        "Installing as Windows default emoji font...",
    );

    let sys_applied = win_native::install_system_font_elevated(&final_local).is_ok();

    emit_progress(
        &app,
        "indexing",
        96.0,
        total_mb,
        total_mb,
        "Preparing crisp HD emoji textures...",
    );

    let _ = fs::remove_file(FontEngine::pak_cache_path());
    let fresh = Arc::new(FontEngine::load());
    {
        let st = app.state::<AppState>();
        if let Ok(mut guard) = st.font.write() {
            *guard = fresh;
        }
        let mut cfg = st.config.lock().unwrap();
        cfg.installed_font_tag = Some(latest.tag.clone());
        cfg.installed_font_sha256 = Some(computed_sha);
        cfg.installed_font_size = Some(downloaded);
        cfg.pending_restart = sys_applied;
        save_config(&cfg);
    }
    if sys_applied {
        win_native::mark_pending_restart_session();
    } else {
        win_native::clear_pending_restart_session();
    }

    let _ = app.emit("font-reloaded", ());
    let msg = if sys_applied {
        format!(
            "Installed {} — restart Windows to apply system-wide",
            latest.tag
        )
    } else {
        format!("Installed {} locally for MacMoji", latest.tag)
    };
    emit_progress(&app, "done", 100.0, total_mb, total_mb, msg);
}

pub fn run_uninstall_pack(app: AppHandle) -> Result<bool, String> {
    let was_system = win_native::is_system_apple_font_active();
    let sys_ttf = Path::new(r"C:\Windows\Fonts\AppleColorEmoji-Windows.ttf");
    if was_system || sys_ttf.exists() {
        win_native::uninstall_system_font_elevated()?;
    }

    let _ = fs::remove_file(FontEngine::local_font_path());
    let _ = fs::remove_file(FontEngine::pak_cache_path());

    let needs_restart =
        was_system || win_native::is_font_pending_reboot_delete() || sys_ttf.exists();

    let fresh = Arc::new(FontEngine::load());
    {
        let st = app.state::<AppState>();
        if let Ok(mut guard) = st.font.write() {
            *guard = fresh;
        }
        let mut cfg = st.config.lock().unwrap();
        cfg.installed_font_tag = None;
        cfg.installed_font_sha256 = None;
        cfg.installed_font_size = None;
        cfg.pending_restart = needs_restart;
        save_config(&cfg);
    }
    if needs_restart {
        win_native::mark_pending_restart_session();
    } else {
        win_native::clear_pending_restart_session();
    }

    let _ = app.emit("font-reloaded", ());
    Ok(needs_restart)
}

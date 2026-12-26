mod app_updater;
mod clip_history;
mod clip_image;
mod favicon;
mod font_engine;
mod font_pack;
mod hotkey;
mod storage;
mod win_native;

use app_updater::AppUpdateStatus;
use clip_history::{
    add_text_entry, classify_clipboard_text, clear_non_favorite_history, clipboard_assets_dir,
    delete_asset_files, format_clipboard_paste_text, is_safe_asset_name, load_clipboard_store,
    now_unix_ms, read_item_asset_bytes, remove_clipboard_item_from_store,
    restore_clipboard_item_in_store, restore_deleted_asset_bytes, save_clipboard_store,
    toggle_favorite_item, toggle_pin_item, write_image_to_store, ClipKind, ClipboardHistoryPayload,
    ClipboardItem, DeletedClipRecord,
};
use font_engine::FontEngine;
use font_pack::FontPackStatus;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use storage::{
    emoji_base_key, load_config, load_recent, load_skin_prefs, migrate_legacy_data_if_needed,
    normalize_selection_mode, remove_recent_item_from_list, restore_recent_item_in_list,
    save_config, save_recent, save_skin_prefs, AppConfig, EmojiCategory, EmojiItem,
};
use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};

pub type TrayBadgeState = (bool, Option<String>, String, String, String);

pub struct AppState {
    pub font: RwLock<Arc<FontEngine>>,
    pub recent: Mutex<Vec<EmojiItem>>,
    pub clipboard_store: Mutex<ClipboardHistoryPayload>,
    pub clipboard_trash: Mutex<Vec<DeletedClipRecord>>,
    pub skin_prefs: Mutex<HashMap<String, String>>,
    pub config: Mutex<AppConfig>,
    pub prev_hwnd: AtomicIsize,
    pub visible: AtomicBool,
    pub active_view: Mutex<String>,
    pub programmatic_move: AtomicBool,
    pub font_busy: AtomicBool,
    pub update_busy: AtomicBool,
    pub app_update: Mutex<AppUpdateStatus>,
    pub check_lock: Mutex<()>,
    pub tray_state: Mutex<Option<TrayBadgeState>>,
    pub active_hotkey: Mutex<Shortcut>,
    pub active_clipboard_hotkey: Mutex<Shortcut>,
    pub hotkey_capturing: AtomicBool,
    pub hotkey_paused: AtomicBool,
    pub action_lock: Mutex<()>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InitialData {
    categories: Vec<EmojiCategory>,
    recent: Vec<EmojiItem>,
    skin_prefs: HashMap<String, String>,
    theme: String,
    app_icon: String,
    win10_blur: bool,
    always_on_top: bool,
    show_preview_bar: bool,
    restore_clipboard: bool,
    default_skin_tone: u8,
    startup_enabled: bool,
    is_win11: bool,
    has_hd_font: bool,
    font_path: Option<String>,
    pending_restart: bool,
    installed_font_tag: Option<String>,
    position_mode: String,
    app_version: String,
    auto_check_updates: bool,
    notify_on_update: bool,
    hotkey: String,
    hotkey_warning: Option<String>,
    hotkey_notice: Option<hotkey::HotkeyNotice>,
    clipboard_hotkey: String,
    clipboard_hotkey_notice: Option<hotkey::HotkeyNotice>,
    clipboard_paused: bool,
    fetch_link_icons: bool,
    clipboard_trailing_space: bool,
    clipboard_history: Vec<ClipboardItem>,
    clipboard_favorites: Vec<ClipboardItem>,
    clipboard_favicons: HashMap<String, String>,
    selection_mode: String,
    is_visible: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PickerShownPayload {
    open_settings: bool,
    view: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelectPayload {
    e: String,
    base: String,
    n: String,
    s: String,
    k: String,
    v: Vec<String>,
    save_skin: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SelectResponse {
    recent: Vec<EmojiItem>,
    skin_prefs: HashMap<String, String>,
}

pub(crate) fn sync_pending_restart(cfg: &mut AppConfig) {
    if cfg.pending_restart && !win_native::has_pending_restart_session() {
        cfg.pending_restart = false;
        save_config(cfg);
    }
}

pub fn cli_elevated_install(path: &str) -> bool {
    win_native::perform_elevated_font_install(std::path::Path::new(path)).is_ok()
}

pub fn cli_elevated_uninstall() -> bool {
    win_native::perform_elevated_font_uninstall().is_ok()
}

pub fn cli_request_uninstall() -> bool {
    win_native::uninstall_system_font_elevated().is_ok()
}

fn build_initial_data(state: &AppState) -> InitialData {
    let font = state.font.read().unwrap().clone();
    let recent: Vec<EmojiItem> = state
        .recent
        .lock()
        .unwrap()
        .iter()
        .filter(|r| font.has_emoji(&r.e))
        .cloned()
        .collect();
    let skin_prefs = state.skin_prefs.lock().unwrap().clone();
    let clip_store = state.clipboard_store.lock().unwrap().clone();
    let config = {
        let mut cfg = state.config.lock().unwrap();
        sync_pending_restart(&mut cfg);
        cfg.clone()
    };

    let clipboard_favicons = if config.fetch_link_icons {
        favicon::cached_favicons_snapshot()
    } else {
        HashMap::new()
    };

    InitialData {
        categories: font.categories.clone(),
        recent,
        skin_prefs,
        theme: config.theme,
        app_icon: config.app_icon,
        win10_blur: config.win10_blur,
        always_on_top: config.always_on_top,
        show_preview_bar: config.show_preview_bar,
        restore_clipboard: config.restore_clipboard,
        default_skin_tone: config.default_skin_tone,
        startup_enabled: win_native::is_startup_enabled(),
        is_win11: win_native::is_windows_11(),
        has_hd_font: font.has_hd_font(),
        font_path: font.font_path.clone(),
        pending_restart: config.pending_restart,
        installed_font_tag: config.installed_font_tag,
        position_mode: config.position_mode,
        app_version: app_updater::CURRENT_VERSION.to_string(),
        auto_check_updates: config.auto_check_updates,
        notify_on_update: config.notify_on_update,
        hotkey_warning: hotkey::parse_loaded_hotkey(&config.hotkey)
            .ok()
            .and_then(|p| hotkey::notice_for_hotkey(p.mods, p.code, &p.canonical))
            .filter(|n| n.level == "error")
            .map(|n| n.message),
        hotkey_notice: hotkey::parse_loaded_hotkey(&config.hotkey)
            .ok()
            .and_then(|p| hotkey::notice_for_hotkey(p.mods, p.code, &p.canonical)),
        hotkey: config.hotkey,
        clipboard_hotkey_notice: hotkey::parse_loaded_hotkey(&config.clipboard_hotkey)
            .ok()
            .and_then(|p| hotkey::notice_for_hotkey(p.mods, p.code, &p.canonical)),
        clipboard_hotkey: config.clipboard_hotkey,
        clipboard_paused: config.clipboard_paused,
        fetch_link_icons: config.fetch_link_icons,
        clipboard_trailing_space: config.clipboard_trailing_space,
        clipboard_history: clip_store.history,
        clipboard_favorites: clip_store.favorites,
        clipboard_favicons,
        selection_mode: normalize_selection_mode(&config.selection_mode).to_string(),
        is_visible: state.visible.load(Ordering::SeqCst),
    }
}

static MEM_GEN: AtomicU64 = AtomicU64::new(0);
static HIDE_GEN: AtomicU64 = AtomicU64::new(0);
static ESC_REGISTERED: AtomicBool = AtomicBool::new(false);

fn escape_shortcut() -> Shortcut {
    Shortcut::new(None, Code::Escape)
}

fn set_escape_shortcut_active(app: &AppHandle, active: bool) {
    let esc = escape_shortcut();
    if active {
        if !ESC_REGISTERED.swap(true, Ordering::SeqCst)
            && app.global_shortcut().register(esc).is_err()
        {
            ESC_REGISTERED.store(false, Ordering::SeqCst);
            let _ = app.emit("escape-shortcut-failed", ());
        }
    } else if ESC_REGISTERED.swap(false, Ordering::SeqCst) {
        let _ = app.global_shortcut().unregister(esc);
    }
}

fn schedule_idle_memory_trim(app: &AppHandle, delay_ms: u64) {
    let gen = MEM_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        if MEM_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        let st = handle.state::<AppState>();
        if st.visible.load(Ordering::SeqCst) {
            return;
        }
        st.font.read().unwrap().clear_png_cache();
        let main_handle = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            let st2 = main_handle.state::<AppState>();
            if !st2.visible.load(Ordering::SeqCst) {
                if let Some(w) = main_handle.get_webview_window("main") {
                    win_native::set_webview_memory_low(&w, true);
                }
            }
        });
    });
}

pub fn show_picker_window(app: &AppHandle, restore_focus_from_shell: bool) {
    show_picker_window_with_view(app, restore_focus_from_shell, false, "emoji");
}

pub fn show_picker_window_with_settings(
    app: &AppHandle,
    restore_focus_from_shell: bool,
    open_settings: bool,
) {
    show_picker_window_with_view(app, restore_focus_from_shell, open_settings, "emoji");
}

pub fn show_picker_window_with_view(
    app: &AppHandle,
    restore_focus_from_shell: bool,
    open_settings: bool,
    view: &str,
) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let state = app.state::<AppState>();

    let target = win_native::get_last_target_hwnd();
    let picker_hwnd = win_native::window_hwnd_isize(&window);
    if target != 0 && target != picker_hwnd {
        state.prev_hwnd.store(target, Ordering::SeqCst);
    }

    let (w, h) = match window.outer_size() {
        Ok(size) => (size.width as i32, size.height as i32),
        Err(_) => (448, 540),
    };

    let (pos_mode, last_x, last_y, win10_blur) = {
        let cfg = state.config.lock().unwrap();
        (
            cfg.position_mode.clone(),
            cfg.last_x,
            cfg.last_y,
            cfg.win10_blur,
        )
    };

    let scale = window.scale_factor().unwrap_or(1.0);
    let is_padded_card = !win_native::is_windows_11() && !win10_blur;
    let edge_margin = if is_padded_card {
        ((6.0 - 14.0) * scale).round() as i32
    } else {
        (6.0 * scale).round() as i32
    };

    let (x, y) = match pos_mode.as_str() {
        "cursor" => win_native::calc_picker_position(w, h).unwrap_or((120, 120)),
        "bottom-right" => {
            win_native::calc_bottom_right_position(w, h, edge_margin).unwrap_or((120, 120))
        }
        _ => match (last_x, last_y) {
            (Some(lx), Some(ly)) => {
                win_native::clamp_position_to_monitor(lx, ly, w, h, edge_margin)
            }
            _ => win_native::calc_bottom_right_position(w, h, edge_margin).unwrap_or((120, 120)),
        },
    };

    MEM_GEN.fetch_add(1, Ordering::SeqCst);
    HIDE_GEN.fetch_add(1, Ordering::SeqCst);
    win_native::set_webview_memory_low(&window, false);

    // Clicking the tray moves foreground to Shell_TrayWnd; return focus to the target before showing
    if restore_focus_from_shell && target != 0 && win_native::is_foreground_shell_or_own() {
        win_native::force_foreground(target);
    }

    let resolved_view = if view == "clipboard" {
        "clipboard"
    } else {
        "emoji"
    };
    *state.active_view.lock().unwrap() = resolved_view.to_string();
    state.programmatic_move.store(true, Ordering::SeqCst);
    state.visible.store(true, Ordering::SeqCst);
    win_native::show_picker_noactivate(&window, x, y);
    state.programmatic_move.store(false, Ordering::SeqCst);
    set_escape_shortcut_active(app, true);
    let _ = app.emit(
        "picker-shown",
        PickerShownPayload {
            open_settings,
            view: resolved_view.to_string(),
        },
    );
    app_updater::maybe_check_updates_on_open(app);
}

pub fn hide_picker_window_immediate(app: &AppHandle) {
    HIDE_GEN.fetch_add(1, Ordering::SeqCst);
    set_escape_shortcut_active(app, false);
    if let Some(window) = app.get_webview_window("main") {
        let state = app.state::<AppState>();
        state.visible.store(false, Ordering::SeqCst);
        win_native::hide_picker_noactivate(&window);
        schedule_idle_memory_trim(app, 15_000);
    }
}

pub fn begin_hide_picker_window(app: &AppHandle) {
    let gen = HIDE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    set_escape_shortcut_active(app, false);
    let state = app.state::<AppState>();
    state.visible.store(false, Ordering::SeqCst);
    let _ = app.emit("picker-prepare-hide", gen);

    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(80));
        if HIDE_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        let st = handle.state::<AppState>();
        if st.visible.load(Ordering::SeqCst) {
            return;
        }
        let main_handle = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            let st2 = main_handle.state::<AppState>();
            if !st2.visible.load(Ordering::SeqCst) && HIDE_GEN.load(Ordering::SeqCst) == gen {
                if let Some(w) = main_handle.get_webview_window("main") {
                    if win_native::is_picker_hwnd_visible(&w) {
                        win_native::hide_picker_noactivate(&w);
                        schedule_idle_memory_trim(&main_handle, 15_000);
                    }
                }
            }
        });
    });
}

pub fn toggle_picker_window(app: &AppHandle, from_tray: bool) {
    toggle_picker_for_view(app, from_tray, "emoji");
}

pub fn toggle_picker_for_view(app: &AppHandle, from_tray: bool, view: &str) {
    let state = app.state::<AppState>();
    let target_view = if view == "clipboard" {
        "clipboard"
    } else {
        "emoji"
    };
    if state.visible.load(Ordering::SeqCst) {
        let cur_view = state.active_view.lock().unwrap().clone();
        if cur_view != target_view {
            *state.active_view.lock().unwrap() = target_view.to_string();
            let _ = app.emit("picker-switch-view", target_view);
        } else {
            begin_hide_picker_window(app);
        }
    } else {
        show_picker_window_with_view(app, from_tray, false, target_view);
    }
}

#[tauri::command]
fn get_initial_data(state: State<'_, AppState>) -> InitialData {
    build_initial_data(&state)
}

#[tauri::command]
fn reload_font(state: State<'_, AppState>) -> InitialData {
    let fresh = Arc::new(FontEngine::load());
    if let Ok(mut guard) = state.font.write() {
        *guard = fresh;
    }
    build_initial_data(&state)
}

#[tauri::command]
fn get_font_pack_status(app: AppHandle) -> FontPackStatus {
    font_pack::get_local_status(&app)
}

#[tauri::command]
async fn check_font_pack_updates(app: AppHandle) -> FontPackStatus {
    tauri::async_runtime::spawn_blocking(move || font_pack::check_status_with_remote(&app))
        .await
        .unwrap_or(FontPackStatus {
            installed: false,
            system_applied: false,
            installed_tag: None,
            latest_tag: None,
            latest_name: None,
            latest_size_mb: None,
            update_available: false,
            pending_restart: false,
            busy: false,
        })
}

#[tauri::command]
fn get_app_update_status(app: AppHandle) -> AppUpdateStatus {
    app_updater::get_cached_status(&app)
}

#[tauri::command]
async fn check_app_updates(app: AppHandle, force: bool) -> AppUpdateStatus {
    tauri::async_runtime::spawn_blocking(move || app_updater::check_for_updates(&app, force))
        .await
        .unwrap_or_default()
}

#[tauri::command]
fn install_app_update(app: AppHandle) {
    std::thread::spawn(move || {
        app_updater::download_and_install(app);
    });
}

#[tauri::command]
fn set_auto_check_updates(app: AppHandle, state: State<'_, AppState>, enabled: bool) {
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.auto_check_updates = enabled;
        save_config(&cfg);
    }
    if enabled {
        app_updater::maybe_check_updates_on_open(&app);
    }
}

#[tauri::command]
fn set_notify_on_update(app: AppHandle, state: State<'_, AppState>, enabled: bool) {
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.notify_on_update = enabled;
        save_config(&cfg);
    }
    sync_tray_update_indicator(&app);
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    win_native::open_external_url(&url)
}

#[tauri::command]
fn install_mac_emoji_pack(app: AppHandle) {
    std::thread::spawn(move || {
        font_pack::run_install_pack(app);
    });
}

#[tauri::command]
async fn uninstall_mac_emoji_pack(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || font_pack::run_uninstall_pack(app))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn dismiss_restart_prompt(state: State<'_, AppState>) {
    let mut cfg = state.config.lock().unwrap();
    cfg.pending_restart = false;
    save_config(&cfg);
    win_native::clear_pending_restart_session();
}

#[tauri::command]
fn restart_windows_now(state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.pending_restart = false;
        save_config(&cfg);
    }
    win_native::clear_pending_restart_session();
    win_native::restart_windows()
}

const PEARL_PNG: &[u8] = include_bytes!("../icons/variants/pearl.png");
const SMOKED_PNG: &[u8] = include_bytes!("../icons/variants/smoked.png");
const PEARL_ICO: &[u8] = include_bytes!("../icons/variants/pearl.ico");
const SMOKED_ICO: &[u8] = include_bytes!("../icons/variants/smoked.ico");

fn blend_dot_pixel(px: &mut [u8], col: [u8; 3], cov: f32) {
    let a = cov.clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let inv = 1.0 - a;
    px[0] = (col[0] as f32 * a + px[0] as f32 * inv).round() as u8;
    px[1] = (col[1] as f32 * a + px[1] as f32 * inv).round() as u8;
    px[2] = (col[2] as f32 * a + px[2] as f32 * inv).round() as u8;
    px[3] = (255.0 * a + px[3] as f32 * inv).round().min(255.0) as u8;
}

fn draw_update_badge_dot(rgba: &mut [u8], width: u32, height: u32) {
    let min_dim = width.min(height) as f32;
    let cx = width as f32 * 0.78;
    let cy = height as f32 * 0.22;
    let r_inner = min_dim * 0.145;
    let r_outer = min_dim * 0.205;

    let x0 = ((cx - r_outer - 2.0).floor().max(0.0)) as u32;
    let x1 = ((cx + r_outer + 2.0).ceil().min((width - 1) as f32)) as u32;
    let y0 = ((cy - r_outer - 2.0).floor().max(0.0)) as u32;
    let y1 = ((cy + r_outer + 2.0).ceil().min((height - 1) as f32)) as u32;

    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= r_outer + 1.0 {
                let idx = ((y * width + x) * 4) as usize;
                let outer_cov = (r_outer + 0.5 - dist).clamp(0.0, 1.0);
                if outer_cov > 0.0 {
                    blend_dot_pixel(&mut rgba[idx..idx + 4], [22, 24, 28], outer_cov * 0.92);
                }
                let inner_cov = (r_inner + 0.5 - dist).clamp(0.0, 1.0);
                if inner_cov > 0.0 {
                    blend_dot_pixel(&mut rgba[idx..idx + 4], [48, 209, 88], inner_cov);
                }
            }
        }
    }
}

fn build_tray_menu(
    app: &AppHandle,
    update_version: Option<&str>,
    hotkey_label: &str,
    clip_hotkey_label: &str,
) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let mut builder = MenuBuilder::new(app);
    if let Some(ver) = update_version {
        let update_label = format!("Update available (v{})", ver);
        let update_item = MenuItemBuilder::with_id("open_update", update_label).build(app)?;
        let update_sep = PredefinedMenuItem::separator(app)?;
        builder = builder.items(&[&update_item, &update_sep]);
    }
    let open_label = format!("Open MacMoji ({})", hotkey_label);
    let open_item = MenuItemBuilder::with_id("open", open_label).build(app)?;
    let clip_label = format!("Open Clipboard ({})", clip_hotkey_label);
    let clip_item = MenuItemBuilder::with_id("open_clipboard", clip_label).build(app)?;
    let theme_item =
        MenuItemBuilder::with_id("toggle_theme", "Toggle Dark / Light Mode").build(app)?;
    let reload_item = MenuItemBuilder::with_id("reload_font", "Reload Emoji Pack").build(app)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
    builder
        .items(&[
            &open_item,
            &clip_item,
            &theme_item,
            &reload_item,
            &sep,
            &quit_item,
        ])
        .build()
}

fn make_tray_icon_image(variant: &str, with_badge: bool) -> Option<tauri::image::Image<'static>> {
    let png_bytes = if variant == "smoked" {
        SMOKED_PNG
    } else {
        PEARL_PNG
    };
    let img = tauri::image::Image::from_bytes(png_bytes).ok()?;
    let w = img.width();
    let h = img.height();
    let mut rgba = img.rgba().to_vec();
    if with_badge {
        draw_update_badge_dot(&mut rgba, w, h);
    }
    Some(tauri::image::Image::new_owned(rgba, w, h))
}

pub(crate) fn sync_tray_update_indicator(app: &AppHandle) {
    let st = app.state::<AppState>();
    let (show_badge, latest_ver) = {
        let upd = st.app_update.lock().unwrap();
        let notify = st.config.lock().unwrap().notify_on_update;
        if upd.update_available && notify {
            (true, upd.latest_version.clone())
        } else {
            (false, None)
        }
    };
    let (app_icon, hotkey_label, clip_hotkey_label) = {
        let cfg = st.config.lock().unwrap();
        (
            cfg.app_icon.clone(),
            cfg.hotkey.clone(),
            cfg.clipboard_hotkey.clone(),
        )
    };
    let desired: TrayBadgeState = (
        show_badge,
        latest_ver.clone(),
        app_icon.clone(),
        hotkey_label.clone(),
        clip_hotkey_label.clone(),
    );

    {
        let mut guard = st.tray_state.lock().unwrap();
        if guard.as_ref() == Some(&desired) {
            return;
        }
        *guard = Some(desired);
    }

    let Some(tray) = app.tray_by_id("macmoji-tray") else {
        return;
    };

    let tooltip = match (&latest_ver, show_badge) {
        (Some(ver), true) => format!("MacMoji ({}) — Update v{} available", hotkey_label, ver),
        _ => format!("MacMoji ({})", hotkey_label),
    };
    let _ = tray.set_tooltip(Some(tooltip));

    let menu_ver = if show_badge {
        latest_ver.as_deref()
    } else {
        None
    };
    if let Ok(menu) = build_tray_menu(app, menu_ver, &hotkey_label, &clip_hotkey_label) {
        let _ = tray.set_menu(Some(menu));
    }

    if let Some(icon_img) = make_tray_icon_image(&app_icon, show_badge) {
        let _ = tray.set_icon(Some(icon_img));
    }
}

fn apply_app_icon(app: &AppHandle, variant: &str, update_shortcuts: bool) {
    let is_smoked = variant == "smoked";
    if let Some(window) = app.get_webview_window("main") {
        if let Some(img) = make_tray_icon_image(variant, false) {
            let _ = window.set_icon(img);
        }
    }
    sync_tray_update_indicator(app);

    if update_shortcuts {
        let ico_name = if is_smoked { "smoked.ico" } else { "pearl.ico" };
        let ico_bytes = if is_smoked { SMOKED_ICO } else { PEARL_ICO };
        let icon_variant = variant.to_string();
        std::thread::spawn(move || {
            let dir = storage::data_dir().join("icons");
            let _ = std::fs::create_dir_all(&dir);
            let ico_path = dir.join(ico_name);
            let _ = std::fs::write(&ico_path, ico_bytes);
            win_native::update_shortcut_icons(&ico_path);
            win_native::ensure_toast_aumid_registered(&icon_variant);
        });
    }
}

#[tauri::command]
fn set_app_icon(app: AppHandle, state: State<'_, AppState>, icon: String) {
    let normalized = if icon == "smoked" {
        "smoked".to_string()
    } else {
        "pearl".to_string()
    };
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.app_icon = normalized.clone();
        save_config(&cfg);
    }
    apply_app_icon(&app, &normalized, true);
}

#[tauri::command]
fn set_theme(app: AppHandle, state: State<'_, AppState>, theme: String) {
    let is_light = theme == "light";
    let win10_blur = {
        let mut cfg = state.config.lock().unwrap();
        cfg.theme = if is_light {
            "light".to_string()
        } else {
            "dark".to_string()
        };
        save_config(&cfg);
        cfg.win10_blur
    };

    if let Some(window) = app.get_webview_window("main") {
        win_native::apply_native_appearance(&window, is_light, win10_blur);
    }
}

#[tauri::command]
fn set_win10_blur(app: AppHandle, state: State<'_, AppState>, enabled: bool) {
    let is_light = {
        let mut cfg = state.config.lock().unwrap();
        cfg.win10_blur = enabled;
        save_config(&cfg);
        cfg.theme == "light"
    };

    if let Some(window) = app.get_webview_window("main") {
        win_native::apply_native_appearance(&window, is_light, enabled);
    }
}

#[tauri::command]
fn set_always_on_top(app: AppHandle, state: State<'_, AppState>, enabled: bool) {
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.always_on_top = enabled;
        save_config(&cfg);
    }
    if let Some(window) = app.get_webview_window("main") {
        win_native::set_always_on_top(&window, enabled);
    }
}

#[tauri::command]
fn set_show_preview_bar(state: State<'_, AppState>, enabled: bool) {
    let mut cfg = state.config.lock().unwrap();
    cfg.show_preview_bar = enabled;
    save_config(&cfg);
}

#[tauri::command]
fn set_restore_clipboard(state: State<'_, AppState>, enabled: bool) {
    let mut cfg = state.config.lock().unwrap();
    cfg.restore_clipboard = enabled;
    save_config(&cfg);
}

#[tauri::command]
fn set_selection_mode(state: State<'_, AppState>, mode: String) -> String {
    let normalized = normalize_selection_mode(&mode).to_string();
    let mut cfg = state.config.lock().unwrap();
    cfg.selection_mode = normalized.clone();
    save_config(&cfg);
    normalized
}

fn restore_hotkey_after_capture(app: &AppHandle, state: &AppState) {
    if state.hotkey_paused.swap(false, Ordering::SeqCst) {
        let cur = *state.active_hotkey.lock().unwrap();
        let clip = *state.active_clipboard_hotkey.lock().unwrap();
        let _ = app.global_shortcut().register(cur);
        if clip != cur {
            let _ = app.global_shortcut().register(clip);
        }
    }
    state.hotkey_capturing.store(false, Ordering::SeqCst);
    if state.visible.load(Ordering::SeqCst) {
        set_escape_shortcut_active(app, true);
    }
    if let Some(window) = app.get_webview_window("main") {
        win_native::set_search_activation(&window, false);
    }
}

#[tauri::command]
fn begin_hotkey_capture(app: AppHandle, state: State<'_, AppState>) {
    state.hotkey_capturing.store(true, Ordering::SeqCst);
    if !state.hotkey_paused.swap(true, Ordering::SeqCst) {
        let cur = *state.active_hotkey.lock().unwrap();
        let clip = *state.active_clipboard_hotkey.lock().unwrap();
        let _ = app.global_shortcut().unregister(cur);
        if clip != cur {
            let _ = app.global_shortcut().unregister(clip);
        }
    }
    set_escape_shortcut_active(&app, false);
    if let Some(window) = app.get_webview_window("main") {
        win_native::set_search_activation(&window, true);
    }
}

#[tauri::command]
fn cancel_hotkey_capture(app: AppHandle, state: State<'_, AppState>) {
    restore_hotkey_after_capture(&app, &state);
}

fn update_hotkey_slot(
    app: &AppHandle,
    state: &AppState,
    is_clipboard: bool,
    raw_hotkey: String,
) -> Result<String, String> {
    let (other_shortcut, other_label) = if is_clipboard {
        (*state.active_hotkey.lock().unwrap(), "Global Hotkey")
    } else {
        (
            *state.active_clipboard_hotkey.lock().unwrap(),
            "Clipboard Hotkey",
        )
    };

    let parsed = match hotkey::validate_hotkey_pair(&raw_hotkey, &other_shortcut, other_label) {
        Ok(p) => p,
        Err(msg) => {
            restore_hotkey_after_capture(app, state);
            return Err(msg);
        }
    };

    let old_shortcut = if is_clipboard {
        *state.active_clipboard_hotkey.lock().unwrap()
    } else {
        *state.active_hotkey.lock().unwrap()
    };
    let old_canonical = {
        let cfg = state.config.lock().unwrap();
        if is_clipboard {
            cfg.clipboard_hotkey.clone()
        } else {
            cfg.hotkey.clone()
        }
    };
    let was_paused = state.hotkey_paused.load(Ordering::SeqCst);

    if parsed.shortcut == old_shortcut {
        restore_hotkey_after_capture(app, state);
        if old_canonical != parsed.canonical {
            let mut cfg = state.config.lock().unwrap();
            if is_clipboard {
                cfg.clipboard_hotkey = parsed.canonical.clone();
            } else {
                cfg.hotkey = parsed.canonical.clone();
            }
            save_config(&cfg);
            sync_tray_update_indicator(app);
        }
        return Ok(parsed.canonical);
    }

    if app.global_shortcut().register(parsed.shortcut).is_err() {
        restore_hotkey_after_capture(app, state);
        return Err(format!(
            "{} is already in use by another app — kept {}.",
            parsed.canonical, old_canonical
        ));
    }

    if !was_paused {
        let _ = app.global_shortcut().unregister(old_shortcut);
    } else if state.hotkey_paused.swap(false, Ordering::SeqCst) {
        // Restore the opposite slot without re-registering the replaced old_shortcut
        let _ = app.global_shortcut().register(other_shortcut);
    }
    if is_clipboard {
        *state.active_clipboard_hotkey.lock().unwrap() = parsed.shortcut;
    } else {
        *state.active_hotkey.lock().unwrap() = parsed.shortcut;
    }
    {
        let mut cfg = state.config.lock().unwrap();
        if is_clipboard {
            cfg.clipboard_hotkey = parsed.canonical.clone();
        } else {
            cfg.hotkey = parsed.canonical.clone();
        }
        save_config(&cfg);
    }
    sync_tray_update_indicator(app);
    restore_hotkey_after_capture(app, state);
    Ok(parsed.canonical)
}

#[tauri::command]
fn update_hotkey(
    app: AppHandle,
    state: State<'_, AppState>,
    hotkey: String,
) -> Result<String, String> {
    update_hotkey_slot(&app, &state, false, hotkey)
}

#[tauri::command]
fn update_clipboard_hotkey(
    app: AppHandle,
    state: State<'_, AppState>,
    hotkey: String,
) -> Result<String, String> {
    update_hotkey_slot(&app, &state, true, hotkey)
}

#[tauri::command]
fn set_position_mode(state: State<'_, AppState>, mode: String) {
    let mut cfg = state.config.lock().unwrap();
    cfg.position_mode = match mode.as_str() {
        "cursor" | "bottom-right" | "smart" => mode,
        _ => "bottom-right".to_string(),
    };
    if cfg.position_mode == "bottom-right" {
        cfg.last_x = None;
        cfg.last_y = None;
    }
    save_config(&cfg);
}

#[tauri::command]
fn set_startup_enabled(enabled: bool) -> bool {
    win_native::set_startup_enabled(enabled);
    win_native::is_startup_enabled()
}

#[tauri::command]
fn set_default_skin_tone(state: State<'_, AppState>, tone: u8) -> SelectResponse {
    let clamped = if tone > 5 { 0 } else { tone };
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.default_skin_tone = clamped;
        save_config(&cfg);
    }

    let updated_skin = {
        let mut prefs = state.skin_prefs.lock().unwrap();
        prefs.clear();
        save_skin_prefs(&prefs);
        prefs.clone()
    };

    let updated_recent = {
        let mut rec = state.recent.lock().unwrap();
        for item in rec.iter_mut() {
            if !item.v.is_empty() {
                let base_seq = item
                    .base
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| item.e.clone());
                if clamped == 0 {
                    item.e = base_seq;
                } else if let Some(var) = item.v.get((clamped - 1) as usize) {
                    item.e = var.clone();
                }
            }
        }
        save_recent(&rec);
        rec.clone()
    };

    SelectResponse {
        recent: updated_recent,
        skin_prefs: updated_skin,
    }
}

#[tauri::command]
fn clear_recent(state: State<'_, AppState>) -> Vec<EmojiItem> {
    let mut rec = state.recent.lock().unwrap();
    rec.clear();
    save_recent(&rec);
    rec.clone()
}

#[tauri::command]
fn remove_recent_item(state: State<'_, AppState>, base: String, emoji: String) -> Vec<EmojiItem> {
    let mut rec = state.recent.lock().unwrap();
    if remove_recent_item_from_list(&mut rec, &base, &emoji).is_some() {
        save_recent(&rec);
    }
    rec.clone()
}

#[tauri::command]
fn restore_recent_item(
    state: State<'_, AppState>,
    item: EmojiItem,
    index: usize,
) -> Vec<EmojiItem> {
    let mut rec = state.recent.lock().unwrap();
    restore_recent_item_in_list(&mut rec, item, index);
    save_recent(&rec);
    rec.clone()
}

#[tauri::command]
fn set_search_active(app: AppHandle, active: bool) {
    if let Some(window) = app.get_webview_window("main") {
        win_native::set_search_activation(&window, active);
    }
}

#[tauri::command]
fn hide_picker(app: AppHandle, gen: Option<u64>) {
    if let Some(g) = gen {
        let state = app.state::<AppState>();
        if state.visible.load(Ordering::SeqCst) || HIDE_GEN.load(Ordering::SeqCst) != g {
            return;
        }
    }
    hide_picker_window_immediate(&app);
}

#[tauri::command]
fn select_emoji(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: SelectPayload,
) -> SelectResponse {
    let emoji_char = payload.e.clone();
    let base_char = if payload.base.is_empty() {
        payload.e.clone()
    } else {
        payload.base.clone()
    };
    let base_norm = emoji_base_key(Some(&base_char), &emoji_char);

    let updated_skin = {
        let mut prefs = state.skin_prefs.lock().unwrap();
        if payload.save_skin && !base_char.is_empty() {
            prefs.insert(base_char.clone(), emoji_char.clone());
            save_skin_prefs(&prefs);
        }
        prefs.clone()
    };

    let updated_recent = {
        let mut rec = state.recent.lock().unwrap();
        rec.retain(|r| {
            let r_base = emoji_base_key(r.base.as_deref(), &r.e);
            r_base != base_norm && r.e != emoji_char
        });
        rec.insert(
            0,
            EmojiItem {
                e: emoji_char.clone(),
                base: Some(base_char),
                n: payload.n,
                s: payload.s,
                k: payload.k,
                v: payload.v,
            },
        );
        if rec.len() > 36 {
            rec.truncate(36);
        }
        save_recent(&rec);
        rec.clone()
    };

    let (restore_clip, copy_only) = {
        let cfg = state.config.lock().unwrap();
        (
            cfg.restore_clipboard,
            normalize_selection_mode(&cfg.selection_mode) == "copy-only",
        )
    };
    let target_hwnd = state.prev_hwnd.load(Ordering::SeqCst);
    let win = app.get_webview_window("main");
    let handle = app.clone();

    std::thread::spawn(move || {
        let st = handle.state::<AppState>();
        let _guard = st.action_lock.lock().unwrap();
        let outcome = if copy_only {
            win_native::copy_emoji_only_to_clipboard(emoji_char)
        } else {
            win_native::paste_emoji_to_target(win, target_hwnd, emoji_char, restore_clip)
        };
        if let win_native::PasteOutcome::Aborted(reason) = outcome {
            let _ = handle.emit("paste-skipped", reason);
        }
    });

    SelectResponse {
        recent: updated_recent,
        skin_prefs: updated_skin,
    }
}

#[tauri::command]
fn set_active_view(state: State<'_, AppState>, view: String) {
    let normalized = if view == "clipboard" {
        "clipboard"
    } else {
        "emoji"
    };
    *state.active_view.lock().unwrap() = normalized.to_string();
}

#[tauri::command]
fn get_clipboard_history(state: State<'_, AppState>) -> ClipboardHistoryPayload {
    state.clipboard_store.lock().unwrap().clone()
}

#[tauri::command]
fn toggle_clipboard_favorite(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<ClipboardHistoryPayload, String> {
    let (snapshot, orphaned) = {
        let mut store = state.clipboard_store.lock().unwrap();
        let Some((_fav, orphaned)) = toggle_favorite_item(&mut store, &id) else {
            return Err("Clipboard item not found".to_string());
        };
        save_clipboard_store(&store);
        (store.clone(), orphaned)
    };
    delete_asset_files(&orphaned);
    let _ = app.emit("clipboard-history-changed", snapshot.clone());
    Ok(snapshot)
}

#[tauri::command]
fn clear_clipboard_history(app: AppHandle, state: State<'_, AppState>) -> ClipboardHistoryPayload {
    let (snapshot, orphaned) = {
        let mut store = state.clipboard_store.lock().unwrap();
        let orphaned = clear_non_favorite_history(&mut store);
        save_clipboard_store(&store);
        (store.clone(), orphaned)
    };
    delete_asset_files(&orphaned);
    let _ = app.emit("clipboard-history-changed", snapshot.clone());
    snapshot
}

#[tauri::command]
fn set_clipboard_paused(state: State<'_, AppState>, paused: bool) -> bool {
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.clipboard_paused = paused;
        save_config(&cfg);
    }
    win_native::set_clipboard_watcher_paused(paused);
    paused
}

#[tauri::command]
fn toggle_clipboard_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<ClipboardHistoryPayload, String> {
    let (snapshot, orphaned) = {
        let mut store = state.clipboard_store.lock().unwrap();
        let Some((_pinned, orphaned)) = toggle_pin_item(&mut store, &id, now_unix_ms()) else {
            return Err("Clipboard item not found".to_string());
        };
        save_clipboard_store(&store);
        (store.clone(), orphaned)
    };
    delete_asset_files(&orphaned);
    let _ = app.emit("clipboard-history-changed", snapshot.clone());
    Ok(snapshot)
}

#[tauri::command]
fn delete_clipboard_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<ClipboardHistoryPayload, String> {
    let (snapshot, assets, record) = {
        let mut store = state.clipboard_store.lock().unwrap();
        let Some((item, from_favorites, index, assets)) =
            remove_clipboard_item_from_store(&mut store, &id)
        else {
            return Err("Clipboard item not found".to_string());
        };
        let (img_bytes, thumb_bytes) = read_item_asset_bytes(&item);
        save_clipboard_store(&store);
        (
            store.clone(),
            assets,
            DeletedClipRecord {
                item,
                from_favorites,
                index,
                img_bytes,
                thumb_bytes,
            },
        )
    };

    delete_asset_files(&assets);
    {
        let mut trash = state.clipboard_trash.lock().unwrap();
        trash.retain(|r| r.item.id != record.item.id);
        if trash.len() >= 20 {
            trash.remove(0);
        }
        trash.push(record);
    }
    let _ = app.emit("clipboard-history-changed", snapshot.clone());
    Ok(snapshot)
}

#[tauri::command]
fn restore_deleted_clipboard_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<ClipboardHistoryPayload, String> {
    let record = {
        let mut trash = state.clipboard_trash.lock().unwrap();
        let pos = trash
            .iter()
            .rposition(|r| r.item.id == id)
            .ok_or_else(|| "Deleted item is no longer available to undo".to_string())?;
        trash.remove(pos)
    };

    if !restore_deleted_asset_bytes(&record) {
        return Err("Failed to restore clipboard image bytes".to_string());
    }

    let (snapshot, orphaned) = {
        let mut store = state.clipboard_store.lock().unwrap();
        let orphaned = restore_clipboard_item_in_store(
            &mut store,
            record.item,
            record.from_favorites,
            record.index,
        );
        save_clipboard_store(&store);
        (store.clone(), orphaned)
    };
    delete_asset_files(&orphaned);
    let _ = app.emit("clipboard-history-changed", snapshot.clone());
    Ok(snapshot)
}

#[tauri::command]
fn clear_clipboard_undo(state: State<'_, AppState>) {
    state.clipboard_trash.lock().unwrap().clear();
}

#[tauri::command]
fn set_fetch_link_icons(state: State<'_, AppState>, enabled: bool) -> bool {
    let mut cfg = state.config.lock().unwrap();
    cfg.fetch_link_icons = enabled;
    save_config(&cfg);
    enabled
}

#[tauri::command]
fn set_clipboard_trailing_space(state: State<'_, AppState>, enabled: bool) -> bool {
    let mut cfg = state.config.lock().unwrap();
    cfg.clipboard_trailing_space = enabled;
    save_config(&cfg);
    enabled
}

#[tauri::command]
fn resolve_link_favicons(
    app: AppHandle,
    state: State<'_, AppState>,
    urls: Vec<String>,
) -> HashMap<String, String> {
    if !state.config.lock().unwrap().fetch_link_icons {
        return HashMap::new();
    }
    favicon::enqueue_or_get_favicons(&app, &urls)
}

#[tauri::command]
fn paste_clipboard_item(app: AppHandle, state: State<'_, AppState>, id: String) {
    enum ClipPastePayload {
        Text(String),
        Image(Vec<u8>),
    }

    let (found, restore_clip, trailing_space) = {
        let store = state.clipboard_store.lock().unwrap();
        let item = store
            .favorites
            .iter()
            .chain(store.history.iter())
            .find(|i| i.id == id)
            .cloned();
        let cfg = state.config.lock().unwrap();
        (item, cfg.restore_clipboard, cfg.clipboard_trailing_space)
    };
    let Some(item) = found else {
        return;
    };

    let payload = match item.kind {
        ClipKind::Text | ClipKind::Link => match item.text {
            Some(t) => ClipPastePayload::Text(format_clipboard_paste_text(&t, trailing_space)),
            None => return,
        },
        ClipKind::Image => match item.image_file.as_deref().filter(|n| is_safe_asset_name(n)) {
            Some(name) => match std::fs::read(clipboard_assets_dir().join(name)) {
                Ok(bytes) => ClipPastePayload::Image(bytes),
                Err(_) => return,
            },
            None => return,
        },
    };
    let target_hwnd = state.prev_hwnd.load(Ordering::SeqCst);
    let win = app.get_webview_window("main");
    let handle = app.clone();

    std::thread::spawn(move || {
        let st = handle.state::<AppState>();
        let _guard = st.action_lock.lock().unwrap();
        let outcome = match payload {
            ClipPastePayload::Text(t) => {
                win_native::paste_clipboard_text_to_target(win, target_hwnd, t, restore_clip)
            }
            ClipPastePayload::Image(png) => {
                win_native::paste_clipboard_image_to_target(win, target_hwnd, png, restore_clip)
            }
        };
        if let win_native::PasteOutcome::Aborted(reason) = outcome {
            let _ = handle.emit("paste-skipped", reason);
        }
    });
}

#[tauri::command]
fn send_backspace(app: AppHandle, state: State<'_, AppState>) {
    let target_hwnd = state.prev_hwnd.load(Ordering::SeqCst);
    let win = app.get_webview_window("main");
    let handle = app.clone();

    std::thread::spawn(move || {
        let st = handle.state::<AppState>();
        let _guard = st.action_lock.lock().unwrap();
        win_native::send_backspace_to_target(win, target_hwnd);
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    migrate_legacy_data_if_needed();

    let font_engine = Arc::new(FontEngine::load());
    let mut initial_recent = load_recent();
    let before_len = initial_recent.len();
    initial_recent.retain(|r| font_engine.has_emoji(&r.e));
    if initial_recent.len() != before_len {
        save_recent(&initial_recent);
    }

    let mut initial_cfg = load_config();
    if !initial_cfg.startup_initialized {
        win_native::set_startup_enabled(true);
        initial_cfg.startup_initialized = true;
        save_config(&initial_cfg);
    } else {
        win_native::ensure_startup_uses_flag();
    }

    let initial_hotkey = match hotkey::parse_loaded_hotkey(&initial_cfg.hotkey) {
        Ok(parsed) => {
            if initial_cfg.hotkey != parsed.canonical {
                initial_cfg.hotkey = parsed.canonical.clone();
                save_config(&initial_cfg);
            }
            parsed
        }
        Err(_) => {
            let fallback = hotkey::default_hotkey_parsed();
            initial_cfg.hotkey = fallback.canonical.clone();
            save_config(&initial_cfg);
            fallback
        }
    };

    let clip_hk_raw = initial_cfg.clipboard_hotkey.clone();
    let mut initial_clip_hotkey = match hotkey::parse_loaded_hotkey(&clip_hk_raw) {
        Ok(parsed) => {
            if initial_cfg.clipboard_hotkey != parsed.canonical {
                initial_cfg.clipboard_hotkey = parsed.canonical.clone();
                save_config(&initial_cfg);
            }
            parsed
        }
        Err(_) => {
            let fallback = hotkey::default_clipboard_hotkey_parsed();
            initial_cfg.clipboard_hotkey = fallback.canonical.clone();
            save_config(&initial_cfg);
            fallback
        }
    };

    if initial_clip_hotkey.shortcut == initial_hotkey.shortcut {
        let alt_combo = if initial_hotkey.canonical == "Ctrl+Shift+V" {
            "Alt+Shift+V"
        } else {
            "Ctrl+Shift+V"
        };
        if let Ok(resolved) = hotkey::parse_and_validate_hotkey(alt_combo) {
            initial_clip_hotkey = resolved;
            initial_cfg.clipboard_hotkey = initial_clip_hotkey.canonical.clone();
            save_config(&initial_cfg);
        }
    }

    let initial_clipboard_paused = initial_cfg.clipboard_paused;
    let initial_clip_store = load_clipboard_store();

    let app_state = AppState {
        font: RwLock::new(font_engine),
        recent: Mutex::new(initial_recent),
        clipboard_store: Mutex::new(initial_clip_store),
        clipboard_trash: Mutex::new(Vec::new()),
        skin_prefs: Mutex::new(load_skin_prefs()),
        config: Mutex::new(initial_cfg),
        prev_hwnd: AtomicIsize::new(0),
        visible: AtomicBool::new(false),
        active_view: Mutex::new("emoji".to_string()),
        programmatic_move: AtomicBool::new(false),
        font_busy: AtomicBool::new(false),
        update_busy: AtomicBool::new(false),
        app_update: Mutex::new(AppUpdateStatus::default()),
        check_lock: Mutex::new(()),
        tray_state: Mutex::new(None),
        active_hotkey: Mutex::new(initial_hotkey.shortcut),
        active_clipboard_hotkey: Mutex::new(initial_clip_hotkey.shortcut),
        hotkey_capturing: AtomicBool::new(false),
        hotkey_paused: AtomicBool::new(false),
        action_lock: Mutex::new(()),
    };

    tauri::Builder::default()
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Moved(pos) = event {
                let st = window.app_handle().state::<AppState>();
                if st.visible.load(Ordering::SeqCst) && !st.programmatic_move.load(Ordering::SeqCst)
                {
                    let mut cfg = st.config.lock().unwrap();
                    if cfg.position_mode == "smart" {
                        cfg.last_x = Some(pos.x);
                        cfg.last_y = Some(pos.y);
                        save_config(&cfg);
                    }
                }
            }
        })
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !args.iter().any(|a| a == "--startup") {
                show_picker_window(app, false);
            }
        }))
        .manage(app_state)
        .register_uri_scheme_protocol("emoji", |ctx, request| {
            let raw_path = request.uri().path();
            let key = raw_path
                .trim_start_matches('/')
                .trim_end_matches(".png")
                .to_lowercase();

            let font = ctx
                .app_handle()
                .state::<AppState>()
                .font
                .read()
                .unwrap()
                .clone();
            if let Some(png) = font.get_png_bytes(&key) {
                tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", "image/png")
                    .header("Cache-Control", "public, max-age=31536000, immutable")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(png)
                    .unwrap()
            } else {
                tauri::http::Response::builder()
                    .status(404)
                    .header("Access-Control-Allow-Origin", "*")
                    .body(Vec::new())
                    .unwrap()
            }
        })
        .register_uri_scheme_protocol("clipboard", |_ctx, request| {
            let raw_name = request.uri().path().trim_start_matches('/').to_string();
            if is_safe_asset_name(&raw_name) {
                let path = clipboard_assets_dir().join(&raw_name);
                if let Ok(bytes) = std::fs::read(&path) {
                    return tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", "image/png")
                        .header("Cache-Control", "public, max-age=31536000, immutable")
                        .header("Access-Control-Allow-Origin", "*")
                        .body(bytes)
                        .unwrap();
                }
            }
            tauri::http::Response::builder()
                .status(404)
                .header("Access-Control-Allow-Origin", "*")
                .body(Vec::new())
                .unwrap()
        })
        .register_uri_scheme_protocol("favicon", |_ctx, request| {
            let raw_name = request.uri().path().trim_start_matches('/').to_string();
            if let Some((mime, bytes)) = favicon::read_cached_favicon_bytes(&raw_name) {
                return tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Cache-Control", "public, max-age=31536000, immutable")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(bytes)
                    .unwrap();
            }
            tauri::http::Response::builder()
                .status(404)
                .header("Access-Control-Allow-Origin", "*")
                .body(Vec::new())
                .unwrap()
        })
        .invoke_handler(tauri::generate_handler![
            get_initial_data,
            reload_font,
            get_font_pack_status,
            check_font_pack_updates,
            get_app_update_status,
            check_app_updates,
            install_app_update,
            set_auto_check_updates,
            set_notify_on_update,
            open_external_url,
            install_mac_emoji_pack,
            uninstall_mac_emoji_pack,
            dismiss_restart_prompt,
            restart_windows_now,
            set_app_icon,
            set_theme,
            set_win10_blur,
            set_always_on_top,
            set_show_preview_bar,
            set_restore_clipboard,
            set_selection_mode,
            begin_hotkey_capture,
            cancel_hotkey_capture,
            update_hotkey,
            update_clipboard_hotkey,
            set_position_mode,
            set_startup_enabled,
            set_default_skin_tone,
            clear_recent,
            remove_recent_item,
            restore_recent_item,
            set_active_view,
            get_clipboard_history,
            toggle_clipboard_favorite,
            toggle_clipboard_pin,
            delete_clipboard_item,
            restore_deleted_clipboard_item,
            clear_clipboard_undo,
            clear_clipboard_history,
            set_clipboard_paused,
            set_fetch_link_icons,
            set_clipboard_trailing_space,
            resolve_link_favicons,
            paste_clipboard_item,
            set_search_active,
            hide_picker,
            select_emoji,
            send_backspace,
        ])
        .setup(move |app| {
            if let Some(window) = app.get_webview_window("main") {
                let state = app.state::<AppState>();
                let cfg = state.config.lock().unwrap().clone();
                win_native::init_noactivate_picker(&window, cfg.always_on_top);
                win_native::apply_native_appearance(&window, cfg.theme == "light", cfg.win10_blur);
            }

            let esc = escape_shortcut();
            let shortcut_handle = app.handle().clone();
            app.handle().plugin(
                tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(move |_app, shortcut, event| {
                        if event.state != ShortcutState::Pressed {
                            return;
                        }
                        let st = shortcut_handle.state::<AppState>();
                        if st.hotkey_capturing.load(Ordering::SeqCst) {
                            return;
                        }
                        let main_sc = *st.active_hotkey.lock().unwrap();
                        let clip_sc = *st.active_clipboard_hotkey.lock().unwrap();
                        if shortcut == &main_sc {
                            toggle_picker_for_view(&shortcut_handle, false, "emoji");
                        } else if shortcut == &clip_sc {
                            toggle_picker_for_view(&shortcut_handle, false, "clipboard");
                        } else if shortcut == &esc && st.visible.load(Ordering::SeqCst) {
                            let _ = shortcut_handle.emit("picker-escape", ());
                        }
                    })
                    .build(),
            )?;
            let (initial_shortcut, initial_clip_sc) = {
                let st = app.state::<AppState>();
                let a = *st.active_hotkey.lock().unwrap();
                let b = *st.active_clipboard_hotkey.lock().unwrap();
                (a, b)
            };
            let _ = app.global_shortcut().register(initial_shortcut);
            if initial_clip_sc != initial_shortcut {
                let _ = app.global_shortcut().register(initial_clip_sc);
            }

            let clip_watch_handle = app.handle().clone();
            win_native::start_clipboard_watcher(initial_clipboard_paused, move |captured| {
                let now_ms = now_unix_ms();
                let st = clip_watch_handle.state::<AppState>();
                let mut warm_link: Option<String> = None;
                let result = {
                    let mut store = st.clipboard_store.lock().unwrap();
                    let orphaned = match captured {
                        win_native::CapturedClipboard::Text(text, seq) => {
                            let classified = classify_clipboard_text(&text);
                            if let Some((ClipKind::Link, clean_url)) = classified {
                                warm_link = Some(clean_url);
                            }
                            add_text_entry(&mut store, &text, now_ms, seq as u64)
                        }
                        win_native::CapturedClipboard::Image(prepared, seq) => {
                            write_image_to_store(&mut store, prepared, now_ms, seq as u64)
                        }
                    };
                    orphaned.map(|files| {
                        save_clipboard_store(&store);
                        (store.clone(), files)
                    })
                };
                if let Some((snapshot, orphaned)) = result {
                    delete_asset_files(&orphaned);
                    let _ = clip_watch_handle.emit("clipboard-history-changed", snapshot);
                    if let Some(link_url) = warm_link {
                        if st.config.lock().unwrap().fetch_link_icons {
                            let _ =
                                favicon::enqueue_or_get_favicons(&clip_watch_handle, &[link_url]);
                        }
                    }
                }
            });

            let (initial_hotkey_str, initial_clip_hotkey_str, saved_icon) = {
                let state = app.state::<AppState>();
                let cfg = state.config.lock().unwrap();
                (
                    cfg.hotkey.clone(),
                    cfg.clipboard_hotkey.clone(),
                    cfg.app_icon.clone(),
                )
            };
            let tray_menu = build_tray_menu(
                app.handle(),
                None,
                &initial_hotkey_str,
                &initial_clip_hotkey_str,
            )?;

            let mut tray_builder = TrayIconBuilder::with_id("macmoji-tray")
                .menu(&tray_menu)
                .tooltip(format!("MacMoji ({})", initial_hotkey_str))
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open_update" => show_picker_window_with_settings(app, true, true),
                    "open" => show_picker_window(app, true),
                    "open_clipboard" => {
                        show_picker_window_with_view(app, true, false, "clipboard");
                    }
                    "toggle_theme" => {
                        let state = app.state::<AppState>();
                        let (new_theme, win10_blur) = {
                            let mut cfg = state.config.lock().unwrap();
                            cfg.theme = if cfg.theme == "light" {
                                "dark".to_string()
                            } else {
                                "light".to_string()
                            };
                            save_config(&cfg);
                            (cfg.theme.clone(), cfg.win10_blur)
                        };
                        if let Some(window) = app.get_webview_window("main") {
                            win_native::apply_native_appearance(
                                &window,
                                new_theme == "light",
                                win10_blur,
                            );
                        }
                        let _ = app.emit("theme-changed", new_theme);
                    }
                    "reload_font" => {
                        let state = app.state::<AppState>();
                        let fresh = Arc::new(FontEngine::load());
                        if let Ok(mut guard) = state.font.write() {
                            *guard = fresh;
                        }
                        let _ = app.emit("font-reloaded", ());
                    }
                    "quit" => {
                        set_escape_shortcut_active(app, false);
                        win_native::flush_pending_clipboard_restore();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_picker_window(tray.app_handle(), true);
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            tray_builder.build(app)?;

            if saved_icon != "pearl" {
                apply_app_icon(app.handle(), &saved_icon, true);
            } else {
                sync_tray_update_indicator(app.handle());
            }

            let launched_at_startup = std::env::args().any(|a| a == "--startup");
            if !launched_at_startup {
                let startup_handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(260));
                    show_picker_window(&startup_handle, false);
                });
            } else {
                schedule_idle_memory_trim(app.handle(), 1500);
            }

            let update_check_handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(4));
                let _ = app_updater::check_for_updates(&update_check_handle, false);

                loop {
                    std::thread::sleep(std::time::Duration::from_secs(
                        app_updater::AUTO_CHECK_INTERVAL_SECS + 5,
                    ));
                    let _ = app_updater::check_for_updates(&update_check_handle, false);
                }
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running MacMoji");
}

#[cfg(test)]
mod tests {
    use super::draw_update_badge_dot;

    #[test]
    fn draws_update_badge_in_top_right_within_bounds() {
        let mut rgba = vec![0u8; 64 * 64 * 4];
        draw_update_badge_dot(&mut rgba, 64, 64);

        let cx = (64.0f32 * 0.78) as usize;
        let cy = (64.0f32 * 0.22) as usize;
        let center_idx = (cy * 64 + cx) * 4;
        assert_eq!(rgba[center_idx], 48);
        assert_eq!(rgba[center_idx + 1], 209);
        assert_eq!(rgba[center_idx + 2], 88);
        assert!(rgba[center_idx + 3] > 240);
        // Bottom-left remains untouched
        assert_eq!(rgba[(63 * 64) * 4 + 3], 0);
    }
}

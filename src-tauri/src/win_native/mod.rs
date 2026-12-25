#[cfg(target_os = "windows")]
mod clip_watch;
#[cfg(target_os = "windows")]
mod clipboard;
#[cfg(target_os = "windows")]
mod focus;
#[cfg(target_os = "windows")]
mod font_sys;
#[cfg(target_os = "windows")]
mod notify;
#[cfg(target_os = "windows")]
mod shell;

#[cfg(target_os = "windows")]
pub use clip_watch::{set_clipboard_watcher_paused, start_clipboard_watcher, CapturedClipboard};
#[cfg(target_os = "windows")]
pub use clipboard::{
    copy_emoji_only_to_clipboard, flush_pending_clipboard_restore, paste_clipboard_image_to_target,
    paste_clipboard_text_to_target, paste_emoji_to_target, send_backspace_to_target, PasteOutcome,
};
#[cfg(target_os = "windows")]
pub use focus::{
    apply_native_appearance, calc_bottom_right_position, calc_picker_position,
    clamp_position_to_monitor, force_foreground, get_last_target_hwnd, hide_picker_noactivate,
    init_noactivate_picker, is_foreground_shell_or_own, is_picker_hwnd_visible, is_windows_11,
    set_always_on_top, set_search_activation, show_picker_noactivate, window_hwnd_isize,
};
#[cfg(target_os = "windows")]
pub use font_sys::{
    clear_pending_restart_session, has_pending_restart_session, install_system_font_elevated,
    is_font_pending_reboot_delete, is_system_apple_font_active, mark_pending_restart_session,
    perform_elevated_font_install, perform_elevated_font_uninstall, uninstall_system_font_elevated,
};
#[cfg(target_os = "windows")]
pub use notify::{
    ensure_toast_aumid_registered, open_external_url, show_update_toast_notification,
};
#[cfg(target_os = "windows")]
pub use shell::{
    detect_msi_install, ensure_startup_uses_flag, is_startup_enabled, restart_windows,
    set_startup_enabled, set_webview_memory_low, update_shortcut_icons,
};

#[cfg(not(target_os = "windows"))]
mod imp {
    use std::path::Path;
    use tauri::WebviewWindow;

    pub fn calc_picker_position(_w: i32, _h: i32) -> Option<(i32, i32)> {
        None
    }
    pub fn calc_bottom_right_position(_w: i32, _h: i32, _edge_margin: i32) -> Option<(i32, i32)> {
        None
    }
    pub fn clamp_position_to_monitor(
        x: i32,
        y: i32,
        _w: i32,
        _h: i32,
        _edge_margin: i32,
    ) -> (i32, i32) {
        (x, y)
    }
    pub fn ensure_startup_uses_flag() {}
    pub fn detect_msi_install() -> bool {
        false
    }
    pub fn is_font_pending_reboot_delete() -> bool {
        false
    }
    pub fn is_windows_11() -> bool {
        false
    }
    pub fn window_hwnd_isize(_window: &WebviewWindow) -> isize {
        0
    }
    pub fn is_foreground_shell_or_own() -> bool {
        false
    }
    pub fn is_picker_hwnd_visible(_window: &WebviewWindow) -> bool {
        false
    }
    pub fn force_foreground(_hwnd: isize) -> bool {
        false
    }
    pub fn flush_pending_clipboard_restore() {}
    pub fn init_noactivate_picker(_window: &WebviewWindow, _always_on_top: bool) {}
    pub fn set_always_on_top(_window: &WebviewWindow, _enabled: bool) {}
    pub fn set_search_activation(_window: &WebviewWindow, _active: bool) {}
    pub fn show_picker_noactivate(_window: &WebviewWindow, _x: i32, _y: i32) {}
    pub fn hide_picker_noactivate(_window: &WebviewWindow) {}
    pub fn get_last_target_hwnd() -> isize {
        0
    }
    pub fn apply_native_appearance(_window: &WebviewWindow, _is_light: bool, _win10_blur: bool) {}
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum PasteOutcome {
        Pasted,
        Aborted(&'static str),
    }

    pub fn paste_emoji_to_target(
        _w: Option<WebviewWindow>,
        _t: isize,
        _e: String,
        _r: bool,
    ) -> PasteOutcome {
        PasteOutcome::Pasted
    }
    pub fn paste_clipboard_text_to_target(
        _w: Option<WebviewWindow>,
        _t: isize,
        _text: String,
        _r: bool,
    ) -> PasteOutcome {
        PasteOutcome::Pasted
    }
    pub fn paste_clipboard_image_to_target(
        _w: Option<WebviewWindow>,
        _t: isize,
        _png: Vec<u8>,
        _r: bool,
    ) -> PasteOutcome {
        PasteOutcome::Pasted
    }
    pub enum CapturedClipboard {
        Text(String, u32),
        Image(crate::clip_image::PreparedClipboardImage, u32),
    }
    pub fn set_clipboard_watcher_paused(_paused: bool) {}
    pub fn start_clipboard_watcher<F>(_initially_paused: bool, _on_capture: F)
    where
        F: Fn(CapturedClipboard) + Send + Sync + 'static,
    {
    }
    pub fn copy_emoji_only_to_clipboard(_e: String) -> PasteOutcome {
        PasteOutcome::Pasted
    }
    pub fn send_backspace_to_target(_w: Option<WebviewWindow>, _t: isize) {}
    pub fn is_startup_enabled() -> bool {
        false
    }
    pub fn set_startup_enabled(_enabled: bool) -> bool {
        false
    }
    pub fn is_system_apple_font_active() -> bool {
        false
    }
    pub fn mark_pending_restart_session() {}
    pub fn has_pending_restart_session() -> bool {
        false
    }
    pub fn clear_pending_restart_session() {}
    pub fn perform_elevated_font_install(_src_ttf: &Path) -> Result<(), String> {
        Err("Windows only".into())
    }
    pub fn perform_elevated_font_uninstall() -> Result<(), String> {
        Err("Windows only".into())
    }
    pub fn install_system_font_elevated(_src_ttf: &Path) -> Result<(), String> {
        Err("Windows only".into())
    }
    pub fn uninstall_system_font_elevated() -> Result<(), String> {
        Err("Windows only".into())
    }
    pub fn restart_windows() -> Result<(), String> {
        Err("Windows only".into())
    }
    pub fn update_shortcut_icons(_ico_path: &Path) {}
    pub fn set_webview_memory_low(_window: &WebviewWindow, _low: bool) {}
    pub fn ensure_toast_aumid_registered(_app_icon: &str) -> Option<String> {
        None
    }
    pub fn show_update_toast_notification(
        _app: &tauri::AppHandle,
        _version: &str,
        _app_icon: &str,
    ) -> bool {
        false
    }
    pub fn open_external_url(_url: &str) -> Result<(), String> {
        Err("Windows only".into())
    }
}

#[cfg(not(target_os = "windows"))]
pub use imp::*;

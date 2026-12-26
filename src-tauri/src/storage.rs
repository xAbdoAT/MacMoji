use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmojiItem {
    pub e: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    pub n: String,
    #[serde(default)]
    pub s: String,
    #[serde(default)]
    pub k: String,
    #[serde(default)]
    pub v: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmojiCategory {
    pub id: String,
    pub name: String,
    pub emojis: Vec<EmojiItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_app_icon")]
    pub app_icon: String,
    #[serde(default)]
    pub win10_blur: bool,
    #[serde(default = "default_true")]
    pub restore_clipboard: bool,
    #[serde(default = "default_true")]
    pub always_on_top: bool,
    #[serde(default)]
    pub show_preview_bar: bool,
    #[serde(default)]
    pub startup_initialized: bool,
    #[serde(default)]
    pub default_skin_tone: u8,
    #[serde(default)]
    pub installed_font_tag: Option<String>,
    #[serde(default)]
    pub installed_font_sha256: Option<String>,
    #[serde(default)]
    pub installed_font_size: Option<u64>,
    #[serde(default)]
    pub pending_restart: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_true")]
    pub notify_on_update: bool,
    #[serde(default)]
    pub last_update_check: u64,
    #[serde(default)]
    pub last_notified_version: Option<String>,
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    #[serde(default = "default_clipboard_hotkey")]
    pub clipboard_hotkey: String,
    #[serde(default)]
    pub clipboard_paused: bool,
    #[serde(default = "default_true")]
    pub fetch_link_icons: bool,
    #[serde(default = "default_true")]
    pub clipboard_trailing_space: bool,
    #[serde(default = "default_selection_mode")]
    pub selection_mode: String, // "paste" | "copy-only"
    #[serde(default = "default_position_mode")]
    pub position_mode: String, // "smart" | "bottom-right" | "cursor"
    #[serde(default)]
    pub last_x: Option<i32>,
    #[serde(default)]
    pub last_y: Option<i32>,
}

fn default_theme() -> String {
    "dark".to_string()
}

fn default_app_icon() -> String {
    "pearl".to_string()
}

fn default_true() -> bool {
    true
}

fn default_position_mode() -> String {
    "bottom-right".to_string()
}

fn default_hotkey() -> String {
    "Alt+E".to_string()
}

fn default_clipboard_hotkey() -> String {
    "Alt+V".to_string()
}

fn default_selection_mode() -> String {
    "paste".to_string()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            app_icon: default_app_icon(),
            win10_blur: false,
            restore_clipboard: true,
            always_on_top: true,
            show_preview_bar: false,
            startup_initialized: false,
            default_skin_tone: 0,
            installed_font_tag: None,
            installed_font_sha256: None,
            installed_font_size: None,
            pending_restart: false,
            auto_check_updates: true,
            notify_on_update: true,
            last_update_check: 0,
            last_notified_version: None,
            hotkey: default_hotkey(),
            clipboard_hotkey: default_clipboard_hotkey(),
            clipboard_paused: false,
            fetch_link_icons: true,
            clipboard_trailing_space: true,
            selection_mode: default_selection_mode(),
            position_mode: default_position_mode(),
            last_x: None,
            last_y: None,
        }
    }
}

/// Permanent dedicated user data directory (%APPDATA%\MacMoji), cleanly separated from NSIS install binaries
pub fn data_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .or_else(|_| std::env::var("LOCALAPPDATA"))
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("MacMoji")
}

/// Migrate user data once from earlier %LOCALAPPDATA% locations into permanent %APPDATA%\MacMoji
pub fn migrate_legacy_data_if_needed() {
    let dst = data_dir();
    if dst.join("config.json").is_file() || dst.join("recent.json").is_file() {
        return;
    }
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return;
    };

    for old_name in ["MacMoji", "AppleEmojiPicker"] {
        let legacy = PathBuf::from(&local).join(old_name);
        if !legacy.is_dir() {
            continue;
        }
        let has_data = legacy.join("config.json").is_file()
            || legacy.join("recent.json").is_file()
            || legacy.join("skin_prefs.json").is_file();
        if !has_data {
            continue;
        }
        let _ = fs::create_dir_all(&dst);
        for fname in [
            "config.json",
            "recent.json",
            "skin_prefs.json",
            "emoji_textures_64_v2.pak",
        ] {
            let src_f = legacy.join(fname);
            if src_f.is_file() && !dst.join(fname).exists() {
                let _ = fs::copy(&src_f, dst.join(fname));
            }
        }
        break;
    }
}

fn read_json_or<T: for<'de> Deserialize<'de>>(filename: &str, default: T) -> T {
    let path = data_dir().join(filename);
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or(default),
        Err(_) => default,
    }
}

fn write_json<T: Serialize>(filename: &str, value: &T) {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(filename);
    let tmp = dir.join(format!("{}.tmp", filename));
    if let Ok(json) = serde_json::to_string_pretty(value) {
        if fs::write(&tmp, &json).is_ok() && fs::rename(&tmp, &path).is_err() {
            let _ = fs::write(&path, json);
            let _ = fs::remove_file(&tmp);
        }
    }
}

pub fn load_recent() -> Vec<EmojiItem> {
    let raw: Vec<EmojiItem> = read_json_or("recent.json", Vec::new());
    dedupe_recent_items(raw)
}

pub fn save_recent(recent: &[EmojiItem]) {
    write_json("recent.json", &recent);
}

pub fn load_skin_prefs() -> HashMap<String, String> {
    read_json_or("skin_prefs.json", HashMap::new())
}

pub fn save_skin_prefs(prefs: &HashMap<String, String>) {
    write_json("skin_prefs.json", prefs);
}

pub fn load_config() -> AppConfig {
    read_json_or("config.json", AppConfig::default())
}

pub fn save_config(cfg: &AppConfig) {
    write_json("config.json", cfg);
}

pub fn normalize_selection_mode(raw: &str) -> &'static str {
    if raw == "copy-only" {
        "copy-only"
    } else {
        "paste"
    }
}

pub fn emoji_base_key(base_opt: Option<&str>, emoji: &str) -> String {
    base_opt
        .filter(|s| !s.is_empty())
        .unwrap_or(emoji)
        .replace('\u{FE0F}', "")
}

pub fn remove_recent_item_from_list(
    recent: &mut Vec<EmojiItem>,
    base: &str,
    emoji: &str,
) -> Option<EmojiItem> {
    let target_base = emoji_base_key(Some(base).filter(|s| !s.is_empty()), emoji);
    let idx = recent.iter().position(|r| {
        let r_base = emoji_base_key(r.base.as_deref(), &r.e);
        r_base == target_base || r.e == emoji
    })?;
    Some(recent.remove(idx))
}

pub fn restore_recent_item_in_list(recent: &mut Vec<EmojiItem>, item: EmojiItem, index: usize) {
    let target_base = emoji_base_key(item.base.as_deref(), &item.e);
    recent.retain(|r| {
        let r_base = emoji_base_key(r.base.as_deref(), &r.e);
        r_base != target_base && r.e != item.e
    });
    let pos = index.min(recent.len());
    recent.insert(pos, item);
    if recent.len() > 36 {
        recent.truncate(36);
    }
}

fn dedupe_recent_items(raw: Vec<EmojiItem>) -> Vec<EmojiItem> {
    let mut seen_bases: HashSet<String> = HashSet::new();
    let mut deduped = Vec::with_capacity(raw.len());
    for item in raw {
        let base_key = item
            .base
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&item.e)
            .replace('\u{FE0F}', "");
        if seen_bases.insert(base_key) {
            deduped.push(item);
        }
    }
    deduped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_shipped_defaults() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.theme, "dark");
        assert_eq!(cfg.app_icon, "pearl");
        assert!(!cfg.win10_blur);
        assert!(cfg.restore_clipboard);
        assert!(cfg.always_on_top);
        assert!(!cfg.show_preview_bar);
        assert_eq!(cfg.position_mode, "bottom-right");
        assert!(cfg.auto_check_updates);
        assert!(cfg.notify_on_update);
        assert_eq!(cfg.hotkey, "Alt+E");
        assert_eq!(cfg.clipboard_hotkey, "Alt+V");
        assert!(!cfg.clipboard_paused);
        assert!(cfg.fetch_link_icons);
        assert!(cfg.clipboard_trailing_space);
        assert_eq!(cfg.selection_mode, "paste");
    }

    #[test]
    fn partial_legacy_json_fills_safe_defaults() {
        let cfg: AppConfig = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert_eq!(cfg.theme, "light");
        assert_eq!(cfg.app_icon, "pearl");
        assert!(cfg.restore_clipboard);
        assert_eq!(cfg.position_mode, "bottom-right");
        assert_eq!(cfg.hotkey, "Alt+E");
        assert_eq!(cfg.clipboard_hotkey, "Alt+V");
        assert!(!cfg.clipboard_paused);
        assert!(cfg.fetch_link_icons);
        assert!(cfg.clipboard_trailing_space);
        assert_eq!(cfg.selection_mode, "paste");
        assert!(cfg.auto_check_updates);
        assert!(cfg.notify_on_update);
        assert_eq!(cfg.last_notified_version, None);
    }

    #[test]
    fn dedupes_skin_variants_sharing_base_or_vs16() {
        let item = |e: &str, base: Option<&str>| EmojiItem {
            e: e.to_string(),
            base: base.map(str::to_string),
            n: "wave".to_string(),
            s: "wave".to_string(),
            k: "wave".to_string(),
            v: Vec::new(),
        };
        let list = vec![
            item("👋🏽", Some("👋")),
            item("👋", Some("👋")),
            item("❤️", Some("❤️")),
            item("❤", Some("❤")),
            item("🔥", None),
        ];
        let deduped = dedupe_recent_items(list);
        assert_eq!(deduped.len(), 3);
        assert_eq!(deduped[0].e, "👋🏽");
        assert_eq!(deduped[1].e, "❤️");
        assert_eq!(deduped[2].e, "🔥");
    }

    #[test]
    fn removes_and_restores_single_recent_item_cleanly() {
        let item = |e: &str, base: Option<&str>| EmojiItem {
            e: e.to_string(),
            base: base.map(str::to_string),
            n: "emoji".to_string(),
            s: "emoji".to_string(),
            k: "emoji".to_string(),
            v: Vec::new(),
        };
        let mut list = vec![
            item("😀", Some("😀")),
            item("👋🏽", Some("👋")),
            item("🔥", Some("🔥")),
        ];

        let removed = remove_recent_item_from_list(&mut list, "👋", "👋🏽");
        assert!(removed.is_some());
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].e, "😀");
        assert_eq!(list[1].e, "🔥");

        restore_recent_item_in_list(&mut list, removed.unwrap(), 1);
        assert_eq!(list.len(), 3);
        assert_eq!(list[1].e, "👋🏽");
    }
}

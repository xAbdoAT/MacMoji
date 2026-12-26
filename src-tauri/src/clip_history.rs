use crate::clip_image::PreparedClipboardImage;
use crate::storage::data_dir;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_HISTORY_ITEMS: usize = 100;
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;
const STORE_FILENAME: &str = "clipboard_history.json";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ClipKind {
    Text,
    Link,
    Image,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub id: String,
    pub kind: ClipKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub byte_size: Option<u64>,
    pub content_hash: String,
    pub created_at: u64,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_at: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardHistoryPayload {
    #[serde(default)]
    pub history: Vec<ClipboardItem>,
    #[serde(default)]
    pub favorites: Vec<ClipboardItem>,
}

pub struct DeletedClipRecord {
    pub item: ClipboardItem,
    pub from_favorites: bool,
    pub index: usize,
    pub img_bytes: Option<Vec<u8>>,
    pub thumb_bytes: Option<Vec<u8>>,
}

pub fn clipboard_assets_dir() -> PathBuf {
    data_dir().join("clipboard")
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn is_pure_url(s: &str) -> bool {
    if s.is_empty() || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port
            .strip_prefix('[')
            .and_then(|h| h.split(']').next())
            .unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') {
        return false;
    }
    host == "localhost" || host.contains('.')
}

pub fn classify_clipboard_text(raw: &str) -> Option<(ClipKind, String)> {
    if raw.len() > MAX_TEXT_BYTES {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_pure_url(trimmed) {
        Some((ClipKind::Link, trimmed.to_string()))
    } else {
        Some((ClipKind::Text, raw.to_string()))
    }
}

pub fn format_clipboard_paste_text(text: &str, add_trailing_space: bool) -> String {
    if add_trailing_space && !text.is_empty() && !text.ends_with(char::is_whitespace) {
        format!("{text} ")
    } else {
        text.to_string()
    }
}

fn collect_item_asset_names(item: &ClipboardItem, out: &mut Vec<String>) {
    if let Some(img) = &item.image_file {
        out.push(img.clone());
    }
    if let Some(thumb) = &item.thumb_file {
        out.push(thumb.clone());
    }
}

pub fn sort_history(history: &mut [ClipboardItem]) {
    history.sort_by(|a, b| match (a.pinned, b.pinned) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (true, true) => {
            let ap = a.pinned_at.unwrap_or(a.created_at);
            let bp = b.pinned_at.unwrap_or(b.created_at);
            bp.cmp(&ap).then_with(|| b.created_at.cmp(&a.created_at))
        }
        (false, false) => b.created_at.cmp(&a.created_at),
    });
}

pub fn sort_favorites(favorites: &mut [ClipboardItem]) {
    favorites.sort_by_key(|a| std::cmp::Reverse(a.created_at));
}

fn trim_history_to_cap(history: &mut Vec<ClipboardItem>) -> Vec<String> {
    sort_history(history);
    let mut removed = Vec::new();
    let mut unpinned_count = history.iter().filter(|i| !i.pinned).count();
    while unpinned_count > MAX_HISTORY_ITEMS {
        if let Some(idx) = history.iter().rposition(|i| !i.pinned) {
            let evicted = history.remove(idx);
            collect_item_asset_names(&evicted, &mut removed);
            unpinned_count -= 1;
        } else {
            break;
        }
    }
    removed
}

pub fn add_text_entry(
    store: &mut ClipboardHistoryPayload,
    raw: &str,
    now_ms: u64,
    seq_hint: u64,
) -> Option<Vec<String>> {
    let (kind, value) = classify_clipboard_text(raw)?;
    let content_hash = sha256_hex(value.as_bytes());
    let byte_size = Some(value.len() as u64);

    if let Some(pos) = store
        .favorites
        .iter()
        .position(|i| i.kind == kind && i.content_hash == content_hash)
    {
        store.favorites[pos].created_at = now_ms;
        sort_favorites(&mut store.favorites);
        return Some(Vec::new());
    }

    if let Some(pos) = store
        .history
        .iter()
        .position(|i| i.kind == kind && i.content_hash == content_hash)
    {
        store.history[pos].created_at = now_ms;
        sort_history(&mut store.history);
        return Some(Vec::new());
    }

    let short_hash: String = content_hash.chars().take(10).collect();
    store.history.insert(
        0,
        ClipboardItem {
            id: format!("{now_ms}-{seq_hint}-{short_hash}"),
            kind,
            text: Some(value),
            image_file: None,
            thumb_file: None,
            width: None,
            height: None,
            byte_size,
            content_hash,
            created_at: now_ms,
            favorite: false,
            pinned: false,
            pinned_at: None,
        },
    );

    Some(trim_history_to_cap(&mut store.history))
}

pub fn add_image_entry<F>(
    store: &mut ClipboardHistoryPayload,
    prepared: PreparedClipboardImage,
    now_ms: u64,
    seq_hint: u64,
    write_assets: F,
) -> Option<Vec<String>>
where
    F: FnOnce(&str, &str, &[u8], &[u8]) -> bool,
{
    if let Some(pos) = store
        .favorites
        .iter()
        .position(|i| i.kind == ClipKind::Image && i.content_hash == prepared.sha256)
    {
        store.favorites[pos].created_at = now_ms;
        sort_favorites(&mut store.favorites);
        return Some(Vec::new());
    }

    if let Some(pos) = store
        .history
        .iter()
        .position(|i| i.kind == ClipKind::Image && i.content_hash == prepared.sha256)
    {
        store.history[pos].created_at = now_ms;
        sort_history(&mut store.history);
        return Some(Vec::new());
    }

    let short_hash: String = prepared.sha256.chars().take(12).collect();
    let id = format!("{now_ms}-{seq_hint}-{short_hash}");
    let img_name = format!("img_{id}.png");
    let thumb_name = format!("thumb_{id}.png");
    if !write_assets(
        &img_name,
        &thumb_name,
        &prepared.png_bytes,
        &prepared.thumb_bytes,
    ) {
        return None;
    }

    store.history.insert(
        0,
        ClipboardItem {
            id,
            kind: ClipKind::Image,
            text: None,
            image_file: Some(img_name),
            thumb_file: Some(thumb_name),
            width: Some(prepared.width),
            height: Some(prepared.height),
            byte_size: Some(prepared.png_bytes.len() as u64),
            content_hash: prepared.sha256,
            created_at: now_ms,
            favorite: false,
            pinned: false,
            pinned_at: None,
        },
    );

    Some(trim_history_to_cap(&mut store.history))
}

pub fn toggle_favorite_item(
    store: &mut ClipboardHistoryPayload,
    id: &str,
) -> Option<(bool, Vec<String>)> {
    if let Some(pos) = store.history.iter().position(|i| i.id == id) {
        let mut item = store.history.remove(pos);
        item.favorite = true;
        item.pinned = false;
        item.pinned_at = None;
        store.favorites.insert(0, item);
        sort_favorites(&mut store.favorites);
        return Some((true, Vec::new()));
    }

    if let Some(pos) = store.favorites.iter().position(|i| i.id == id) {
        let mut item = store.favorites.remove(pos);
        item.favorite = false;
        item.pinned = false;
        item.pinned_at = None;
        store.history.push(item);
        let orphaned = trim_history_to_cap(&mut store.history);
        return Some((false, orphaned));
    }

    None
}

pub fn toggle_pin_item(
    store: &mut ClipboardHistoryPayload,
    id: &str,
    now_ms: u64,
) -> Option<(bool, Vec<String>)> {
    let pos = store.history.iter().position(|i| i.id == id)?;
    let next_pinned = !store.history[pos].pinned;
    store.history[pos].pinned = next_pinned;
    store.history[pos].pinned_at = if next_pinned { Some(now_ms) } else { None };
    let orphaned = trim_history_to_cap(&mut store.history);
    Some((next_pinned, orphaned))
}

pub fn remove_clipboard_item_from_store(
    store: &mut ClipboardHistoryPayload,
    id: &str,
) -> Option<(ClipboardItem, bool, usize, Vec<String>)> {
    if let Some(pos) = store.favorites.iter().position(|i| i.id == id) {
        let item = store.favorites.remove(pos);
        let mut assets = Vec::new();
        collect_item_asset_names(&item, &mut assets);
        return Some((item, true, pos, assets));
    }

    if let Some(pos) = store.history.iter().position(|i| i.id == id) {
        let item = store.history.remove(pos);
        let mut assets = Vec::new();
        collect_item_asset_names(&item, &mut assets);
        return Some((item, false, pos, assets));
    }

    None
}

pub fn restore_clipboard_item_in_store(
    store: &mut ClipboardHistoryPayload,
    mut item: ClipboardItem,
    to_favorites: bool,
    _index: usize,
) -> Vec<String> {
    store.history.retain(|i| i.id != item.id);
    store.favorites.retain(|i| i.id != item.id);

    if to_favorites {
        item.favorite = true;
        item.pinned = false;
        item.pinned_at = None;
        store.favorites.push(item);
        sort_favorites(&mut store.favorites);
        Vec::new()
    } else {
        item.favorite = false;
        store.history.push(item);
        trim_history_to_cap(&mut store.history)
    }
}

pub fn read_item_asset_bytes(item: &ClipboardItem) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let dir = clipboard_assets_dir();
    let img_bytes = item
        .image_file
        .as_deref()
        .filter(|n| is_safe_asset_name(n))
        .and_then(|n| fs::read(dir.join(n)).ok());
    let thumb_bytes = item
        .thumb_file
        .as_deref()
        .filter(|n| is_safe_asset_name(n))
        .and_then(|n| fs::read(dir.join(n)).ok());
    (img_bytes, thumb_bytes)
}

pub fn restore_deleted_asset_bytes(record: &DeletedClipRecord) -> bool {
    if record.item.kind != ClipKind::Image {
        return true;
    }
    let dir = clipboard_assets_dir();
    if fs::create_dir_all(&dir).is_err() {
        return false;
    }
    if let (Some(name), Some(bytes)) = (&record.item.image_file, &record.img_bytes) {
        if !is_safe_asset_name(name) || fs::write(dir.join(name), bytes).is_err() {
            return false;
        }
    }
    if let (Some(name), Some(bytes)) = (&record.item.thumb_file, &record.thumb_bytes) {
        if !is_safe_asset_name(name) || fs::write(dir.join(name), bytes).is_err() {
            return false;
        }
    }
    true
}

pub fn clear_non_favorite_history(store: &mut ClipboardHistoryPayload) -> Vec<String> {
    let mut orphaned = Vec::new();
    store.history.retain(|item| {
        if item.pinned {
            true
        } else {
            collect_item_asset_names(item, &mut orphaned);
            false
        }
    });
    sort_history(&mut store.history);
    orphaned
}

pub fn delete_asset_files(names: &[String]) {
    let dir = clipboard_assets_dir();
    for name in names {
        if is_safe_asset_name(name) {
            let _ = fs::remove_file(dir.join(name));
        }
    }
}

pub fn is_safe_asset_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && name.ends_with(".png")
}

fn write_asset_pair(img_name: &str, thumb_name: &str, png: &[u8], thumb: &[u8]) -> bool {
    let dir = clipboard_assets_dir();
    if fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let img_path = dir.join(img_name);
    let thumb_path = dir.join(thumb_name);
    if fs::write(&img_path, png).is_err() {
        return false;
    }
    if fs::write(&thumb_path, thumb).is_err() {
        let _ = fs::remove_file(&img_path);
        return false;
    }
    true
}

pub fn write_image_to_store(
    store: &mut ClipboardHistoryPayload,
    prepared: PreparedClipboardImage,
    now_ms: u64,
    seq_hint: u64,
) -> Option<Vec<String>> {
    add_image_entry(store, prepared, now_ms, seq_hint, write_asset_pair)
}

pub fn load_clipboard_store() -> ClipboardHistoryPayload {
    let path = data_dir().join(STORE_FILENAME);
    let mut payload: ClipboardHistoryPayload = match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => ClipboardHistoryPayload::default(),
    };
    for item in &mut payload.history {
        item.favorite = false;
        if !item.pinned {
            item.pinned_at = None;
        }
    }
    for item in &mut payload.favorites {
        item.favorite = true;
        item.pinned = false;
        item.pinned_at = None;
    }
    sort_favorites(&mut payload.favorites);
    let orphaned = trim_history_to_cap(&mut payload.history);
    delete_asset_files(&orphaned);
    cleanup_orphaned_assets(&payload);
    payload
}

pub fn save_clipboard_store(store: &ClipboardHistoryPayload) {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(STORE_FILENAME);
    let tmp = dir.join(format!("{STORE_FILENAME}.tmp"));
    if let Ok(json) = serde_json::to_string_pretty(store) {
        if fs::write(&tmp, &json).is_ok() && fs::rename(&tmp, &path).is_err() {
            let _ = fs::write(&path, json);
            let _ = fs::remove_file(&tmp);
        }
    }
}

fn cleanup_orphaned_assets(store: &ClipboardHistoryPayload) {
    let dir = clipboard_assets_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    let mut live: HashSet<String> = HashSet::new();
    for item in store.history.iter().chain(store.favorites.iter()) {
        if let Some(f) = &item.image_file {
            live.insert(f.clone());
        }
        if let Some(f) = &item.thumb_file {
            live.insert(f.clone());
        }
    }
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !live.contains(&name) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_pure_urls_as_links_and_mixed_text_as_text() {
        assert_eq!(
            classify_clipboard_text("https://github.com/xAbdoAT/MacMoji"),
            Some((
                ClipKind::Link,
                "https://github.com/xAbdoAT/MacMoji".to_string()
            ))
        );
        assert_eq!(
            classify_clipboard_text("  http://localhost:3000/api?x=1  "),
            Some((ClipKind::Link, "http://localhost:3000/api?x=1".to_string()))
        );
        assert_eq!(
            classify_clipboard_text("Check https://github.com/xAbdoAT/MacMoji out"),
            Some((
                ClipKind::Text,
                "Check https://github.com/xAbdoAT/MacMoji out".to_string()
            ))
        );
        assert_eq!(
            classify_clipboard_text("https://a.com https://b.com"),
            Some((ClipKind::Text, "https://a.com https://b.com".to_string()))
        );
        assert_eq!(
            classify_clipboard_text("   \n\t  "),
            None,
            "whitespace-only text should be ignored"
        );
    }

    #[test]
    fn trailing_space_only_appends_when_enabled_and_not_already_whitespace() {
        assert_eq!(
            format_clipboard_paste_text("https://example.com", true),
            "https://example.com "
        );
        assert_eq!(format_clipboard_paste_text("hello", true), "hello ");
        assert_eq!(format_clipboard_paste_text("hello ", true), "hello ");
        assert_eq!(format_clipboard_paste_text("line\n", true), "line\n");
        assert_eq!(format_clipboard_paste_text("hello", false), "hello");
    }

    #[test]
    fn favorites_move_between_history_and_favorites_and_survive_clear_and_cap() {
        let mut store = ClipboardHistoryPayload::default();
        add_text_entry(&mut store, "pinned quote", 1000, 1).unwrap();
        let fav_id = store.history[0].id.clone();

        let (fav_state, _) = toggle_favorite_item(&mut store, &fav_id).unwrap();
        assert!(fav_state);
        assert!(store.history.is_empty());
        assert_eq!(store.favorites.len(), 1);
        assert_eq!(store.favorites[0].id, fav_id);

        for i in 0..105 {
            add_text_entry(&mut store, &format!("entry-{i}"), 2000 + i as u64, i as u64);
        }
        assert_eq!(store.history.len(), MAX_HISTORY_ITEMS);
        assert_eq!(store.favorites.len(), 1);
        assert_eq!(store.history[0].text.as_deref(), Some("entry-104"));

        clear_non_favorite_history(&mut store);
        assert!(store.history.is_empty());
        assert_eq!(store.favorites.len(), 1);

        let (unfav_state, _) = toggle_favorite_item(&mut store, &fav_id).unwrap();
        assert!(!unfav_state);
        assert!(store.favorites.is_empty());
        assert_eq!(store.history.len(), 1);
        assert_eq!(store.history[0].id, fav_id);
    }

    #[test]
    fn pinned_items_stay_at_top_newest_pinned_first_and_survive_cap_and_clear() {
        let mut store = ClipboardHistoryPayload::default();
        add_text_entry(&mut store, "first", 100, 1).unwrap();
        add_text_entry(&mut store, "second", 200, 2).unwrap();
        add_text_entry(&mut store, "third", 300, 3).unwrap();

        let first_id = store
            .history
            .iter()
            .find(|i| i.text.as_deref() == Some("first"))
            .unwrap()
            .id
            .clone();
        let second_id = store
            .history
            .iter()
            .find(|i| i.text.as_deref() == Some("second"))
            .unwrap()
            .id
            .clone();

        assert!(toggle_pin_item(&mut store, &first_id, 500).unwrap().0);
        assert!(toggle_pin_item(&mut store, &second_id, 600).unwrap().0);

        // Newest pinned appears first, unpinned sorted newest created_at after
        assert_eq!(store.history[0].text.as_deref(), Some("second"));
        assert_eq!(store.history[1].text.as_deref(), Some("first"));
        assert_eq!(store.history[2].text.as_deref(), Some("third"));

        for i in 0..105 {
            add_text_entry(&mut store, &format!("fill-{i}"), 1000 + i as u64, i as u64);
        }
        assert_eq!(store.history.len(), MAX_HISTORY_ITEMS + 2);
        assert_eq!(store.history[0].text.as_deref(), Some("second"));
        assert_eq!(store.history[1].text.as_deref(), Some("first"));

        clear_non_favorite_history(&mut store);
        assert_eq!(store.history.len(), 2);
        assert_eq!(store.history[0].text.as_deref(), Some("second"));
        assert_eq!(store.history[1].text.as_deref(), Some("first"));

        // Re-copying a pinned item preserves its pinned status
        add_text_entry(&mut store, "first", 9000, 9).unwrap();
        assert!(
            store
                .history
                .iter()
                .find(|i| i.text.as_deref() == Some("first"))
                .unwrap()
                .pinned
        );

        // Unpinning returns item to normal created_at position
        let unpinned_first = toggle_pin_item(&mut store, &first_id, 9500);
        assert!(!unpinned_first.unwrap().0);
        assert_eq!(store.history[0].text.as_deref(), Some("second"));
        assert_eq!(store.history[1].text.as_deref(), Some("first"));
        assert!(!store.history[1].pinned);
    }

    #[test]
    fn single_item_delete_and_restore_works_for_history_and_favorites() {
        let mut store = ClipboardHistoryPayload::default();
        add_text_entry(&mut store, "alpha", 100, 1).unwrap();
        add_text_entry(&mut store, "beta", 200, 2).unwrap();
        let beta_id = store.history[0].id.clone();

        let (removed, from_favs, idx, _) =
            remove_clipboard_item_from_store(&mut store, &beta_id).unwrap();
        assert!(!from_favs);
        assert_eq!(store.history.len(), 1);

        restore_clipboard_item_in_store(&mut store, removed, from_favs, idx);
        assert_eq!(store.history.len(), 2);
        assert_eq!(store.history[0].text.as_deref(), Some("beta"));

        // Favorite and delete from Favorites, then restore
        toggle_favorite_item(&mut store, &beta_id).unwrap();
        let (removed_fav, was_fav, fav_idx, _) =
            remove_clipboard_item_from_store(&mut store, &beta_id).unwrap();
        assert!(was_fav);
        assert!(store.favorites.is_empty());

        restore_clipboard_item_in_store(&mut store, removed_fav, was_fav, fav_idx);
        assert_eq!(store.favorites.len(), 1);
        assert_eq!(store.favorites[0].id, beta_id);
        assert!(store.favorites[0].favorite);
    }

    #[test]
    fn image_cap_evicts_oldest_and_returns_orphans_while_keeping_favorites_and_pins() {
        let mut store = ClipboardHistoryPayload::default();
        let make_img = |tag: u8| PreparedClipboardImage {
            png_bytes: vec![tag; 64],
            thumb_bytes: vec![tag; 16],
            width: 100,
            height: 80,
            sha256: format!("hash_{tag:03}"),
        };

        let write_ok = |_: &str, _: &str, _: &[u8], _: &[u8]| true;
        add_image_entry(&mut store, make_img(0), 100, 0, write_ok);
        let fav_id = store.history[0].id.clone();
        toggle_favorite_item(&mut store, &fav_id).unwrap();

        add_image_entry(&mut store, make_img(250), 150, 1, write_ok);
        let pin_id = store.history[0].id.clone();
        toggle_pin_item(&mut store, &pin_id, 160).unwrap();

        for i in 1..=101u8 {
            add_image_entry(&mut store, make_img(i), 200 + i as u64, i as u64, write_ok);
        }
        assert_eq!(store.history.len(), MAX_HISTORY_ITEMS + 1);
        assert_eq!(store.favorites.len(), 1);
        assert!(store.history[0].pinned);

        let orphans = clear_non_favorite_history(&mut store);
        assert_eq!(orphans.len(), MAX_HISTORY_ITEMS * 2);
        assert_eq!(store.history.len(), 1);
        assert!(store.history[0].pinned);
        assert_eq!(store.favorites.len(), 1);
    }
}

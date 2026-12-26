use crate::storage::data_dir;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Read;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const FAVICONS_DIR_NAME: &str = "favicons";
const INDEX_FILENAME: &str = "index.json";
const MAX_FAVICON_BYTES: usize = 256 * 1024;
const MAX_HTML_SNIFF_BYTES: usize = 64 * 1024;
const MAX_CACHE_ENTRIES: usize = 300;
const HIT_TTL_SECS: u64 = 14 * 24 * 3600;
const MISS_TTL_SECS: u64 = 24 * 3600;
const FETCH_TIMEOUT_SECS: u64 = 3;
const MAX_WORKERS: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaviconCacheEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaviconReadyPayload {
    pub origin_key: String,
    pub file_name: Option<String>,
}

struct FaviconJob {
    app: AppHandle,
    origin_key: String,
}

static MEMORY_INDEX: OnceLock<Mutex<HashMap<String, FaviconCacheEntry>>> = OnceLock::new();
static IN_FLIGHT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static JOB_QUEUE: OnceLock<(Mutex<VecDeque<FaviconJob>>, Condvar)> = OnceLock::new();
static WORKERS_STARTED: OnceLock<()> = OnceLock::new();

fn favicons_dir() -> PathBuf {
    data_dir().join(FAVICONS_DIR_NAME)
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sha256_prefix_hex(input: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(input);
    let digest = h.finalize();
    digest
        .iter()
        .take(12)
        .map(|b| format!("{:02x}", b))
        .collect()
}

pub fn is_safe_favicon_filename(name: &str) -> bool {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return false;
    }
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && mime_for_extension(ext).is_some()
}

pub fn mime_for_extension(ext: &str) -> Option<&'static str> {
    match ext.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "ico" => Some("image/x-icon"),
        "svg" => Some("image/svg+xml"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

pub fn read_cached_favicon_bytes(filename: &str) -> Option<(&'static str, Vec<u8>)> {
    if !is_safe_favicon_filename(filename) {
        return None;
    }
    let (_, ext) = filename.rsplit_once('.')?;
    let mime = mime_for_extension(ext)?;
    let bytes = fs::read(favicons_dir().join(filename)).ok()?;
    if bytes.is_empty() || bytes.len() > MAX_FAVICON_BYTES {
        return None;
    }
    Some((mime, bytes))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrlOrigin {
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
    pub origin_key: String,
}

pub fn parse_url_origin(raw: &str) -> Option<ParsedUrlOrigin> {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let (scheme, rest) = if let Some(r) = lower.strip_prefix("https://") {
        ("https", r)
    } else {
        let r = lower.strip_prefix("http://")?;
        ("http", r)
    };

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    if host_port.is_empty() {
        return None;
    }

    let (host, port) = if host_port.starts_with('[') {
        let end = host_port.find(']')?;
        let host_slice = &host_port[1..end];
        if host_slice.is_empty() {
            return None;
        }
        let after = &host_port[end + 1..];
        let port = if let Some(p_str) = after.strip_prefix(':') {
            p_str.parse::<u16>().ok()
        } else {
            None
        };
        (format!("[{host_slice}]"), port)
    } else if let Some((h, p_str)) = host_port.rsplit_once(':') {
        let port = if p_str.is_empty() {
            None
        } else {
            Some(p_str.parse::<u16>().ok()?)
        };
        (h.to_string(), port)
    } else {
        (host_port.to_string(), None)
    };

    let bare_host = host.trim_matches(['[', ']']);
    if bare_host.is_empty() || bare_host.starts_with('.') || bare_host.ends_with('.') {
        return None;
    }
    if !(bare_host == "localhost" || bare_host.contains('.') || bare_host.contains(':')) {
        return None;
    }

    let effective_port = match (scheme, port) {
        ("http", Some(80)) | ("https", Some(443)) => None,
        (_, p) => p,
    };

    let origin_key = match effective_port {
        Some(p) => format!("{scheme}://{host}:{p}"),
        None => format!("{scheme}://{host}"),
    };

    Some(ParsedUrlOrigin {
        scheme: scheme.to_string(),
        host,
        port: effective_port,
        origin_key,
    })
}

pub fn origin_key_from_url(raw: &str) -> Option<String> {
    parse_url_origin(raw).map(|o| o.origin_key)
}

fn is_two_part_public_suffix(second_last: &str, last: &str) -> bool {
    matches!(
        (second_last, last),
        ("co", "uk")
            | ("org", "uk")
            | ("gov", "uk")
            | ("ac", "uk")
            | ("net", "uk")
            | ("me", "uk")
            | ("com", "au")
            | ("net", "au")
            | ("org", "au")
            | ("edu", "au")
            | ("co", "jp")
            | ("ne", "jp")
            | ("or", "jp")
            | ("ac", "jp")
            | ("com", "br")
            | ("org", "br")
            | ("com", "cn")
            | ("net", "cn")
            | ("org", "cn")
            | ("com", "tw")
            | ("co", "kr")
            | ("com", "mx")
            | ("co", "in")
            | ("co", "nz")
            | ("co", "za")
            | ("com", "sg")
            | ("com", "tr")
            | ("com", "sa")
            | ("com", "eg")
            | ("com", "ae")
    )
}

pub fn extract_base_domain(host: &str) -> Option<String> {
    let bare = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if bare.is_empty() || bare == "localhost" || bare.parse::<IpAddr>().is_ok() {
        return None;
    }
    let labels: Vec<&str> = bare.split('.').collect();
    if labels.len() < 3 {
        return None;
    }
    let len = labels.len();
    if is_two_part_public_suffix(labels[len - 2], labels[len - 1]) {
        if len > 3 {
            Some(labels[len - 3..].join("."))
        } else {
            None
        }
    } else {
        Some(labels[len - 2..].join("."))
    }
}

pub fn detect_favicon_kind(
    bytes: &[u8],
    content_type: Option<&str>,
) -> Option<(&'static str, &'static str)> {
    if bytes.is_empty() || bytes.len() > MAX_FAVICON_BYTES {
        return None;
    }
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(("png", "image/png"));
    }
    let is_ico = bytes.starts_with(&[0x00, 0x00, 0x01, 0x00])
        || bytes.starts_with(&[0x00, 0x00, 0x02, 0x00]);
    if is_ico {
        return Some(("ico", "image/x-icon"));
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(("gif", "image/gif"));
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(("jpg", "image/jpeg"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("webp", "image/webp"));
    }

    let ct_is_svg = content_type
        .map(|ct| ct.to_ascii_lowercase().contains("svg"))
        .unwrap_or(false);
    if let Ok(text) = std::str::from_utf8(bytes) {
        let lower = text.trim_start().to_ascii_lowercase();
        let has_xml_svg = lower.starts_with("<?xml") && lower.contains("<svg");
        let looks_svg = lower.starts_with("<svg") || has_xml_svg;
        let unsafe_svg = lower.contains("<script") || lower.contains("javascript:");
        if (looks_svg || ct_is_svg) && lower.contains("<svg") && !unsafe_svg {
            return Some(("svg", "image/svg+xml"));
        }
    }

    None
}

fn extract_tag_attr<'a>(tag: &'a str, attr_name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let needle = attr_name.as_bytes();
    let mut pos = 0;

    while pos + needle.len() < bytes.len() {
        let found = lower[pos..].find(attr_name)?;
        let idx = pos + found;
        let prev_ok = idx == 0 || bytes[idx - 1].is_ascii_whitespace();
        let mut cursor = idx + needle.len();
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if prev_ok && cursor < bytes.len() && bytes[cursor] == b'=' {
            cursor += 1;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor >= tag.len() {
                return None;
            }
            let quote = tag.as_bytes()[cursor];
            if quote == b'"' || quote == b'\'' {
                let start = cursor + 1;
                let end = tag[start..].find(quote as char)?;
                return Some(tag[start..start + end].trim());
            }
            let start = cursor;
            let end = tag[start..]
                .find(|c: char| c.is_ascii_whitespace() || c == '>')
                .unwrap_or(tag.len() - start);
            return Some(tag[start..start + end].trim());
        }
        pos = idx + needle.len();
    }

    None
}

pub fn extract_html_icon_href(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut pos = 0usize;
    let mut fallback_apple: Option<String> = None;

    while let Some(rel_start) = lower[pos..].find("<link") {
        let start = pos + rel_start;
        let Some(tag_end_rel) = lower[start..].find('>') else {
            break;
        };
        let end = start + tag_end_rel + 1;
        let tag = &html[start..end];

        let rel_attr = extract_tag_attr(tag, "rel");
        let href_attr = extract_tag_attr(tag, "href");
        if let (Some(rel), Some(href)) = (rel_attr, href_attr) {
            let rel_low = rel.to_ascii_lowercase();
            let tokens: Vec<&str> = rel_low.split_whitespace().collect();
            let trimmed_href = href.trim();
            if !trimmed_href.is_empty() && !trimmed_href.to_ascii_lowercase().starts_with("data:") {
                if tokens.contains(&"icon") {
                    return Some(trimmed_href.to_string());
                }
                if fallback_apple.is_none() && tokens.contains(&"apple-touch-icon") {
                    fallback_apple = Some(trimmed_href.to_string());
                }
            }
        }
        pos = end;
    }

    fallback_apple
}

pub fn resolve_icon_url(origin_base: &str, href: &str) -> Option<String> {
    let trimmed = href.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Some(trimmed.to_string());
    }
    if lower.starts_with("javascript:") || lower.starts_with("data:") {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("//") {
        let scheme = if origin_base.starts_with("http://") {
            "http"
        } else {
            "https"
        };
        return Some(format!("{scheme}://{rest}"));
    }
    let clean_base = origin_base.trim_end_matches('/');
    if trimmed.starts_with('/') {
        Some(format!("{clean_base}{trimmed}"))
    } else {
        Some(format!("{clean_base}/{trimmed}"))
    }
}

fn memory_index_lock() -> &'static Mutex<HashMap<String, FaviconCacheEntry>> {
    MEMORY_INDEX.get_or_init(|| Mutex::new(load_index_from_disk()))
}

fn in_flight_lock() -> &'static Mutex<HashSet<String>> {
    IN_FLIGHT.get_or_init(|| Mutex::new(HashSet::new()))
}

fn job_queue() -> &'static (Mutex<VecDeque<FaviconJob>>, Condvar) {
    JOB_QUEUE.get_or_init(|| (Mutex::new(VecDeque::new()), Condvar::new()))
}

fn load_index_from_disk() -> HashMap<String, FaviconCacheEntry> {
    let path = favicons_dir().join(INDEX_FILENAME);
    let mut map: HashMap<String, FaviconCacheEntry> = match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => HashMap::new(),
    };
    let dir = favicons_dir();
    for entry in map.values_mut() {
        if let Some(fname) = &entry.file {
            if !is_safe_favicon_filename(fname) || !dir.join(fname).is_file() {
                entry.file = None;
                entry.updated_at = 0;
            }
        }
    }
    map
}

fn save_index_to_disk(map: &HashMap<String, FaviconCacheEntry>) {
    let dir = favicons_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(INDEX_FILENAME);
    let tmp = dir.join(format!("{INDEX_FILENAME}.tmp"));
    if let Ok(json) = serde_json::to_string_pretty(map) {
        if fs::write(&tmp, &json).is_ok() && fs::rename(&tmp, &path).is_err() {
            let _ = fs::write(&path, json);
            let _ = fs::remove_file(&tmp);
        }
    }
}

fn trim_index_to_cap(map: &mut HashMap<String, FaviconCacheEntry>) -> Vec<String> {
    let mut removed_files = Vec::new();
    while map.len() > MAX_CACHE_ENTRIES {
        let oldest_key = map
            .iter()
            .min_by_key(|(_, entry)| entry.updated_at)
            .map(|(k, _)| k.clone());
        let Some(k) = oldest_key else {
            break;
        };
        if let Some(removed) = map.remove(&k) {
            if let Some(f) = removed.file {
                let still_referenced = map.values().any(|e| e.file.as_deref() == Some(&f));
                if !still_referenced {
                    removed_files.push(f);
                }
            }
        }
    }
    removed_files
}

fn entry_is_fresh(entry: &FaviconCacheEntry, now_secs: u64) -> Option<Option<&str>> {
    match entry.file.as_deref() {
        Some(f) if now_secs.saturating_sub(entry.updated_at) <= HIT_TTL_SECS => Some(Some(f)),
        None if now_secs.saturating_sub(entry.updated_at) <= MISS_TTL_SECS => Some(None),
        _ => None,
    }
}

pub fn cached_favicons_snapshot() -> HashMap<String, String> {
    let now_secs = now_unix_secs();
    let index = memory_index_lock().lock().unwrap();
    let mut out = HashMap::new();
    for (origin_key, entry) in index.iter() {
        if let Some(Some(f)) = entry_is_fresh(entry, now_secs) {
            out.insert(origin_key.clone(), f.to_string());
        }
    }
    out
}

fn read_limited_body(resp: reqwest::blocking::Response, cap: usize) -> Option<Vec<u8>> {
    let mut reader = resp.take((cap + 1) as u64);
    let mut buf = Vec::new();
    reader.read_to_end(&mut buf).ok()?;
    if buf.is_empty() || buf.len() > cap {
        return None;
    }
    Some(buf)
}

fn fetch_image_url(client: &Client, url: &str) -> Option<(&'static str, Vec<u8>)> {
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let bytes = read_limited_body(resp, MAX_FAVICON_BYTES)?;
    let (ext, _mime) = detect_favicon_kind(&bytes, ct.as_deref())?;
    Some((ext, bytes))
}

fn fetch_origin_favicon(client: &Client, origin_base: &str) -> Option<(&'static str, Vec<u8>)> {
    let direct_ico = format!("{}/favicon.ico", origin_base.trim_end_matches('/'));
    if let Some(found) = fetch_image_url(client, &direct_ico) {
        return Some(found);
    }

    let html_resp = client.get(origin_base).send().ok()?;
    if !html_resp.status().is_success() {
        return None;
    }
    let ct_is_html = html_resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|ct| {
            let low = ct.to_ascii_lowercase();
            low.contains("text/html") || low.contains("application/xhtml")
        })
        .unwrap_or(true);
    if !ct_is_html {
        return None;
    }

    let final_base = {
        let u = html_resp.url();
        origin_key_from_url(u.as_str()).unwrap_or_else(|| origin_base.to_string())
    };
    let html_bytes = read_limited_body(html_resp, MAX_HTML_SNIFF_BYTES)?;
    let html = String::from_utf8_lossy(&html_bytes);
    let href = extract_html_icon_href(&html)?;
    let icon_url = resolve_icon_url(&final_base, &href)?;
    fetch_image_url(client, &icon_url)
}

fn resolve_and_store_origin(origin_key: &str) -> Option<String> {
    let parsed = parse_url_origin(origin_key)?;
    let client = Client::builder()
        .user_agent(format!(
            "MacMoji/{} (https://github.com/xAbdoAT/MacMoji)",
            crate::app_updater::CURRENT_VERSION
        ))
        .timeout(Duration::from_secs(FETCH_TIMEOUT_SECS))
        .build()
        .ok()?;

    let mut fetched = fetch_origin_favicon(&client, &parsed.origin_key);
    if fetched.is_none() {
        if let Some(base_domain) = extract_base_domain(&parsed.host) {
            let fallback_origin = format!("{}://{}", parsed.scheme, base_domain);
            fetched = fetch_origin_favicon(&client, &fallback_origin);
            if fetched.is_none() && parsed.scheme == "http" {
                let https_fallback = format!("https://{base_domain}");
                fetched = fetch_origin_favicon(&client, &https_fallback);
            }
        }
    }

    let dir = favicons_dir();
    let _ = fs::create_dir_all(&dir);
    let now_secs = now_unix_secs();

    let saved_file = match fetched {
        Some((ext, bytes)) => {
            let fname = format!("{}.{ext}", sha256_prefix_hex(&bytes));
            let path = dir.join(&fname);
            if fs::write(&path, &bytes).is_ok() {
                Some(fname)
            } else {
                None
            }
        }
        None => None,
    };

    let evicted = {
        let mut index = memory_index_lock().lock().unwrap();
        index.insert(
            origin_key.to_string(),
            FaviconCacheEntry {
                file: saved_file.clone(),
                updated_at: now_secs,
            },
        );
        let evicted = trim_index_to_cap(&mut index);
        save_index_to_disk(&index);
        evicted
    };

    for fname in evicted {
        if is_safe_favicon_filename(&fname) {
            let _ = fs::remove_file(dir.join(fname));
        }
    }

    saved_file
}

fn ensure_workers_started() {
    WORKERS_STARTED.get_or_init(|| {
        for _ in 0..MAX_WORKERS {
            thread::spawn(|| {
                let (lock, cv) = job_queue();
                loop {
                    let job = {
                        let mut guard = lock.lock().unwrap();
                        while guard.is_empty() {
                            guard = cv.wait(guard).unwrap();
                        }
                        guard.pop_front()
                    };
                    let Some(job) = job else {
                        continue;
                    };
                    let enabled = job
                        .app
                        .state::<crate::AppState>()
                        .config
                        .lock()
                        .unwrap()
                        .fetch_link_icons;
                    let resolved = if enabled {
                        resolve_and_store_origin(&job.origin_key)
                    } else {
                        None
                    };
                    in_flight_lock().lock().unwrap().remove(&job.origin_key);
                    if enabled {
                        let _ = job.app.emit(
                            "link-favicon-ready",
                            FaviconReadyPayload {
                                origin_key: job.origin_key,
                                file_name: resolved,
                            },
                        );
                    }
                }
            });
        }
    });
}

pub fn enqueue_or_get_favicons(app: &AppHandle, urls: &[String]) -> HashMap<String, String> {
    let now_secs = now_unix_secs();
    let mut hits = HashMap::new();
    let mut to_fetch = Vec::new();
    let mut seen_origins = HashSet::new();

    {
        let index = memory_index_lock().lock().unwrap();
        for url in urls {
            let Some(origin_key) = origin_key_from_url(url) else {
                continue;
            };
            if !seen_origins.insert(origin_key.clone()) {
                continue;
            }
            if let Some(entry) = index.get(&origin_key) {
                match entry_is_fresh(entry, now_secs) {
                    Some(Some(fname)) => {
                        hits.insert(origin_key, fname.to_string());
                        continue;
                    }
                    Some(None) => {
                        hits.insert(origin_key, String::new());
                        continue;
                    }
                    None => {}
                }
            }
            to_fetch.push(origin_key);
        }
    }

    if !to_fetch.is_empty() {
        ensure_workers_started();
        let mut inflight = in_flight_lock().lock().unwrap();
        let (q_lock, cv) = job_queue();
        let mut queue = q_lock.lock().unwrap();
        for origin_key in to_fetch {
            if inflight.insert(origin_key.clone()) {
                queue.push_back(FaviconJob {
                    app: app.clone(),
                    origin_key,
                });
            }
        }
        cv.notify_all();
    }

    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_normalized_origin_keys() {
        let u1 = origin_key_from_url("https://Sub.Example.COM:443/path?x=1");
        assert_eq!(u1.as_deref(), Some("https://sub.example.com"));
        let u2 = origin_key_from_url("http://localhost:3000/test");
        assert_eq!(u2.as_deref(), Some("http://localhost:3000"));
        let u3 = origin_key_from_url("https://github.com/xAbdoAT/MacMoji");
        assert_eq!(u3.as_deref(), Some("https://github.com"));
        assert_eq!(origin_key_from_url("not a url"), None);
    }

    #[test]
    fn extracts_base_domain_for_subdomains_and_public_suffixes() {
        assert_eq!(
            extract_base_domain("sub.example.com").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            extract_base_domain("a.b.example.com").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            extract_base_domain("news.bbc.co.uk").as_deref(),
            Some("bbc.co.uk")
        );
        assert_eq!(extract_base_domain("bbc.co.uk"), None);
        assert_eq!(extract_base_domain("example.com"), None);
        assert_eq!(extract_base_domain("localhost"), None);
        assert_eq!(extract_base_domain("127.0.0.1"), None);
    }

    #[test]
    fn extracts_icon_links_from_html_head() {
        let html = r#"
            <html><head>
            <link rel="stylesheet" href="/app.css">
            <link href="/assets/logo.png?v=2" rel="icon" type="image/png">
            </head></html>
        "#;
        assert_eq!(
            extract_html_icon_href(html).as_deref(),
            Some("/assets/logo.png?v=2")
        );

        let shortcut = r#"<link rel="shortcut icon" href="//cdn.example.com/fav.ico">"#;
        let parsed_shortcut = extract_html_icon_href(shortcut);
        assert_eq!(
            parsed_shortcut.as_deref(),
            Some("//cdn.example.com/fav.ico")
        );

        let r1 = resolve_icon_url("https://sub.example.com", "/assets/logo.png");
        assert_eq!(
            r1.as_deref(),
            Some("https://sub.example.com/assets/logo.png")
        );
        let r2 = resolve_icon_url("https://example.com", "//cdn.example.com/a.ico");
        assert_eq!(r2.as_deref(), Some("https://cdn.example.com/a.ico"));
    }

    #[test]
    fn validates_image_bytes_and_rejects_html_error_pages() {
        let png = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00];
        assert_eq!(detect_favicon_kind(&png, None), Some(("png", "image/png")));
        let ico = [0x00, 0x00, 0x01, 0x00, 0x01, 0x00];
        assert_eq!(
            detect_favicon_kind(&ico, None),
            Some(("ico", "image/x-icon"))
        );
        let svg = b"<svg viewBox=\"0 0 16 16\"></svg>";
        assert_eq!(
            detect_favicon_kind(svg, None),
            Some(("svg", "image/svg+xml"))
        );
        let bad_svg = b"<svg><script>alert(1)</script></svg>";
        assert_eq!(detect_favicon_kind(bad_svg, Some("image/svg+xml")), None);
        let html_err = b"<!DOCTYPE html><html>404</html>";
        assert_eq!(detect_favicon_kind(html_err, Some("image/x-icon")), None);
    }

    #[test]
    fn validates_safe_favicon_filenames() {
        assert!(is_safe_favicon_filename("a1b2c3d4.png"));
        assert!(is_safe_favicon_filename("feedface-01.ico"));
        assert!(!is_safe_favicon_filename("../evil.png"));
        assert!(!is_safe_favicon_filename("sub/evil.png"));
        assert!(!is_safe_favicon_filename("bad.exe"));
    }
}

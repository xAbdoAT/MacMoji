use super::focus::ensure_target_focused_if_needed;
use std::collections::VecDeque;
use std::mem::{size_of, zeroed};
use std::ptr::copy_nonoverlapping;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tauri::WebviewWindow;
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardFormatNameW, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_BACK, VK_CONTROL, VK_V,
};

const CF_TEXT: u32 = 1;
const CF_OEMTEXT: u32 = 7;
const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const CF_LOCALE: u32 = 16;
const CF_DIBV5: u32 = 17;
const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;
const CLIPBOARD_RESTORE_DEBOUNCE_MS: u64 = 380;

struct SavedClipFormat {
    format: u32,
    data: Vec<u8>,
}

enum ClipCapture {
    Empty,
    Saved(Vec<SavedClipFormat>),
    Aborted(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasteOutcome {
    Pasted,
    Aborted(&'static str),
}

struct PendingClipboardRestore {
    snapshot: Vec<SavedClipFormat>,
    expected_seq: u32,
}

static CLIPBOARD_SESSION: Mutex<Option<PendingClipboardRestore>> = Mutex::new(None);
static CLIPBOARD_OP_LOCK: Mutex<()> = Mutex::new(());
static RESTORE_GEN: AtomicU64 = AtomicU64::new(0);
static HISTORY_EXCLUSION_FORMATS: OnceLock<(u32, u32)> = OnceLock::new();
static PNG_CLIP_FORMAT: OnceLock<u32> = OnceLock::new();
static INTERNAL_WRITE_DEPTH: AtomicUsize = AtomicUsize::new(0);
static IGNORED_SEQ_NUMS: OnceLock<Mutex<VecDeque<u32>>> = OnceLock::new();

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn ignored_seqs_lock() -> &'static Mutex<VecDeque<u32>> {
    IGNORED_SEQ_NUMS.get_or_init(|| Mutex::new(VecDeque::with_capacity(64)))
}

pub(crate) fn record_ignored_sequence(seq: u32) {
    if seq == 0 {
        return;
    }
    if let Ok(mut ring) = ignored_seqs_lock().lock() {
        if !ring.contains(&seq) {
            if ring.len() >= 64 {
                ring.pop_front();
            }
            ring.push_back(seq);
        }
    }
}

pub(crate) fn should_ignore_sequence(seq: u32) -> bool {
    if INTERNAL_WRITE_DEPTH.load(Ordering::SeqCst) > 0 {
        return true;
    }
    ignored_seqs_lock()
        .lock()
        .map(|ring| ring.contains(&seq))
        .unwrap_or(false)
}

struct InternalClipWriteGuard;

impl InternalClipWriteGuard {
    fn begin() -> Self {
        INTERNAL_WRITE_DEPTH.fetch_add(1, Ordering::SeqCst);
        Self
    }

    fn note_now(&self) {
        record_ignored_sequence(unsafe { GetClipboardSequenceNumber() });
    }
}

impl Drop for InternalClipWriteGuard {
    fn drop(&mut self) {
        self.note_now();
        INTERNAL_WRITE_DEPTH.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(crate) fn get_png_clipboard_format() -> u32 {
    *PNG_CLIP_FORMAT.get_or_init(|| unsafe { RegisterClipboardFormatW(to_wide_z("PNG").as_ptr()) })
}

pub(crate) fn get_history_exclusion_formats() -> (u32, u32) {
    *HISTORY_EXCLUSION_FORMATS.get_or_init(|| unsafe {
        let f_hist = RegisterClipboardFormatW(to_wide_z("CanIncludeInClipboardHistory").as_ptr());
        let f_proc = RegisterClipboardFormatW(
            to_wide_z("ExcludeClipboardContentFromMonitorProcessing").as_ptr(),
        );
        (f_hist, f_proc)
    })
}

unsafe fn set_zero_dword_format(fmt: u32) {
    if fmt == 0 {
        return;
    }
    let hmem = GlobalAlloc(GMEM_MOVEABLE, size_of::<u32>());
    if hmem.is_null() {
        return;
    }
    let ptr = GlobalLock(hmem) as *mut u32;
    if !ptr.is_null() {
        *ptr = 0;
        GlobalUnlock(hmem);
        if SetClipboardData(fmt, hmem as _).is_null() {
            GlobalFree(hmem);
        }
    } else {
        GlobalFree(hmem);
    }
}

fn should_exclude_history_in_mode(copy_only: bool) -> bool {
    !copy_only
}

/// Tags transient emoji writes and snapshot restores so Windows Clipboard History (Win+V) skips them.
unsafe fn apply_clipboard_history_exclusion() {
    let (cf_hist, cf_proc) = get_history_exclusion_formats();
    set_zero_dword_format(cf_hist);
    set_zero_dword_format(cf_proc);
}

fn named_format_priority(name: &str) -> Option<u8> {
    match name {
        "HTML Format"
        | "Rich Text Format"
        | "Preferred DropEffect"
        | "Shell IDList Array"
        | "UniformResourceLocatorW"
        | "UniformResourceLocator" => Some(1),
        "PNG" => Some(2),
        _ => None,
    }
}

fn format_priority_with_name(fmt: u32, registered_name: Option<&str>) -> Option<u8> {
    match fmt {
        CF_UNICODETEXT | CF_TEXT | CF_OEMTEXT | CF_LOCALE | CF_HDROP => Some(0),
        CF_DIBV5 => Some(3),
        CF_DIB => Some(4),
        _ if fmt >= 0xC000 => registered_name.and_then(named_format_priority),
        _ => None,
    }
}

fn get_clipboard_format_priority(fmt: u32) -> Option<u8> {
    if fmt < 0xC000 {
        return format_priority_with_name(fmt, None);
    }
    let mut buf = [0u16; 128];
    let len = unsafe { GetClipboardFormatNameW(fmt, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return None;
    }
    let name = String::from_utf16_lossy(&buf[..len as usize]);
    format_priority_with_name(fmt, Some(&name))
}

fn capture_clipboard_snapshot() -> ClipCapture {
    unsafe {
        for _ in 0..4 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                let first_fmt = EnumClipboardFormats(0);
                if first_fmt == 0 {
                    CloseClipboard();
                    return ClipCapture::Empty;
                }

                let mut candidates: Vec<(u8, u32)> = Vec::new();
                let mut fmt = first_fmt;
                while fmt != 0 {
                    if let Some(prio) = get_clipboard_format_priority(fmt) {
                        candidates.push((prio, fmt));
                    }
                    fmt = EnumClipboardFormats(fmt);
                }

                // Capture text, file drops, and compressed PNG before heavy uncompressed DIB bitmaps
                candidates.sort_by_key(|&(prio, id)| (prio, id));

                let mut saved = Vec::new();
                let mut total_bytes = 0usize;
                for &(_, fmt_id) in &candidates {
                    let handle = GetClipboardData(fmt_id);
                    if !handle.is_null() {
                        let size = GlobalSize(handle as _);
                        if size > 0 && total_bytes.saturating_add(size) <= MAX_SNAPSHOT_BYTES {
                            let ptr = GlobalLock(handle as _) as *const u8;
                            if !ptr.is_null() {
                                let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
                                GlobalUnlock(handle as _);
                                total_bytes += bytes.len();
                                saved.push(SavedClipFormat {
                                    format: fmt_id,
                                    data: bytes,
                                });
                            }
                        }
                    }
                }

                CloseClipboard();
                return if saved.is_empty() {
                    ClipCapture::Aborted("Clipboard preserved — item too large or unsupported")
                } else {
                    ClipCapture::Saved(saved)
                };
            }
            thread::sleep(Duration::from_millis(15));
        }
        ClipCapture::Aborted("Clipboard is busy — paste skipped")
    }
}

unsafe fn alloc_and_set_clipboard_bytes(fmt: u32, bytes: &[u8]) -> bool {
    if fmt == 0 || bytes.is_empty() {
        return false;
    }
    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
    if hmem.is_null() {
        return false;
    }
    let ptr = GlobalLock(hmem) as *mut u8;
    if !ptr.is_null() {
        copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        GlobalUnlock(hmem);
        if SetClipboardData(fmt, hmem as _).is_null() {
            GlobalFree(hmem);
            return false;
        }
        true
    } else {
        GlobalFree(hmem);
        false
    }
}

fn restore_clipboard_snapshot(snapshot: &[SavedClipFormat], expected_seq: u32) {
    if unsafe { GetClipboardSequenceNumber() } != expected_seq {
        return;
    }
    let internal = InternalClipWriteGuard::begin();
    unsafe {
        for _ in 0..6 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                if GetClipboardSequenceNumber() != expected_seq {
                    CloseClipboard();
                    return;
                }
                EmptyClipboard();
                for item in snapshot {
                    alloc_and_set_clipboard_bytes(item.format, &item.data);
                }
                apply_clipboard_history_exclusion();
                internal.note_now();
                CloseClipboard();
                internal.note_now();
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn write_clipboard_text(text: &str, exclude_from_history: bool) -> Option<u32> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * size_of::<u16>();
    let internal = InternalClipWriteGuard::begin();

    unsafe {
        for _ in 0..6 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                EmptyClipboard();
                let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
                if !hmem.is_null() {
                    let ptr = GlobalLock(hmem) as *mut u16;
                    if !ptr.is_null() {
                        copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                        GlobalUnlock(hmem);
                        let ok = !SetClipboardData(CF_UNICODETEXT, hmem as _).is_null();
                        if !ok {
                            GlobalFree(hmem);
                        } else if exclude_from_history {
                            // Only Paste mode suppresses Win+V history; Copy Only keeps copied emojis available
                            apply_clipboard_history_exclusion();
                        }
                        internal.note_now();
                        CloseClipboard();
                        let seq_after = GetClipboardSequenceNumber();
                        internal.note_now();
                        return if ok { Some(seq_after) } else { None };
                    }
                    GlobalFree(hmem);
                }
                internal.note_now();
                CloseClipboard();
                return None;
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

fn write_clipboard_image(png_bytes: &[u8], exclude_from_history: bool) -> Option<u32> {
    let png_fmt = get_png_clipboard_format();
    let dib_bytes = crate::clip_image::decode_png_to_rgba(png_bytes)
        .and_then(|(w, h, rgba)| crate::clip_image::encode_dib_from_rgba(w, h, &rgba));
    let internal = InternalClipWriteGuard::begin();

    unsafe {
        for _ in 0..6 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                EmptyClipboard();
                let mut ok = alloc_and_set_clipboard_bytes(png_fmt, png_bytes);
                if let Some(dib) = &dib_bytes {
                    ok = alloc_and_set_clipboard_bytes(CF_DIB, dib) || ok;
                }
                if ok && exclude_from_history {
                    apply_clipboard_history_exclusion();
                }
                internal.note_now();
                CloseClipboard();
                let seq_after = GetClipboardSequenceNumber();
                internal.note_now();
                return if ok { Some(seq_after) } else { None };
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

fn send_key_sequence(seq: &[(u16, bool)]) {
    unsafe {
        let mut inputs: Vec<INPUT> = Vec::with_capacity(seq.len());
        for &(vk, key_up) in seq {
            let mut input: INPUT = zeroed();
            input.r#type = INPUT_KEYBOARD;
            input.Anonymous.ki = KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            };
            inputs.push(input);
        }
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        );
    }
}

fn schedule_debounced_restore(gen: u64) {
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(CLIPBOARD_RESTORE_DEBOUNCE_MS));
        if RESTORE_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        let _op = CLIPBOARD_OP_LOCK.lock().unwrap();
        if RESTORE_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        let pending = CLIPBOARD_SESSION.lock().unwrap().take();
        if let Some(item) = pending {
            restore_clipboard_snapshot(&item.snapshot, item.expected_seq);
        }
    });
}

pub fn flush_pending_clipboard_restore() {
    RESTORE_GEN.fetch_add(1, Ordering::SeqCst);
    let _op = CLIPBOARD_OP_LOCK.lock().unwrap();
    let pending = CLIPBOARD_SESSION.lock().unwrap().take();
    if let Some(item) = pending {
        restore_clipboard_snapshot(&item.snapshot, item.expected_seq);
    }
}

fn paste_with_writer<F>(
    window: Option<WebviewWindow>,
    target_hwnd: isize,
    restore_clipboard: bool,
    write_fn: F,
) -> PasteOutcome
where
    F: FnOnce() -> Option<u32>,
{
    // Cancel any sleeping debounce timer BEFORE acquiring clipboard lock
    let burst_gen = RESTORE_GEN.fetch_add(1, Ordering::SeqCst) + 1;

    let saved_items = {
        let _op = CLIPBOARD_OP_LOCK.lock().unwrap();
        let capture = if restore_clipboard {
            let cur_seq = unsafe { GetClipboardSequenceNumber() };
            let existing = CLIPBOARD_SESSION.lock().unwrap().take();
            match existing {
                Some(prev) if prev.expected_seq == cur_seq => ClipCapture::Saved(prev.snapshot),
                _ => capture_clipboard_snapshot(),
            }
        } else {
            *CLIPBOARD_SESSION.lock().unwrap() = None;
            ClipCapture::Empty
        };

        let items = match capture {
            ClipCapture::Aborted(reason) => return PasteOutcome::Aborted(reason),
            ClipCapture::Empty => None,
            ClipCapture::Saved(items) => Some(items),
        };

        let Some(our_seq) = write_fn() else {
            if let Some(snapshot) = items {
                *CLIPBOARD_SESSION.lock().unwrap() = Some(PendingClipboardRestore {
                    snapshot,
                    expected_seq: unsafe { GetClipboardSequenceNumber() },
                });
            }
            return PasteOutcome::Aborted("Clipboard is busy — paste skipped");
        };

        if let Some(snapshot) = items {
            *CLIPBOARD_SESSION.lock().unwrap() = Some(PendingClipboardRestore {
                snapshot,
                expected_seq: our_seq,
            });
            true
        } else {
            false
        }
    };

    ensure_target_focused_if_needed(window.as_ref(), target_hwnd);
    send_key_sequence(&[
        (VK_CONTROL, false),
        (VK_V, false),
        (VK_V, true),
        (VK_CONTROL, true),
    ]);

    if saved_items {
        schedule_debounced_restore(burst_gen);
    }
    PasteOutcome::Pasted
}

pub fn paste_emoji_to_target(
    window: Option<WebviewWindow>,
    target_hwnd: isize,
    emoji: String,
    restore_clipboard: bool,
) -> PasteOutcome {
    paste_with_writer(window, target_hwnd, restore_clipboard, || {
        write_clipboard_text(&emoji, should_exclude_history_in_mode(false))
    })
}

pub fn paste_clipboard_text_to_target(
    window: Option<WebviewWindow>,
    target_hwnd: isize,
    text: String,
    restore_clipboard: bool,
) -> PasteOutcome {
    paste_with_writer(window, target_hwnd, restore_clipboard, || {
        write_clipboard_text(&text, true)
    })
}

pub fn paste_clipboard_image_to_target(
    window: Option<WebviewWindow>,
    target_hwnd: isize,
    png_bytes: Vec<u8>,
    restore_clipboard: bool,
) -> PasteOutcome {
    paste_with_writer(window, target_hwnd, restore_clipboard, || {
        write_clipboard_image(&png_bytes, true)
    })
}

pub fn copy_emoji_only_to_clipboard(emoji: String) -> PasteOutcome {
    // Invalidate any pending Paste-mode restore timer before placing the copied emoji on the clipboard
    RESTORE_GEN.fetch_add(1, Ordering::SeqCst);
    let _op = CLIPBOARD_OP_LOCK.lock().unwrap();
    *CLIPBOARD_SESSION.lock().unwrap() = None;

    if write_clipboard_text(&emoji, should_exclude_history_in_mode(true)).is_some() {
        PasteOutcome::Pasted
    } else {
        PasteOutcome::Aborted("Clipboard is busy — copy failed")
    }
}

pub fn send_backspace_to_target(window: Option<WebviewWindow>, target_hwnd: isize) {
    ensure_target_focused_if_needed(window.as_ref(), target_hwnd);
    send_key_sequence(&[(VK_BACK, false), (VK_BACK, true)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prioritizes_png_and_text_before_uncompressed_dib() {
        let mut formats = vec![
            (format_priority_with_name(CF_DIB, None).unwrap(), CF_DIB),
            (format_priority_with_name(CF_DIBV5, None).unwrap(), CF_DIBV5),
            (
                format_priority_with_name(0xC100, Some("PNG")).unwrap(),
                0xC100,
            ),
            (
                format_priority_with_name(0xC101, Some("HTML Format")).unwrap(),
                0xC101,
            ),
            (
                format_priority_with_name(CF_UNICODETEXT, None).unwrap(),
                CF_UNICODETEXT,
            ),
        ];
        formats.sort_by_key(|&(prio, id)| (prio, id));
        let ordered: Vec<u32> = formats.into_iter().map(|(_, id)| id).collect();
        assert_eq!(
            ordered,
            vec![CF_UNICODETEXT, 0xC101, 0xC100, CF_DIBV5, CF_DIB]
        );
    }

    #[test]
    fn skips_unsupported_and_history_exclusion_formats() {
        assert!(format_priority_with_name(0xC200, Some("Chromium Web Custom MIME")).is_none());
        assert!(format_priority_with_name(0xC201, Some("CanIncludeInClipboardHistory")).is_none());
        assert!(format_priority_with_name(
            0xC202,
            Some("ExcludeClipboardContentFromMonitorProcessing")
        )
        .is_none());
        assert!(format_priority_with_name(2, None).is_none()); // CF_BITMAP (GDI handle)
    }

    #[test]
    fn suppresses_history_only_in_paste_mode() {
        assert!(should_exclude_history_in_mode(false));
        assert!(!should_exclude_history_in_mode(true));
    }

    #[test]
    fn tracks_internal_write_sequences_to_prevent_self_capture() {
        record_ignored_sequence(4242);
        assert!(should_ignore_sequence(4242));
        assert!(!should_ignore_sequence(9999));
    }
}

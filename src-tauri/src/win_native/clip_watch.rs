use super::clipboard::{
    get_history_exclusion_formats, get_png_clipboard_format, should_ignore_sequence,
};
use crate::clip_history::MAX_TEXT_BYTES;
use crate::clip_image::{
    prepare_stored_image_and_thumb, PreparedClipboardImage, MAX_RAW_IMAGE_BYTES,
};
use std::mem::{transmute, zeroed};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard,
};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW,
    SetWindowLongPtrW, TranslateMessage, GWLP_WNDPROC, MSG, WNDPROC,
};

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const CF_DIBV5: u32 = 17;
const WM_CLIPBOARDUPDATE: u32 = 0x031D;
const HWND_MESSAGE_PARENT: HWND = (-3isize) as HWND;
const CAPTURE_DEBOUNCE_MS: u64 = 90;

pub enum CapturedClipboard {
    Text(String, u32),
    Image(PreparedClipboardImage, u32),
}

static CLIPBOARD_PAUSED: AtomicBool = AtomicBool::new(false);
static LISTENER_STARTED: AtomicBool = AtomicBool::new(false);
static PREV_CLIP_WNDPROC: AtomicIsize = AtomicIsize::new(0);
static PENDING_GEN: AtomicU64 = AtomicU64::new(0);

type CaptureSignalState = (Mutex<Option<(u64, Instant)>>, Condvar);

static CAPTURE_SIGNAL: OnceLock<CaptureSignalState> = OnceLock::new();

fn capture_signal() -> &'static CaptureSignalState {
    CAPTURE_SIGNAL.get_or_init(|| (Mutex::new(None), Condvar::new()))
}

pub fn set_clipboard_watcher_paused(paused: bool) {
    CLIPBOARD_PAUSED.store(paused, Ordering::SeqCst);
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn read_global_bytes(fmt: u32, max_bytes: usize) -> Option<Vec<u8>> {
    let handle = GetClipboardData(fmt);
    if handle.is_null() {
        return None;
    }
    let size = GlobalSize(handle as _);
    if size == 0 || size > max_bytes {
        return None;
    }
    let ptr = GlobalLock(handle as _) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
    GlobalUnlock(handle as _);
    Some(bytes)
}

unsafe fn read_unicode_text() -> Option<String> {
    let handle = GetClipboardData(CF_UNICODETEXT);
    if handle.is_null() {
        return None;
    }
    let size = GlobalSize(handle as _);
    if size < 2 || size > MAX_TEXT_BYTES.saturating_mul(3) {
        return None;
    }
    let ptr = GlobalLock(handle as _) as *const u16;
    if ptr.is_null() {
        return None;
    }
    let u16_count = size / 2;
    let slice = std::slice::from_raw_parts(ptr, u16_count);
    let nul_pos = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    let text = String::from_utf16_lossy(&slice[..nul_pos]);
    GlobalUnlock(handle as _);
    Some(text)
}

unsafe fn is_history_excluded_on_clipboard() -> bool {
    let (cf_hist, cf_proc) = get_history_exclusion_formats();
    if cf_proc != 0 && IsClipboardFormatAvailable(cf_proc) != 0 {
        return true;
    }
    if cf_hist != 0 && IsClipboardFormatAvailable(cf_hist) != 0 {
        if let Some(bytes) = read_global_bytes(cf_hist, 16) {
            if bytes.len() >= 4 {
                let flag = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                if flag == 0 {
                    return true;
                }
            }
        }
    }
    false
}

enum RawClipRead {
    Text(String, u32),
    Image {
        png: Option<Vec<u8>>,
        dib: Option<Vec<u8>>,
        seq: u32,
    },
}

fn read_clipboard_raw() -> Option<RawClipRead> {
    let seq_initial = unsafe { GetClipboardSequenceNumber() };
    if CLIPBOARD_PAUSED.load(Ordering::SeqCst) || should_ignore_sequence(seq_initial) {
        return None;
    }

    unsafe {
        for _ in 0..4 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                let seq = GetClipboardSequenceNumber();
                if CLIPBOARD_PAUSED.load(Ordering::SeqCst)
                    || should_ignore_sequence(seq)
                    || is_history_excluded_on_clipboard()
                    || IsClipboardFormatAvailable(CF_HDROP) != 0
                {
                    CloseClipboard();
                    return None;
                }

                if IsClipboardFormatAvailable(CF_UNICODETEXT) != 0 {
                    if let Some(text) = read_unicode_text() {
                        if !text.trim().is_empty() {
                            CloseClipboard();
                            return Some(RawClipRead::Text(text, seq));
                        }
                    }
                }

                let png_fmt = get_png_clipboard_format();
                let png = if png_fmt != 0 && IsClipboardFormatAvailable(png_fmt) != 0 {
                    read_global_bytes(png_fmt, MAX_RAW_IMAGE_BYTES)
                } else {
                    None
                };
                let dib = if png.is_none() {
                    if IsClipboardFormatAvailable(CF_DIBV5) != 0 {
                        read_global_bytes(CF_DIBV5, MAX_RAW_IMAGE_BYTES)
                    } else if IsClipboardFormatAvailable(CF_DIB) != 0 {
                        read_global_bytes(CF_DIB, MAX_RAW_IMAGE_BYTES)
                    } else {
                        None
                    }
                } else {
                    None
                };

                CloseClipboard();
                if png.is_some() || dib.is_some() {
                    return Some(RawClipRead::Image { png, dib, seq });
                }
                return None;
            }
            thread::sleep(Duration::from_millis(12));
        }
    }
    None
}

unsafe extern "system" fn clip_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        let seq = GetClipboardSequenceNumber();
        if !CLIPBOARD_PAUSED.load(Ordering::SeqCst) && !should_ignore_sequence(seq) {
            let gen = PENDING_GEN.fetch_add(1, Ordering::SeqCst) + 1;
            let (lock, cv) = capture_signal();
            if let Ok(mut guard) = lock.lock() {
                *guard = Some((
                    gen,
                    Instant::now() + Duration::from_millis(CAPTURE_DEBOUNCE_MS),
                ));
                cv.notify_one();
            }
        }
        return 0;
    }

    let prev = PREV_CLIP_WNDPROC.load(Ordering::SeqCst);
    if prev != 0 {
        let proc = transmute::<isize, WNDPROC>(prev);
        if let Some(f) = proc {
            return f(hwnd, msg, wparam, lparam);
        }
        return CallWindowProcW(proc, hwnd, msg, wparam, lparam);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn start_clipboard_watcher<F>(initially_paused: bool, on_capture: F)
where
    F: Fn(CapturedClipboard) + Send + Sync + 'static,
{
    CLIPBOARD_PAUSED.store(initially_paused, Ordering::SeqCst);
    if LISTENER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    thread::spawn(move || {
        let (lock, cv) = capture_signal();
        let mut last_captured_seq: Option<u32> = None;

        loop {
            let gen = {
                let mut guard = lock.lock().unwrap();
                loop {
                    let Some((cur_gen, deadline)) = *guard else {
                        guard = cv.wait(guard).unwrap();
                        continue;
                    };
                    let now = Instant::now();
                    if now >= deadline {
                        *guard = None;
                        break cur_gen;
                    }
                    let (next_guard, _) = cv.wait_timeout(guard, deadline - now).unwrap();
                    guard = next_guard;
                }
            };

            let still_latest = PENDING_GEN.load(Ordering::SeqCst) == gen;
            if !still_latest || CLIPBOARD_PAUSED.load(Ordering::SeqCst) {
                continue;
            }

            if let Some(raw) = read_clipboard_raw() {
                match raw {
                    RawClipRead::Text(text, seq) => {
                        if last_captured_seq == Some(seq) || should_ignore_sequence(seq) {
                            continue;
                        }
                        last_captured_seq = Some(seq);
                        on_capture(CapturedClipboard::Text(text, seq));
                    }
                    RawClipRead::Image { png, dib, seq } => {
                        if last_captured_seq == Some(seq) || should_ignore_sequence(seq) {
                            continue;
                        }
                        if let Some(prepared) =
                            prepare_stored_image_and_thumb(png.as_deref(), dib.as_deref())
                        {
                            last_captured_seq = Some(seq);
                            on_capture(CapturedClipboard::Image(prepared, seq));
                        }
                    }
                }
            }
        }
    });

    thread::spawn(|| unsafe {
        let cls = to_wide_z("STATIC");
        let title = to_wide_z("MacMojiClipWatch");
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE_PARENT,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        let proc_ptr = clip_wndproc as *const () as isize;
        let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_ptr);
        PREV_CLIP_WNDPROC.store(prev, Ordering::SeqCst);
        let _ = AddClipboardFormatListener(hwnd);

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

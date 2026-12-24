use super::focus::ensure_target_focused_if_needed;
use std::mem::{size_of, zeroed};
use std::ptr::copy_nonoverlapping;
use std::thread;
use std::time::Duration;
use tauri::WebviewWindow;
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardFormatNameW,
    GetClipboardSequenceNumber, OpenClipboard, SetClipboardData,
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
const CLIPBOARD_RESTORE_DELAY_MS: u64 = 300;

struct SavedClipFormat {
    format: u32,
    data: Vec<u8>,
}

fn is_safe_restorable_format(fmt: u32) -> bool {
    if matches!(
        fmt,
        CF_TEXT | CF_OEMTEXT | CF_DIB | CF_UNICODETEXT | CF_HDROP | CF_LOCALE | CF_DIBV5
    ) {
        return true;
    }
    if fmt < 0xC000 {
        return false;
    }
    let mut buf = [0u16; 128];
    let len = unsafe { GetClipboardFormatNameW(fmt, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return false;
    }
    let name = String::from_utf16_lossy(&buf[..len as usize]);
    matches!(
        name.as_str(),
        "PNG"
            | "HTML Format"
            | "Rich Text Format"
            | "Preferred DropEffect"
            | "Shell IDList Array"
            | "UniformResourceLocatorW"
            | "UniformResourceLocator"
    )
}

fn capture_clipboard_snapshot() -> Option<Vec<SavedClipFormat>> {
    unsafe {
        for _ in 0..4 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                let mut saved = Vec::new();
                let mut total_bytes = 0usize;
                let mut fmt = EnumClipboardFormats(0);

                while fmt != 0 {
                    if is_safe_restorable_format(fmt) {
                        let handle = GetClipboardData(fmt);
                        if !handle.is_null() {
                            let size = GlobalSize(handle as _);
                            if size > 0 && total_bytes.saturating_add(size) <= MAX_SNAPSHOT_BYTES {
                                let ptr = GlobalLock(handle as _) as *const u8;
                                if !ptr.is_null() {
                                    let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
                                    GlobalUnlock(handle as _);
                                    total_bytes += bytes.len();
                                    saved.push(SavedClipFormat {
                                        format: fmt,
                                        data: bytes,
                                    });
                                }
                            }
                        }
                    }
                    fmt = EnumClipboardFormats(fmt);
                }

                CloseClipboard();
                return if saved.is_empty() { None } else { Some(saved) };
            }
            thread::sleep(Duration::from_millis(15));
        }
        None
    }
}

fn restore_clipboard_snapshot(snapshot: &[SavedClipFormat], expected_seq: u32) {
    if unsafe { GetClipboardSequenceNumber() } != expected_seq {
        return;
    }
    unsafe {
        for _ in 0..6 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                if GetClipboardSequenceNumber() != expected_seq {
                    CloseClipboard();
                    return;
                }
                EmptyClipboard();
                for item in snapshot {
                    if item.data.is_empty() {
                        continue;
                    }
                    let hmem = GlobalAlloc(GMEM_MOVEABLE, item.data.len());
                    if hmem.is_null() {
                        continue;
                    }
                    let ptr = GlobalLock(hmem) as *mut u8;
                    if !ptr.is_null() {
                        copy_nonoverlapping(item.data.as_ptr(), ptr, item.data.len());
                        GlobalUnlock(hmem);
                        if SetClipboardData(item.format, hmem as _).is_null() {
                            GlobalFree(hmem);
                        }
                    } else {
                        GlobalFree(hmem);
                    }
                }
                CloseClipboard();
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn write_clipboard_text(text: &str) -> Option<u32> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * size_of::<u16>();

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
                        }
                        CloseClipboard();
                        return if ok {
                            Some(GetClipboardSequenceNumber())
                        } else {
                            None
                        };
                    }
                    GlobalFree(hmem);
                }
                CloseClipboard();
                return None;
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

pub fn paste_emoji_to_target(
    window: Option<WebviewWindow>,
    target_hwnd: isize,
    emoji: String,
    restore_clipboard: bool,
) {
    let snapshot = if restore_clipboard {
        capture_clipboard_snapshot()
    } else {
        None
    };

    let Some(our_seq) = write_clipboard_text(&emoji) else {
        return;
    };

    ensure_target_focused_if_needed(window.as_ref(), target_hwnd);
    send_key_sequence(&[
        (VK_CONTROL, false),
        (VK_V, false),
        (VK_V, true),
        (VK_CONTROL, true),
    ]);

    if let Some(items) = snapshot {
        thread::sleep(Duration::from_millis(CLIPBOARD_RESTORE_DELAY_MS));
        restore_clipboard_snapshot(&items, our_seq);
    }
}

pub fn send_backspace_to_target(window: Option<WebviewWindow>, target_hwnd: isize) {
    ensure_target_focused_if_needed(window.as_ref(), target_hwnd);
    send_key_sequence(&[(VK_BACK, false), (VK_BACK, true)]);
}

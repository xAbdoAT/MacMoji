use std::ffi::c_void;
use std::mem::{size_of, transmute, zeroed};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::thread;
use std::time::Duration;
use tauri::WebviewWindow;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, DispatchMessageW, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetWindowLongPtrW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, EVENT_SYSTEM_FOREGROUND, GWLP_WNDPROC, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOP,
    HWND_TOPMOST, MA_NOACTIVATE, MSG, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_HIDE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_MOUSEACTIVATE,
    WNDPROC, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};
use windows_version::OsVersion;

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: u32 = 2;

static PICKER_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static PREV_WNDPROC: AtomicIsize = AtomicIsize::new(0);
static ALLOW_ACTIVATE: AtomicBool = AtomicBool::new(false);
static ALWAYS_ON_TOP: AtomicBool = AtomicBool::new(true);
static WATCHER_STARTED: AtomicBool = AtomicBool::new(false);

pub fn is_windows_11() -> bool {
    OsVersion::current() >= OsVersion::new(10, 0, 0, 22_000)
}

pub fn window_hwnd_isize(window: &WebviewWindow) -> isize {
    window.hwnd().map(|h| h.0 as isize).unwrap_or(0)
}

pub fn is_picker_hwnd_visible(window: &WebviewWindow) -> bool {
    let hwnd = window
        .hwnd()
        .map(|h| h.0 as HWND)
        .unwrap_or(std::ptr::null_mut());
    if hwnd.is_null() {
        return false;
    }
    unsafe { IsWindowVisible(hwnd) != 0 }
}

fn is_shell_or_desktop_window(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return true;
    }
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return false;
    }
    let cls = String::from_utf16_lossy(&buf[..len as usize]);
    matches!(
        cls.as_str(),
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Progman"
            | "WorkerW"
            | "TaskListThumbnailWnd"
    )
}

fn is_non_target_foreground(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return true;
    }
    let ph = PICKER_HWND.load(Ordering::SeqCst);
    if ph != 0 && (hwnd as isize) == ph {
        return true;
    }
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == std::process::id() {
        return true;
    }
    is_shell_or_desktop_window(hwnd)
}

pub fn is_foreground_shell_or_own() -> bool {
    let fg = unsafe { GetForegroundWindow() };
    is_non_target_foreground(fg)
}

pub fn record_foreground_if_target() {
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.is_null() && !is_non_target_foreground(fg) {
            LAST_TARGET_HWND.store(fg as isize, Ordering::SeqCst);
        }
    }
}

pub fn get_last_target_hwnd() -> isize {
    record_foreground_if_target();
    let candidate = LAST_TARGET_HWND.load(Ordering::SeqCst);
    if candidate != 0 && unsafe { IsWindow(candidate as HWND) } == 0 {
        LAST_TARGET_HWND.store(0, Ordering::SeqCst);
        return 0;
    }
    candidate
}

unsafe extern "system" fn foreground_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND && !hwnd.is_null() && !is_non_target_foreground(hwnd) {
        LAST_TARGET_HWND.store(hwnd as isize, Ordering::SeqCst);
    }
}

unsafe extern "system" fn picker_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_MOUSEACTIVATE && !ALLOW_ACTIVATE.load(Ordering::SeqCst) {
        return MA_NOACTIVATE as LRESULT;
    }
    let prev = PREV_WNDPROC.load(Ordering::SeqCst);
    if prev != 0 {
        let proc = transmute::<isize, WNDPROC>(prev);
        if let Some(f) = proc {
            return f(hwnd, msg, wparam, lparam);
        }
        return CallWindowProcW(proc, hwnd, msg, wparam, lparam);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn apply_ex_styles(hwnd: HWND, no_activate: bool, topmost: bool) {
    unsafe {
        let cur_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let mut desired_ex = cur_ex | (WS_EX_TOOLWINDOW as isize);
        if no_activate {
            desired_ex |= WS_EX_NOACTIVATE as isize;
        } else {
            desired_ex &= !(WS_EX_NOACTIVATE as isize);
        }
        if topmost {
            desired_ex |= WS_EX_TOPMOST as isize;
        } else {
            desired_ex &= !(WS_EX_TOPMOST as isize);
        }

        let prev_topmost = (cur_ex & (WS_EX_TOPMOST as isize)) != 0;
        let prev_toolwindow = (cur_ex & (WS_EX_TOOLWINDOW as isize)) != 0;
        if desired_ex == cur_ex && prev_topmost == topmost {
            return;
        }

        if desired_ex != cur_ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired_ex);
        }
        // Only trigger SetWindowPos(SWP_FRAMECHANGED) when z-order or WS_EX_TOOLWINDOW actually changes;
        // toggling WS_EX_NOACTIVATE alone does not need a frame redraw and avoids acrylic flicker.
        if prev_topmost != topmost || !prev_toolwindow {
            let insert_after = if topmost {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            SetWindowPos(
                hwnd,
                insert_after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

pub fn init_noactivate_picker(window: &WebviewWindow, always_on_top: bool) {
    let hwnd = window
        .hwnd()
        .map(|h| h.0 as HWND)
        .unwrap_or(std::ptr::null_mut());
    if hwnd.is_null() {
        return;
    }
    PICKER_HWND.store(hwnd as isize, Ordering::SeqCst);
    ALWAYS_ON_TOP.store(always_on_top, Ordering::SeqCst);

    apply_ex_styles(hwnd, true, always_on_top);

    unsafe {
        if PREV_WNDPROC.load(Ordering::SeqCst) == 0 {
            let proc_ptr = picker_wndproc as *const () as isize;
            let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_ptr);
            PREV_WNDPROC.store(prev, Ordering::SeqCst);
        }
    }

    if !WATCHER_STARTED.swap(true, Ordering::SeqCst) {
        record_foreground_if_target();
        thread::spawn(|| unsafe {
            let hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                std::ptr::null_mut(),
                Some(foreground_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            if hook.is_null() {
                loop {
                    record_foreground_if_target();
                    thread::sleep(Duration::from_millis(120));
                }
            }
            let mut msg: MSG = zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    }
}

pub fn set_always_on_top(window: &WebviewWindow, enabled: bool) {
    ALWAYS_ON_TOP.store(enabled, Ordering::SeqCst);
    let hwnd = window
        .hwnd()
        .map(|h| h.0 as HWND)
        .unwrap_or(std::ptr::null_mut());
    if !hwnd.is_null() {
        let no_activate = !ALLOW_ACTIVATE.load(Ordering::SeqCst);
        apply_ex_styles(hwnd, no_activate, enabled);
    }
}

pub fn set_search_activation(window: &WebviewWindow, active: bool) {
    let hwnd = window
        .hwnd()
        .map(|h| h.0 as HWND)
        .unwrap_or(std::ptr::null_mut());
    if hwnd.is_null() {
        return;
    }
    ALLOW_ACTIVATE.store(active, Ordering::SeqCst);
    let topmost = ALWAYS_ON_TOP.load(Ordering::SeqCst);
    apply_ex_styles(hwnd, !active, topmost);

    if active {
        record_foreground_if_target();
        force_foreground(hwnd as isize);
        let _ = window.set_focus();
    }
}

pub fn show_picker_noactivate(window: &WebviewWindow, x: i32, y: i32) {
    let hwnd = window
        .hwnd()
        .map(|h| h.0 as HWND)
        .unwrap_or(std::ptr::null_mut());
    if hwnd.is_null() {
        return;
    }
    ALLOW_ACTIVATE.store(false, Ordering::SeqCst);
    let topmost = ALWAYS_ON_TOP.load(Ordering::SeqCst);
    apply_ex_styles(hwnd, true, topmost);
    unsafe {
        let insert_after = if topmost { HWND_TOPMOST } else { HWND_TOP };
        SetWindowPos(
            hwnd,
            insert_after,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

pub fn hide_picker_noactivate(window: &WebviewWindow) {
    ALLOW_ACTIVATE.store(false, Ordering::SeqCst);
    let hwnd = window
        .hwnd()
        .map(|h| h.0 as HWND)
        .unwrap_or(std::ptr::null_mut());
    if !hwnd.is_null() {
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub fn apply_native_appearance(window: &WebviewWindow, is_light: bool, win10_blur: bool) {
    let hwnd = window
        .hwnd()
        .map(|h| h.0 as HWND)
        .unwrap_or(std::ptr::null_mut());
    if !hwnd.is_null() {
        unsafe {
            let dark: BOOL = if is_light { 0 } else { 1 };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const BOOL as *const c_void,
                size_of::<BOOL>() as u32,
            );

            if is_windows_11() {
                let pref: u32 = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &pref as *const u32 as *const c_void,
                    size_of::<u32>() as u32,
                );
            }
        }
    }

    let tint = if is_light {
        (248, 248, 252, 185)
    } else {
        (24, 24, 28, 175)
    };

    if is_windows_11() {
        let _ = window_vibrancy::clear_blur(window);
        let _ = window_vibrancy::apply_acrylic(window, Some(tint));
    } else if win10_blur {
        let _ = window_vibrancy::clear_acrylic(window);
        let _ = window_vibrancy::apply_blur(window, Some(tint));
    } else {
        let _ = window_vibrancy::clear_acrylic(window);
        let _ = window_vibrancy::clear_blur(window);
    }
}

pub fn force_foreground(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return false;
    }
    let hwnd = hwnd_raw as HWND;
    unsafe {
        if IsWindow(hwnd) == 0 || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return false;
        }
        let fg = GetForegroundWindow();
        if fg == hwnd {
            return true;
        }

        let cur_tid = GetCurrentThreadId();
        let fg_tid = if !fg.is_null() {
            GetWindowThreadProcessId(fg, std::ptr::null_mut())
        } else {
            0
        };
        let target_tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());

        if fg_tid != 0 && fg_tid != cur_tid {
            AttachThreadInput(cur_tid, fg_tid, 1);
        }
        if target_tid != 0 && target_tid != cur_tid {
            AttachThreadInput(cur_tid, target_tid, 1);
        }

        SetForegroundWindow(hwnd);

        if fg_tid != 0 && fg_tid != cur_tid {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }
        if target_tid != 0 && target_tid != cur_tid {
            AttachThreadInput(cur_tid, target_tid, 0);
        }
        true
    }
}

pub fn ensure_target_focused_if_needed(window: Option<&WebviewWindow>, fallback_target: isize) {
    let picker_hwnd = PICKER_HWND.load(Ordering::SeqCst);
    let was_activated = ALLOW_ACTIVATE.load(Ordering::SeqCst);
    let fg = unsafe { GetForegroundWindow() };

    if was_activated
        || (picker_hwnd != 0 && (fg as isize) == picker_hwnd)
        || is_non_target_foreground(fg)
    {
        if was_activated {
            if let Some(w) = window {
                set_search_activation(w, false);
            } else {
                ALLOW_ACTIVATE.store(false, Ordering::SeqCst);
            }
        }
        if fallback_target != 0
            && fallback_target != picker_hwnd
            && !is_non_target_foreground(fallback_target as HWND)
        {
            force_foreground(fallback_target);
            thread::sleep(Duration::from_millis(45));
        }
    }
}

pub fn calc_picker_position(win_w: i32, win_h: i32) -> Option<(i32, i32)> {
    unsafe {
        let mut pt: POINT = zeroed();
        if GetCursorPos(&mut pt) == 0 {
            return None;
        }
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) == 0 {
            return Some((pt.x - win_w / 2, pt.y - win_h / 2));
        }
        let work = mi.rcWork;
        let margin = 12;
        let min_x = work.left + margin;
        let max_x = (work.right - win_w - margin).max(min_x);
        let min_y = work.top + margin;
        let max_y = (work.bottom - win_h - margin).max(min_y);

        let x = (pt.x - win_w / 2).clamp(min_x, max_x);
        let y = (pt.y - win_h / 2).clamp(min_y, max_y);
        Some((x, y))
    }
}

pub fn calc_bottom_right_position(win_w: i32, win_h: i32, edge_margin: i32) -> Option<(i32, i32)> {
    unsafe {
        let mut pt: POINT = zeroed();
        let _ = GetCursorPos(&mut pt);
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) == 0 {
            return None;
        }
        let work = mi.rcWork;
        let min_x = work.left + edge_margin;
        let max_x = (work.right - win_w - edge_margin).max(min_x);
        let min_y = work.top + edge_margin;
        let max_y = (work.bottom - win_h - edge_margin).max(min_y);
        Some((max_x, max_y))
    }
}

pub fn clamp_position_to_monitor(
    x: i32,
    y: i32,
    win_w: i32,
    win_h: i32,
    edge_margin: i32,
) -> (i32, i32) {
    unsafe {
        let pt = POINT {
            x: x + win_w / 2,
            y: y + win_h / 2,
        };
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) == 0 {
            return (x, y);
        }
        let work = mi.rcWork;
        let min_x = work.left + edge_margin;
        let max_x = (work.right - win_w - edge_margin).max(min_x);
        let min_y = work.top + edge_margin;
        let max_y = (work.bottom - win_h - edge_margin).max(min_y);
        (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
    }
}

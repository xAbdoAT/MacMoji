#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::mem::{size_of, transmute, zeroed};
    use std::path::Path;
    use std::process::Command;
    use std::ptr::copy_nonoverlapping;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::thread;
    use std::time::Duration;
    use tauri::WebviewWindow;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;
    use windows_sys::Win32::Foundation::{
        CloseHandle, BOOL, ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, WPARAM,
    };
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::Graphics::Gdi::{
        AddFontResourceW, GetMonitorInfoW, MonitorFromPoint, RemoveFontResourceW, MONITORINFO,
        MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE,
        REG_DWORD, REG_MULTI_SZ, REG_OPTION_NON_VOLATILE, REG_OPTION_VOLATILE, REG_SZ,
    };
    use windows_sys::Win32::System::Threading::{
        AttachThreadInput, GetCurrentProcess, GetCurrentThreadId, GetExitCodeProcess,
        SetProcessWorkingSetSize, WaitForSingleObject, INFINITE,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_BACK, VK_CONTROL, VK_V,
    };
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, ShellExecuteExW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, GetClassNameW, GetCursorPos, GetForegroundWindow,
        GetWindowLongPtrW, GetWindowThreadProcessId, IsWindow, SendMessageTimeoutW,
        SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_WNDPROC,
        GWL_EXSTYLE, HWND_BROADCAST, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, MA_NOACTIVATE,
        SMTO_ABORTIFHUNG, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, WM_FONTCHANGE, WM_MOUSEACTIVATE, WNDPROC,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    };
    use windows_version::OsVersion;

    const CF_UNICODETEXT: u32 = 13;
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

    pub fn record_foreground_if_target() {
        unsafe {
            let fg = GetForegroundWindow();
            let ph = PICKER_HWND.load(Ordering::SeqCst);
            if !fg.is_null() && (fg as isize) != ph && !is_shell_or_desktop_window(fg) {
                LAST_TARGET_HWND.store(fg as isize, Ordering::SeqCst);
            }
        }
    }

    pub fn get_last_target_hwnd() -> isize {
        record_foreground_if_target();
        LAST_TARGET_HWND.load(Ordering::SeqCst)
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
            let proc: WNDPROC = transmute(prev);
            if let Some(f) = proc {
                return f(hwnd, msg, wparam, lparam);
            }
            return CallWindowProcW(proc, hwnd, msg, wparam, lparam);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    fn apply_ex_styles(hwnd: HWND, no_activate: bool, topmost: bool) {
        unsafe {
            let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            ex |= WS_EX_TOOLWINDOW as isize;
            if no_activate {
                ex |= WS_EX_NOACTIVATE as isize;
            } else {
                ex &= !(WS_EX_NOACTIVATE as isize);
            }
            if topmost {
                ex |= WS_EX_TOPMOST as isize;
            } else {
                ex &= !(WS_EX_TOPMOST as isize);
            }
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
            let insert_after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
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

    pub fn init_noactivate_picker(window: &WebviewWindow, always_on_top: bool) {
        let hwnd = window.hwnd().map(|h| h.0 as HWND).unwrap_or(std::ptr::null_mut());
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
            thread::spawn(|| loop {
                record_foreground_if_target();
                thread::sleep(Duration::from_millis(120));
            });
        }
    }

    pub fn set_always_on_top(window: &WebviewWindow, enabled: bool) {
        ALWAYS_ON_TOP.store(enabled, Ordering::SeqCst);
        let hwnd = window.hwnd().map(|h| h.0 as HWND).unwrap_or(std::ptr::null_mut());
        if !hwnd.is_null() {
            let no_activate = !ALLOW_ACTIVATE.load(Ordering::SeqCst);
            apply_ex_styles(hwnd, no_activate, enabled);
        }
    }

    pub fn set_search_activation(window: &WebviewWindow, active: bool) {
        let hwnd = window.hwnd().map(|h| h.0 as HWND).unwrap_or(std::ptr::null_mut());
        if hwnd.is_null() {
            return;
        }
        ALLOW_ACTIVATE.store(active, Ordering::SeqCst);
        let topmost = ALWAYS_ON_TOP.load(Ordering::SeqCst);
        apply_ex_styles(hwnd, !active, topmost);

        if active {
            record_foreground_if_target();
            force_foreground(hwnd as isize);
        }
    }

    pub fn show_picker_noactivate(window: &WebviewWindow, x: i32, y: i32) {
        let hwnd = window.hwnd().map(|h| h.0 as HWND).unwrap_or(std::ptr::null_mut());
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
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }

    pub fn hide_picker_noactivate(window: &WebviewWindow) {
        ALLOW_ACTIVATE.store(false, Ordering::SeqCst);
        let hwnd = window.hwnd().map(|h| h.0 as HWND).unwrap_or(std::ptr::null_mut());
        if !hwnd.is_null() {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
        }
        let _ = window.hide();
    }

    pub fn apply_native_appearance(window: &WebviewWindow, is_light: bool, win10_blur: bool) {
        let hwnd = window.hwnd().map(|h| h.0 as HWND).unwrap_or(std::ptr::null_mut());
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

    pub fn get_foreground_hwnd() -> isize {
        unsafe { GetForegroundWindow() as isize }
    }

    pub fn force_foreground(hwnd_raw: isize) -> bool {
        if hwnd_raw == 0 {
            return false;
        }
        let hwnd = hwnd_raw as HWND;
        unsafe {
            if IsWindow(hwnd) == 0 {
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

            ShowWindow(hwnd, SW_SHOW);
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

    pub fn calc_bottom_right_position(
        win_w: i32,
        win_h: i32,
        edge_margin: i32,
    ) -> Option<(i32, i32)> {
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

    fn read_clipboard_text() -> Option<String> {
        unsafe {
            for _ in 0..4 {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    let handle = GetClipboardData(CF_UNICODETEXT);
                    let result = if !handle.is_null() {
                        let ptr = GlobalLock(handle as _) as *const u16;
                        if !ptr.is_null() {
                            let mut len = 0usize;
                            while *ptr.add(len) != 0 {
                                len += 1;
                            }
                            let slice = std::slice::from_raw_parts(ptr, len);
                            let s = String::from_utf16_lossy(slice);
                            GlobalUnlock(handle as _);
                            Some(s)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    CloseClipboard();
                    return result;
                }
                thread::sleep(Duration::from_millis(15));
            }
            None
        }
    }

    fn write_clipboard_text(text: &str) -> bool {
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
                            CloseClipboard();
                            return ok;
                        }
                    }
                    CloseClipboard();
                    return false;
                }
                thread::sleep(Duration::from_millis(20));
            }
            false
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

    pub fn send_ctrl_v() {
        send_key_sequence(&[
            (VK_CONTROL, false),
            (VK_V, false),
            (VK_V, true),
            (VK_CONTROL, true),
        ]);
    }

    pub fn send_vk_back() {
        send_key_sequence(&[(VK_BACK, false), (VK_BACK, true)]);
    }

    fn ensure_target_focused_if_needed(window: Option<&WebviewWindow>, fallback_target: isize) {
        let picker_hwnd = PICKER_HWND.load(Ordering::SeqCst);
        let was_activated = ALLOW_ACTIVATE.load(Ordering::SeqCst);
        let fg = get_foreground_hwnd();

        if was_activated || (picker_hwnd != 0 && fg == picker_hwnd) {
            if let Some(w) = window {
                set_search_activation(w, false);
            } else {
                ALLOW_ACTIVATE.store(false, Ordering::SeqCst);
            }
            if fallback_target != 0 && fallback_target != picker_hwnd {
                force_foreground(fallback_target);
                thread::sleep(Duration::from_millis(45));
            }
        }
    }

    pub fn paste_emoji_to_target(
        window: Option<WebviewWindow>,
        target_hwnd: isize,
        emoji: String,
        restore_clipboard: bool,
    ) {
        let prev_clip = if restore_clipboard {
            read_clipboard_text()
        } else {
            None
        };

        if !write_clipboard_text(&emoji) {
            return;
        }

        ensure_target_focused_if_needed(window.as_ref(), target_hwnd);
        send_ctrl_v();

        if let Some(old_text) = prev_clip {
            if old_text != emoji {
                thread::sleep(Duration::from_millis(240));
                let _ = write_clipboard_text(&old_text);
            }
        }
    }

    pub fn send_backspace_to_target(window: Option<WebviewWindow>, target_hwnd: isize) {
        ensure_target_focused_if_needed(window.as_ref(), target_hwnd);
        send_vk_back();
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_VALUE: &str = "MacMoji";
    const FONTS_SUBKEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts";
    const SEGUIEMJ_VALUE: &str = "Segoe UI Emoji (TrueType)";

    pub fn is_startup_enabled() -> bool {
        let subkey = to_wide(RUN_SUBKEY);
        let val_name = to_wide(RUN_VALUE);
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
                != ERROR_SUCCESS
            {
                return false;
            }
            let status = RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            RegCloseKey(hkey);
            status == ERROR_SUCCESS
        }
    }

    pub fn set_startup_enabled(enabled: bool) -> bool {
        let subkey = to_wide(RUN_SUBKEY);
        let val_name = to_wide(RUN_VALUE);
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey)
                != ERROR_SUCCESS
            {
                return false;
            }
            let ok = if enabled {
                let exe = std::env::current_exe()
                    .map(|p| format!("\"{}\" --startup", p.to_string_lossy()))
                    .unwrap_or_default();
                if exe.is_empty() {
                    false
                } else {
                    let wide = to_wide(&exe);
                    let bytes = (wide.len() * size_of::<u16>()) as u32;
                    RegSetValueExW(
                        hkey,
                        val_name.as_ptr(),
                        0,
                        REG_SZ,
                        wide.as_ptr() as *const u8,
                        bytes,
                    ) == ERROR_SUCCESS
                }
            } else {
                let status = RegDeleteValueW(hkey, val_name.as_ptr());
                status == ERROR_SUCCESS || status == 2
            };
            RegCloseKey(hkey);
            ok
        }
    }

    pub fn ensure_startup_uses_flag() {
        let subkey = to_wide(RUN_SUBKEY);
        let val_name = to_wide(RUN_VALUE);
        let mut hkey: HKEY = std::ptr::null_mut();
        let needs_update = unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
                != ERROR_SUCCESS
            {
                return;
            }
            let mut buf = [0u16; 520];
            let mut byte_len = (buf.len() * size_of::<u16>()) as u32;
            let mut reg_type: u32 = 0;
            let status = RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                &mut byte_len,
            );
            RegCloseKey(hkey);
            if status == ERROR_SUCCESS && reg_type == REG_SZ {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                let cur = String::from_utf16_lossy(&buf[..len]);
                !cur.contains("--startup")
            } else {
                false
            }
        };
        if needs_update {
            set_startup_enabled(true);
        }
    }

    pub fn is_system_apple_font_active() -> bool {
        let subkey = to_wide(FONTS_SUBKEY);
        let val_name = to_wide(SEGUIEMJ_VALUE);
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
                != ERROR_SUCCESS
            {
                return false;
            }
            let mut buf = [0u16; 260];
            let mut byte_len = (buf.len() * size_of::<u16>()) as u32;
            let mut reg_type: u32 = 0;
            let status = RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                &mut byte_len,
            );
            RegCloseKey(hkey);
            if status != ERROR_SUCCESS || reg_type != REG_SZ {
                return false;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let val = String::from_utf16_lossy(&buf[..len]);
            val.eq_ignore_ascii_case("AppleColorEmoji-Windows.ttf")
                && Path::new(r"C:\Windows\Fonts\AppleColorEmoji-Windows.ttf").is_file()
        }
    }

    const SESSION_PARENT_SUBKEY: &str = "Software\\MacMoji";
    const SESSION_VOLATILE_SUBKEY: &str = "Software\\MacMoji\\Session";
    const PENDING_RESTART_VAL: &str = "PendingFontRestart";

    /// Creates a volatile registry marker that automatically clears when Windows restarts, shuts down, or signs out.
    pub fn mark_pending_restart_session() {
        let parent = to_wide(SESSION_PARENT_SUBKEY);
        let volatile_sub = to_wide(SESSION_VOLATILE_SUBKEY);
        let val_name = to_wide(PENDING_RESTART_VAL);
        unsafe {
            let mut hp: HKEY = std::ptr::null_mut();
            if RegCreateKeyExW(
                HKEY_CURRENT_USER,
                parent.as_ptr(),
                0,
                std::ptr::null_mut(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                std::ptr::null(),
                &mut hp,
                std::ptr::null_mut(),
            ) == ERROR_SUCCESS
            {
                RegCloseKey(hp);
            }

            let mut hv: HKEY = std::ptr::null_mut();
            if RegCreateKeyExW(
                HKEY_CURRENT_USER,
                volatile_sub.as_ptr(),
                0,
                std::ptr::null_mut(),
                REG_OPTION_VOLATILE,
                KEY_WRITE,
                std::ptr::null(),
                &mut hv,
                std::ptr::null_mut(),
            ) == ERROR_SUCCESS
            {
                let one: u32 = 1;
                RegSetValueExW(
                    hv,
                    val_name.as_ptr(),
                    0,
                    REG_DWORD,
                    &one as *const u32 as *const u8,
                    size_of::<u32>() as u32,
                );
                RegCloseKey(hv);
            }
        }
    }

    pub fn has_pending_restart_session() -> bool {
        let volatile_sub = to_wide(SESSION_VOLATILE_SUBKEY);
        let val_name = to_wide(PENDING_RESTART_VAL);
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                volatile_sub.as_ptr(),
                0,
                KEY_READ,
                &mut hkey,
            ) != ERROR_SUCCESS
            {
                return false;
            }
            let mut val: u32 = 0;
            let mut byte_len = size_of::<u32>() as u32;
            let mut reg_type: u32 = 0;
            let status = RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                &mut val as *mut u32 as *mut u8,
                &mut byte_len,
            );
            RegCloseKey(hkey);
            status == ERROR_SUCCESS && reg_type == REG_DWORD && val == 1
        }
    }

    pub fn clear_pending_restart_session() {
        let volatile_sub = to_wide(SESSION_VOLATILE_SUBKEY);
        let val_name = to_wide(PENDING_RESTART_VAL);
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                volatile_sub.as_ptr(),
                0,
                KEY_WRITE,
                &mut hkey,
            ) == ERROR_SUCCESS
            {
                RegDeleteValueW(hkey, val_name.as_ptr());
                RegCloseKey(hkey);
            }
        }
    }

    fn set_system_emoji_font_reg(value: &str) -> Result<(), String> {
        let subkey = to_wide(FONTS_SUBKEY);
        let val_name = to_wide(SEGUIEMJ_VALUE);
        let val_wide = to_wide(value);
        let bytes = (val_wide.len() * size_of::<u16>()) as u32;
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            let status = RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey);
            if status != ERROR_SUCCESS {
                return Err(format!("Failed to open Fonts registry key (code {})", status));
            }
            let wr = RegSetValueExW(
                hkey,
                val_name.as_ptr(),
                0,
                REG_SZ,
                val_wide.as_ptr() as *const u8,
                bytes,
            );
            RegCloseKey(hkey);
            if wr != ERROR_SUCCESS {
                return Err(format!("Failed to update Fonts registry value (code {})", wr));
            }
        }
        Ok(())
    }

    fn broadcast_font_change() {
        unsafe {
            let mut result: usize = 0;
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_FONTCHANGE,
                0,
                0,
                SMTO_ABORTIFHUNG,
                1500,
                &mut result,
            );
        }
    }

    const SESSION_MGR_SUBKEY: &str = "SYSTEM\\CurrentControlSet\\Control\\Session Manager";
    const PENDING_RENAME_VAL: &str = "PendingFileRenameOperations";

    fn read_pending_rename_entries() -> Vec<String> {
        let subkey = to_wide(SESSION_MGR_SUBKEY);
        let val_name = to_wide(PENDING_RENAME_VAL);
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
                != ERROR_SUCCESS
            {
                return Vec::new();
            }
            let mut byte_len: u32 = 0;
            let mut reg_type: u32 = 0;
            if RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                std::ptr::null_mut(),
                &mut byte_len,
            ) != ERROR_SUCCESS
                || reg_type != REG_MULTI_SZ
                || byte_len < 2
            {
                RegCloseKey(hkey);
                return Vec::new();
            }
            let mut buf = vec![0u16; (byte_len as usize + 1) / 2];
            let status = RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                &mut byte_len,
            );
            RegCloseKey(hkey);
            if status != ERROR_SUCCESS {
                return Vec::new();
            }
            buf.split(|&c| c == 0)
                .filter(|s| !s.is_empty())
                .map(String::from_utf16_lossy)
                .collect()
        }
    }

    pub fn is_font_pending_reboot_delete() -> bool {
        read_pending_rename_entries().iter().any(|s| {
            s.to_ascii_lowercase()
                .contains("applecoloremoji-windows.ttf")
        })
    }

    fn clear_font_pending_reboot_delete() {
        let subkey = to_wide(SESSION_MGR_SUBKEY);
        let val_name = to_wide(PENDING_RENAME_VAL);
        let mut hkey: HKEY = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                subkey.as_ptr(),
                0,
                KEY_READ | KEY_WRITE,
                &mut hkey,
            ) != ERROR_SUCCESS
            {
                return;
            }
            let mut byte_len: u32 = 0;
            let mut reg_type: u32 = 0;
            if RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                std::ptr::null_mut(),
                &mut byte_len,
            ) == ERROR_SUCCESS
                && reg_type == REG_MULTI_SZ
                && byte_len >= 2
            {
                let mut buf = vec![0u16; (byte_len as usize + 1) / 2];
                if RegQueryValueExW(
                    hkey,
                    val_name.as_ptr(),
                    std::ptr::null_mut(),
                    &mut reg_type,
                    buf.as_mut_ptr() as *mut u8,
                    &mut byte_len,
                ) == ERROR_SUCCESS
                {
                    let raw_entries: Vec<String> =
                        buf.split(|&c| c == 0).map(String::from_utf16_lossy).collect();
                    let mut filtered_wide: Vec<u16> = Vec::new();
                    let mut changed = false;
                    let mut i = 0usize;
                    while i + 1 < raw_entries.len() {
                        let src = &raw_entries[i];
                        let dst = &raw_entries[i + 1];
                        if src.is_empty() && dst.is_empty() {
                            break;
                        }
                        if src
                            .to_ascii_lowercase()
                            .contains("applecoloremoji-windows.ttf")
                        {
                            changed = true;
                        } else {
                            filtered_wide.extend(src.encode_utf16());
                            filtered_wide.push(0);
                            filtered_wide.extend(dst.encode_utf16());
                            filtered_wide.push(0);
                        }
                        i += 2;
                    }
                    if changed {
                        if filtered_wide.is_empty() {
                            RegDeleteValueW(hkey, val_name.as_ptr());
                        } else {
                            filtered_wide.push(0);
                            let bytes = (filtered_wide.len() * size_of::<u16>()) as u32;
                            RegSetValueExW(
                                hkey,
                                val_name.as_ptr(),
                                0,
                                REG_MULTI_SZ,
                                filtered_wide.as_ptr() as *const u8,
                                bytes,
                            );
                        }
                    }
                }
            }
            RegCloseKey(hkey);
        }
    }

    pub fn perform_elevated_font_install(src_ttf: &Path) -> Result<(), String> {
        clear_font_pending_reboot_delete();
        let dst = Path::new(r"C:\Windows\Fonts\AppleColorEmoji-Windows.ttf");
        std::fs::copy(src_ttf, dst).map_err(|e| format!("Failed to copy font: {}", e))?;
        set_system_emoji_font_reg("AppleColorEmoji-Windows.ttf")?;
        let wide_dst = to_wide(r"C:\Windows\Fonts\AppleColorEmoji-Windows.ttf");
        unsafe {
            AddFontResourceW(wide_dst.as_ptr());
        }
        broadcast_font_change();
        Ok(())
    }

    pub fn perform_elevated_font_uninstall() -> Result<(), String> {
        set_system_emoji_font_reg("seguiemj.ttf")?;
        let dst = Path::new(r"C:\Windows\Fonts\AppleColorEmoji-Windows.ttf");
        let wide_dst = to_wide(r"C:\Windows\Fonts\AppleColorEmoji-Windows.ttf");
        unsafe {
            RemoveFontResourceW(wide_dst.as_ptr());
        }
        if dst.exists() && std::fs::remove_file(dst).is_err() {
            unsafe {
                MoveFileExW(wide_dst.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
            }
        }
        broadcast_font_change();
        Ok(())
    }

    fn run_elevated_self(args: &str) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let verb = to_wide("runas");
        let file = to_wide(&exe.to_string_lossy());
        let params = to_wide(args);

        unsafe {
            let mut sei: SHELLEXECUTEINFOW = zeroed();
            sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
            sei.fMask = SEE_MASK_NOCLOSEPROCESS;
            sei.lpVerb = verb.as_ptr();
            sei.lpFile = file.as_ptr();
            sei.lpParameters = params.as_ptr();
            sei.nShow = SW_HIDE;

            if ShellExecuteExW(&mut sei) == 0 {
                return Err("Administrator permission was declined.".to_string());
            }

            if !sei.hProcess.is_null() {
                WaitForSingleObject(sei.hProcess, INFINITE);
                let mut exit_code: u32 = 0;
                GetExitCodeProcess(sei.hProcess, &mut exit_code);
                CloseHandle(sei.hProcess);
                if exit_code != 0 {
                    return Err(format!("Elevated step exited with code {}", exit_code));
                }
            }
        }
        Ok(())
    }

    pub fn install_system_font_elevated(src_ttf: &Path) -> Result<(), String> {
        let args = format!("--elevated-install-font \"{}\"", src_ttf.to_string_lossy());
        run_elevated_self(&args)?;
        if is_system_apple_font_active() {
            Ok(())
        } else {
            Err("Registry font update did not apply.".to_string())
        }
    }

    pub fn uninstall_system_font_elevated() -> Result<(), String> {
        run_elevated_self("--elevated-uninstall-font")
    }

    pub fn restart_windows() -> Result<(), String> {
        Command::new("shutdown")
            .args(["/r", "/t", "0"])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn set_webview_memory_low(window: &WebviewWindow, low: bool) {
        let _ = window.with_webview(move |wv| unsafe {
            if let Ok(core) = wv.controller().CoreWebView2() {
                if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                    let level = if low {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                    } else {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                    };
                    let _ = wv19.SetMemoryUsageTargetLevel(level);
                }
            }
        });
        if low {
            unsafe {
                let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
            }
        }
    }

    pub fn update_shortcut_icons(ico_path: &Path) {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let ico = ico_path.to_string_lossy().replace('\'', "''");
        let ps = format!(
            "$ico = '{},0'; \
             $sh = New-Object -ComObject WScript.Shell; \
             $dirs = @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('CommonDesktopDirectory')); \
             foreach ($d in $dirs) {{ \
               if ($d -and (Test-Path $d)) {{ \
                 Get-ChildItem -Path $d -Filter 'MacMoji.lnk' -Recurse -ErrorAction SilentlyContinue | ForEach-Object {{ \
                   try {{ \
                     $sc = $sh.CreateShortcut($_.FullName); \
                     $sc.IconLocation = $ico; \
                     $sc.Save(); \
                   }} catch {{}} \
                 }} \
               }} \
             }}",
            ico
        );
        let _ = Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null());
        }
    }
}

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
    pub fn is_font_pending_reboot_delete() -> bool {
        false
    }
    pub fn is_windows_11() -> bool {
        false
    }
    pub fn window_hwnd_isize(_window: &WebviewWindow) -> isize {
        0
    }
    pub fn init_noactivate_picker(_window: &WebviewWindow, _always_on_top: bool) {}
    pub fn set_always_on_top(_window: &WebviewWindow, _enabled: bool) {}
    pub fn set_search_activation(_window: &WebviewWindow, _active: bool) {}
    pub fn show_picker_noactivate(_window: &WebviewWindow, _x: i32, _y: i32) {}
    pub fn hide_picker_noactivate(_window: &WebviewWindow) {}
    pub fn get_last_target_hwnd() -> isize {
        0
    }
    pub fn apply_native_appearance(_window: &WebviewWindow, _is_light: bool, _win10_blur: bool) {}
    pub fn paste_emoji_to_target(
        _w: Option<WebviewWindow>,
        _t: isize,
        _e: String,
        _r: bool,
    ) {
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
}

pub use imp::*;

use std::mem::{size_of, zeroed};
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
use windows_sys::Win32::Graphics::Gdi::{AddFontResourceW, RemoveFontResourceW};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD, REG_MULTI_SZ,
    REG_OPTION_NON_VOLATILE, REG_OPTION_VOLATILE, REG_SZ,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_HIDE, WM_FONTCHANGE,
};

const FONTS_SUBKEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts";
const SEGUIEMJ_VALUE: &str = "Segoe UI Emoji (TrueType)";
const SESSION_PARENT_SUBKEY: &str = "Software\\MacMoji";
const SESSION_VOLATILE_SUBKEY: &str = "Software\\MacMoji\\Session";
const PENDING_RESTART_VAL: &str = "PendingFontRestart";
const SESSION_MGR_SUBKEY: &str = "SYSTEM\\CurrentControlSet\\Control\\Session Manager";
const PENDING_RENAME_VAL: &str = "PendingFileRenameOperations";

pub(super) fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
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
            return Err(format!(
                "Failed to open Fonts registry key (code {})",
                status
            ));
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
            return Err(format!(
                "Failed to update Fonts registry value (code {})",
                wr
            ));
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
        let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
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
            let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
            if RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                &mut byte_len,
            ) == ERROR_SUCCESS
            {
                let raw_entries: Vec<String> = buf
                    .split(|&c| c == 0)
                    .map(String::from_utf16_lossy)
                    .collect();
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
            MoveFileExW(
                wide_dst.as_ptr(),
                std::ptr::null(),
                MOVEFILE_DELAY_UNTIL_REBOOT,
            );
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

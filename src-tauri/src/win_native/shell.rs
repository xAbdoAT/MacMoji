use super::font_sys::to_wide;
use std::mem::size_of;
use std::path::Path;
use std::process::Command;
use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
};
use windows_core::Interface;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "MacMoji";
const NSIS_UNINSTALL_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MacMoji";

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

pub fn detect_msi_install() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_lower = exe.to_string_lossy().to_ascii_lowercase();
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let local_lower = local.to_ascii_lowercase();
        if !local_lower.is_empty() && exe_lower.starts_with(&local_lower) {
            return false;
        }
    }

    // Check if an explicit per-user NSIS key points elsewhere; WiX MSI installs under Program Files
    let in_program_files = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(|v| std::env::var(v).ok())
        .map(|p| p.to_ascii_lowercase())
        .any(|p| !p.is_empty() && exe_lower.starts_with(&p));

    if in_program_files {
        return true;
    }

    let nsis_key = to_wide(NSIS_UNINSTALL_SUBKEY);
    let mut hkey: HKEY = std::ptr::null_mut();
    let has_nsis_key = unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, nsis_key.as_ptr(), 0, KEY_READ, &mut hkey)
            == ERROR_SUCCESS
        {
            RegCloseKey(hkey);
            true
        } else {
            false
        }
    };
    !has_nsis_key && exe_lower.contains("\\program files")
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
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &ps,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
}

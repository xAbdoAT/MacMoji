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
    RegCloseKey, RegDeleteValueW, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    KEY_WRITE, REG_DWORD, REG_SZ,
};
use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "MacMoji";
const UNINSTALL_ROOT: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";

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

unsafe fn reg_read_sz(hkey: HKEY, name: &str) -> Option<String> {
    let val_name = to_wide(name);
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
    if status == ERROR_SUCCESS && reg_type == REG_SZ {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let val = String::from_utf16_lossy(&buf[..len]);
        if !val.trim().is_empty() {
            return Some(val);
        }
    }
    None
}

unsafe fn reg_read_dword(hkey: HKEY, name: &str) -> Option<u32> {
    let val_name = to_wide(name);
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
    if status == ERROR_SUCCESS && reg_type == REG_DWORD {
        Some(val)
    } else {
        None
    }
}

fn normalize_dir_str(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/'])
        .to_ascii_lowercase()
}

fn dir_matches_install_entry(
    exe_dir_norm: &str,
    install_loc: Option<&str>,
    uninstall_str: Option<&str>,
) -> bool {
    if exe_dir_norm.is_empty() {
        return false;
    }
    if install_loc.map(normalize_dir_str).as_deref() == Some(exe_dir_norm) {
        return true;
    }
    uninstall_str
        .map(|u| u.to_ascii_lowercase().contains(exe_dir_norm))
        .unwrap_or(false)
}

fn inspect_uninstall_hive(root: HKEY, sam_extra: u32, exe_dir_norm: &str) -> Option<bool> {
    let subkey = to_wide(UNINSTALL_ROOT);
    let mut parent: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(root, subkey.as_ptr(), 0, KEY_READ | sam_extra, &mut parent) }
        != ERROR_SUCCESS
    {
        return None;
    }

    let mut index = 0u32;
    loop {
        let mut name_buf = [0u16; 260];
        let mut name_len = name_buf.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                parent,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        index += 1;
        if status != ERROR_SUCCESS {
            break;
        }

        let mut child: HKEY = std::ptr::null_mut();
        if unsafe {
            RegOpenKeyExW(
                parent,
                name_buf.as_ptr(),
                0,
                KEY_READ | sam_extra,
                &mut child,
            )
        } != ERROR_SUCCESS
        {
            continue;
        }

        let display_name = unsafe { reg_read_sz(child, "DisplayName") };
        if display_name
            .as_deref()
            .map(|d| d.trim().eq_ignore_ascii_case("MacMoji"))
            .unwrap_or(false)
        {
            let is_msi_entry = unsafe { reg_read_dword(child, "WindowsInstaller") } == Some(1);
            let loc = unsafe { reg_read_sz(child, "InstallLocation") };
            let uninst = unsafe { reg_read_sz(child, "UninstallString") };
            unsafe { RegCloseKey(child) };

            if dir_matches_install_entry(exe_dir_norm, loc.as_deref(), uninst.as_deref()) {
                unsafe { RegCloseKey(parent) };
                return Some(is_msi_entry);
            }
        } else {
            unsafe { RegCloseKey(child) };
        }
    }

    unsafe { RegCloseKey(parent) };
    None
}

pub fn detect_msi_install() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_dir_norm = exe
        .parent()
        .map(|p| normalize_dir_str(&p.to_string_lossy()))
        .unwrap_or_default();

    for (root, extra) in [
        (HKEY_CURRENT_USER, 0),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
    ] {
        if let Some(found) = inspect_uninstall_hive(root, extra, &exe_dir_norm) {
            return found;
        }
    }

    // Fallback when running outside registered uninstall entries
    ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(|v| std::env::var(v).ok())
        .map(|p| normalize_dir_str(&p))
        .any(|p| !p.is_empty() && exe_dir_norm.starts_with(&p))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_uninstall_entries_only_for_active_directory() {
        let exe_dir = normalize_dir_str(r"C:\Program Files\MacMoji\");
        assert!(dir_matches_install_entry(
            &exe_dir,
            Some(r"C:\Program Files\MacMoji\"),
            None
        ));
        assert!(!dir_matches_install_entry(
            &exe_dir,
            Some(r"C:\Users\Demo\AppData\Local\MacMoji"),
            Some(r#""C:\Users\Demo\AppData\Local\MacMoji\uninstall.exe""#)
        ));
        assert!(dir_matches_install_entry(
            r"d:\apps\macmoji",
            None,
            Some(r#""D:\Apps\MacMoji\uninstall.exe" /S"#)
        ));
    }
}

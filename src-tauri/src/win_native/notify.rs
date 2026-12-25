use super::font_sys::to_wide;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use tauri::AppHandle;
use windows::core::HSTRING;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
    REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const TOAST_AUMID: &str = "com.xabdoat.macmoji";
const AUMID_SUBKEY: &str = "Software\\Classes\\AppUserModelId\\com.xabdoat.macmoji";
const PEARL_PNG: &[u8] = include_bytes!("../../icons/variants/pearl.png");
const SMOKED_PNG: &[u8] = include_bytes!("../../icons/variants/smoked.png");

fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn build_update_toast_xml(version: &str, icon_path: Option<&str>) -> String {
    let title = escape_xml(&format!("MacMoji v{} is available", version));
    let body = escape_xml("Open MacMoji Settings to review release notes and install.");
    let image_tag = match icon_path {
        Some(path) if !path.trim().is_empty() => format!(
            "<image placement=\"appLogoOverride\" hint-crop=\"none\" src=\"{}\"/>",
            escape_xml(path)
        ),
        _ => String::new(),
    };
    format!(
        "<toast launch=\"open-updates\">\
           <visual>\
             <binding template=\"ToastGeneric\">\
               <text>{}</text>\
               <text>{}</text>\
               {}\
             </binding>\
           </visual>\
         </toast>",
        title, body, image_tag
    )
}

fn write_toast_icon(app_icon: &str) -> Option<PathBuf> {
    let is_smoked = app_icon == "smoked";
    let dir = crate::storage::data_dir().join("icons");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(if is_smoked {
        "toast-smoked.png"
    } else {
        "toast-pearl.png"
    });
    let bytes = if is_smoked { SMOKED_PNG } else { PEARL_PNG };
    if std::fs::write(&path, bytes).is_ok() {
        Some(path)
    } else {
        None
    }
}

pub fn ensure_toast_aumid_registered(app_icon: &str) -> Option<String> {
    let icon_path = write_toast_icon(app_icon);
    let subkey = to_wide(AUMID_SUBKEY);
    let disp_name = to_wide("DisplayName");
    let disp_val = to_wide("MacMoji");
    let icon_name = to_wide("IconUri");

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null_mut(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        ) == ERROR_SUCCESS
        {
            let disp_bytes = (disp_val.len() * size_of::<u16>()) as u32;
            let _ = RegSetValueExW(
                hkey,
                disp_name.as_ptr(),
                0,
                REG_SZ,
                disp_val.as_ptr() as *const u8,
                disp_bytes,
            );
            if let Some(ref p) = icon_path {
                let icon_val = to_wide(&p.to_string_lossy());
                let icon_bytes = (icon_val.len() * size_of::<u16>()) as u32;
                let _ = RegSetValueExW(
                    hkey,
                    icon_name.as_ptr(),
                    0,
                    REG_SZ,
                    icon_val.as_ptr() as *const u8,
                    icon_bytes,
                );
            }
            RegCloseKey(hkey);
        }
    }

    icon_path.map(|p| p.to_string_lossy().into_owned())
}

pub fn show_update_toast_notification(app: &AppHandle, version: &str, app_icon: &str) -> bool {
    let icon_path = ensure_toast_aumid_registered(app_icon);
    let xml = build_update_toast_xml(version, icon_path.as_deref());

    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };

    let Ok(doc) = XmlDocument::new() else {
        return false;
    };
    if doc.LoadXml(&HSTRING::from(xml)).is_err() {
        return false;
    }
    let Ok(toast) = ToastNotification::CreateToastNotification(&doc) else {
        return false;
    };

    let click_app = app.clone();
    let _ = toast.Activated(&TypedEventHandler::new(move |_, _| {
        let target_app = click_app.clone();
        let _ = click_app.run_on_main_thread(move || {
            crate::show_picker_window_with_settings(&target_app, false, true);
        });
        Ok(())
    }));

    let app_id = HSTRING::from(TOAST_AUMID);
    let Ok(notifier) = ToastNotificationManager::CreateToastNotifierWithId(&app_id) else {
        return false;
    };
    notifier.Show(&toast).is_ok()
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Only http and https URLs are allowed".to_string());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("Invalid control characters in URL".to_string());
    }

    let verb = to_wide("open");
    let target = to_wide(trimmed);
    unsafe {
        let mut sei: SHELLEXECUTEINFOW = zeroed();
        sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.lpVerb = verb.as_ptr();
        sei.lpFile = target.as_ptr();
        sei.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut sei) == 0 {
            return Err("Failed to open link in default browser".to_string());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_xml_special_characters() {
        assert_eq!(
            escape_xml(r#"A & B <tag attr="1" alt='2'>"#),
            "A &amp; B &lt;tag attr=&quot;1&quot; alt=&apos;2&apos;&gt;"
        );
    }

    #[test]
    fn builds_valid_update_toast_payload() {
        let xml = build_update_toast_xml("1.0.4", Some(r#"C:\Users\Demo\toast&"1".png"#));
        assert!(xml.contains("MacMoji v1.0.4 is available"));
        assert!(xml.contains("toast&amp;&quot;1&quot;.png"));
        assert!(xml.contains("<toast launch=\"open-updates\">"));
    }
}

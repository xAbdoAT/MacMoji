use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

pub const DEFAULT_HOTKEY: &str = "Alt+E";
pub const DEFAULT_CLIPBOARD_HOTKEY: &str = "Alt+V";
pub const RISKY_HOTKEY_WARNING: &str = "This may clash with shortcuts inside apps";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub shortcut: Shortcut,
    pub canonical: String,
    pub mods: Modifiers,
    pub code: Code,
}

#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyNotice {
    pub level: &'static str,
    pub message: String,
}

fn parse_key_token(token: &str) -> Option<(Code, &'static str)> {
    let lower = token.trim().to_ascii_lowercase();
    let res = match lower.as_str() {
        "a" | "keya" => (Code::KeyA, "A"),
        "b" | "keyb" => (Code::KeyB, "B"),
        "c" | "keyc" => (Code::KeyC, "C"),
        "d" | "keyd" => (Code::KeyD, "D"),
        "e" | "keye" => (Code::KeyE, "E"),
        "f" | "keyf" => (Code::KeyF, "F"),
        "g" | "keyg" => (Code::KeyG, "G"),
        "h" | "keyh" => (Code::KeyH, "H"),
        "i" | "keyi" => (Code::KeyI, "I"),
        "j" | "keyj" => (Code::KeyJ, "J"),
        "k" | "keyk" => (Code::KeyK, "K"),
        "l" | "keyl" => (Code::KeyL, "L"),
        "m" | "keym" => (Code::KeyM, "M"),
        "n" | "keyn" => (Code::KeyN, "N"),
        "o" | "keyo" => (Code::KeyO, "O"),
        "p" | "keyp" => (Code::KeyP, "P"),
        "q" | "keyq" => (Code::KeyQ, "Q"),
        "r" | "keyr" => (Code::KeyR, "R"),
        "s" | "keys" => (Code::KeyS, "S"),
        "t" | "keyt" => (Code::KeyT, "T"),
        "u" | "keyu" => (Code::KeyU, "U"),
        "v" | "keyv" => (Code::KeyV, "V"),
        "w" | "keyw" => (Code::KeyW, "W"),
        "x" | "keyx" => (Code::KeyX, "X"),
        "y" | "keyy" => (Code::KeyY, "Y"),
        "z" | "keyz" => (Code::KeyZ, "Z"),
        "0" | "digit0" => (Code::Digit0, "0"),
        "1" | "digit1" => (Code::Digit1, "1"),
        "2" | "digit2" => (Code::Digit2, "2"),
        "3" | "digit3" => (Code::Digit3, "3"),
        "4" | "digit4" => (Code::Digit4, "4"),
        "5" | "digit5" => (Code::Digit5, "5"),
        "6" | "digit6" => (Code::Digit6, "6"),
        "7" | "digit7" => (Code::Digit7, "7"),
        "8" | "digit8" => (Code::Digit8, "8"),
        "9" | "digit9" => (Code::Digit9, "9"),
        "f1" => (Code::F1, "F1"),
        "f2" => (Code::F2, "F2"),
        "f3" => (Code::F3, "F3"),
        "f4" => (Code::F4, "F4"),
        "f5" => (Code::F5, "F5"),
        "f6" => (Code::F6, "F6"),
        "f7" => (Code::F7, "F7"),
        "f8" => (Code::F8, "F8"),
        "f9" => (Code::F9, "F9"),
        "f10" => (Code::F10, "F10"),
        "f11" => (Code::F11, "F11"),
        "f12" => (Code::F12, "F12"),
        "space" | " " => (Code::Space, "Space"),
        "tab" => (Code::Tab, "Tab"),
        "enter" | "return" => (Code::Enter, "Enter"),
        "backspace" => (Code::Backspace, "Backspace"),
        "insert" => (Code::Insert, "Insert"),
        "delete" | "del" => (Code::Delete, "Delete"),
        "home" => (Code::Home, "Home"),
        "end" => (Code::End, "End"),
        "pageup" => (Code::PageUp, "PageUp"),
        "pagedown" => (Code::PageDown, "PageDown"),
        "arrowup" | "up" => (Code::ArrowUp, "Up"),
        "arrowdown" | "down" => (Code::ArrowDown, "Down"),
        "arrowleft" | "left" => (Code::ArrowLeft, "Left"),
        "arrowright" | "right" => (Code::ArrowRight, "Right"),
        "semicolon" | ";" => (Code::Semicolon, ";"),
        "equal" | "=" => (Code::Equal, "="),
        "comma" | "," => (Code::Comma, ","),
        "minus" | "-" => (Code::Minus, "-"),
        "period" | "." => (Code::Period, "."),
        "slash" | "/" => (Code::Slash, "/"),
        "backquote" | "`" => (Code::Backquote, "`"),
        "bracketleft" | "[" => (Code::BracketLeft, "["),
        "backslash" | "\\" => (Code::Backslash, "\\"),
        "bracketright" | "]" => (Code::BracketRight, "]"),
        "quote" | "'" => (Code::Quote, "'"),
        "esc" | "escape" => (Code::Escape, "Escape"),
        _ => return None,
    };
    Some(res)
}

/// Parses hotkey syntax for already-saved config so valid existing shortcuts keep working across updates.
pub fn parse_loaded_hotkey(raw: &str) -> Result<ParsedHotkey, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Shortcut cannot be empty.".to_string());
    }

    let mut has_ctrl = false;
    let mut has_alt = false;
    let mut has_shift = false;
    let mut has_win = false;
    let mut key: Option<(Code, &'static str)> = None;

    for part in trimmed.split('+') {
        let tok = part.trim();
        if tok.is_empty() {
            continue;
        }
        match tok.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "controlleft" | "controlright" => has_ctrl = true,
            "alt" | "option" | "altleft" | "altright" => has_alt = true,
            "shift" | "shiftleft" | "shiftright" => has_shift = true,
            "win" | "super" | "meta" | "metaleft" | "metaright" | "cmd" | "command" => {
                has_win = true;
            }
            _ => {
                if key.is_some() {
                    return Err("Use one key alongside modifier keys.".to_string());
                }
                let parsed =
                    parse_key_token(tok).ok_or_else(|| format!("Unsupported key \"{}\".", tok))?;
                key = Some(parsed);
            }
        }
    }

    let (code, label) = key.ok_or_else(|| "Press a key with Ctrl, Alt, or Win.".to_string())?;

    if !has_ctrl && !has_alt && !has_win {
        return Err("Include Ctrl, Alt, or Win so normal typing still works.".to_string());
    }

    if code == Code::Escape {
        return Err("Escape is reserved to close the picker.".to_string());
    }

    let mut mods = Modifiers::empty();
    let mut parts: Vec<&str> = Vec::with_capacity(5);
    if has_ctrl {
        mods |= Modifiers::CONTROL;
        parts.push("Ctrl");
    }
    if has_alt {
        mods |= Modifiers::ALT;
        parts.push("Alt");
    }
    if has_shift {
        mods |= Modifiers::SHIFT;
        parts.push("Shift");
    }
    if has_win {
        mods |= Modifiers::META;
        parts.push("Win");
    }
    parts.push(label);

    Ok(ParsedHotkey {
        shortcut: Shortcut::new(Some(mods), code),
        canonical: parts.join("+"),
        mods,
        code,
    })
}

pub fn is_reserved_hotkey(mods: Modifiers, code: Code) -> bool {
    if mods == Modifiers::CONTROL
        && matches!(
            code,
            Code::KeyA
                | Code::KeyC
                | Code::KeyF
                | Code::KeyN
                | Code::KeyP
                | Code::KeyS
                | Code::KeyV
                | Code::KeyW
                | Code::KeyX
                | Code::KeyY
                | Code::KeyZ
        )
    {
        return true;
    }

    if mods == Modifiers::ALT && matches!(code, Code::Tab | Code::F4) {
        return true;
    }

    if mods == Modifiers::META
        && matches!(
            code,
            Code::Tab
                | Code::KeyD
                | Code::KeyE
                | Code::KeyL
                | Code::KeyR
                | Code::KeyV
                | Code::Period
                | Code::Semicolon
        )
    {
        return true;
    }

    mods == (Modifiers::CONTROL | Modifiers::ALT) && code == Code::Delete
}

fn modifier_count(mods: Modifiers) -> u8 {
    u8::from(mods.contains(Modifiers::CONTROL))
        + u8::from(mods.contains(Modifiers::ALT))
        + u8::from(mods.contains(Modifiers::SHIFT))
        + u8::from(mods.contains(Modifiers::META))
}

pub fn is_default_hotkey_combo(canonical: &str) -> bool {
    canonical.eq_ignore_ascii_case(DEFAULT_HOTKEY)
        || canonical.eq_ignore_ascii_case(DEFAULT_CLIPBOARD_HOTKEY)
}

pub fn is_risky_hotkey(mods: Modifiers, code: Code) -> bool {
    modifier_count(mods) == 1 && !is_reserved_hotkey(mods, code)
}

pub fn notice_for_hotkey(mods: Modifiers, code: Code, canonical: &str) -> Option<HotkeyNotice> {
    if is_reserved_hotkey(mods, code) {
        Some(HotkeyNotice {
            level: "error",
            message: format!(
                "{} conflicts with a standard system or editing shortcut — consider choosing another.",
                canonical
            ),
        })
    } else if !is_default_hotkey_combo(canonical) && is_risky_hotkey(mods, code) {
        Some(HotkeyNotice {
            level: "warning",
            message: RISKY_HOTKEY_WARNING.to_string(),
        })
    } else {
        None
    }
}

/// Parses and rejects reserved OS/editing combos when binding a new shortcut in Settings.
pub fn parse_and_validate_hotkey(raw: &str) -> Result<ParsedHotkey, String> {
    let parsed = parse_loaded_hotkey(raw)?;
    if is_reserved_hotkey(parsed.mods, parsed.code) {
        return Err(format!(
            "{} is a reserved system or editing shortcut. Choose another.",
            parsed.canonical
        ));
    }
    Ok(parsed)
}

pub fn default_hotkey_parsed() -> ParsedHotkey {
    parse_and_validate_hotkey(DEFAULT_HOTKEY).expect("default hotkey must be valid")
}

pub fn default_clipboard_hotkey_parsed() -> ParsedHotkey {
    parse_and_validate_hotkey(DEFAULT_CLIPBOARD_HOTKEY)
        .expect("default clipboard hotkey must be valid")
}

pub fn validate_hotkey_pair(
    new_combo: &str,
    other_shortcut: &Shortcut,
    other_label: &str,
) -> Result<ParsedHotkey, String> {
    let parsed = parse_and_validate_hotkey(new_combo)?;
    if parsed.shortcut == *other_shortcut {
        return Err(format!(
            "{} is already used for {}. Choose another.",
            parsed.canonical, other_label
        ));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_and_normalized_combos() {
        let def = parse_and_validate_hotkey("alt+keye").unwrap();
        assert_eq!(def.canonical, "Alt+E");
        assert_eq!(
            def.shortcut,
            Shortcut::new(Some(Modifiers::ALT), Code::KeyE)
        );

        let custom = parse_and_validate_hotkey("shift + ctrl + space").unwrap();
        assert_eq!(custom.canonical, "Ctrl+Shift+Space");
        assert_eq!(
            custom.shortcut,
            Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)
        );

        let shift_c = parse_and_validate_hotkey("Ctrl+Shift+C").unwrap();
        assert_eq!(shift_c.canonical, "Ctrl+Shift+C");
    }

    #[test]
    fn rejects_editing_and_system_reserved_shortcuts_on_rebind() {
        for blocked in [
            "",
            "E",
            "Shift+E",
            "Ctrl",
            "Alt+Escape",
            "Alt+F4",
            "Alt+Tab",
            "Win+L",
            "Win+V",
            "Ctrl+Alt+Delete",
            "Ctrl+A+B",
            "Ctrl+C",
            "Ctrl+V",
            "Ctrl+X",
            "Ctrl+A",
            "Ctrl+Z",
            "Ctrl+Y",
            "Ctrl+S",
        ] {
            assert!(
                parse_and_validate_hotkey(blocked).is_err(),
                "{blocked} should be rejected"
            );
        }
    }

    #[test]
    fn keeps_legacy_saved_custom_hotkeys_working() {
        let legacy = parse_loaded_hotkey("Ctrl+C").unwrap();
        assert_eq!(legacy.canonical, "Ctrl+C");
        assert!(is_reserved_hotkey(legacy.mods, legacy.code));
        assert!(!is_risky_hotkey(legacy.mods, legacy.code));
        let notice = notice_for_hotkey(legacy.mods, legacy.code, &legacy.canonical);
        assert_eq!(notice.map(|n| n.level), Some("error"));
    }

    #[test]
    fn flags_non_default_single_modifier_combos_as_risky_and_silences_defaults() {
        for def in ["Alt+E", "Alt+V"] {
            let parsed = parse_and_validate_hotkey(def).unwrap();
            assert!(!is_reserved_hotkey(parsed.mods, parsed.code));
            assert!(is_default_hotkey_combo(&parsed.canonical));
            let notice = notice_for_hotkey(parsed.mods, parsed.code, &parsed.canonical);
            assert!(notice.is_none(), "default {def} must never warn");
        }

        let expected = HotkeyNotice {
            level: "warning",
            message: RISKY_HOTKEY_WARNING.to_string(),
        };
        for combo in ["Alt+Q", "Ctrl+E"] {
            let parsed = parse_and_validate_hotkey(combo).unwrap();
            assert!(!is_reserved_hotkey(parsed.mods, parsed.code));
            assert!(is_risky_hotkey(parsed.mods, parsed.code));
            let notice = notice_for_hotkey(parsed.mods, parsed.code, &parsed.canonical);
            assert_eq!(notice.as_ref(), Some(&expected));
        }

        for multi in ["Ctrl+Shift+C", "Ctrl+Alt+E", "Alt+Shift+E"] {
            let parsed = parse_and_validate_hotkey(multi).unwrap();
            assert!(!is_risky_hotkey(parsed.mods, parsed.code));
            let notice = notice_for_hotkey(parsed.mods, parsed.code, &parsed.canonical);
            assert!(notice.is_none());
        }
    }

    #[test]
    fn rejects_identical_shortcut_across_hotkey_slots() {
        let clip_def = default_clipboard_hotkey_parsed();
        assert_eq!(clip_def.canonical, "Alt+V");

        let main_def = default_hotkey_parsed();
        let err = validate_hotkey_pair("Alt+V", &clip_def.shortcut, "Clipboard Hotkey");
        assert!(err.is_err());

        let ok = validate_hotkey_pair("Alt+V", &main_def.shortcut, "Global Hotkey");
        assert!(ok.is_ok());
    }
}

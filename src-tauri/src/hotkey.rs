use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

pub const DEFAULT_HOTKEY: &str = "Alt+E";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub shortcut: Shortcut,
    pub canonical: String,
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

pub fn parse_and_validate_hotkey(raw: &str) -> Result<ParsedHotkey, String> {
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

    if matches!(
        (has_ctrl, has_alt, has_win, code),
        (false, true, false, Code::Tab | Code::F4)
            | (false, false, true, Code::KeyL | Code::Tab)
            | (true, true, false, Code::Delete)
    ) {
        return Err(format!(
            "{} is reserved by Windows. Choose another shortcut.",
            raw.trim()
        ));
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
    })
}

pub fn default_hotkey_parsed() -> ParsedHotkey {
    parse_and_validate_hotkey(DEFAULT_HOTKEY).expect("default hotkey must be valid")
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

        let punct = parse_and_validate_hotkey("Win+Period").unwrap();
        assert_eq!(punct.canonical, "Win+.");
    }

    #[test]
    fn rejects_unmodified_or_reserved_shortcuts() {
        assert!(parse_and_validate_hotkey("").is_err());
        assert!(parse_and_validate_hotkey("E").is_err());
        assert!(parse_and_validate_hotkey("Shift+E").is_err());
        assert!(parse_and_validate_hotkey("Ctrl").is_err());
        assert!(parse_and_validate_hotkey("Alt+Escape").is_err());
        assert!(parse_and_validate_hotkey("Alt+F4").is_err());
        assert!(parse_and_validate_hotkey("Alt+Tab").is_err());
        assert!(parse_and_validate_hotkey("Win+L").is_err());
        assert!(parse_and_validate_hotkey("Ctrl+Alt+Delete").is_err());
        assert!(parse_and_validate_hotkey("Ctrl+A+B").is_err());
    }
}

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Location, Modifiers};

pub fn is_modifier(key: &Key) -> bool {
    matches!(
        key,
        Key::Named(
            Named::Control
                | Named::Shift
                | Named::Alt
                | Named::AltGraph
                | Named::Meta
                | Named::Super
                | Named::Hyper
                | Named::CapsLock
                | Named::NumLock
        )
    )
}

fn named(key: Named) -> &'static str {
    match key {
        Named::Space => "space",
        Named::Tab => "Tab",
        Named::Enter => "Return",
        Named::Backspace => "BackSpace",
        Named::Insert => "Insert",
        Named::Delete => "Delete",
        Named::Home => "Home",
        Named::End => "End",
        Named::PageUp => "Page_Up",
        Named::PageDown => "Page_Down",
        Named::ArrowLeft => "Left",
        Named::ArrowRight => "Right",
        Named::ArrowUp => "Up",
        Named::ArrowDown => "Down",
        Named::Pause => "Pause",
        Named::PrintScreen => "Print",
        Named::ScrollLock => "Scroll_Lock",
        Named::ContextMenu => "Menu",
        Named::AudioVolumeUp => "XF86AudioRaiseVolume",
        Named::AudioVolumeDown => "XF86AudioLowerVolume",
        Named::AudioVolumeMute => "XF86AudioMute",
        Named::MicrophoneVolumeMute => "XF86AudioMicMute",
        Named::MediaPlay | Named::MediaPlayPause => "XF86AudioPlay",
        Named::MediaStop => "XF86AudioStop",
        Named::MediaTrackNext => "XF86AudioNext",
        Named::MediaTrackPrevious => "XF86AudioPrev",
        _ => "",
    }
}

fn function_key(key: Named) -> Option<u8> {
    let name = format!("{key:?}");
    let number: u8 = name.strip_prefix('F')?.parse().ok()?;
    (1..=35).contains(&number).then_some(number)
}

fn punctuation(ch: char) -> &'static str {
    match ch {
        ' ' => "space",
        '-' => "minus",
        '=' => "equal",
        '[' => "bracketleft",
        ']' => "bracketright",
        '\\' => "backslash",
        ';' => "semicolon",
        '\'' => "apostrophe",
        '`' => "grave",
        ',' => "comma",
        '.' => "period",
        '/' => "slash",
        _ => "",
    }
}

fn keypad(ch: char) -> &'static str {
    match ch {
        '+' => "KP_Add",
        '-' => "KP_Subtract",
        '*' => "KP_Multiply",
        '/' => "KP_Divide",
        '.' | ',' => "KP_Decimal",
        _ => "",
    }
}

fn single_char(key: &Key) -> Option<char> {
    match key {
        Key::Character(s) => {
            let mut chars = s.chars();
            let ch = chars.next()?;
            chars.next().is_none().then_some(ch)
        }
        _ => None,
    }
}

pub fn key_name(key: &Key, location: Location) -> String {
    let ch = single_char(key);
    let digit = ch.filter(|c| c.is_ascii_digit());
    if location == Location::Numpad {
        if let Some(d) = digit {
            return format!("KP_{d}");
        }
        if let Key::Named(Named::Enter) = key {
            return "KP_Enter".into();
        }
        if let Some(name) = ch.map(keypad).filter(|n| !n.is_empty()) {
            return name.into();
        }
    }
    if let Some(d) = digit {
        return d.to_string();
    }
    if let Some(c) = ch.filter(|c| c.is_ascii_alphabetic()) {
        return c.to_ascii_lowercase().to_string();
    }
    match key {
        Key::Named(n) => match function_key(*n) {
            Some(f) => format!("F{f}"),
            None => named(*n).to_string(),
        },
        _ => ch.map(punctuation).unwrap_or("").to_string(),
    }
}

pub fn from_key(key: &Key, location: Location, modifiers: Modifiers) -> String {
    let name = key_name(key, location);
    if name.is_empty() {
        return String::new();
    }
    let mut parts: Vec<String> = Vec::new();
    if modifiers.control() {
        parts.push("CTRL".into());
    }
    if modifiers.alt() {
        parts.push("ALT".into());
    }
    if modifiers.shift() {
        parts.push("SHIFT".into());
    }
    if modifiers.logo() {
        parts.push("LOGO".into());
    }
    parts.push(name);
    parts.join("+")
}

pub fn label(trigger: &str) -> String {
    trigger
        .split('+')
        .map(|part| match part {
            "LOGO" => "Super".to_string(),
            "CTRL" | "ALT" | "SHIFT" => {
                let mut chars = part.chars();
                let first = chars.next().map(String::from).unwrap_or_default();
                first + &chars.as_str().to_lowercase()
            }
            _ if part.encode_utf16().count() == 1 => part.to_uppercase(),
            _ => part.strip_prefix("XF86").unwrap_or(part).replace('_', " "),
        })
        .collect::<Vec<_>>()
        .join("+")
}

pub fn hyprland_bind(trigger: &str, id: &str) -> String {
    let mut parts: Vec<&str> = trigger.split('+').collect();
    let key = parts.pop().unwrap_or_default();
    let mods = parts
        .iter()
        .map(|m| if *m == "LOGO" { "SUPER" } else { m })
        .collect::<Vec<_>>()
        .join(" ");
    format!("bind = {mods}, {key}, global, zestbay:{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(s: &str) -> Key {
        Key::Character(s.into())
    }

    #[test]
    fn key_names() {
        assert_eq!(
            from_key(&ch("M"), Location::Standard, Modifiers::SHIFT | Modifiers::LOGO),
            "SHIFT+LOGO+m"
        );
        assert_eq!(from_key(&ch("5"), Location::Numpad, Modifiers::empty()), "KP_5");
        assert_eq!(from_key(&ch("5"), Location::Standard, Modifiers::empty()), "5");
        assert_eq!(from_key(&Key::Named(Named::F13), Location::Standard, Modifiers::empty()), "F13");
        assert_eq!(from_key(&Key::Named(Named::Escape), Location::Standard, Modifiers::empty()), "");
        assert_eq!(from_key(&Key::Named(Named::F9), Location::Standard, Modifiers::CTRL), "CTRL+F9");
        assert_eq!(from_key(&Key::Named(Named::Enter), Location::Numpad, Modifiers::empty()), "KP_Enter");
        assert_eq!(from_key(&Key::Named(Named::Enter), Location::Standard, Modifiers::empty()), "Return");
        assert_eq!(from_key(&ch("+"), Location::Numpad, Modifiers::empty()), "KP_Add");
        assert_eq!(from_key(&ch("+"), Location::Standard, Modifiers::empty()), "");
        assert_eq!(from_key(&ch("!"), Location::Standard, Modifiers::SHIFT), "");
        assert_eq!(from_key(&ch("/"), Location::Standard, Modifiers::ALT), "ALT+slash");
        assert_eq!(from_key(&Key::Named(Named::Space), Location::Standard, Modifiers::empty()), "space");
        assert_eq!(
            from_key(&Key::Named(Named::AudioVolumeUp), Location::Standard, Modifiers::empty()),
            "XF86AudioRaiseVolume"
        );
        assert_eq!(
            from_key(&Key::Named(Named::Tab), Location::Standard, Modifiers::SHIFT),
            "SHIFT+Tab"
        );
    }

    #[test]
    fn modifiers_are_ignored() {
        assert!(is_modifier(&Key::Named(Named::Control)));
        assert!(is_modifier(&Key::Named(Named::Super)));
        assert!(!is_modifier(&Key::Named(Named::F9)));
    }

    #[test]
    fn labels_and_hyprland_binds() {
        assert_eq!(label("CTRL+LOGO+m"), "Ctrl+Super+M");
        assert_eq!(label("XF86AudioRaiseVolume"), "AudioRaiseVolume");
        assert_eq!(label("SHIFT+Page_Up"), "Shift+Page Up");
        assert_eq!(hyprland_bind("F9", "x"), "bind = , F9, global, zestbay:x");
        assert_eq!(
            hyprland_bind("LOGO+F9", "fade-up"),
            "bind = SUPER, F9, global, zestbay:fade-up"
        );
        assert_eq!(
            hyprland_bind("CTRL+ALT+k", "a"),
            "bind = CTRL ALT, k, global, zestbay:a"
        );
    }
}

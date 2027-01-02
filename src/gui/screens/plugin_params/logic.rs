use serde_json::Value;

use super::key_trigger;
use crate::key_bindings::is_for_typing;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Param {
    pub port_index: u32,
    pub symbol: String,
    pub name: String,
    pub value: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub default: Option<f64>,
    pub is_toggle: bool,
}

impl Param {
    pub fn from_json(p: &Value) -> Option<Self> {
        let port_index = p.get("portIndex")?.as_u64().and_then(|v| u32::try_from(v).ok())?;
        Some(Self {
            port_index,
            symbol: str_or_empty(p.get("symbol")),
            name: str_or_empty(p.get("name")),
            value: p.get("value").and_then(Value::as_f64),
            min: p.get("min").and_then(Value::as_f64),
            max: p.get("max").and_then(Value::as_f64),
            default: p.get("default").and_then(Value::as_f64),
            is_toggle: truthy(p.get("isToggle")),
        })
    }

    pub fn current(&self) -> f64 {
        self.value.unwrap_or(0.0)
    }

    pub fn min_value(&self) -> f64 {
        self.min.unwrap_or(0.0)
    }

    pub fn max_value(&self) -> f64 {
        self.max.unwrap_or(1.0)
    }

    pub fn bipolar(&self) -> bool {
        self.min_value() < 0.0 && self.max_value() > 0.0 && is_balance_name(&format!("{} {}", self.name, self.symbol))
    }
}

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct KeyBindingInfo {
    pub id: String,
    #[serde(rename = "portIndex")]
    pub port_index: Option<u32>,
    pub action: String,
    pub value: Option<f64>,
    pub trigger: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct KeyInfo {
    pub status: String,
    pub hyprland: bool,
    #[serde(rename = "canConfigure")]
    pub can_configure: bool,
    pub bindings: Vec<KeyBindingInfo>,
}

impl Default for KeyInfo {
    fn default() -> Self {
        Self {
            status: "off".into(),
            hyprland: false,
            can_configure: false,
            bindings: Vec::new(),
        }
    }
}

impl KeyInfo {
    pub fn parse(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn for_port(&self, port_index: u32) -> Vec<&KeyBindingInfo> {
        self.bindings
            .iter()
            .filter(|b| b.port_index == Some(port_index))
            .collect()
    }

    pub fn switch_action(&self, port_index: u32) -> String {
        self.for_port(port_index)
            .first()
            .map(|b| b.action.clone())
            .unwrap_or_else(|| "toggle".into())
    }

    pub fn needs_desktop_key(&self, binding: &KeyBindingInfo) -> bool {
        self.can_configure && !self.hyprland && self.status == "active" && binding.key.is_empty()
    }

    pub fn copy_text(&self, binding: &KeyBindingInfo) -> String {
        if self.hyprland && binding.key.is_empty() && self.status == "active" {
            key_trigger::hyprland_bind(&binding.trigger, &binding.id)
        } else {
            String::new()
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MidiInfo {
    pub text: String,
    pub present: bool,
    pub mode: Option<String>,
}

impl MidiInfo {
    pub fn parse(json: &str) -> Self {
        if json.is_empty() {
            return Self::default();
        }
        match serde_json::from_str::<Value>(json) {
            Ok(m) if !m.is_null() && m != Value::Bool(false) => Self {
                text: midi_mapping_text(&m),
                present: true,
                mode: m.get("mode").and_then(Value::as_str).map(String::from),
            },
            _ => Self::default(),
        }
    }

    pub fn momentary(&self) -> bool {
        self.present && self.mode.as_deref() != Some("Toggle")
    }

    pub fn learn_mode(&self, is_toggle: bool) -> &'static str {
        if !is_toggle {
            "continuous"
        } else if self.momentary() {
            "momentary"
        } else {
            "toggle"
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VolumeInfo {
    pub port: Option<u32>,
    pub param_name: String,
    pub tray: bool,
    pub master: bool,
    pub scale: String,
    pub top: Option<f64>,
    pub default_top: Option<f64>,
    pub custom_top: bool,
    pub mute_mode: String,
    pub mute_switch: String,
    pub switches: Vec<(String, String)>,
}

impl Default for VolumeInfo {
    fn default() -> Self {
        Self {
            port: None,
            param_name: String::new(),
            tray: false,
            master: false,
            scale: String::new(),
            top: None,
            default_top: None,
            custom_top: false,
            mute_mode: "lower".into(),
            mute_switch: String::new(),
            switches: Vec::new(),
        }
    }
}

pub const MUTE_MODES: [&str; 3] = ["lower", "off", "both"];

impl VolumeInfo {
    pub fn parse(text: &str) -> Self {
        let info: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        let param = info.get("param").filter(|p| p.is_object());
        let field = |k: &str| param.and_then(|p| p.get(k));
        let name = str_or_empty(field("name"));
        let param_name = if name.is_empty() { str_or_empty(field("symbol")) } else { name };
        Self {
            port: field("portIndex").and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok()),
            param_name,
            tray: truthy(info.get("tray")),
            master: truthy(info.get("master")),
            scale: str_or_empty(field("scale")),
            top: field("top").and_then(Value::as_f64),
            default_top: field("defaultTop").and_then(Value::as_f64),
            custom_top: param.is_some() && field("ceiling").is_some_and(|v| !v.is_null()),
            mute_mode: info
                .get("mute")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("lower")
                .to_string(),
            mute_switch: str_or_empty(info.get("muteSwitch")),
            switches: info
                .get("switches")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .map(|s| (str_or_empty(s.get("symbol")), str_or_empty(s.get("name"))))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    pub fn value_text(&self, v: Option<f64>) -> String {
        volume_value_text(v, &self.scale)
    }

    pub fn switch_label(&self, symbol: &str) -> String {
        self.switches
            .iter()
            .find(|(s, _)| s == symbol)
            .map(|(_, n)| n.clone())
            .unwrap_or_else(|| symbol.to_string())
    }

    pub fn mute_index(&self) -> usize {
        MUTE_MODES.iter().position(|m| *m == self.mute_mode).unwrap_or(0)
    }
}

pub fn str_or_empty(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(v) if truthy(Some(v)) => js_text(Some(v)),
        _ => String::new(),
    }
}

pub fn truthy_value(v: &Value) -> bool {
    truthy(Some(v))
}

pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

pub fn js_number(f: f64) -> String {
    if f.is_nan() {
        "NaN".into()
    } else if f.is_infinite() {
        if f > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else if f == 0.0 {
        "0".into()
    } else {
        format!("{f}")
    }
}

pub fn js_text(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => i.to_string(),
            (_, Some(u)) => u.to_string(),
            _ => js_number(n.as_f64().unwrap_or(f64::NAN)),
        },
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| if i.is_null() { String::new() } else { js_text(Some(i)) })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

pub fn channel_text(src: &Value) -> Option<String> {
    match src.get("channel") {
        None | Some(Value::Null) => None,
        Some(Value::Number(n)) => Some(js_number(n.as_f64().unwrap_or(f64::NAN) + 1.0)),
        Some(other) => Some(format!("{}1", js_text(Some(other)))),
    }
}

pub fn message_prefix(src: &Value) -> &'static str {
    if src.get("message_type").and_then(Value::as_str) == Some("Note") {
        "Note "
    } else {
        "CC "
    }
}

pub fn midi_mapping_text(m: &Value) -> String {
    let Some(src) = m.get("source").filter(|s| truthy(Some(s))) else {
        return String::new();
    };
    let ch = channel_text(src).unwrap_or_else(|| "*".into());
    format!("{}{} ch{}", message_prefix(src), js_text(src.get("cc")), ch)
}

pub fn conflict_text(source_json: &str, existing_label: &str) -> String {
    match serde_json::from_str::<Value>(source_json) {
        Ok(src) if !src.is_null() => {
            let ch = channel_text(&src).unwrap_or_else(|| "*".into());
            format!(
                "{}{} on channel {} from \"{}\" is already assigned to:\n\n\"{}\"\n\nReassign to the current parameter?",
                message_prefix(&src),
                js_text(src.get("cc")),
                ch,
                js_text(src.get("device_name")),
                existing_label
            )
        }
        _ => format!("This control is already assigned to \"{existing_label}\". Reassign?"),
    }
}

pub fn to_fixed(v: f64, digits: i32) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let neg = v < 0.0;
    let a = v.abs();
    let width = digits.max(0) as usize;
    let doubled = a * 2f64.powi(digits + 1);
    let tie = doubled.fract() == 0.0 && doubled % 2.0 == 1.0;
    let body = if tie {
        let scale = 10f64.powi(digits);
        let rounded = (a * scale + 0.5).floor();
        format!("{:.*}", width, rounded / scale)
    } else {
        format!("{a:.width$}")
    };
    if neg { format!("-{body}") } else { body }
}

pub fn format_number(v: Option<f64>) -> String {
    v.map(|v| to_fixed(v, 3)).unwrap_or_default()
}

pub fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

pub fn volume_value_text(v: Option<f64>, scale: &str) -> String {
    let Some(v) = v else {
        return String::new();
    };
    let t = if (v - js_round(v)).abs() < 0.005 {
        js_number(js_round(v))
    } else {
        to_fixed(v, 2)
    };
    if scale == "db" { format!("{t} dB") } else { t }
}

pub fn parse_float(text: &str) -> Option<f64> {
    let s = text.trim_start();
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if s[i..].starts_with("Infinity") {
        return Some(if b.first() == Some(&b'-') { f64::NEG_INFINITY } else { f64::INFINITY });
    }
    let int_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - int_start;
    let mut frac_digits = 0;
    let mut end = i;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            frac_digits += 1;
        }
        if int_digits + frac_digits > 0 {
            end = i;
        }
    }
    if int_digits + frac_digits == 0 {
        return None;
    }
    if end < b.len() && (b[end] == b'e' || b[end] == b'E') {
        let mut j = end + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let exp_start = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_start {
            end = j;
        }
    }
    let mut number = s[..end].to_string();
    if number.ends_with('.') {
        number.push('0');
    }
    if number[int_start..].starts_with('.') {
        number.insert(int_start, '0');
    }
    number.parse::<f64>().ok()
}

pub fn matches_filter(name: &str, symbol: &str, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    let f = filter.to_lowercase();
    name.to_lowercase().contains(&f) || symbol.to_lowercase().contains(&f)
}

pub fn is_balance_name(text: &str) -> bool {
    text.split(|ch: char| !ch.is_ascii_alphabetic())
        .any(|word| matches!(word.to_ascii_lowercase().as_str(), "bal" | "balance" | "pan" | "panning"))
}

pub fn key_text(binding: &KeyBindingInfo) -> String {
    let key = if binding.key.is_empty() {
        key_trigger::label(&binding.trigger)
    } else {
        binding.key.clone()
    };
    match binding.action.as_str() {
        "up" => format!("{key} up"),
        "down" => format!("{key} down"),
        "set" => format!("{key} sets {}", format_number(binding.value)),
        "hold-set" => format!("{key} held sets {}", format_number(binding.value)),
        _ => key,
    }
}

pub fn key_note(binding: &KeyBindingInfo, info: &KeyInfo) -> String {
    if !binding.key.is_empty() {
        return String::new();
    }
    if info.status == "starting" {
        return "Waiting for the desktop\u{2026}".into();
    }
    if info.status.starts_with("unavailable") {
        let reason = info.status.strip_prefix("unavailable: ").unwrap_or(&info.status);
        return format!(
            "This key does nothing yet: {reason}. Bind it to zbctl param in your desktop's settings instead."
        );
    }
    if info.hyprland {
        return "Add this to your Hyprland config:".into();
    }
    if is_for_typing(&binding.trigger) {
        return "This key is for typing, so your desktop may not assign it. Press KEY and choose one with Ctrl, Alt or Super, or a function key.".into();
    }
    "Your desktop has not assigned a key to this yet. Until it does, pressing the key may do nothing. Allow or choose the key in your desktop's shortcut settings.".into()
}

pub fn count_text(filter: &str, matches: usize, total: usize) -> String {
    if !filter.is_empty() {
        format!("{matches} of {total} parameters")
    } else {
        format!("{total} parameter{}", if total != 1 { "s" } else { "" })
    }
}

pub fn blink_opacity(elapsed_ms: u128) -> f32 {
    let t = (elapsed_ms % 1200) as f32;
    if t < 600.0 {
        1.0 - 0.7 * t / 600.0
    } else {
        0.3 + 0.7 * (t - 600.0) / 600.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_format_like_to_fixed() {
        assert_eq!(format_number(Some(10.0)), "10.000");
        assert_eq!(format_number(Some(0.0625)), "0.063");
        assert_eq!(format_number(Some(-0.0625)), "-0.063");
        assert_eq!(format_number(Some(1.0005)), "1.000");
        assert_eq!(format_number(Some(-0.0)), "0.000");
        assert_eq!(format_number(Some(-0.0001)), "-0.000");
        assert_eq!(format_number(None), "");
        assert_eq!(to_fixed(0.125, 2), "0.13");
    }

    #[test]
    fn volume_text_rounds_near_integers() {
        assert_eq!(volume_value_text(Some(6.0), "db"), "6 dB");
        assert_eq!(volume_value_text(Some(5.996), ""), "6");
        assert_eq!(volume_value_text(Some(-0.001), ""), "0");
        assert_eq!(volume_value_text(Some(0.5), "linear"), "0.50");
        assert_eq!(volume_value_text(Some(-12.25), "db"), "-12.25 dB");
        assert_eq!(volume_value_text(None, "db"), "");
    }

    #[test]
    fn parse_float_matches_javascript() {
        assert_eq!(parse_float("12abc"), Some(12.0));
        assert_eq!(parse_float("  3.5"), Some(3.5));
        assert_eq!(parse_float(".5"), Some(0.5));
        assert_eq!(parse_float("-.5"), Some(-0.5));
        assert_eq!(parse_float("5."), Some(5.0));
        assert_eq!(parse_float("-1e3x"), Some(-1000.0));
        assert_eq!(parse_float("2e"), Some(2.0));
        assert_eq!(parse_float("1,5"), Some(1.0));
        assert_eq!(parse_float("-Infinity"), Some(f64::NEG_INFINITY));
        assert_eq!(parse_float("abc"), None);
        assert_eq!(parse_float("."), None);
        assert_eq!(parse_float(""), None);
        assert_eq!(parse_float("-"), None);
    }

    #[test]
    fn filter_matches_name_or_symbol() {
        assert!(matches_filter("Gain", "gain_db", ""));
        assert!(matches_filter("Gain", "x", "GA"));
        assert!(matches_filter("Level", "gain_db", "db"));
        assert!(!matches_filter("Level", "out", "gain"));
    }

    #[test]
    fn balance_detection_needs_a_whole_word() {
        assert!(is_balance_name("Pan pan"));
        assert!(is_balance_name("Stereo Balance x"));
        assert!(is_balance_name("in_bal level"));
        assert!(is_balance_name("Panning "));
        assert!(!is_balance_name("Panorama pano"));
        assert!(!is_balance_name("Expand expand"));
        let p = Param {
            name: "Pan".into(),
            min: Some(-1.0),
            max: Some(1.0),
            ..Param::default()
        };
        assert!(p.bipolar());
        let q = Param {
            name: "Pan".into(),
            min: Some(0.0),
            max: Some(1.0),
            ..Param::default()
        };
        assert!(!q.bipolar());
    }

    #[test]
    fn midi_texts() {
        let m = MidiInfo::parse(r#"{"mode":"Toggle","source":{"channel":0,"cc":48,"message_type":"Cc"}}"#);
        assert_eq!(m.text, "CC 48 ch1");
        assert!(m.present);
        assert!(!m.momentary());
        assert_eq!(m.learn_mode(true), "toggle");
        assert_eq!(m.learn_mode(false), "continuous");
        let n = MidiInfo::parse(r#"{"mode":"Momentary","source":{"channel":null,"cc":3,"message_type":"Note"}}"#);
        assert_eq!(n.text, "Note 3 ch*");
        assert_eq!(n.learn_mode(true), "momentary");
        let none = MidiInfo::parse("");
        assert!(!none.present);
        assert_eq!(none.learn_mode(true), "toggle");
    }

    #[test]
    fn conflict_texts() {
        let text = conflict_text(
            r#"{"device_name":"Pad","channel":1,"cc":7,"message_type":"Cc"}"#,
            "Gain > Level",
        );
        assert_eq!(
            text,
            "CC 7 on channel 2 from \"Pad\" is already assigned to:\n\n\"Gain > Level\"\n\nReassign to the current parameter?"
        );
        assert_eq!(conflict_text("", "X"), "This control is already assigned to \"X\". Reassign?");
    }

    #[test]
    fn key_texts_and_notes() {
        let mut b = KeyBindingInfo {
            id: "fade-up".into(),
            port_index: Some(6),
            action: "up".into(),
            trigger: "LOGO+F9".into(),
            ..KeyBindingInfo::default()
        };
        assert_eq!(key_text(&b), "Super+F9 up");
        b.action = "set".into();
        b.value = Some(0.5);
        assert_eq!(key_text(&b), "Super+F9 sets 0.500");
        b.action = "hold-set".into();
        assert_eq!(key_text(&b), "Super+F9 held sets 0.500");
        b.key = "Ctrl+F9".into();
        b.action = "toggle".into();
        assert_eq!(key_text(&b), "Ctrl+F9");
        assert_eq!(key_note(&b, &KeyInfo::default()), "");
        b.key.clear();
        let mut info = KeyInfo {
            status: "unavailable: no portal".into(),
            ..KeyInfo::default()
        };
        assert_eq!(
            key_note(&b, &info),
            "This key does nothing yet: no portal. Bind it to zbctl param in your desktop's settings instead."
        );
        info.status = "starting".into();
        assert_eq!(key_note(&b, &info), "Waiting for the desktop\u{2026}");
        info.status = "active".into();
        info.hyprland = true;
        assert_eq!(key_note(&b, &info), "Add this to your Hyprland config:");
        assert_eq!(info.copy_text(&b), "bind = SUPER, F9, global, zestbay:fade-up");
    }

    #[test]
    fn a_key_the_desktop_has_not_assigned_offers_its_settings() {
        let mut info = KeyInfo::parse(
            r#"{"status":"active","hyprland":false,"canConfigure":true,"bindings":[{"id":"talk","portIndex":4,"action":"momentary","value":null,"trigger":"CTRL+F9","key":""}]}"#,
        );
        let waiting = info.bindings[0].clone();
        assert!(info.needs_desktop_key(&waiting));
        assert!(key_note(&waiting, &info).starts_with("Your desktop has not assigned a key"));
        let typed = KeyBindingInfo { trigger: "SHIFT+g".into(), ..waiting.clone() };
        assert!(key_note(&typed, &info).starts_with("This key is for typing"));
        let assigned = KeyBindingInfo { key: "Ctrl+F9".into(), ..waiting.clone() };
        assert!(!info.needs_desktop_key(&assigned));
        assert_eq!(key_note(&assigned, &info), "");
        info.can_configure = false;
        assert!(!info.needs_desktop_key(&waiting));
        info.can_configure = true;
        info.status = "starting".into();
        assert!(!info.needs_desktop_key(&waiting));
        info.status = "active".into();
        info.hyprland = true;
        assert!(!info.needs_desktop_key(&waiting));
    }

    #[test]
    fn switch_key_action_keeps_momentary() {
        let info = KeyInfo::parse(
            r#"{"status":"active","hyprland":false,"bindings":[{"id":"talk","portIndex":4,"action":"momentary","value":null,"trigger":"F9","key":"F9"}]}"#,
        );
        assert_eq!(info.switch_action(4), "momentary");
        assert_eq!(info.switch_action(6), "toggle");
        assert_eq!(KeyInfo::parse("nope"), KeyInfo::default());
    }

    #[test]
    fn volume_info_parses() {
        let v = VolumeInfo::parse(
            r#"{"tray":true,"master":false,"param":{"portIndex":3,"symbol":"gain","name":"","scale":"db","top":0.0,"defaultTop":6.0,"ceiling":0.0},"mute":"both","muteSwitch":"","switches":[{"symbol":"on","name":"Enabled"}]}"#,
        );
        assert_eq!(v.port, Some(3));
        assert_eq!(v.param_name, "gain");
        assert!(v.tray);
        assert!(v.custom_top);
        assert_eq!(v.mute_index(), 2);
        assert_eq!(v.switch_label("on"), "Enabled");
        assert_eq!(v.switch_label("x"), "x");
        assert_eq!(v.value_text(v.default_top), "6 dB");
        let empty = VolumeInfo::parse("{}");
        assert_eq!(empty, VolumeInfo::default());
    }

    #[test]
    fn count_texts() {
        assert_eq!(count_text("", 0, 1), "1 parameter");
        assert_eq!(count_text("", 0, 2), "2 parameters");
        assert_eq!(count_text("g", 1, 2), "1 of 2 parameters");
    }
}

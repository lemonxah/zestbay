use serde::{Deserialize, Serialize};

use crate::osc::slug;
use crate::plugin::ParameterValue;
use crate::shortcuts::MASTER_PREFIX;

pub const FILE: &str = "key_bindings.json";

const KEY_STEPS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeyAction {
    Momentary,
    Toggle,
    Up,
    Down,
    Set,
    HoldSet,
}

impl KeyAction {
    pub fn as_str(self) -> &'static str {
        match self {
            KeyAction::Momentary => "momentary",
            KeyAction::Toggle => "toggle",
            KeyAction::Up => "up",
            KeyAction::Down => "down",
            KeyAction::Set => "set",
            KeyAction::HoldSet => "hold-set",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [
            KeyAction::Momentary,
            KeyAction::Toggle,
            KeyAction::Up,
            KeyAction::Down,
            KeyAction::Set,
            KeyAction::HoldSet,
        ]
        .into_iter()
        .find(|a| a.as_str() == text)
    }

    pub fn is_switch(self) -> bool {
        matches!(self, KeyAction::Momentary | KeyAction::Toggle)
    }

    pub fn is_hold(self) -> bool {
        matches!(self, KeyAction::Momentary | KeyAction::HoldSet)
    }

    pub fn takes_value(self) -> bool {
        matches!(self, KeyAction::Set | KeyAction::HoldSet)
    }

    fn suffix(self) -> &'static str {
        match self {
            KeyAction::Momentary | KeyAction::Toggle => "",
            KeyAction::Up => " up",
            KeyAction::Down => " down",
            KeyAction::Set => " set to",
            KeyAction::HoldSet => " while held, set to",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steps {
    pub count: u32,
    pub logarithmic: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyBinding {
    pub id: String,
    pub stable_id: String,
    pub port_index: usize,
    #[serde(default)]
    pub symbol: String,
    pub action: KeyAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f32>,
    #[serde(default)]
    pub trigger: String,
    #[serde(default)]
    pub label: String,
}

impl KeyBinding {
    pub fn targets(&self, p: &ParameterValue) -> bool {
        if self.symbol.is_empty() || p.symbol.is_empty() {
            self.port_index == p.port_index
        } else {
            self.symbol == p.symbol
        }
    }

    pub fn find_param<'a>(&self, params: &'a [ParameterValue]) -> Option<&'a ParameterValue> {
        params.iter().find(|p| self.targets(p))
    }

    pub fn pressed(&self, p: &ParameterValue, steps: Steps) -> f32 {
        match self.action {
            KeyAction::Momentary => p.max,
            KeyAction::Toggle if p.value > (p.min + p.max) / 2.0 => p.min,
            KeyAction::Toggle => p.max,
            KeyAction::Up => step(p, steps, 1.0),
            KeyAction::Down => step(p, steps, -1.0),
            KeyAction::Set | KeyAction::HoldSet => {
                self.value.unwrap_or(p.value).max(p.min).min(p.max)
            }
        }
    }

    pub fn at_rest(&self, p: &ParameterValue) -> Option<f32> {
        (self.action == KeyAction::Momentary).then_some(p.min)
    }

    pub fn description(&self) -> String {
        match self.value {
            Some(v) => format!("{}{} {}", self.label, self.action.suffix(), v),
            None => format!("{}{}", self.label, self.action.suffix()),
        }
    }
}

pub fn is_for_typing(trigger: &str) -> bool {
    let mut held: Vec<&str> = trigger.split('+').collect();
    let key = held.pop().unwrap_or_default();
    let is_held = held.iter().any(|m| matches!(*m, "CTRL" | "ALT" | "LOGO"));
    let is_function = key
        .strip_prefix('F')
        .and_then(|number| number.parse::<u8>().ok())
        .is_some_and(|number| (1..=35).contains(&number));
    let is_lone = matches!(key, "" | "Pause" | "Scroll_Lock" | "Print") || key.starts_with("XF86");
    !is_held && !is_function && !is_lone
}

fn step(p: &ParameterValue, steps: Steps, direction: f32) -> f32 {
    let range = p.max - p.min;
    if range.is_nan() || range <= 0.0 {
        return p.value;
    }
    let share = direction / KEY_STEPS as f32;
    if steps.count > 0 {
        let unit = range / steps.count as f32;
        let units = (steps.count / KEY_STEPS).max(1) as f32;
        let at = ((p.value - p.min) / unit).round() + direction * units;
        return (p.min + at * unit).max(p.min).min(p.max);
    }
    if steps.logarithmic && p.min > 0.0 {
        let t = (p.value.max(p.min) / p.min).ln() / (p.max / p.min).ln() + share;
        return p.min * (p.max / p.min).powf(t.clamp(0.0, 1.0));
    }
    (p.value + share * range).max(p.min).min(p.max)
}

pub struct NewBinding<'a> {
    pub stable_id: &'a str,
    pub plugin: &'a str,
    pub param: &'a ParameterValue,
    pub action: KeyAction,
    pub trigger: &'a str,
}

pub fn bind(list: &mut Vec<KeyBinding>, new: NewBinding) {
    let value = new.action.takes_value().then_some(new.param.value);
    let label = format!("{}: {}", new.plugin, new.param.name);
    let same = list.iter().position(|b| {
        b.stable_id == new.stable_id
            && (b.action == new.action || b.action.is_switch() && new.action.is_switch())
            && b.targets(new.param)
            && (b.action != KeyAction::Set || b.value == value)
    });
    if let Some(at) = same {
        if list[at].trigger != new.trigger {
            list[at].id = free_id(list, new.plugin, &new.param.name, new.action);
        }
        let binding = &mut list[at];
        binding.action = new.action;
        binding.trigger = new.trigger.to_string();
        binding.value = value;
        binding.label = label;
        return;
    }
    let id = free_id(list, new.plugin, &new.param.name, new.action);
    list.push(KeyBinding {
        id,
        stable_id: new.stable_id.to_string(),
        port_index: new.param.port_index,
        symbol: new.param.symbol.clone(),
        action: new.action,
        value,
        trigger: new.trigger.to_string(),
        label,
    });
}

fn free_id(list: &[KeyBinding], plugin: &str, param: &str, action: KeyAction) -> String {
    let part = |text: &str, fallback: &str| match slug(text).replace('_', "-") {
        s if s.is_empty() => fallback.to_string(),
        s => s,
    };
    let base = format!(
        "{}-{}{}",
        part(plugin, "plugin"),
        part(param, "parameter"),
        match action.is_switch() {
            true => String::new(),
            false => format!("-{}", action.as_str()),
        }
    );
    let base = match base.starts_with(MASTER_PREFIX) {
        true => format!("plugin-{base}"),
        false => base,
    };
    let taken = |id: &str| list.iter().any(|b| b.id == id);
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(value: f32, min: f32, max: f32, is_toggle: bool) -> ParameterValue {
        ParameterValue {
            port_index: 4,
            symbol: "talk".into(),
            name: "Talk".into(),
            value,
            min,
            max,
            default: min,
            is_toggle,
        }
    }

    fn bound(action: KeyAction, value: f32) -> KeyBinding {
        let mut list = Vec::new();
        add(&mut list, "sid", &param(value, 0.0, 1.0, false), action, "F9");
        list.remove(0)
    }

    fn add(list: &mut Vec<KeyBinding>, sid: &str, p: &ParameterValue, action: KeyAction, trigger: &str) {
        bind(list, NewBinding { stable_id: sid, plugin: "Push to Talk", param: p, action, trigger });
    }

    #[test]
    fn a_momentary_switch_is_on_while_held_and_rests_off() {
        let p = param(0.0, 0.0, 1.0, true);
        let held = bound(KeyAction::Momentary, 0.0);
        assert_eq!(held.pressed(&p, Steps::default()), 1.0);
        assert_eq!(held.at_rest(&p), Some(0.0));
        assert_eq!(bound(KeyAction::Toggle, 0.0).at_rest(&p), None);
        assert_eq!(bound(KeyAction::HoldSet, 0.3).at_rest(&p), None);
    }

    #[test]
    fn keys_for_typing_need_ctrl_alt_or_super() {
        for trigger in ["g", "SHIFT+g", "SHIFT+1", "space", "KP_5", "SHIFT+Tab", "Return"] {
            assert!(is_for_typing(trigger), "{trigger}");
        }
        for trigger in [
            "CTRL+g",
            "ALT+SHIFT+g",
            "SHIFT+LOGO+g",
            "F9",
            "SHIFT+F13",
            "Pause",
            "Print",
            "XF86AudioPlay",
            "",
        ] {
            assert!(!is_for_typing(trigger), "{trigger}");
        }
    }

    #[test]
    fn toggling_flips_the_current_value() {
        let t = bound(KeyAction::Toggle, 0.0);
        assert_eq!(t.pressed(&param(0.0, 0.0, 1.0, true), Steps::default()), 1.0);
        assert_eq!(t.pressed(&param(1.0, 0.0, 1.0, true), Steps::default()), 0.0);
    }

    #[test]
    fn steps_follow_the_kind_of_parameter() {
        let up = bound(KeyAction::Up, 0.0);
        let down = bound(KeyAction::Down, 0.0);
        let linear = param(0.0, -60.0, 40.0, false);
        assert_eq!(up.pressed(&linear, Steps::default()), 5.0);
        assert_eq!(down.pressed(&linear, Steps::default()), -5.0);
        assert_eq!(up.pressed(&param(39.0, -60.0, 40.0, false), Steps::default()), 40.0);

        let whole = Steps { count: 4, logarithmic: false };
        assert_eq!(up.pressed(&param(1.0, 1.0, 5.0, false), whole), 2.0);
        assert_eq!(down.pressed(&param(1.0, 1.0, 5.0, false), whole), 1.0);

        let log = Steps { count: 0, logarithmic: true };
        let next = up.pressed(&param(20.0, 20.0, 20000.0, false), log);
        assert!((next - 28.25).abs() < 0.1, "{next}");
        assert!((up.pressed(&param(20000.0, 20.0, 20000.0, false), log) - 20000.0).abs() < 0.1);
        assert_eq!(up.pressed(&param(3.0, 3.0, 3.0, false), Steps::default()), 3.0);
    }

    #[test]
    fn set_uses_the_value_it_was_bound_at() {
        let set = bound(KeyAction::Set, 0.25);
        assert_eq!(set.pressed(&param(0.9, 0.0, 1.0, false), Steps::default()), 0.25);
    }

    #[test]
    fn actions_are_for_switches_or_sliders() {
        assert!([KeyAction::Momentary, KeyAction::Toggle].iter().all(|a| a.is_switch()));
        assert!([KeyAction::Up, KeyAction::Down, KeyAction::Set, KeyAction::HoldSet].iter().all(|a| !a.is_switch()));
        assert_eq!(KeyAction::parse("hold-set"), Some(KeyAction::HoldSet));
        assert_eq!(KeyAction::parse("nope"), None);
    }

    #[test]
    fn a_switch_has_one_key_whose_mode_can_change() {
        let mut list = Vec::new();
        let p = param(0.0, 0.0, 1.0, true);
        add(&mut list, "a", &p, KeyAction::Momentary, "F9");
        let before = list[0].description();
        assert_eq!(list[0].id, "push-to-talk-talk");
        add(&mut list, "a", &p, KeyAction::Toggle, "F9");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "push-to-talk-talk");
        assert_eq!((list[0].action, list[0].trigger.as_str()), (KeyAction::Toggle, "F9"));
        assert_eq!(list[0].description(), before);
        add(&mut list, "b", &p, KeyAction::Momentary, "F11");
        assert_eq!(list[1].id, "push-to-talk-talk-2");
    }

    #[test]
    fn a_new_key_gets_a_new_shortcut_id() {
        let mut list = Vec::new();
        let p = param(0.0, 0.0, 1.0, true);
        add(&mut list, "a", &p, KeyAction::Momentary, "F9");
        add(&mut list, "a", &p, KeyAction::Momentary, "F10");
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].id.as_str(), list[0].trigger.as_str()), ("push-to-talk-talk-2", "F10"));
        add(&mut list, "a", &p, KeyAction::Momentary, "F11");
        assert_eq!((list[0].id.as_str(), list[0].trigger.as_str()), ("push-to-talk-talk", "F11"));
    }

    #[test]
    fn a_slider_can_have_several_keys() {
        let mut list = Vec::new();
        let p = param(0.0, 0.0, 1.0, false);
        add(&mut list, "a", &p, KeyAction::Up, "F9");
        add(&mut list, "a", &p, KeyAction::Down, "F10");
        add(&mut list, "a", &p, KeyAction::Set, "F11");
        add(&mut list, "a", &param(0.5, 0.0, 1.0, false), KeyAction::Set, "F12");
        assert_eq!(list.len(), 4);
    }

    #[test]
    fn ids_never_clash_with_the_master_volume() {
        let mut p = param(0.0, 0.0, 1.0, false);
        p.name = "Volume".into();
        let mut list = Vec::new();
        bind(&mut list, NewBinding { stable_id: "a", plugin: "Master", param: &p, action: KeyAction::Up, trigger: "" });
        assert_eq!(list[0].id, "plugin-master-volume-up");
    }

    #[test]
    fn saved_bindings_load_again() {
        let binding = bound(KeyAction::HoldSet, 0.0);
        let text = serde_json::to_string(&binding).unwrap();
        assert!(text.contains("\"hold-set\""));
        assert_eq!(serde_json::from_str::<KeyBinding>(&text).unwrap(), binding);
    }
}

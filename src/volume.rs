use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

use crate::plugin::ParameterValue;
use crate::tray_icon::{IconStyle, Look};

pub const FILE: &str = "volume.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scale {
    #[default]
    Db,
    Gain,
    Range,
}

impl Scale {
    pub fn as_str(self) -> &'static str {
        match self {
            Scale::Db => "db",
            Scale::Gain => "gain",
            Scale::Range => "range",
        }
    }

    pub fn parse(text: &str) -> Option<Scale> {
        match text.trim().to_ascii_lowercase().as_str() {
            "db" | "decibel" | "decibels" => Some(Scale::Db),
            "gain" | "linear" => Some(Scale::Gain),
            "range" => Some(Scale::Range),
            _ => None,
        }
    }

    pub fn fit(self, p: &ParameterValue) -> Scale {
        match self {
            Scale::Db if p.min >= 0.0 && p.max <= 16.0 => Scale::Gain,
            Scale::Db if p.min >= 0.0 => Scale::Range,
            other => other,
        }
    }

    pub fn guess(p: &ParameterValue) -> Scale {
        Self::guess_unit(p).fit(p)
    }

    fn guess_unit(p: &ParameterValue) -> Scale {
        let text = format!("{} {}", p.name, p.symbol).to_ascii_lowercase();
        let has_db = text
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| w == "db" || w.ends_with("db"));
        if has_db || p.min < 0.0 {
            Scale::Db
        } else if p.max <= 16.0 && ["gain", "level", "volume", "vol", "amp"].iter().any(|w| text.contains(w)) {
            Scale::Gain
        } else {
            Scale::Range
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MuteMode {
    #[default]
    Lower,
    Off,
    Both,
}

impl MuteMode {
    pub fn as_str(self) -> &'static str {
        match self {
            MuteMode::Lower => "lower",
            MuteMode::Off => "off",
            MuteMode::Both => "both",
        }
    }

    pub fn parse(text: &str) -> Option<MuteMode> {
        match text.trim().to_ascii_lowercase().as_str() {
            "lower" | "level" | "volume" => Some(MuteMode::Lower),
            "off" => Some(MuteMode::Off),
            "both" => Some(MuteMode::Both),
            _ => None,
        }
    }

    pub fn lowers(self) -> bool {
        matches!(self, MuteMode::Lower | MuteMode::Both)
    }

    pub fn turns_off(self) -> bool {
        matches!(self, MuteMode::Off | MuteMode::Both)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginVolume {
    pub stable_id: String,
    pub port_index: usize,
    #[serde(default)]
    pub symbol: String,
    #[serde(default)]
    pub scale: Scale,
    #[serde(default)]
    pub muted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceiling: Option<f32>,
    #[serde(default)]
    pub mute: MuteMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mute_switch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch_restore: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled_restore: Option<bool>,
}

impl PluginVolume {
    pub fn level(&self, p: &ParameterValue) -> f64 {
        level_of(p, self.scale, self.ceiling)
    }

    pub fn value(&self, p: &ParameterValue, level: f64) -> f32 {
        value_for(p, self.scale, self.ceiling, level)
    }

    pub fn db_offset(&self, p: &ParameterValue) -> Option<f64> {
        db_offset(p, self.scale, self.ceiling)
    }

    pub fn silent(&self, p: &ParameterValue) -> f32 {
        value_for(p, self.scale, self.ceiling, 0.0)
    }

    pub fn find_switch<'a>(&self, params: &'a [ParameterValue]) -> Option<&'a ParameterValue> {
        let symbol = self.mute_switch.as_deref()?;
        params.iter().find(|p| p.symbol == symbol)
    }

    pub fn find_param<'a>(&self, params: &'a [ParameterValue]) -> Option<&'a ParameterValue> {
        params
            .iter()
            .find(|p| !self.symbol.is_empty() && p.symbol == self.symbol)
            .or_else(|| params.iter().find(|p| p.port_index == self.port_index))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeConfig {
    #[serde(default)]
    pub plugins: Vec<PluginVolume>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master: Option<String>,
    #[serde(default)]
    pub tray: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub icons: BTreeMap<String, TrayIcon>,
}

pub const AUTO_LETTER: &str = "auto";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayIcon {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<IconStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter: Option<String>,
}

impl TrayIcon {
    pub fn is_default(&self) -> bool {
        self.style.is_none() && self.color.is_none() && self.letter.is_none()
    }

    pub fn look(&self, name: &str, capture: bool) -> Look {
        let fallback = if capture { IconStyle::Microphone } else { IconStyle::Speaker };
        let letter = match self.letter.as_deref() {
            None => None,
            Some(AUTO_LETTER) => crate::tray_icon::first_letter(name),
            Some(text) => crate::tray_icon::parse_letter(text),
        };
        Look {
            style: self.style.unwrap_or(fallback),
            color: self.color.clone().unwrap_or_else(|| crate::tray_icon::ZEST.to_string()),
            letter,
        }
    }
}

impl VolumeConfig {
    pub fn plugin(&self, stable_id: &str) -> Option<&PluginVolume> {
        self.plugins.iter().find(|p| p.stable_id == stable_id)
    }

    pub fn plugin_mut(&mut self, stable_id: &str) -> Option<&mut PluginVolume> {
        self.plugins.iter_mut().find(|p| p.stable_id == stable_id)
    }

    pub fn in_tray(&self, key: &str) -> bool {
        self.tray.iter().any(|k| k == key)
    }

    pub fn is_master(&self, key: &str) -> bool {
        self.master.as_deref() == Some(key)
    }

    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty() && self.master.is_none() && self.tray.is_empty() && self.icons.is_empty()
    }

    pub fn icon(&self, key: &str) -> TrayIcon {
        self.icons.get(key).cloned().unwrap_or_default()
    }

    pub fn set_icon(&mut self, key: &str, icon: TrayIcon) {
        if icon.is_default() {
            self.icons.remove(key);
        } else {
            self.icons.insert(key.to_string(), icon);
        }
    }
}

pub fn level_to_db(level: f64) -> f64 {
    if level <= 0.0 {
        f64::NEG_INFINITY
    } else {
        60.0 * level.log10()
    }
}

pub fn db_text(level: f64, offset: f64) -> String {
    if level <= 0.0 {
        "-\u{221e} dB".to_string()
    } else {
        format!("{:.1} dB", level_to_db(level) + offset)
    }
}

pub fn db_offset(p: &ParameterValue, scale: Scale, ceiling: Option<f32>) -> Option<f64> {
    let top = top_value(p, scale, ceiling);
    match scale {
        Scale::Db => Some(top),
        Scale::Gain if top > 0.0 => Some(20.0 * top.log10()),
        _ => None,
    }
}

pub fn db_to_level(db: f64) -> f64 {
    if db == f64::NEG_INFINITY {
        0.0
    } else {
        10f64.powf(db / 60.0)
    }
}

pub fn top_value(p: &ParameterValue, scale: Scale, ceiling: Option<f32>) -> f64 {
    let (lo, hi) = (p.min.min(p.max) as f64, p.min.max(p.max) as f64);
    let top = match (ceiling, scale) {
        (Some(c), _) => c as f64,
        (None, Scale::Db) => 0.0,
        (None, Scale::Gain) => 1.0,
        (None, Scale::Range) => p.max as f64,
    };
    top.clamp(lo, hi)
}

pub fn level_of(p: &ParameterValue, scale: Scale, ceiling: Option<f32>) -> f64 {
    let (min, value) = (p.min as f64, p.value as f64);
    let top = top_value(p, scale, ceiling);
    let level = match scale {
        Scale::Db => {
            if value <= min {
                0.0
            } else {
                db_to_level(value - top)
            }
        }
        Scale::Gain => {
            if top > 0.0 {
                (value / top).max(0.0).cbrt()
            } else {
                0.0
            }
        }
        Scale::Range => {
            if top > min {
                (value - min) / (top - min)
            } else {
                0.0
            }
        }
    };
    if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 }
}

pub fn value_for(p: &ParameterValue, scale: Scale, ceiling: Option<f32>, level: f64) -> f32 {
    let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
    let (min, max) = (p.min as f64, p.max as f64);
    let top = top_value(p, scale, ceiling);
    let value = match scale {
        Scale::Db => {
            if level <= 0.0 {
                min
            } else {
                top + level_to_db(level)
            }
        }
        Scale::Gain => top * level.powi(3),
        Scale::Range => min + level * (top - min),
    };
    value.clamp(min.min(max), max.max(min)) as f32
}

pub fn check_ceiling(p: &ParameterValue, scale: Scale, ceiling: f32) -> Result<(), String> {
    let (lo, hi) = (p.min.min(p.max), p.min.max(p.max));
    if !ceiling.is_finite() || ceiling < lo || ceiling > hi {
        return Err(format!("100% has to be between {lo} and {hi}"));
    }
    let floor_ok = match scale {
        Scale::Db | Scale::Range => ceiling > p.min,
        Scale::Gain => ceiling > 0.0,
    };
    if !floor_ok {
        return Err(format!("100% can't be {ceiling}: the volume would have no range left"));
    }
    Ok(())
}

pub fn flipped(p: &ParameterValue) -> f32 {
    if p.value >= (p.min + p.max) / 2.0 { p.min } else { p.max }
}

pub fn parse_level(text: &str, current: f64, offset: f64) -> Result<f64, String> {
    let bad = || format!("\"{text}\" is not a volume: use 50%, 0.5, +5%, -5%, +2dB, -2dB or =-6dB");
    let t = text.trim();
    let (relative, sign, body) = match t.as_bytes().first() {
        Some(b'+') => (true, 1.0, &t[1..]),
        Some(b'-') => (true, -1.0, &t[1..]),
        Some(b'=') => (false, 1.0, &t[1..]),
        _ => (false, 1.0, t),
    };
    let body = body.trim();
    let lower = body.to_ascii_lowercase();
    if let Some(db_text) = lower.strip_suffix("db") {
        let n: f64 = db_text.trim().parse().map_err(|_| bad())?;
        if !n.is_finite() {
            return Err(bad());
        }
        let db = if relative {
            let now = level_to_db(current.clamp(0.0, 1.0));
            if now == f64::NEG_INFINITY {
                if sign < 0.0 {
                    return Ok(0.0);
                }
                -60.0 + n
            } else {
                now + sign * n
            }
        } else {
            n - offset
        };
        return Ok(db_to_level(db).clamp(0.0, 1.0));
    }
    let (body, percent) = match body.strip_suffix('%') {
        Some(b) => (b, true),
        None => (body, false),
    };
    let mut n: f64 = body.trim().parse().map_err(|_| bad())?;
    if !n.is_finite() {
        return Err(bad());
    }
    if percent {
        n /= 100.0;
    }
    let value = if relative { current + sign * n } else { n };
    Ok(value.clamp(0.0, 1.0))
}

pub fn step(current: f64, steps: i32, step_percent: u32) -> f64 {
    (current + steps as f64 * step_percent as f64 / 100.0).clamp(0.0, 1.0)
}

pub const STEP_FLOOR_DB: f64 = -60.0;

pub fn step_db(current: f64, steps: i32, step_db: u32, offset: f64) -> f64 {
    let step = step_db.max(1) as f64;
    if steps == 0 {
        return current.clamp(0.0, 1.0);
    }
    if current <= 0.0 {
        if steps < 0 {
            return 0.0;
        }
        let first = ((STEP_FLOOR_DB + offset) / step).ceil() * step;
        return db_to_level((first + (steps - 1) as f64 * step - offset).min(0.0));
    }
    let db = level_to_db(current.min(1.0)) + offset;
    let grid = if steps > 0 { (db / step + 1e-9).floor() } else { (db / step - 1e-9).ceil() };
    let target = (grid + steps as f64) * step - offset;
    if target < STEP_FLOOR_DB {
        0.0
    } else {
        db_to_level(target.min(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(name: &str, value: f32, min: f32, max: f32) -> ParameterValue {
        ParameterValue {
            port_index: 3,
            symbol: name.to_ascii_lowercase(),
            name: name.into(),
            value,
            min,
            max,
            default: 0.0,
            is_toggle: false,
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn guesses_scales() {
        assert_eq!(Scale::guess(&param("Volume", 0.0, -83.0, 12.0)), Scale::Db);
        assert_eq!(Scale::guess(&param("Output dB", 0.0, -60.0, 10.0)), Scale::Db);
        assert_eq!(Scale::guess(&param("Output gain", 1.0, 0.0, 3.981)), Scale::Gain);
    }

    #[test]
    fn db_needs_a_range_below_zero() {
        let gain = param("Output gain", 1.0, 0.0, 3.981);
        assert_eq!(Scale::Db.fit(&gain), Scale::Gain);
        assert_eq!(Scale::Db.fit(&param("Mix", 50.0, 0.0, 100.0)), Scale::Range);
        assert_eq!(Scale::Db.fit(&param("Volume", 0.0, -60.0, 12.0)), Scale::Db);
        assert_eq!(Scale::Range.fit(&gain), Scale::Range);
        let s = Scale::Db.fit(&gain);
        assert!(close(level_of(&gain, s, None), 1.0));
        let down = value_for(&gain, s, None, step(level_of(&gain, s, None), -1, 5));
        assert!(down > 0.8 && down < 1.0);
        assert_eq!(Scale::guess(&param("Gain", 1.0, 0.0, 4.0)), Scale::Gain);
        assert_eq!(Scale::guess(&param("Mix", 0.5, 0.0, 100.0)), Scale::Range);
    }

    #[test]
    fn db_round_trip() {
        let mut p = param("Volume", 0.0, -60.0, 12.0);
        assert!(close(level_of(&p, Scale::Db, None), 1.0));
        let v = value_for(&p, Scale::Db, None, 0.5);
        assert!(close(v as f64, 60.0 * 0.5f64.log10()));
        p.value = v;
        assert!(close(level_of(&p, Scale::Db, None), 0.5));
        assert_eq!(value_for(&p, Scale::Db, None, 0.0), -60.0);
        p.value = -60.0;
        assert_eq!(level_of(&p, Scale::Db, None), 0.0);
        assert_eq!(value_for(&p, Scale::Db, None, 1.0), 0.0);
    }

    #[test]
    fn db_range_below_zero_caps_at_max() {
        let p = param("Volume", -10.0, -40.0, -6.0);
        assert_eq!(value_for(&p, Scale::Db, None, 1.0), -6.0);
        assert_eq!(value_for(&p, Scale::Db, None, 0.01), -40.0);
    }

    #[test]
    fn gain_and_range() {
        let mut p = param("Gain", 0.125, 0.0, 2.0);
        assert!(close(level_of(&p, Scale::Gain, None), 0.5));
        assert!(close(value_for(&p, Scale::Gain, None, 0.5) as f64, 0.125));
        p.value = 2.0;
        assert_eq!(level_of(&p, Scale::Gain, None), 1.0);
        let r = param("Level", 25.0, 0.0, 100.0);
        assert!(close(level_of(&r, Scale::Range, None), 0.25));
        assert!(close(value_for(&r, Scale::Range, None, 0.75) as f64, 75.0));
    }

    #[test]
    fn parses_levels() {
        assert_eq!(parse_level("50%", 0.2, 0.0).unwrap(), 0.5);
        assert_eq!(parse_level("0.25", 0.2, 0.0).unwrap(), 0.25);
        assert!(close(parse_level("+5%", 0.5, 0.0).unwrap(), 0.55));
        assert!(close(parse_level("-10%", 0.5, 0.0).unwrap(), 0.4));
        assert_eq!(parse_level("150%", 0.0, 0.0).unwrap(), 1.0);
        assert_eq!(parse_level("-50%", 0.2, 0.0).unwrap(), 0.0);
        assert!(close(parse_level("=-6dB", 1.0, 0.0).unwrap(), db_to_level(-6.0)));
        assert!(close(parse_level("0dB", 0.3, 0.0).unwrap(), 1.0));
        assert!(close(parse_level("-6dB", 1.0, 0.0).unwrap(), db_to_level(-6.0)));
        assert!(close(parse_level("+3 dB", db_to_level(-9.0), 0.0).unwrap(), db_to_level(-6.0)));
        assert_eq!(parse_level("-3dB", 0.0, 0.0).unwrap(), 0.0);
        assert!(close(parse_level("+3dB", 0.0, 0.0).unwrap(), db_to_level(-57.0)));
        assert!(parse_level("loud", 0.5, 0.0).is_err());
        assert!(parse_level("nan", 0.5, 0.0).is_err());
        assert!(parse_level("xdB", 0.5, 0.0).is_err());
    }

    #[test]
    fn steps_clamp() {
        assert!(close(step(0.5, 1, 5), 0.55));
        assert!(close(step(0.5, -2, 5), 0.4));
        assert_eq!(step(0.98, 1, 5), 1.0);
        assert_eq!(step(0.02, -1, 5), 0.0);
    }

    #[test]
    fn ceiling_moves_the_top_of_the_volume() {
        let mut p = param("Volume", -12.0, -83.0, 7.0);
        assert!(close(level_of(&p, Scale::Db, Some(-12.0)), 1.0));
        assert_eq!(value_for(&p, Scale::Db, Some(-12.0), 1.0), -12.0);
        let half = value_for(&p, Scale::Db, Some(-12.0), 0.5) as f64;
        assert!(close(half, -12.0 + 60.0 * 0.5f64.log10()));
        p.value = half as f32;
        assert!(close(level_of(&p, Scale::Db, Some(-12.0)), 0.5));
        p.value = 0.0;
        assert_eq!(level_of(&p, Scale::Db, Some(-12.0)), 1.0);
        let g = param("Output gain", 0.5, 0.0, 3.981);
        assert!(close(level_of(&g, Scale::Gain, Some(0.5)), 1.0));
        assert!(close(value_for(&g, Scale::Gain, Some(0.5), 0.5) as f64, 0.0625));
        let r = param("Mix", 25.0, 0.0, 100.0);
        assert!(close(level_of(&r, Scale::Range, Some(50.0)), 0.5));
        assert_eq!(value_for(&r, Scale::Range, Some(50.0), 1.0), 50.0);
    }

    #[test]
    fn ceilings_are_checked() {
        let p = param("Volume", 0.0, -83.0, 7.0);
        assert!(check_ceiling(&p, Scale::Db, -12.0).is_ok());
        assert!(check_ceiling(&p, Scale::Db, 9.0).is_err());
        assert!(check_ceiling(&p, Scale::Db, -83.0).is_err());
        let g = param("Gain", 1.0, 0.0, 4.0);
        assert!(check_ceiling(&g, Scale::Gain, 0.0).is_err());
        assert!(check_ceiling(&g, Scale::Gain, 2.0).is_ok());
    }

    #[test]
    fn mute_modes_and_switches() {
        assert_eq!(MuteMode::parse("Both"), Some(MuteMode::Both));
        assert!(MuteMode::Both.lowers() && MuteMode::Both.turns_off());
        assert!(!MuteMode::Off.lowers());
        assert!(!MuteMode::Lower.turns_off());
        assert_eq!(flipped(&param("Enabled", 1.0, 0.0, 1.0)), 0.0);
        assert_eq!(flipped(&param("Mute", 0.0, 0.0, 1.0)), 1.0);
        let old: PluginVolume =
            serde_json::from_str(r#"{"stableId":"a","portIndex":9,"symbol":"g","scale":"gain","muted":false}"#).unwrap();
        assert_eq!(old.mute, MuteMode::Lower);
        assert_eq!(old.ceiling, None);
    }

    #[test]
    fn db_steps_snap_to_the_grid() {
        let db = |l: f64| level_to_db(l);
        assert!(close(db(step_db(db_to_level(-6.7), 1, 2, 0.0)), -6.0));
        assert!(close(db(step_db(db_to_level(-6.7), -1, 2, 0.0)), -8.0));
        assert!(close(db(step_db(db_to_level(-6.0), 1, 2, 0.0)), -4.0));
        assert!(close(db(step_db(db_to_level(-6.0), -2, 3, 0.0)), -12.0));
        assert_eq!(step_db(1.0, 1, 2, 0.0), 1.0);
        assert!(close(db(step_db(1.0, -1, 2, 0.0)), -2.0));
    }

    #[test]
    fn db_steps_and_text_follow_the_ceiling() {
        let db = |l: f64| level_to_db(l);
        assert!(close(db(step_db(1.0, -1, 2, -11.0)), -1.0));
        assert!(close(db(step_db(db_to_level(-1.0), -1, 2, -11.0)), -3.0));
        assert_eq!(db_text(1.0, -12.0), "-12.0 dB");
        assert!(close(parse_level("=-18dB", 1.0, -12.0).unwrap(), db_to_level(-6.0)));
        assert!(close(parse_level("-2dB", 1.0, -12.0).unwrap(), db_to_level(-2.0)));
        let p = ParameterValue { port_index: 1, symbol: "g".into(), name: "Gain".into(), value: 0.5, min: 0.0, max: 4.0, default: 1.0, is_toggle: false };
        assert!(close(db_offset(&p, Scale::Gain, Some(0.5)).unwrap(), 20.0 * 0.5f64.log10()));
        assert_eq!(db_offset(&p, Scale::Range, None), None);
    }

    #[test]
    fn db_steps_reach_and_leave_silence() {
        let db = |l: f64| level_to_db(l);
        assert_eq!(step_db(db_to_level(-60.0), -1, 2, 0.0), 0.0);
        assert!(close(db(step_db(0.0, 1, 2, 0.0)), -60.0));
        assert!(close(db(step_db(0.0, 1, 7, 0.0)), -56.0));
        assert!(close(db(step_db(0.0, 3, 2, 0.0)), -56.0));
        assert_eq!(step_db(0.0, -1, 2, 0.0), 0.0);
    }

    #[test]
    fn config_keys() {
        let c = VolumeConfig {
            master: Some("Sink:A".into()),
            tray: vec!["Sink:A".into(), "LV2:B".into()],
            ..Default::default()
        };
        assert!(c.is_master("Sink:A"));
        assert!(c.in_tray("LV2:B"));
        assert!(!c.in_tray("Sink:C"));
        let json = serde_json::to_string(&c).unwrap();
        let back: VolumeConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);
        let empty: VolumeConfig = serde_json::from_str("{}").unwrap();
        assert!(empty.is_empty());
    }

    #[test]
    fn tray_icon_looks() {
        let mut c = VolumeConfig::default();
        assert_eq!(c.icon("Sink:A").look("Speakers", false).style, IconStyle::Speaker);
        assert_eq!(c.icon("Source:B").look("Mic", true).style, IconStyle::Microphone);
        c.set_icon(
            "Sink:A",
            TrayIcon { style: Some(IconStyle::Headphones), color: Some("blue".into()), letter: Some(AUTO_LETTER.into()) },
        );
        let look = c.icon("Sink:A").look("speakers", false);
        assert_eq!(look.style, IconStyle::Headphones);
        assert_eq!(look.color, "blue");
        assert_eq!(look.letter, Some('S'));
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains("\"style\":\"headphones\""));
        assert_eq!(serde_json::from_str::<VolumeConfig>(&json).unwrap(), c);
        c.set_icon("Sink:A", TrayIcon { letter: Some("k".into()), ..TrayIcon::default() });
        assert_eq!(c.icon("Sink:A").look("x", false).letter, Some('K'));
        c.set_icon("Sink:A", TrayIcon::default());
        assert!(c.is_empty());
    }
}

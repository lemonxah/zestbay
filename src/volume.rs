use serde::{Deserialize, Serialize};

use crate::plugin::ParameterValue;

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

    pub fn guess(p: &ParameterValue) -> Scale {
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
}

impl PluginVolume {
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
        self.plugins.is_empty() && self.master.is_none() && self.tray.is_empty()
    }
}

pub fn level_to_db(level: f64) -> f64 {
    if level <= 0.0 {
        f64::NEG_INFINITY
    } else {
        60.0 * level.log10()
    }
}

pub fn db_to_level(db: f64) -> f64 {
    if db == f64::NEG_INFINITY {
        0.0
    } else {
        10f64.powf(db / 60.0)
    }
}

pub fn level_of(p: &ParameterValue, scale: Scale) -> f64 {
    let (min, max, value) = (p.min as f64, p.max as f64, p.value as f64);
    let level = match scale {
        Scale::Db => {
            if value <= min {
                0.0
            } else {
                db_to_level(value)
            }
        }
        Scale::Gain => value.max(0.0).cbrt(),
        Scale::Range => {
            if max > min {
                (value - min) / (max - min)
            } else {
                0.0
            }
        }
    };
    if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 }
}

pub fn value_for(p: &ParameterValue, scale: Scale, level: f64) -> f32 {
    let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
    let (min, max) = (p.min as f64, p.max as f64);
    let value = match scale {
        Scale::Db => {
            if level <= 0.0 {
                min
            } else {
                level_to_db(level)
            }
        }
        Scale::Gain => level.powi(3),
        Scale::Range => min + level * (max - min),
    };
    value.clamp(min.min(max), max.max(min)) as f32
}

pub fn silent_value(p: &ParameterValue, scale: Scale) -> f32 {
    value_for(p, scale, 0.0)
}

pub fn parse_level(text: &str, current: f64) -> Result<f64, String> {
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
            let now = level_to_db(current.max(0.0));
            if now == f64::NEG_INFINITY {
                if sign < 0.0 {
                    return Ok(0.0);
                }
                -60.0 + n
            } else {
                now + sign * n
            }
        } else {
            n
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
        assert_eq!(Scale::guess(&param("Output dB", 0.0, 0.0, 10.0)), Scale::Db);
        assert_eq!(Scale::guess(&param("Gain", 1.0, 0.0, 4.0)), Scale::Gain);
        assert_eq!(Scale::guess(&param("Mix", 0.5, 0.0, 100.0)), Scale::Range);
    }

    #[test]
    fn db_round_trip() {
        let mut p = param("Volume", 0.0, -60.0, 12.0);
        assert!(close(level_of(&p, Scale::Db), 1.0));
        let v = value_for(&p, Scale::Db, 0.5);
        assert!(close(v as f64, 60.0 * 0.5f64.log10()));
        p.value = v;
        assert!(close(level_of(&p, Scale::Db), 0.5));
        assert_eq!(value_for(&p, Scale::Db, 0.0), -60.0);
        p.value = -60.0;
        assert_eq!(level_of(&p, Scale::Db), 0.0);
        assert_eq!(value_for(&p, Scale::Db, 1.0), 0.0);
    }

    #[test]
    fn db_range_below_zero_caps_at_max() {
        let p = param("Volume", -10.0, -40.0, -6.0);
        assert_eq!(value_for(&p, Scale::Db, 1.0), -6.0);
        assert_eq!(value_for(&p, Scale::Db, 0.01), -40.0);
    }

    #[test]
    fn gain_and_range() {
        let mut p = param("Gain", 0.125, 0.0, 2.0);
        assert!(close(level_of(&p, Scale::Gain), 0.5));
        assert!(close(value_for(&p, Scale::Gain, 0.5) as f64, 0.125));
        p.value = 2.0;
        assert_eq!(level_of(&p, Scale::Gain), 1.0);
        let r = param("Level", 25.0, 0.0, 100.0);
        assert!(close(level_of(&r, Scale::Range), 0.25));
        assert!(close(value_for(&r, Scale::Range, 0.75) as f64, 75.0));
    }

    #[test]
    fn parses_levels() {
        assert_eq!(parse_level("50%", 0.2).unwrap(), 0.5);
        assert_eq!(parse_level("0.25", 0.2).unwrap(), 0.25);
        assert!(close(parse_level("+5%", 0.5).unwrap(), 0.55));
        assert!(close(parse_level("-10%", 0.5).unwrap(), 0.4));
        assert_eq!(parse_level("150%", 0.0).unwrap(), 1.0);
        assert_eq!(parse_level("-50%", 0.2).unwrap(), 0.0);
        assert!(close(parse_level("=-6dB", 1.0).unwrap(), db_to_level(-6.0)));
        assert!(close(parse_level("0dB", 0.3).unwrap(), 1.0));
        assert!(close(parse_level("-6dB", 1.0).unwrap(), db_to_level(-6.0)));
        assert!(close(parse_level("+3 dB", db_to_level(-9.0)).unwrap(), db_to_level(-6.0)));
        assert_eq!(parse_level("-3dB", 0.0).unwrap(), 0.0);
        assert!(close(parse_level("+3dB", 0.0).unwrap(), db_to_level(-57.0)));
        assert!(parse_level("loud", 0.5).is_err());
        assert!(parse_level("nan", 0.5).is_err());
        assert!(parse_level("xdB", 0.5).is_err());
    }

    #[test]
    fn steps_clamp() {
        assert!(close(step(0.5, 1, 5), 0.55));
        assert!(close(step(0.5, -2, 5), 0.4));
        assert_eq!(step(0.98, 1, 5), 1.0);
        assert_eq!(step(0.02, -1, 5), 0.0);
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
}

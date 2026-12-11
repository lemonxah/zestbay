use serde::{Deserialize, Serialize};

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

pub const FILE: &str = "hw_volume.json";

const HOLD_FOR: Duration = Duration::from_secs(5);
const RESEND_AFTER: Duration = Duration::from_millis(500);
const MAX_SENDS: u32 = 6;
const NEAR: f32 = 0.01;
const MOVED: f32 = 1e-6;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    #[serde(default)]
    pub levels: BTreeMap<String, f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub node_id: u32,
    pub key: String,
    pub level: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub sets: Vec<(u32, f32)>,
    pub resends: Vec<u32>,
    pub changed: bool,
}

#[derive(Debug)]
struct Hold {
    target: f32,
    until: Instant,
    sent_at: Option<Instant>,
    sends: u32,
    written: bool,
}

#[derive(Debug)]
struct Track {
    key: String,
    last: f32,
    hold: Option<Hold>,
}

#[derive(Debug, Default)]
pub struct HwMemory {
    saved: Saved,
    tracks: HashMap<u32, Track>,
}

impl HwMemory {
    pub fn new(saved: Saved) -> Self {
        Self {
            saved,
            tracks: HashMap::new(),
        }
    }

    pub fn saved(&self) -> &Saved {
        &self.saved
    }

    pub fn start_fresh(&mut self, readings: &[Reading]) {
        self.saved.levels.clear();
        self.tracks.clear();
        for r in readings {
            self.saved.levels.insert(r.key.clone(), r.level);
            self.tracks.insert(
                r.node_id,
                Track {
                    key: r.key.clone(),
                    last: r.level,
                    hold: None,
                },
            );
        }
    }

    pub fn stop(&mut self) {
        self.tracks.clear();
    }

    pub fn release(&mut self, node_id: u32) {
        if let Some(t) = self.tracks.get_mut(&node_id) {
            t.hold = None;
        }
    }

    pub fn observe(&mut self, readings: &[Reading], now: Instant) -> Outcome {
        let mut out = Outcome::default();
        self.tracks
            .retain(|id, t| readings.iter().any(|r| r.node_id == *id && r.key == t.key));
        for r in readings {
            if !r.level.is_finite() {
                continue;
            }
            if !self.tracks.contains_key(&r.node_id) {
                let hold = self
                    .saved
                    .levels
                    .get(&r.key)
                    .copied()
                    .filter(|l| l.is_finite())
                    .map(|target| Hold {
                        target: target.clamp(0.0, 1.0),
                        until: now + HOLD_FOR,
                        sent_at: None,
                        sends: 0,
                        written: false,
                    });
                if hold.is_none() {
                    self.saved.levels.insert(r.key.clone(), r.level);
                    out.changed = true;
                }
                self.tracks.insert(
                    r.node_id,
                    Track {
                        key: r.key.clone(),
                        last: r.level,
                        hold,
                    },
                );
            }
            let Some(t) = self.tracks.get_mut(&r.node_id) else {
                continue;
            };
            if let Some(h) = t.hold.as_mut() {
                let near = (r.level - h.target).abs() <= NEAR;
                if now >= h.until {
                    if near {
                        out.resends.push(r.node_id);
                    }
                    t.hold = None;
                    t.last = r.level;
                } else if near {
                    if !h.written {
                        h.written = true;
                        out.resends.push(r.node_id);
                    }
                } else {
                    let due = h.sent_at.is_none_or(|at| now.duration_since(at) >= RESEND_AFTER);
                    if due && h.sends < MAX_SENDS {
                        h.sent_at = Some(now);
                        h.sends += 1;
                        h.written = true;
                        out.sets.push((r.node_id, h.target));
                    }
                }
                continue;
            }
            if (r.level - t.last).abs() > MOVED {
                t.last = r.level;
                self.saved.levels.insert(r.key.clone(), r.level);
                out.changed = true;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(node_id: u32, key: &str, level: f32) -> Reading {
        Reading {
            node_id,
            key: key.to_string(),
            level,
        }
    }

    fn saved(pairs: &[(&str, f32)]) -> Saved {
        Saved {
            levels: pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        }
    }

    #[test]
    fn unknown_device_is_recorded_not_changed() {
        let mut m = HwMemory::default();
        let out = m.observe(&[reading(7, "dongle", 0.16)], Instant::now());
        assert!(out.sets.is_empty());
        assert!(out.changed);
        assert_eq!(m.saved().levels.get("dongle"), Some(&0.16));
    }

    #[test]
    fn known_device_is_put_back_on_connect() {
        let mut m = HwMemory::new(saved(&[("dongle", 1.0)]));
        let t0 = Instant::now();
        let out = m.observe(&[reading(7, "dongle", 0.16)], t0);
        assert_eq!(out.sets, vec![(7, 1.0)]);
        assert!(!out.changed);
        assert_eq!(m.saved().levels.get("dongle"), Some(&1.0));
        let out = m.observe(&[reading(7, "dongle", 1.0)], t0 + Duration::from_millis(100));
        assert_eq!(out, Outcome::default());
    }

    #[test]
    fn matching_level_is_sent_again_on_connect_and_after_the_hold() {
        let mut m = HwMemory::new(saved(&[("dongle", 0.5)]));
        let t0 = Instant::now();
        let again = Outcome {
            resends: vec![7],
            ..Outcome::default()
        };
        let r = [reading(7, "dongle", 0.5)];
        assert_eq!(m.observe(&r, t0), again);
        assert_eq!(m.observe(&r, t0 + Duration::from_millis(100)), Outcome::default());
        assert_eq!(m.observe(&r, t0 + HOLD_FOR), again);
        assert_eq!(m.observe(&r, t0 + HOLD_FOR * 2), Outcome::default());
    }

    #[test]
    fn nothing_is_sent_again_once_you_set_it_yourself() {
        let mut m = HwMemory::new(saved(&[("dongle", 0.5)]));
        let t0 = Instant::now();
        m.observe(&[reading(7, "dongle", 0.5)], t0);
        m.release(7);
        let out = m.observe(&[reading(7, "dongle", 0.5)], t0 + HOLD_FOR);
        assert_eq!(out, Outcome::default());
    }

    #[test]
    fn low_level_is_not_remembered_while_restoring() {
        let mut m = HwMemory::new(saved(&[("dongle", 1.0)]));
        let t0 = Instant::now();
        m.observe(&[reading(7, "dongle", 0.16)], t0);
        let out = m.observe(&[reading(7, "dongle", 0.16)], t0 + Duration::from_millis(100));
        assert_eq!(out, Outcome::default());
        assert_eq!(m.saved().levels.get("dongle"), Some(&1.0));
    }

    #[test]
    fn restore_is_retried_then_given_up_without_forgetting() {
        let mut m = HwMemory::new(saved(&[("dongle", 1.0)]));
        let t0 = Instant::now();
        let mut sends = 0;
        for tick in 0..80u64 {
            let out = m.observe(&[reading(7, "dongle", 0.16)], t0 + Duration::from_millis(tick * 100));
            sends += out.sets.len();
            assert!(!out.changed);
        }
        assert_eq!(sends, MAX_SENDS as usize);
        assert_eq!(m.saved().levels.get("dongle"), Some(&1.0));
    }

    #[test]
    fn late_reset_inside_the_hold_is_put_back() {
        let mut m = HwMemory::new(saved(&[("dongle", 1.0)]));
        let t0 = Instant::now();
        m.observe(&[reading(7, "dongle", 1.0)], t0);
        let out = m.observe(&[reading(7, "dongle", 0.2)], t0 + Duration::from_secs(3));
        assert_eq!(out.sets, vec![(7, 1.0)]);
        assert_eq!(m.saved().levels.get("dongle"), Some(&1.0));
    }

    #[test]
    fn changes_after_the_hold_are_remembered() {
        let mut m = HwMemory::new(saved(&[("dongle", 1.0)]));
        let t0 = Instant::now();
        m.observe(&[reading(7, "dongle", 0.16)], t0);
        m.observe(&[reading(7, "dongle", 1.0)], t0 + Duration::from_millis(100));
        let after = t0 + HOLD_FOR + Duration::from_millis(100);
        assert!(!m.observe(&[reading(7, "dongle", 1.0)], after).changed);
        let out = m.observe(&[reading(7, "dongle", 0.6)], after + Duration::from_millis(100));
        assert!(out.sets.is_empty());
        assert!(out.changed);
        assert_eq!(m.saved().levels.get("dongle"), Some(&0.6));
    }

    #[test]
    fn setting_it_yourself_ends_the_hold() {
        let mut m = HwMemory::new(saved(&[("dongle", 1.0)]));
        let t0 = Instant::now();
        m.observe(&[reading(7, "dongle", 0.16)], t0);
        m.release(7);
        let out = m.observe(&[reading(7, "dongle", 0.4)], t0 + Duration::from_millis(100));
        assert!(out.sets.is_empty());
        assert!(out.changed);
        assert_eq!(m.saved().levels.get("dongle"), Some(&0.4));
    }

    #[test]
    fn reconnect_under_a_new_id_restores_again() {
        let mut m = HwMemory::default();
        let t0 = Instant::now();
        m.observe(&[reading(7, "dongle", 0.8)], t0);
        m.observe(&[], t0 + Duration::from_secs(1));
        let out = m.observe(&[reading(12, "dongle", 0.16)], t0 + Duration::from_secs(3));
        assert_eq!(out.sets, vec![(12, 0.8)]);
        assert_eq!(m.saved().levels.get("dongle"), Some(&0.8));
    }

    #[test]
    fn reused_id_with_another_device_is_a_new_connect() {
        let mut m = HwMemory::new(saved(&[("a", 0.9), ("b", 0.3)]));
        let t0 = Instant::now();
        m.observe(&[reading(7, "a", 0.9)], t0);
        let out = m.observe(&[reading(7, "b", 0.9)], t0 + HOLD_FOR + Duration::from_secs(1));
        assert_eq!(out.sets, vec![(7, 0.3)]);
        assert_eq!(m.saved().levels.get("a"), Some(&0.9));
        assert_eq!(m.saved().levels.get("b"), Some(&0.3));
    }

    #[test]
    fn starting_fresh_keeps_only_what_is_plugged_in() {
        let mut m = HwMemory::new(saved(&[("old", 1.0), ("dongle", 1.0)]));
        m.start_fresh(&[reading(7, "dongle", 0.16)]);
        assert_eq!(m.saved(), &saved(&[("dongle", 0.16)]));
        let out = m.observe(&[reading(7, "dongle", 0.16)], Instant::now());
        assert_eq!(out, Outcome::default());
    }

    #[test]
    fn stopping_forgets_who_is_connected_but_not_the_levels() {
        let mut m = HwMemory::new(saved(&[("dongle", 1.0)]));
        let t0 = Instant::now();
        m.observe(&[reading(7, "dongle", 1.0)], t0);
        m.stop();
        assert_eq!(m.saved().levels.get("dongle"), Some(&1.0));
        let out = m.observe(&[reading(7, "dongle", 0.16)], t0 + Duration::from_secs(60));
        assert_eq!(out.sets, vec![(7, 1.0)]);
    }

    #[test]
    fn saved_file_round_trips() {
        let s = saved(&[("alsa_output.usb-dongle.pro-output-0", 0.75)]);
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Saved>(&json).unwrap(), s);
        assert_eq!(serde_json::from_str::<Saved>("{}").unwrap(), Saved::default());
    }
}

use std::collections::HashMap;

use alsa::mixer::{Mixer, Selem, SelemChannelId, SelemId};
use alsa::poll::Descriptors;

use super::types::HwVolume;

const PLAYBACK: &[&str] = &["PCM", "Master", "Speaker", "Headphone", "Front"];
const CAPTURE: &[&str] = &["Mic", "Capture", "Headset", "Line"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HwControl {
    pub card: u32,
    pub name: String,
    pub index: u32,
    pub capture: bool,
}

#[derive(Default)]
pub struct AlsaHw {
    mixers: HashMap<u32, Option<Mixer>>,
}

fn rank(names: &[&str], name: &str, index: u32, device: u32) -> (usize, u32) {
    let by_name = names.iter().position(|n| *n == name).unwrap_or(names.len());
    let by_index = if index == device {
        0
    } else if index == 0 {
        1
    } else {
        2
    };
    (by_name, by_index)
}

fn neighbour(raw: i64, min: i64, max: i64) -> Option<i64> {
    if max <= min {
        None
    } else if raw > min {
        Some(raw - 1)
    } else {
        Some(raw + 1)
    }
}

impl AlsaHw {
    fn mixer(&mut self, card: u32) -> Option<&Mixer> {
        self.mixers
            .entry(card)
            .or_insert_with(|| Mixer::new(&format!("hw:{card}"), true).ok())
            .as_ref()
    }

    pub fn changed_cards(&mut self) -> Vec<u32> {
        let mut changed = Vec::new();
        for (card, mixer) in &self.mixers {
            let Some(mixer) = mixer else { continue };
            let Ok(mut fds) = mixer.get() else { continue };
            if fds.is_empty() {
                continue;
            }
            if matches!(alsa::poll::poll(&mut fds, 0), Ok(n) if n > 0) {
                let _ = mixer.handle_events();
                changed.push(*card);
            }
        }
        changed
    }

    pub fn retain_cards(&mut self, cards: &[u32]) {
        self.mixers.retain(|c, _| cards.contains(c));
    }

    pub fn find(&mut self, card: u32, device: u32, capture: bool) -> Option<HwControl> {
        let names = if capture { CAPTURE } else { PLAYBACK };
        let mixer = self.mixer(card)?;
        let mut best: Option<((usize, u32), String, u32)> = None;
        for elem in mixer.iter() {
            let Some(selem) = Selem::new(elem) else { continue };
            let has = if capture {
                selem.has_capture_volume()
            } else {
                selem.has_playback_volume()
            };
            if !has {
                continue;
            }
            let id = selem.get_id();
            let Ok(name) = id.get_name() else { continue };
            let index = id.get_index();
            let score = rank(names, name, index, device);
            if score.1 == 2 {
                continue;
            }
            if best.as_ref().is_none_or(|(b, _, _)| score < *b) {
                best = Some((score, name.to_string(), index));
            }
        }
        best.map(|(_, name, index)| HwControl {
            card,
            name,
            index,
            capture,
        })
    }

    pub fn read(&mut self, c: &HwControl) -> Option<HwVolume> {
        let mixer = self.mixer(c.card)?;
        let _ = mixer.handle_events();
        let selem = mixer.find_selem(&SelemId::new(&c.name, c.index))?;
        let ch = SelemChannelId::mono();
        let ((min, max), raw, db, switch) = if c.capture {
            (
                selem.get_capture_volume_range(),
                selem.get_capture_volume(ch).ok()?,
                selem.get_capture_vol_db(ch).ok(),
                selem
                    .has_capture_switch()
                    .then(|| selem.get_capture_switch(ch).ok())
                    .flatten(),
            )
        } else {
            (
                selem.get_playback_volume_range(),
                selem.get_playback_volume(ch).ok()?,
                selem.get_playback_vol_db(ch).ok(),
                selem
                    .has_playback_switch()
                    .then(|| selem.get_playback_switch(ch).ok())
                    .flatten(),
            )
        };
        let level = if max > min {
            (raw - min) as f32 / (max - min) as f32
        } else {
            0.0
        };
        Some(HwVolume {
            level,
            db: db.map(|d| d.to_db()),
            mute: switch.map(|s| s == 0),
        })
    }

    pub fn set_level(&mut self, c: &HwControl, level: f32) {
        let Some(mixer) = self.mixer(c.card) else { return };
        let Some(selem) = mixer.find_selem(&SelemId::new(&c.name, c.index)) else {
            return;
        };
        let (min, max) = if c.capture {
            selem.get_capture_volume_range()
        } else {
            selem.get_playback_volume_range()
        };
        let raw = min + ((max - min) as f32 * level.clamp(0.0, 1.0)).round() as i64;
        let result = if c.capture {
            selem.set_capture_volume_all(raw)
        } else {
            selem.set_playback_volume_all(raw)
        };
        if let Err(e) = result {
            log::warn!("ALSA hw:{} {} volume: {}", c.card, c.name, e);
        }
    }

    pub fn resend_level(&mut self, c: &HwControl) {
        let Some(mixer) = self.mixer(c.card) else { return };
        let _ = mixer.handle_events();
        let Some(selem) = mixer.find_selem(&SelemId::new(&c.name, c.index)) else {
            return;
        };
        let (min, max) = if c.capture {
            selem.get_capture_volume_range()
        } else {
            selem.get_playback_volume_range()
        };
        let levels: Vec<(SelemChannelId, i64, i64)> = SelemChannelId::all()
            .iter()
            .filter_map(|&ch| {
                let raw = if c.capture {
                    selem
                        .has_capture_channel(ch)
                        .then(|| selem.get_capture_volume(ch).ok())
                } else {
                    selem
                        .has_playback_channel(ch)
                        .then(|| selem.get_playback_volume(ch).ok())
                }
                .flatten()?;
                Some((ch, raw, neighbour(raw, min, max)?))
            })
            .collect();
        let write = |ch: SelemChannelId, raw: i64| {
            let result = if c.capture {
                selem.set_capture_volume(ch, raw)
            } else {
                selem.set_playback_volume(ch, raw)
            };
            if let Err(e) = result {
                log::warn!("ALSA hw:{} {} volume: {}", c.card, c.name, e);
            }
        };
        for &(ch, _, step) in &levels {
            write(ch, step);
        }
        for &(ch, raw, _) in &levels {
            write(ch, raw);
        }
    }

    pub fn set_mute(&mut self, c: &HwControl, mute: bool) {
        let Some(mixer) = self.mixer(c.card) else { return };
        let Some(selem) = mixer.find_selem(&SelemId::new(&c.name, c.index)) else {
            return;
        };
        let value = if mute { 0 } else { 1 };
        let result = if c.capture {
            selem.set_capture_switch_all(value)
        } else {
            selem.set_playback_switch_all(value)
        };
        if let Err(e) = result {
            log::warn!("ALSA hw:{} {} switch: {}", c.card, c.name, e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbour_steps_down_unless_at_the_bottom() {
        assert_eq!(neighbour(73, 0, 73), Some(72));
        assert_eq!(neighbour(40, 0, 73), Some(39));
        assert_eq!(neighbour(0, 0, 73), Some(1));
        assert_eq!(neighbour(0, 0, 0), None);
    }

    #[test]
    fn prefers_named_control_matching_device() {
        assert!(rank(PLAYBACK, "PCM", 1, 1) < rank(PLAYBACK, "PCM", 0, 1));
        assert!(rank(PLAYBACK, "PCM", 0, 1) < rank(PLAYBACK, "Master", 1, 1));
        assert!(rank(PLAYBACK, "Master", 0, 0) < rank(PLAYBACK, "Other", 0, 0));
        assert_eq!(rank(PLAYBACK, "PCM", 3, 1).1, 2);
        assert_eq!(rank(CAPTURE, "Mic", 0, 0), (0, 0));
    }
}

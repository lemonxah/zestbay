use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::types::ObjectId;

#[cfg(test)]
mod tests;

pub const MAX_KEY: &str = "clock.max-quantum";
pub const MARK_KEY: &str = "zestbay.max-quantum";
pub const LIFT_DELAY: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortBuffer {
    pub frames: u32,
    pub rate: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Timing {
    pub name: String,
    pub live: bool,
    pub driver: Option<ObjectId>,
    pub clock: Option<String>,
    pub short_buffer: Option<ShortBuffer>,
}

impl Timing {
    pub fn read<'a>(live: bool, prop: impl Fn(&str) -> Option<&'a str>) -> Self {
        let number = |key: &str| prop(key).and_then(|v| v.parse::<u32>().ok());
        let exposed = prop("media.class") == Some("Audio/Sink")
            && matches!(prop("api.alsa.disable-tsched"), Some("true" | "1"))
            && prop("node.max-latency").is_none();
        let frames = number("api.alsa.period-size")
            .zip(number("api.alsa.period-num"))
            .and_then(|(size, count)| size.checked_mul(count))
            .filter(|frames| *frames > 0);
        Self {
            name: prop("node.description")
                .or_else(|| prop("node.name"))
                .unwrap_or("An audio device")
                .to_string(),
            live,
            driver: number("node.driver-id"),
            clock: prop("clock.name").map(str::to_string),
            short_buffer: frames.filter(|_| exposed).map(|frames| ShortBuffer {
                frames,
                rate: number("audio.rate").filter(|rate| *rate > 0),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Risk {
    pub device: String,
    pub limit: u32,
}

pub fn worst(nodes: &HashMap<ObjectId, Timing>, clock_rate: u32) -> Option<Risk> {
    nodes
        .iter()
        .filter_map(|(id, node)| {
            let buffer = node.short_buffer.filter(|_| node.live)?;
            let driver = nodes.get(&node.driver.filter(|driver| driver != id)?)?;
            if driver.clock.is_some() && driver.clock == node.clock {
                return None;
            }
            Some(Risk {
                device: node.name.clone(),
                limit: safe_quantum(buffer, clock_rate)?,
            })
        })
        .min_by(|a, b| (a.limit, &a.device).cmp(&(b.limit, &b.device)))
}

fn safe_quantum(buffer: ShortBuffer, clock_rate: u32) -> Option<u32> {
    let rate = u64::from(buffer.rate.unwrap_or(clock_rate).max(1));
    let half = u64::from(buffer.frames / 2) * u64::from(clock_rate) / rate;
    let half = u32::try_from(half).unwrap_or(u32::MAX);
    (half > 0).then(|| 1 << half.ilog2())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub before: u32,
    pub limit: u32,
}

impl Mark {
    pub fn text(&self) -> String {
        format!("{} {}", self.before, self.limit)
    }

    fn parse(text: &str) -> Option<Self> {
        let (before, limit) = text.split_once(' ')?;
        Some(Self {
            before: before.parse().ok()?,
            limit: limit.parse().ok()?,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClockSettings {
    pub rate: Option<u32>,
    pub quantum: Option<u32>,
    pub min: Option<u32>,
    pub max: Option<u32>,
    pub forced: Option<u32>,
    pub forced_rate: Option<u32>,
    pub allowed_rates: Vec<u32>,
    pub mark: Option<Mark>,
}

impl ClockSettings {
    pub fn set(&mut self, key: Option<&str>, value: Option<&str>) {
        let number = value.and_then(|v| v.parse::<u32>().ok()).filter(|v| *v > 0);
        match key {
            None => *self = Self::default(),
            Some("clock.rate") => self.rate = number,
            Some("clock.quantum") => self.quantum = number,
            Some("clock.force-rate") => self.forced_rate = number,
            Some("clock.allowed-rates") => {
                self.allowed_rates = value.map(super::clock::parse_rates).unwrap_or_default()
            }
            Some("clock.min-quantum") => self.min = number,
            Some(MAX_KEY) => self.max = number,
            Some("clock.force-quantum") => self.forced = number,
            Some(MARK_KEY) => self.mark = value.and_then(Mark::parse),
            Some(_) => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Limit(Mark),
    Restore(u32),
    Forget,
}

#[derive(Debug, Default)]
pub struct Guard {
    yielded: bool,
    safe_since: Option<Instant>,
}

impl Guard {
    pub fn step(
        &mut self,
        now: Instant,
        on: bool,
        clock: &ClockSettings,
        risk: Option<&Risk>,
    ) -> Option<Step> {
        let max = clock.max?;
        if !on {
            self.yielded = false;
            self.safe_since = None;
            return clock.mark.map(|mark| match mark.limit == max {
                true => Step::Restore(mark.before),
                false => Step::Forget,
            });
        }
        if clock.mark.is_some_and(|mark| mark.limit != max) {
            self.yielded = true;
            self.safe_since = None;
            return Some(Step::Forget);
        }
        if self.yielded || clock.forced.is_some() {
            return None;
        }
        let before = clock.mark.map_or(max, |mark| mark.before);
        let target = risk
            .map(|risk| risk.limit)
            .filter(|limit| *limit >= clock.min.unwrap_or(0))
            .map_or(before, |limit| limit.min(before));
        if target <= max {
            self.safe_since = None;
            return (target < max).then_some(Step::Limit(Mark { before, limit: target }));
        }
        let since = *self.safe_since.get_or_insert(now);
        if now.duration_since(since) < LIFT_DELAY {
            return None;
        }
        self.safe_since = None;
        Some(match target == before {
            true => Step::Restore(before),
            false => Step::Limit(Mark { before, limit: target }),
        })
    }
}

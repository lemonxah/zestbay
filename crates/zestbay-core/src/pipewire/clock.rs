use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use libspa::pod::{Pod, PodObject};
use libspa::sys as spa_sys;

#[cfg(test)]
mod tests;

pub const STALE: Duration = Duration::from_secs(2);
pub const COMMON_RATES: [u32; 6] = [44100, 48000, 88200, 96000, 176400, 192000];
pub const QUANTUM_STEPS: [u32; 10] = [16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DriverClock {
    pub id: u32,
    pub name: String,
    pub quantum: u32,
    pub rate: u32,
    pub followers: u32,
}

impl DriverClock {
    pub fn latency_ms(&self) -> f64 {
        latency_ms(self.quantum, self.rate)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClockStatus {
    pub drivers: Vec<DriverClock>,
    pub xruns: u64,
    pub watching: bool,
    pub rate: Option<u32>,
    pub quantum: Option<u32>,
    pub min_quantum: Option<u32>,
    pub max_quantum: Option<u32>,
    pub forced_quantum: Option<u32>,
    pub forced_rate: Option<u32>,
    pub allowed_rates: Vec<u32>,
}

impl ClockStatus {
    pub fn main_driver(&self) -> Option<&DriverClock> {
        self.drivers.first()
    }

    pub fn running_rate(&self) -> u32 {
        self.main_driver()
            .map(|d| d.rate)
            .filter(|r| *r > 0)
            .or(self.forced_rate)
            .or(self.rate)
            .unwrap_or(48000)
    }

    pub fn running_quantum(&self) -> u32 {
        self.main_driver()
            .map(|d| d.quantum)
            .filter(|q| *q > 0)
            .or(self.forced_quantum)
            .or(self.quantum)
            .unwrap_or(1024)
    }

    pub fn quantum_choices(&self) -> Vec<u32> {
        let min = self.min_quantum.unwrap_or(32);
        let max = self.max_quantum.unwrap_or(2048);
        let mut choices: Vec<u32> = QUANTUM_STEPS
            .iter()
            .copied()
            .filter(|q| *q >= min && *q <= max)
            .collect();
        if let Some(forced) = self.forced_quantum
            && !choices.contains(&forced)
        {
            choices.push(forced);
            choices.sort_unstable();
        }
        choices
    }

    pub fn rate_choices(&self) -> Vec<u32> {
        let mut rates: Vec<u32> = COMMON_RATES
            .iter()
            .copied()
            .chain(self.allowed_rates.iter().copied())
            .chain(self.forced_rate)
            .filter(|r| *r > 0)
            .collect();
        rates.sort_unstable();
        rates.dedup();
        rates
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeTiming {
    pub id: u32,
    pub name: String,
    pub driver: u32,
    pub quantum: u32,
    pub rate: u32,
    pub wait_ns: Option<u64>,
    pub busy_ns: Option<u64>,
    pub period_ns: u64,
    pub xruns: u64,
    pub detached: bool,
}

impl NodeTiming {
    pub fn is_driver(&self) -> bool {
        self.id == self.driver
    }

    pub fn wait_share(&self) -> Option<f64> {
        share(self.wait_ns, self.period_ns)
    }

    pub fn busy_share(&self) -> Option<f64> {
        share(self.busy_ns, self.period_ns)
    }
}

fn share(ns: Option<u64>, period_ns: u64) -> Option<f64> {
    (period_ns > 0).then(|| ns.map(|ns| ns as f64 / period_ns as f64)).flatten()
}

static GRAPH: Mutex<Vec<NodeTiming>> = Mutex::new(Vec::new());

pub fn graph_timing() -> Vec<NodeTiming> {
    GRAPH.lock().map(|rows| rows.clone()).unwrap_or_default()
}

pub(crate) fn publish_graph(rows: Vec<NodeTiming>) {
    if let Ok(mut graph) = GRAPH.lock() {
        *graph = rows;
    }
}

pub fn latency_ms(quantum: u32, rate: u32) -> f64 {
    if rate == 0 {
        return 0.0;
    }
    f64::from(quantum) * 1000.0 / f64::from(rate)
}

pub fn rate_text(rate: u32) -> String {
    let khz = format!("{}.{:03}", rate / 1000, rate % 1000);
    format!("{} kHz", khz.trim_end_matches('0').trim_end_matches('.'))
}

pub fn parse_rates(text: &str) -> Vec<u32> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse::<u32>().ok())
        .filter(|rate| *rate > 0)
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Sample {
    pub id: u32,
    pub name: String,
    pub quantum: u32,
    pub rate: u32,
    pub xruns: Option<u32>,
    pub followers: u32,
    pub nodes: Vec<RawTiming>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RawTiming {
    pub id: u32,
    pub name: String,
    pub quantum: u32,
    pub rate: u32,
    pub wait_ns: Option<u64>,
    pub busy_ns: Option<u64>,
    pub xruns: Option<u32>,
    pub detached: bool,
}

pub(crate) fn read_profile(pod: &Pod, detail: bool, out: &mut Vec<Sample>) {
    let Ok(list) = pod.as_struct() else {
        return;
    };
    for item in list.fields() {
        let Ok(object) = item.as_object() else {
            continue;
        };
        if object.type_().as_raw() != spa_sys::SPA_TYPE_OBJECT_Profiler {
            continue;
        }
        if let Some(sample) = read_driver(object, detail) {
            out.push(sample);
        }
    }
}

fn read_block(fields: &[&Pod]) -> Option<RawTiming> {
    let long = |i: usize| fields.get(i).and_then(|f| f.get_long().ok());
    let (signal, awake, finish) = (long(3)?, long(4)?, long(5)?);
    let latency = fields.get(7).and_then(|f| f.get_fraction().ok());
    Some(RawTiming {
        id: fields.first()?.get_int().ok()? as u32,
        name: fields
            .get(1)
            .and_then(|f| f.get_string_raw().ok().flatten())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        quantum: latency.map_or(0, |l| l.num),
        rate: latency.map_or(0, |l| l.denom),
        wait_ns: (awake >= signal).then(|| (awake - signal) as u64),
        busy_ns: (finish >= awake).then(|| (finish - awake) as u64),
        xruns: fields.get(8).and_then(|f| f.get_int().ok()).map(|n| n.max(0) as u32),
        detached: fields.get(9).and_then(|f| f.get_bool().ok()).unwrap_or(false),
    })
}

fn read_driver(object: &PodObject, detail: bool) -> Option<Sample> {
    let mut sample = Sample::default();
    let mut found = false;
    let mut driver_block = None;
    for prop in object.props() {
        let Ok(fields) = prop.value().as_struct() else {
            continue;
        };
        let fields: Vec<&Pod> = fields.fields().collect();
        match prop.key().0 {
            spa_sys::SPA_PROFILER_info => {
                sample.xruns = fields
                    .get(4)
                    .and_then(|f| f.get_int().ok())
                    .map(|n| n.max(0) as u32);
            }
            spa_sys::SPA_PROFILER_clock => {
                if let Some(rate) = fields.get(4).and_then(|f| f.get_fraction().ok()) {
                    sample.rate = rate.denom;
                }
                if let Some(duration) = fields.get(6).and_then(|f| f.get_long().ok()) {
                    sample.quantum = u32::try_from(duration.max(0)).unwrap_or(u32::MAX);
                }
            }
            spa_sys::SPA_PROFILER_driverBlock => {
                sample.id = fields.first()?.get_int().ok()? as u32;
                sample.name = fields
                    .get(1)
                    .and_then(|f| f.get_string_raw().ok().flatten())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                found = true;
                if detail {
                    driver_block = read_block(&fields);
                }
            }
            spa_sys::SPA_PROFILER_followerBlock => {
                sample.followers += 1;
                if detail && let Some(block) = read_block(&fields) {
                    sample.nodes.push(block);
                }
            }
            _ => {}
        }
    }
    if let Some(mut block) = driver_block {
        block.quantum = sample.quantum;
        block.rate = sample.rate;
        block.xruns = block.xruns.or(sample.xruns);
        sample.nodes.insert(0, block);
    }
    found.then_some(sample)
}

#[derive(Debug, Default)]
struct Counter {
    base: u32,
    last: u32,
}

impl Counter {
    fn since_base(&mut self, count: u32) -> u64 {
        if count < self.last {
            self.base = 0;
        }
        self.last = count;
        u64::from(count.saturating_sub(self.base))
    }
}

#[derive(Debug, Default)]
pub(crate) struct ClockWatch {
    drivers: HashMap<u32, (DriverClock, Instant)>,
    counts: HashMap<u32, u32>,
    xruns: u64,
    timings: HashMap<u32, (NodeTiming, Instant)>,
    node_counts: HashMap<u32, Counter>,
}

impl ClockWatch {
    pub fn note(&mut self, sample: Sample, now: Instant) {
        let period_ns = if sample.rate > 0 {
            u64::from(sample.quantum) * 1_000_000_000 / u64::from(sample.rate)
        } else {
            0
        };
        for raw in sample.nodes {
            let xruns = raw.xruns.map_or(0, |count| {
                self.node_counts
                    .entry(raw.id)
                    .or_insert(Counter { base: count, last: count })
                    .since_base(count)
            });
            let timing = NodeTiming {
                id: raw.id,
                name: raw.name,
                driver: sample.id,
                quantum: raw.quantum,
                rate: raw.rate,
                wait_ns: raw.wait_ns,
                busy_ns: raw.busy_ns,
                period_ns,
                xruns,
                detached: raw.detached,
            };
            self.timings.insert(timing.id, (timing, now));
        }
        if let Some(count) = sample.xruns {
            match self.counts.insert(sample.id, count) {
                Some(before) if count >= before => self.xruns += u64::from(count - before),
                Some(_) => self.xruns += u64::from(count),
                None => {}
            }
        }
        let clock = DriverClock {
            id: sample.id,
            name: sample.name,
            quantum: sample.quantum,
            rate: sample.rate,
            followers: sample.followers,
        };
        self.drivers.insert(sample.id, (clock, now));
    }

    pub fn forget(&mut self, id: u32) {
        self.drivers.remove(&id);
        self.counts.remove(&id);
        self.timings.remove(&id);
        self.node_counts.remove(&id);
    }

    pub fn reset_xruns(&mut self) {
        self.xruns = 0;
        for counter in self.node_counts.values_mut() {
            counter.base = counter.last;
        }
        for (timing, _) in self.timings.values_mut() {
            timing.xruns = 0;
        }
    }

    pub fn graph(&mut self, now: Instant) -> Vec<NodeTiming> {
        self.timings
            .retain(|_, (_, seen)| now.saturating_duration_since(*seen) < STALE);
        let order = self.drivers(now);
        let mut rows: Vec<NodeTiming> = Vec::with_capacity(self.timings.len());
        for driver in &order {
            if let Some((timing, _)) = self.timings.get(&driver.id) {
                rows.push(timing.clone());
            }
            let mut followers: Vec<&NodeTiming> = self
                .timings
                .values()
                .map(|(timing, _)| timing)
                .filter(|timing| timing.driver == driver.id && !timing.is_driver())
                .collect();
            followers.sort_by_key(|timing| timing.id);
            rows.extend(followers.into_iter().cloned());
        }
        rows
    }

    pub fn clear_graph(&mut self) {
        self.timings.clear();
    }

    pub fn xruns(&self) -> u64 {
        self.xruns
    }

    pub fn drivers(&mut self, now: Instant) -> Vec<DriverClock> {
        self.drivers
            .retain(|_, (_, seen)| now.saturating_duration_since(*seen) < STALE);
        let mut drivers: Vec<DriverClock> =
            self.drivers.values().map(|(clock, _)| clock.clone()).collect();
        drivers.sort_by(|a, b| b.followers.cmp(&a.followers).then(a.id.cmp(&b.id)));
        drivers
    }
}

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const MIN_BPM: f64 = 20.0;
pub const MAX_BPM: f64 = 400.0;
pub const DEFAULT_BPM: f64 = 120.0;
pub const MAX_BEATS_PER_BAR: u32 = 32;
pub const BEAT_UNITS: [u32; 6] = [1, 2, 4, 8, 16, 32];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tempo {
    pub bpm: f64,
    pub beats_per_bar: u32,
    pub beat_unit: u32,
    pub follow_graph: bool,
}

impl Default for Tempo {
    fn default() -> Self {
        Self {
            bpm: DEFAULT_BPM,
            beats_per_bar: 4,
            beat_unit: 4,
            follow_graph: true,
        }
    }
}

impl Tempo {
    pub fn sanitized(self) -> Self {
        let meter = Meter {
            bpm: self.bpm,
            beats_per_bar: self.beats_per_bar,
            beat_unit: self.beat_unit,
        }
        .sanitized();
        Self {
            bpm: meter.bpm,
            beats_per_bar: meter.beats_per_bar,
            beat_unit: meter.beat_unit,
            follow_graph: self.follow_graph,
        }
    }

    pub fn meter(&self) -> Meter {
        Meter {
            bpm: self.bpm,
            beats_per_bar: self.beats_per_bar,
            beat_unit: self.beat_unit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Meter {
    pub bpm: f64,
    pub beats_per_bar: u32,
    pub beat_unit: u32,
}

impl Default for Meter {
    fn default() -> Self {
        Tempo::default().meter()
    }
}

impl Meter {
    pub fn sanitized(self) -> Self {
        Self {
            bpm: if self.bpm.is_finite() {
                self.bpm.clamp(MIN_BPM, MAX_BPM)
            } else {
                DEFAULT_BPM
            },
            beats_per_bar: self.beats_per_bar.clamp(1, MAX_BEATS_PER_BAR),
            beat_unit: if BEAT_UNITS.contains(&self.beat_unit) {
                self.beat_unit
            } else {
                4
            },
        }
    }

    fn signature(&self) -> u32 {
        (self.beats_per_bar << 16) | (self.beat_unit & 0xffff)
    }

    fn from_parts(bpm_bits: u64, signature: u32) -> Self {
        Self {
            bpm: f64::from_bits(bpm_bits),
            beats_per_bar: signature >> 16,
            beat_unit: signature & 0xffff,
        }
    }
}

const fn packed_signature(beats_per_bar: u32, beat_unit: u32) -> u32 {
    (beats_per_bar << 16) | beat_unit
}

static BPM_BITS: AtomicU64 = AtomicU64::new(DEFAULT_BPM.to_bits());
static SIGNATURE: AtomicU32 = AtomicU32::new(packed_signature(4, 4));
static FOLLOW_GRAPH: AtomicBool = AtomicBool::new(true);

static GRAPH_BPM_BITS: AtomicU64 = AtomicU64::new(0);
static GRAPH_SIGNATURE: AtomicU32 = AtomicU32::new(0);
static REPORTED_GRAPH: Mutex<Option<Meter>> = Mutex::new(None);

pub fn publish(tempo: Tempo) {
    let tempo = tempo.sanitized();
    BPM_BITS.store(tempo.bpm.to_bits(), Ordering::Relaxed);
    SIGNATURE.store(tempo.meter().signature(), Ordering::Relaxed);
    FOLLOW_GRAPH.store(tempo.follow_graph, Ordering::Relaxed);
}

pub fn current() -> Tempo {
    let meter = Meter::from_parts(
        BPM_BITS.load(Ordering::Relaxed),
        SIGNATURE.load(Ordering::Relaxed),
    );
    Tempo {
        bpm: meter.bpm,
        beats_per_bar: meter.beats_per_bar,
        beat_unit: meter.beat_unit,
        follow_graph: FOLLOW_GRAPH.load(Ordering::Relaxed),
    }
}

pub fn graph_meter() -> Option<Meter> {
    let bits = GRAPH_BPM_BITS.load(Ordering::Relaxed);
    if bits == 0 {
        return None;
    }
    Some(Meter::from_parts(bits, GRAPH_SIGNATURE.load(Ordering::Relaxed)))
}

pub fn take_graph_change() -> Option<Option<Meter>> {
    let now = graph_meter();
    let mut reported = REPORTED_GRAPH.lock().unwrap_or_else(|e| e.into_inner());
    if *reported == now {
        return None;
    }
    *reported = now;
    Some(now)
}

fn record_graph(meter: Option<Meter>) {
    let (bits, signature) = match meter {
        Some(m) => (m.bpm.to_bits(), m.signature()),
        None => (0, 0),
    };
    if GRAPH_BPM_BITS.load(Ordering::Relaxed) != bits {
        GRAPH_BPM_BITS.store(bits, Ordering::Relaxed);
    }
    if GRAPH_SIGNATURE.load(Ordering::Relaxed) != signature {
        GRAPH_SIGNATURE.store(signature, Ordering::Relaxed);
    }
}

pub fn meter_from_bar(bar: &libspa::sys::spa_io_segment_bar) -> Option<Meter> {
    if bar.flags & libspa::sys::SPA_IO_SEGMENT_BAR_FLAG_VALID == 0 {
        return None;
    }
    if !bar.bpm.is_finite() || bar.bpm <= 0.0 {
        return None;
    }
    let beats_per_bar = if bar.signature_num.is_finite() && bar.signature_num >= 1.0 {
        bar.signature_num.round() as u32
    } else {
        4
    };
    let beat_unit = if bar.signature_denom.is_finite() && bar.signature_denom >= 1.0 {
        bar.signature_denom.round() as u32
    } else {
        4
    };
    Some(
        Meter {
            bpm: bar.bpm,
            beats_per_bar,
            beat_unit,
        }
        .sanitized(),
    )
}

/// # Safety
/// `position` must point to a live `spa_io_position` that PipeWire handed to the calling process callback.
pub unsafe fn cycle_time(position: *const libspa::sys::spa_io_position, rate: u32) -> BlockTime {
    let tempo = current();
    let pos = unsafe { &*position };
    let graph = if pos.n_segments > 0 {
        meter_from_bar(&pos.segments[0].bar)
    } else {
        None
    };
    record_graph(graph);
    let meter = match graph {
        Some(m) if tempo.follow_graph => m,
        _ => tempo.meter(),
    };
    BlockTime::at(pos.clock.position, rate as f64, meter)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockTime {
    pub sample_rate: f64,
    pub frame: u64,
    pub bpm: f64,
    pub beats_per_bar: u32,
    pub beat_unit: u32,
    pub playing: bool,
}

impl Default for BlockTime {
    fn default() -> Self {
        Self::at(0, 48000.0, Meter::default())
    }
}

impl BlockTime {
    pub fn at(frame: u64, sample_rate: f64, meter: Meter) -> Self {
        let meter = meter.sanitized();
        Self {
            sample_rate: if sample_rate.is_finite() && sample_rate > 0.0 {
                sample_rate
            } else {
                48000.0
            },
            frame,
            bpm: meter.bpm,
            beats_per_bar: meter.beats_per_bar,
            beat_unit: meter.beat_unit,
            playing: true,
        }
    }

    pub fn advanced(self, frames: usize) -> Self {
        Self {
            frame: self.frame.wrapping_add(frames as u64),
            ..self
        }
    }

    pub fn seconds(&self) -> f64 {
        self.frame as f64 / self.sample_rate
    }

    pub fn quarters(&self) -> f64 {
        self.seconds() * self.bpm / 60.0
    }

    pub fn quarters_per_bar(&self) -> f64 {
        self.beats_per_bar as f64 * 4.0 / self.beat_unit as f64
    }

    pub fn bar(&self) -> i64 {
        (self.quarters() / self.quarters_per_bar()).floor() as i64
    }

    pub fn bar_start_quarters(&self) -> f64 {
        self.bar() as f64 * self.quarters_per_bar()
    }

    pub fn unit_beats_per_quarter(&self) -> f64 {
        self.beat_unit as f64 / 4.0
    }

    pub fn beats(&self) -> f64 {
        self.quarters() * self.unit_beats_per_quarter()
    }

    pub fn bar_beat(&self) -> f64 {
        ((self.quarters() - self.bar_start_quarters()) * self.unit_beats_per_quarter())
            .clamp(0.0, self.beats_per_bar as f64)
    }

    pub fn unit_bpm(&self) -> f64 {
        self.bpm * self.unit_beats_per_quarter()
    }
}

const TAP_RESET: Duration = Duration::from_secs(2);
const TAP_KEEP: usize = 5;

#[derive(Debug, Default)]
pub struct TapTempo {
    taps: Vec<Instant>,
}

impl TapTempo {
    pub fn tap(&mut self, now: Instant) -> Option<f64> {
        if self
            .taps
            .last()
            .is_some_and(|&last| now.saturating_duration_since(last) > TAP_RESET)
        {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > TAP_KEEP {
            self.taps.remove(0);
        }
        let (first, last) = (*self.taps.first()?, *self.taps.last()?);
        let intervals = self.taps.len() - 1;
        if intervals == 0 {
            return None;
        }
        let span = last.saturating_duration_since(first).as_secs_f64();
        if span <= 0.0 {
            return None;
        }
        let bpm = 60.0 * intervals as f64 / span;
        Some(((bpm * 10.0).round() / 10.0).clamp(MIN_BPM, MAX_BPM))
    }
}

#[cfg(test)]
mod tests;

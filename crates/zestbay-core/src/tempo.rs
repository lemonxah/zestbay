use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub use zest_host::tempo::{
    BEAT_UNITS, BlockTime, DEFAULT_BPM, MAX_BEATS_PER_BAR, MAX_BPM, MIN_BPM, Meter, Transport,
};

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

fn signature(meter: &Meter) -> u32 {
    packed_signature(meter.beats_per_bar, meter.beat_unit & 0xffff)
}

fn meter_from_parts(bpm_bits: u64, signature: u32) -> Meter {
    Meter {
        bpm: f64::from_bits(bpm_bits),
        beats_per_bar: signature >> 16,
        beat_unit: signature & 0xffff,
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
static GRAPH_TRANSPORT: AtomicU8 = AtomicU8::new(0);
static REPORTED_GRAPH: Mutex<GraphTime> = Mutex::new(GraphTime { meter: None, playing: None });

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct GraphTime {
    pub meter: Option<Meter>,
    pub playing: Option<bool>,
}

pub fn publish(tempo: Tempo) {
    let tempo = tempo.sanitized();
    BPM_BITS.store(tempo.bpm.to_bits(), Ordering::Relaxed);
    SIGNATURE.store(signature(&tempo.meter()), Ordering::Relaxed);
    FOLLOW_GRAPH.store(tempo.follow_graph, Ordering::Relaxed);
}

pub fn current() -> Tempo {
    let meter = meter_from_parts(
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
    Some(meter_from_parts(bits, GRAPH_SIGNATURE.load(Ordering::Relaxed)))
}

pub fn graph_playing() -> Option<bool> {
    match GRAPH_TRANSPORT.load(Ordering::Relaxed) {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

pub fn take_graph_change() -> Option<GraphTime> {
    let now = GraphTime { meter: graph_meter(), playing: graph_playing() };
    let mut reported = REPORTED_GRAPH.lock().unwrap_or_else(|e| e.into_inner());
    if *reported == now {
        return None;
    }
    *reported = now;
    Some(now)
}

fn record_transport(playing: Option<bool>) {
    let code = match playing {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    };
    if GRAPH_TRANSPORT.load(Ordering::Relaxed) != code {
        GRAPH_TRANSPORT.store(code, Ordering::Relaxed);
    }
}

fn record_graph(meter: Option<Meter>) {
    let (bits, signature) = match meter {
        Some(m) => (m.bpm.to_bits(), signature(&m)),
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

pub unsafe fn cycle_time(position: *const libspa::sys::spa_io_position, rate: u32) -> BlockTime {
    let tempo = current();
    let pos = unsafe { &*position };
    let segment = (pos.n_segments > 0).then(|| &pos.segments[0]);
    let graph = segment.and_then(|s| meter_from_bar(&s.bar));
    let transport = read_transport(pos);
    record_graph(graph);
    record_transport(transport.map(|t| t.playing));
    let meter = match graph {
        Some(m) if tempo.follow_graph => m,
        _ => tempo.meter(),
    };
    let free = BlockTime::at(pos.clock.position, rate as f64, meter);
    match transport {
        Some(t) if tempo.follow_graph => free.following(t),
        _ => free,
    }
}

pub fn read_transport(pos: &libspa::sys::spa_io_position) -> Option<Transport> {
    let segment = (pos.n_segments > 0).then(|| &pos.segments[0])?;
    let running = pos.clock.position as i64 - pos.offset;
    let start = segment.start as i64;
    let inside = running >= start && (segment.duration == 0 || running < start + segment.duration as i64);
    let frame = if running >= 0 && inside && segment.rate.is_finite() {
        ((running - start) as f64 * segment.rate + segment.position as f64).max(0.0) as u64
    } else {
        segment.position
    };
    let playing = pos.state != libspa::sys::SPA_IO_POSITION_STATE_STOPPED;
    let bar = &segment.bar;
    let beat = (bar.flags & libspa::sys::SPA_IO_SEGMENT_BAR_FLAG_VALID != 0 && bar.beat.is_finite()).then_some(bar.beat);
    let in_use = playing || frame != 0 || beat.is_some();
    in_use.then_some(Transport { frame, playing, beat })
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

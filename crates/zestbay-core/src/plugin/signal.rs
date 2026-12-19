use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub const MIDI_PORT: usize = 63;
pub const REPORT_INTERVAL: Duration = Duration::from_millis(250);
const SILENCE: f32 = 1.0e-4;
const HOLD: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PluginSignal {
    pub inputs: u64,
    pub outputs: u64,
    pub inputs_unknown: bool,
}

impl PluginSignal {
    pub fn input(&self, index: usize) -> Option<bool> {
        if self.inputs_unknown { None } else { heard(self.inputs, index) }
    }

    pub fn output(&self, index: usize) -> Option<bool> {
        heard(self.outputs, index)
    }
}

fn heard(mask: u64, index: usize) -> Option<bool> {
    (index <= MIDI_PORT).then(|| mask & (1 << index) != 0)
}

#[derive(Default)]
pub struct SignalSlot {
    inputs: AtomicU64,
    outputs: AtomicU64,
    inputs_unknown: AtomicBool,
    recent: Mutex<VecDeque<(Instant, u64, u64)>>,
}

impl SignalSlot {
    #[inline]
    pub fn hear_input(&self, index: usize, samples: &[f32]) {
        hear(&self.inputs, index, samples);
    }

    #[inline]
    pub fn hear_output(&self, index: usize, samples: &[f32]) {
        hear(&self.outputs, index, samples);
    }

    #[inline]
    pub fn hear_midi(&self, input: bool, output: bool) {
        if input {
            self.inputs.fetch_or(1 << MIDI_PORT, Ordering::Relaxed);
        }
        if output {
            self.outputs.fetch_or(1 << MIDI_PORT, Ordering::Relaxed);
        }
    }

    #[inline]
    pub fn set_inputs_unknown(&self, unknown: bool) {
        self.inputs_unknown.store(unknown, Ordering::Relaxed);
    }

    pub fn read(&self, now: Instant) -> PluginSignal {
        let inputs = self.inputs.swap(0, Ordering::Relaxed);
        let outputs = self.outputs.swap(0, Ordering::Relaxed);
        let mut recent = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        recent.retain(|(t, _, _)| now.duration_since(*t) < HOLD);
        if inputs | outputs != 0 {
            recent.push_back((now, inputs, outputs));
        }
        PluginSignal {
            inputs: recent.iter().fold(0, |all, (_, i, _)| all | i),
            outputs: recent.iter().fold(0, |all, (_, _, o)| all | o),
            inputs_unknown: self.inputs_unknown.load(Ordering::Relaxed),
        }
    }
}

#[inline]
fn hear(mask: &AtomicU64, index: usize, samples: &[f32]) {
    if index >= MIDI_PORT {
        return;
    }
    let bit = 1 << index;
    if mask.load(Ordering::Relaxed) & bit == 0 && samples.iter().any(|s| s.abs() > SILENCE) {
        mask.fetch_or(bit, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ports_with_sound_are_heard() {
        let slot = SignalSlot::default();
        slot.hear_input(0, &[0.0; 64]);
        slot.hear_input(1, &[0.0, -0.2, 0.0]);
        slot.hear_output(0, &[0.00001; 64]);
        slot.hear_midi(true, false);
        let signal = slot.read(Instant::now());
        assert_eq!((signal.input(0), signal.input(1)), (Some(false), Some(true)));
        assert_eq!(signal.output(0), Some(false));
        assert_eq!((signal.input(MIDI_PORT), signal.output(MIDI_PORT)), (Some(true), Some(false)));
        assert_eq!(signal.input(64), None);
    }

    #[test]
    fn short_gaps_do_not_count_as_silence() {
        let slot = SignalSlot::default();
        let start = Instant::now();
        slot.hear_output(0, &[0.5]);
        assert_eq!(slot.read(start).output(0), Some(true));
        assert_eq!(slot.read(start + Duration::from_millis(900)).output(0), Some(true));
        assert_eq!(slot.read(start + Duration::from_millis(1100)).output(0), Some(false));
    }

    #[test]
    fn inputs_of_a_plugin_that_is_off_are_unknown() {
        let slot = SignalSlot::default();
        slot.set_inputs_unknown(true);
        let signal = slot.read(Instant::now());
        assert_eq!((signal.input(0), signal.output(0)), (None, Some(false)));
    }
}

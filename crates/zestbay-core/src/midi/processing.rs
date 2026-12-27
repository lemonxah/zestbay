use std::sync::atomic::{AtomicBool, Ordering};

use super::filter::{ResolvedMappingEntry, ResolvedMappings};
use super::types::{MappingMode, MidiMessageType};

mod controller;
mod learn;
mod output;
mod raw_events;
mod scaling;
mod sequence;

#[cfg(test)]
mod tests;

pub use controller::{handle_midi_message, process_midi_buffer};
pub use learn::LearnFlags;
pub use output::{MidiOutBuffer, MidiOutputs, midi_out_port_names};
pub use raw_events::{chunk_midi_events, extract_midi_events};
pub use zest_host::midi::{MAX_MIDI_EVENTS, MIDI_OUT_CAPACITY, MidiSink, RawMidiEvent};
pub use scaling::*;
pub use sequence::{
    Control, Controls, controls, copy_sequence_bounded, midi_input, pod_in_chunk,
    write_midi_sequence,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RtEvent {
    ParameterChanged {
        instance_id: u64,
        port_index: usize,
        value: f32,
    },
    LearnCaptured {
        channel: u8,
        number: u8,
        message_type: MidiMessageType,
    },
}

#[inline]
fn push_event(events: &mut rtrb::Producer<RtEvent>, event: RtEvent) -> bool {
    events.push(event).is_ok()
}

use super::*;
use super::sequence::{CONTROL_HEADER_SIZE, SEQ_HEADER_SIZE, read_u32};
use crate::midi::types::MidiCcSource;
use crate::plugin::types::*;
use std::sync::Arc;

mod controller;
mod output;
mod raw_events;
mod scaling;
mod sequence;

fn make_entry_typed(
    min: f32,
    max: f32,
    mode: MappingMode,
    is_log: bool,
    message_type: MidiMessageType,
) -> (ResolvedMappingEntry, SharedPortUpdates) {
    let port_updates = Arc::new(PortUpdates {
        control_inputs: vec![PortSlot {
            port_index: 0,
            value: AtomicF32::new(min),
        }],
        control_outputs: Vec::new(),
        atom_outputs: Vec::new(),
        atom_inputs: Vec::new(),
    });
    let entry = ResolvedMappingEntry {
        port_updates: port_updates.clone(),
        port_index: 0,
        instance_id: 1,
        min,
        max,
        mode,
        source: MidiCcSource {
            device_name: "test".to_string(),
            channel: Some(0),
            cc: 1,
            message_type,
        },
        is_logarithmic: is_log,
        is_toggle: mode == MappingMode::Toggle,
        step_count: 0,
    };
    (entry, port_updates)
}

fn make_entry(
    min: f32,
    max: f32,
    mode: MappingMode,
    is_log: bool,
) -> (ResolvedMappingEntry, SharedPortUpdates) {
    make_entry_typed(min, max, mode, is_log, MidiMessageType::Cc)
}

fn build_sequence(events: &[(u32, &[u8])]) -> Vec<u8> {
    let mut v = vec![0u8; 16];
    v[4..8].copy_from_slice(&(libspa::sys::SPA_TYPE_Sequence).to_ne_bytes());
    for (offset, data) in events {
        let start = v.len();
        v.extend_from_slice(&offset.to_ne_bytes());
        v.extend_from_slice(&(libspa::sys::SPA_CONTROL_Midi).to_ne_bytes());
        v.extend_from_slice(&(data.len() as u32).to_ne_bytes());
        v.extend_from_slice(&(libspa::sys::SPA_TYPE_Bytes).to_ne_bytes());
        v.extend_from_slice(data);
        let padded = (v.len() - start + 7) & !7;
        v.resize(start + padded, 0);
    }
    let size = (v.len() - 8) as u32;
    v[0..4].copy_from_slice(&size.to_ne_bytes());
    v
}

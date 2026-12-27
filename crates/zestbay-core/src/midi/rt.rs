use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering};

use super::filter::ResolvedMappings;
use super::processing::{
    LearnFlags, MAX_MIDI_EVENTS, MidiOutputs, MidiProcessingState, MidiSink, RawMidiEvent, RtEvent,
    chunk_midi_events, extract_midi_events, midi_input, process_midi_buffer, write_midi_sequence,
};
use crate::plugin::cpu_stats::PluginTimingSlot;

mod cycle;
mod delay;
mod mapping_swap;

#[cfg(test)]
mod tests;

pub use cycle::{available_frames, block_chunks, pass_through};
pub use delay::MAX_DELAY;
pub use mapping_swap::MappingSwap;

pub use zest_host::processor::MAX_BLOCK;

pub const RT_EVENT_CAPACITY: usize = 1024;

const MAX_CYCLE: usize = 1 << 20;

pub struct FilterShared {
    pub gate: crate::clap::threading::RtGate,
    pub ready: AtomicBool,
    pub graph_rate: AtomicU32,
    pub enabled: AtomicBool,
    pub hold: AtomicBool,
    pub learn: LearnFlags,
    pub mappings: MappingSwap,
}

pub struct FilterPorts {
    pub inputs: Vec<*mut std::ffi::c_void>,
    pub outputs: Vec<*mut std::ffi::c_void>,
    pub midi_in: *mut std::ffi::c_void,
    pub midi_outs: Vec<*mut std::ffi::c_void>,
}

pub fn add_midi_ports(
    ports: &mut FilterPorts,
    display_name: &str,
    plugin_midi_outputs: &[String],
    mut add_port: impl FnMut(libspa::sys::spa_direction, &std::ffi::CString) -> *mut std::ffi::c_void,
) {
    let name = std::ffi::CString::new("midi_in").unwrap();
    ports.midi_in = add_port(libspa::sys::SPA_DIRECTION_INPUT, &name);
    if ports.midi_in.is_null() {
        log::error!("Failed to add MIDI input port for {}", display_name);
    }
    for out_name in super::processing::midi_out_port_names(plugin_midi_outputs) {
        let name = std::ffi::CString::new(out_name.as_str()).unwrap();
        let port = add_port(libspa::sys::SPA_DIRECTION_OUTPUT, &name);
        if port.is_null() {
            log::error!("Failed to add MIDI output port '{}' for {}", out_name, display_name);
        }
        ports.midi_outs.push(port);
    }
}

pub fn new_filter_halves(
    ports: FilterPorts,
    has_midi_in: bool,
    plugin_midi_outs: usize,
    cpu_slot: Arc<PluginTimingSlot>,
    enabled: bool,
    hold: bool,
) -> (FilterMain, FilterRt) {
    let shared = Arc::new(FilterShared {
        gate: crate::clap::threading::RtGate::new(),
        ready: AtomicBool::new(false),
        graph_rate: AtomicU32::new(0),
        enabled: AtomicBool::new(enabled),
        hold: AtomicBool::new(hold),
        learn: LearnFlags::new(),
        mappings: MappingSwap::new(Arc::new(ResolvedMappings::empty())),
    });
    let (producer, consumer) = rtrb::RingBuffer::new(RT_EVENT_CAPACITY);
    let n_in = ports.inputs.len();
    let n_out = ports.outputs.len();
    let (delay_control, delays) = delay::delay_halves(n_in, n_out);

    let main = FilterMain {
        shared: shared.clone(),
        events: RefCell::new(consumer),
        retired: RefCell::new(Vec::new()),
        delays: RefCell::new(delay_control),
        node_id_sent: Cell::new(false),
    };
    let rt = FilterRt {
        shared,
        in_bufs: vec![(std::ptr::null(), 0); n_in],
        out_bufs: vec![(std::ptr::null_mut(), 0); n_out],
        scratch: vec![0.0; (n_in + n_out) * MAX_BLOCK],
        in_slices: Vec::with_capacity(n_in),
        out_slices: Vec::with_capacity(n_out),
        ports,
        has_midi_in,
        cpu_slot,
        midi_outputs: MidiOutputs::new(plugin_midi_outs),
        midi_state: MidiProcessingState::new(),
        events: producer,
        midi_events: [RawMidiEvent::EMPTY; MAX_MIDI_EVENTS],
        chunk_events: [RawMidiEvent::EMPTY; MAX_MIDI_EVENTS],
        last_rate: 0,
        delays,
    };
    (main, rt)
}

pub struct FilterMain {
    pub shared: Arc<FilterShared>,
    events: RefCell<rtrb::Consumer<RtEvent>>,
    retired: RefCell<Vec<(u64, Arc<ResolvedMappings>)>>,
    delays: RefCell<delay::DelayControl>,
    node_id_sent: Cell<bool>,
}

impl FilterMain {
    pub fn graph_rate(&self) -> u32 {
        self.shared.graph_rate.load(Ordering::Relaxed)
    }

    pub fn set_learn_mode(&self, enabled: bool) {
        self.shared.learn.set(enabled);
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.shared.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_enabled(&self) -> bool {
        self.shared.enabled.load(Ordering::Relaxed)
    }

    pub fn set_hold(&self, hold: bool) {
        self.shared.hold.store(hold, Ordering::Relaxed);
    }

    pub fn is_held(&self) -> bool {
        self.shared.hold.load(Ordering::Relaxed)
    }

    pub fn set_delays(&self, inputs: &[u32], outputs: &[u32]) {
        self.delays.borrow_mut().set(inputs, outputs);
    }

    pub fn pause_cycles(&self, timeout: std::time::Duration) -> bool {
        self.shared.gate.suspend(timeout)
    }

    pub fn resume_cycles(&self) {
        self.shared.gate.resume();
    }

    pub fn stop_cycles(&self, timeout: std::time::Duration) -> bool {
        self.shared.gate.close(timeout)
    }

    pub fn update_mappings(&self, mappings: Arc<ResolvedMappings>) {
        let retired = self.shared.mappings.publish(mappings);
        self.retired.borrow_mut().push(retired);
        self.release_retired();
    }

    fn release_retired(&self) {
        let mut retired = self.retired.borrow_mut();
        if retired.is_empty() {
            return;
        }
        let releasable = self.shared.mappings.releasable();
        retired.retain(|(epoch, _)| !releasable(*epoch));
    }

    pub fn drain_events(
        &self,
        event_tx: &std::sync::mpsc::Sender<crate::pipewire::PwEvent>,
        instance_id: u64,
        display_name: &str,
        node_id: impl Fn() -> u32,
    ) {
        use crate::pipewire::{PluginEvent, PwEvent};

        if !self.node_id_sent.get() && self.shared.ready.load(Ordering::Acquire) {
            let id = node_id();
            if id != 0 && id != u32::MAX {
                log::info!(
                    "Plugin filter node ID resolved: instance {} -> pw_node {}",
                    instance_id,
                    id
                );
                let _ = event_tx.send(PwEvent::Plugin(PluginEvent::PluginAdded {
                    instance_id,
                    pw_node_id: id,
                    display_name: display_name.to_string(),
                }));
                self.node_id_sent.set(true);
            }
        }

        let mut events = self.events.borrow_mut();
        while let Ok(ev) = events.pop() {
            let pw_event = match ev {
                RtEvent::ParameterChanged {
                    instance_id,
                    port_index,
                    value,
                } => PluginEvent::ParameterChanged {
                    instance_id,
                    port_index,
                    value,
                },
                RtEvent::LearnCaptured {
                    channel,
                    number,
                    message_type,
                } => PluginEvent::MidiCcReceived {
                    device_name: display_name.to_string(),
                    channel,
                    cc: number,
                    message_type,
                },
            };
            let _ = event_tx.send(PwEvent::Plugin(pw_event));
        }
        drop(events);

        if let Some(time) = crate::tempo::take_graph_change() {
            let _ = event_tx.send(PwEvent::Plugin(PluginEvent::GraphTempo { time }));
        }

        self.release_retired();
        self.delays.borrow_mut().pump();
    }
}

pub struct FilterRt {
    shared: Arc<FilterShared>,
    ports: FilterPorts,
    has_midi_in: bool,
    cpu_slot: Arc<PluginTimingSlot>,
    midi_outputs: MidiOutputs,
    midi_state: MidiProcessingState,
    events: rtrb::Producer<RtEvent>,
    in_bufs: Vec<(*const f32, usize)>,
    out_bufs: Vec<(*mut f32, usize)>,
    scratch: Vec<f32>,
    in_slices: Vec<&'static [f32]>,
    out_slices: Vec<&'static mut [f32]>,
    midi_events: [RawMidiEvent; MAX_MIDI_EVENTS],
    chunk_events: [RawMidiEvent; MAX_MIDI_EVENTS],
    last_rate: u32,
    delays: delay::DelayBank,
}

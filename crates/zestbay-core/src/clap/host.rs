use std::cell::Cell;
use std::ffi::{CStr, CString, c_void};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_MIDI, CLAP_EVENT_MIDI_SYSEX, CLAP_EVENT_NOTE_OFF,
    CLAP_EVENT_NOTE_ON, CLAP_EVENT_PARAM_VALUE, clap_event_header, clap_event_midi,
    clap_event_midi_sysex, clap_event_note, clap_event_param_value, clap_input_events,
    clap_output_events,
};
use clap_sys::ext::params::{
    CLAP_PARAM_RESCAN_ALL, CLAP_PARAM_RESCAN_INFO, CLAP_PARAM_RESCAN_VALUES, clap_host_params,
    clap_param_clear_flags, clap_param_rescan_flags, clap_plugin_params,
};
use clap_sys::ext::latency::{CLAP_EXT_LATENCY, clap_host_latency, clap_plugin_latency};
use clap_sys::ext::state::{clap_host_state, clap_plugin_state};
use clap_sys::host::clap_host;
use clap_sys::id::clap_id;
use clap_sys::plugin::clap_plugin;
use clap_sys::stream::{clap_istream, clap_ostream};

use super::threading::{self, RtGate};
use crate::plugin::filter::RtZone;
use crate::plugin::types::*;

mod callbacks;
mod events;
mod library;
mod lifecycle;
mod params;
mod ports;
mod process;
mod setup;
mod state;

use callbacks::*;
use events::*;
use library::*;
use params::*;
use ports::*;
use state::*;

pub const MAX_BLOCK: usize = 8192;
const MAX_MIDI_EVENTS: usize = 512;
const RT_IDLE_BEFORE_FLUSH: Duration = Duration::from_millis(500);

pub(crate) struct HostData {
    pub plugin: *const clap_plugin,
    callback_requested: AtomicBool,
    restart_requested: AtomicBool,
    flush_requested: AtomicBool,
    rescan_flags: AtomicU32,
    latency_changed: AtomicBool,
}

pub struct ClapPluginInstance {
    plugin: *const clap_plugin,
    _host_box: Box<clap_host>,
    host_data: Box<HostData>,

    pub display_name: String,

    pub audio_input_channels: usize,
    pub audio_output_channels: usize,

    pub has_midi_in: bool,
    pub midi_output_names: Vec<String>,

    input_port_channels: Vec<usize>,
    output_port_channels: Vec<usize>,

    pub params: Vec<ClapParam>,
    id_index: Vec<(clap_id, usize)>,
    cookies: Vec<AtomicPtr<c_void>>,
    params_ext: *const clap_plugin_params,
    state_ext: *const clap_plugin_state,

    pub port_updates: SharedPortUpdates,

    bypassed: AtomicBool,
    pub sample_rate: f64,
    activated: Cell<bool>,
    parked: Cell<bool>,
    latency: Cell<Option<u32>>,

    gate: RtGate,
    process_count: AtomicU64,
    host_param_dirty: AtomicBool,
    last_seen_process_count: Cell<u64>,
    last_process_change: Cell<Instant>,

    rt: RtZone<RtState>,

    _library: ClapLibrary,
}

struct RtState {
    started: bool,
    last_applied: Vec<f64>,
    param_events: Vec<clap_event_param_value>,
    midi_events: Vec<clap_event_midi>,
    in_ptrs: Vec<*mut f32>,
    out_ptrs: Vec<*mut f32>,
    in_bufs: Vec<clap_audio_buffer>,
    out_bufs: Vec<clap_audio_buffer>,
    silence: Vec<f32>,
    scratch: Vec<f32>,
}

impl RtState {
    fn new(input_ports: &[usize], output_ports: &[usize], last_applied: Vec<f64>) -> Self {
        let n_in: usize = input_ports.iter().sum();
        let n_out: usize = output_ports.iter().sum();
        let mut rt = Self {
            started: false,
            param_events: Vec::with_capacity(last_applied.len()),
            last_applied,
            midi_events: Vec::with_capacity(MAX_MIDI_EVENTS),
            in_ptrs: vec![std::ptr::null_mut(); n_in],
            out_ptrs: vec![std::ptr::null_mut(); n_out],
            in_bufs: Vec::with_capacity(input_ports.len()),
            out_bufs: Vec::with_capacity(output_ports.len()),
            silence: vec![0.0; MAX_BLOCK],
            scratch: vec![0.0; MAX_BLOCK],
        };
        let mut off = 0;
        for &ch in input_ports {
            rt.in_bufs.push(audio_buffer(unsafe { rt.in_ptrs.as_mut_ptr().add(off) }, ch));
            off += ch;
        }
        let mut off = 0;
        for &ch in output_ports {
            rt.out_bufs.push(audio_buffer(unsafe { rt.out_ptrs.as_mut_ptr().add(off) }, ch));
            off += ch;
        }
        rt
    }
}

fn audio_buffer(data32: *mut *mut f32, channels: usize) -> clap_audio_buffer {
    clap_audio_buffer {
        data32,
        data64: std::ptr::null_mut(),
        channel_count: channels as u32,
        latency: 0,
        constant_mask: 0,
    }
}

#[derive(Debug, Clone)]
pub struct ClapParam {
    pub id: u32,
    pub port_index: usize,
    pub name: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub is_toggle: bool,
    pub step_count: u32,
}

unsafe impl Send for ClapPluginInstance {}

unsafe fn get_plugin_ext<T>(plugin: *const clap_plugin, id: &CStr) -> *const T {
    unsafe {
        match (*plugin).get_extension {
            Some(get_ext) => get_ext(plugin, id.as_ptr()) as *const T,
            None => std::ptr::null(),
        }
    }
}

impl ClapPluginInstance {
    pub fn plugin_ptr(&self) -> *const clap_plugin {
        self.plugin
    }

    pub fn set_bypassed(&self, bypassed: bool) {
        self.bypassed.store(bypassed, Ordering::Relaxed);
    }

    pub fn latency(&self) -> u32 {
        if !self.activated.get() {
            return 0;
        }
        if !self.host_data.latency_changed.swap(false, Ordering::AcqRel)
            && let Some(samples) = self.latency.get()
        {
            return samples;
        }
        let ext: *const clap_plugin_latency = unsafe { get_plugin_ext(self.plugin, CLAP_EXT_LATENCY) };
        let get = (!ext.is_null()).then(|| unsafe { (*ext).get }).flatten();
        let samples = get.map_or(0, |get| unsafe { get(self.plugin) });
        self.latency.set(Some(samples));
        samples
    }

    pub fn is_bypassed(&self) -> bool {
        self.bypassed.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rt_buffers_point_into_flat_channel_arrays() {
        let rt = RtState::new(&[2, 1], &[2], Vec::new());
        assert_eq!(rt.in_bufs.len(), 2);
        assert_eq!(rt.in_bufs[0].channel_count, 2);
        assert_eq!(rt.in_bufs[1].data32, unsafe { rt.in_ptrs.as_ptr().add(2) as *mut _ });
        assert_eq!(rt.out_bufs[0].data32, rt.out_ptrs.as_ptr() as *mut _);
        assert_eq!(rt.silence.len(), MAX_BLOCK);
    }
}

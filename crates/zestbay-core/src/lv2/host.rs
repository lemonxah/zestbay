use std::collections::HashMap;
use std::ffi::c_void;
use std::os::raw::c_char;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use super::log::{Lv2LogSetup, RtScope};
use super::options::{Lv2OptionsSetup, MAX_BLOCK_LENGTH, SEQUENCE_SIZE};
use super::state::{LV2_State_Interface, Lv2StatePathSetup, StateEntry, LV2_STATE__INTERFACE};
use super::types::*;
use super::urid::UridMapper;
use super::worker::{LV2_Worker_Interface, Lv2Worker, Lv2WorkerSetup, LV2_WORKER_INTERFACE_URI};

mod atom;
mod extensions;
mod features;
mod instantiate;
mod params;
mod ports;
mod position;
mod process;
mod state;

pub use atom::AtomBuf;

use atom::*;
use extensions::*;
use features::*;
use ports::*;

static NEXT_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

fn next_instance_id() -> PluginInstanceId {
    NEXT_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)
}

static HANDLE_SAMPLE_RATES: OnceLock<Mutex<HashMap<usize, f64>>> = OnceLock::new();

fn handle_sample_rates() -> &'static Mutex<HashMap<usize, f64>> {
    HANDLE_SAMPLE_RATES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn sample_rate_for_handle(handle: *mut c_void) -> Option<f64> {
    if handle.is_null() {
        return None;
    }
    handle_sample_rates()
        .lock()
        .ok()?
        .get(&(handle as usize))
        .copied()
}

const ATOM_BUF_SIZE: usize = SEQUENCE_SIZE;
const DUMMY_PORT_BYTES: usize = 64 * 1024;
const MAX_BLOCK: usize = MAX_BLOCK_LENGTH as usize;

const ATOM_SEQUENCE_URI: &str = "http://lv2plug.in/ns/ext/atom#Sequence";
const ATOM_CHUNK_URI: &str = "http://lv2plug.in/ns/ext/atom#Chunk";
const MIDI_EVENT_URI: &str = "http://lv2plug.in/ns/ext/midi#MidiEvent";

struct Lv2Rt {
    instance: lilv::instance::ActiveInstance,
    worker: Option<Lv2Worker>,
    control_in_mem: Box<[f32]>,
    control_out_mem: Box<[f32]>,
    dummy_audio_in: Box<[f32]>,
    dummy_audio_out: Box<[f32]>,
    atom_in_bufs: Vec<AtomBuf>,
    atom_out_bufs: Vec<AtomBuf>,
    position_buf: [u8; position::POSITION_EVENT_LEN],
}

pub struct Lv2PluginInstance {
    #[allow(dead_code)]
    pub id: PluginInstanceId,
    rt: crate::plugin::filter::RtZone<Lv2Rt>,
    _unused_worker_setup: Option<Lv2WorkerSetup>,
    _lilv_plugin: lilv::plugin::Plugin,
    _urid_map: Box<lv2_raw::urid::LV2UridMap>,
    _urid_unmap: Box<super::urid::LV2UridUnmap>,
    _log_setup: Lv2LogSetup,
    _options_setup: Lv2OptionsSetup,
    state_path_setup: Lv2StatePathSetup,
    _host_features: Box<HostFeatureData>,
    _dummy_ports: Vec<Box<[u64]>>,
    pub plugin_uri: String,
    #[allow(dead_code)]
    pub display_name: String,
    pub audio_input_indices: Vec<usize>,
    pub audio_output_indices: Vec<usize>,
    pub control_inputs: Vec<ControlPort>,
    pub control_outputs: Vec<ControlPort>,
    pub midi_output_names: Vec<String>,
    midi_out_slots: Vec<usize>,
    latency_slot: Option<usize>,
    pub port_updates: SharedPortUpdates,
    atom_sequence_urid: u32,
    atom_chunk_urid: u32,
    midi_event_urid: u32,
    position: position::PositionWriter,
    position_ports: Box<[bool]>,
    sends_position: bool,
    time_controls: Box<[(usize, position::TimeControl)]>,
    bypassed: AtomicBool,
    pub sample_rate: f64,
    state_iface: Option<std::ptr::NonNull<LV2_State_Interface>>,
    lv2_handle: *mut c_void,
    extension_data_fn: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
    urid_mapper: Arc<UridMapper>,
}

#[derive(Debug, Clone)]
pub struct ControlPort {
    pub index: usize,
    pub symbol: String,
    pub name: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub is_toggle: bool,
    pub step_count: u32,
    pub is_logarithmic: bool,
}

impl Lv2PluginInstance {
    pub fn reset_state(&self) {
        let rt = unsafe { &*self.rt.get() };
        let instance = rt.instance.instance();
        let Some(desc) = instance.descriptor() else { return };
        let handle = instance.handle();
        if let Some(deactivate) = desc.deactivate {
            deactivate(handle);
        }
        if let Some(activate) = desc.activate {
            activate(handle);
        }
    }

    pub fn latency(&self) -> u32 {
        match self.latency_slot {
            Some(k) => samples_from_port(self.port_updates.control_outputs[k].value.load()),
            None => 0,
        }
    }

    pub fn lv2_handle_ptr(&self) -> *mut c_void {
        self.lv2_handle
    }

    pub fn extension_data_fn(
        &self,
    ) -> Option<unsafe extern "C" fn(*const c_char) -> *const c_void> {
        self.extension_data_fn
    }
}

impl Drop for Lv2PluginInstance {
    fn drop(&mut self) {
        if let Some(worker) = self.rt.get_mut().worker.as_mut() {
            worker.stop();
        }
        if let Ok(mut rates) = handle_sample_rates().lock() {
            rates.remove(&(self.lv2_handle as usize));
        }
    }
}

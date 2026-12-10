use std::cell::Cell;
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;

use super::com_host::{
    HostApplication, HostComponentHandler, Vst3SharedParams, new_host_application,
    new_host_component_handler,
};
use crate::clap::threading::{self, RtGate};
use crate::plugin::filter::RtZone;
use crate::plugin::types::*;

mod buses;
mod event_list;
mod input_param_changes;
mod instantiate;
mod library;
mod lifecycle;
mod midi_map;
mod output_param_changes;
mod params;
mod process;
mod state;
mod string128;

use buses::*;
use event_list::*;
use input_param_changes::*;
use library::*;
use midi_map::*;
use output_param_changes::*;
use params::*;
use process::*;
use state::*;
use string128::*;

const K_AUDIO: i32 = vst3::Steinberg::Vst::MediaTypes_::kAudio as i32;
const K_EVENT: i32 = vst3::Steinberg::Vst::MediaTypes_::kEvent as i32;
const K_INPUT: i32 = vst3::Steinberg::Vst::BusDirections_::kInput as i32;
const K_OUTPUT: i32 = vst3::Steinberg::Vst::BusDirections_::kOutput as i32;

pub const MAX_BLOCK: usize = 8192;

#[derive(Debug, Clone)]
pub struct Vst3Param {
    pub id: u32,
    pub port_index: usize,
    pub name: String,
    pub default: f64,
    #[allow(dead_code)]
    pub is_bypass: bool,
    pub is_toggle: bool,
    pub step_count: u32,
}

pub struct Vst3PluginInstance {
    component: vst3::ComPtr<IComponent>,
    processor: vst3::ComPtr<IAudioProcessor>,
    controller: Option<vst3::ComPtr<IEditController>>,
    single_component: bool,
    connection: Option<(vst3::ComPtr<IConnectionPoint>, vst3::ComPtr<IConnectionPoint>)>,

    pub plugin_id: String,
    pub display_name: String,

    pub audio_input_channels: usize,
    pub audio_output_channels: usize,

    pub has_midi_in: bool,
    pub midi_output_names: Vec<String>,

    input_bus_channels: Vec<usize>,
    output_bus_channels: Vec<usize>,

    pub params: Vec<Vst3Param>,
    #[allow(dead_code)]
    bypass_param_id: Option<u32>,

    pub port_updates: SharedPortUpdates,
    shared: Arc<Vst3SharedParams>,

    bypassed: AtomicBool,
    pub sample_rate: f64,
    active: AtomicBool,
    processing: Cell<bool>,
    needs_restart: Cell<bool>,
    parked: Cell<bool>,
    latency: Cell<Option<u32>>,

    gate: RtGate,
    rt: RtZone<RtState>,

    host_app: *mut HostApplication,
    component_handler: *mut HostComponentHandler,

    _library: Vst3Library,
}

unsafe impl Send for Vst3PluginInstance {}

impl Vst3PluginInstance {
    pub fn controller_ptr(&self) -> *mut IEditController {
        match self.controller {
            Some(ref ec) => ec.as_ptr(),
            None => std::ptr::null_mut(),
        }
    }

    pub fn set_bypassed(&self, bypassed: bool) {
        self.bypassed.store(bypassed, Ordering::Relaxed);
    }

    pub fn latency(&self) -> u32 {
        if self.parked.get() {
            return 0;
        }
        self.latency.get().unwrap_or_else(|| {
            let samples = unsafe { self.processor.getLatencySamples() };
            self.latency.set(Some(samples));
            samples
        })
    }

    pub fn is_bypassed(&self) -> bool {
        self.bypassed.load(Ordering::Relaxed)
    }
}

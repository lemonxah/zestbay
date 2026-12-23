use std::cell::{Cell, UnsafeCell};
use std::ffi::{CStr, CString, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use super::abi::{self, eff, *};
use crate::clap::threading::{self, RtGate};
use crate::midi::processing::{MAX_MIDI_EVENTS, RawMidiEvent};
use crate::midi::rt::MAX_BLOCK;
use crate::plugin::types::*;

mod callback;
mod effect;
mod params;
mod process;
mod state;

pub(super) use effect::LoadedEffect;
use process::AudioState;
use state::restore_state;

const RT_IDLE_BEFORE_FLUSH: Duration = Duration::from_millis(500);

thread_local! {
    static CONSTRUCTING: Cell<*const HostData> = const { Cell::new(std::ptr::null()) };
}

pub(super) struct HostData {
    sample_rate: f64,
    current_id: i32,
    directory: CString,
    slots: OnceLock<SharedPortUpdates>,
    applied: OnceLock<Vec<AtomicF32>>,
    restart: AtomicBool,
    refresh: AtomicBool,
    pub resize: AtomicU64,
    position: AtomicU64,
    time: SharedTime,
}

pub(super) struct SharedTime {
    frame: AtomicU64,
    bpm: AtomicU64,
    signature: AtomicU32,
    playing: AtomicBool,
    quarter_offset: AtomicU64,
}

impl SharedTime {
    fn new() -> Self {
        let time = Self {
            frame: AtomicU64::new(0),
            bpm: AtomicU64::new(0),
            signature: AtomicU32::new(0),
            playing: AtomicBool::new(true),
            quarter_offset: AtomicU64::new(0),
        };
        time.store(&crate::tempo::BlockTime::default());
        time
    }

    fn store(&self, time: &crate::tempo::BlockTime) {
        self.frame.store(time.frame, Ordering::Relaxed);
        self.bpm.store(time.bpm.to_bits(), Ordering::Relaxed);
        self.signature.store(
            (time.beats_per_bar << 16) | (time.beat_unit & 0xffff),
            Ordering::Relaxed,
        );
        self.playing.store(time.playing, Ordering::Relaxed);
        self.quarter_offset.store(time.quarter_offset.to_bits(), Ordering::Relaxed);
    }

    fn load(&self, sample_rate: f64) -> crate::tempo::BlockTime {
        let signature = self.signature.load(Ordering::Relaxed);
        crate::tempo::BlockTime {
            playing: self.playing.load(Ordering::Relaxed),
            quarter_offset: f64::from_bits(self.quarter_offset.load(Ordering::Relaxed)),
            ..crate::tempo::BlockTime::at(
                self.frame.load(Ordering::Relaxed),
                sample_rate,
                crate::tempo::Meter {
                    bpm: f64::from_bits(self.bpm.load(Ordering::Relaxed)),
                    beats_per_bar: signature >> 16,
                    beat_unit: signature & 0xffff,
                },
            )
        }
    }
}

#[derive(Clone)]
pub struct Vst2Param {
    pub port_index: usize,
    pub name: String,
    pub default: f32,
    pub is_toggle: bool,
    pub step_count: u32,
}

pub struct Vst2PluginInstance {
    loaded: LoadedEffect,
    pub display_name: String,
    pub audio_input_channels: usize,
    pub audio_output_channels: usize,
    pub has_midi_in: bool,
    pub params: Vec<Vst2Param>,
    pub port_updates: SharedPortUpdates,
    pub sample_rate: f64,
    gate: RtGate,
    bypassed: AtomicBool,
    params_dirty: AtomicBool,
    parked: Cell<bool>,
    seen_position: Cell<u64>,
    position_moved: Cell<Instant>,
    audio: UnsafeCell<AudioState>,
}

impl Vst2PluginInstance {
    /// # Safety
    /// Loads and runs foreign plugin code. Call only from the main thread, and only with a path to a plugin library that is safe to load into this process.
    pub unsafe fn new(
        library_path: &str,
        plugin_id: &str,
        info: &PluginInfo,
        sample_rate: f64,
        state: Option<&[u8]>,
    ) -> Option<Self> {
        threading::set_main_thread();
        let id = super::scanner::parse_id(plugin_id)?;
        if !sample_rate.is_finite() || sample_rate <= 0.0 {
            return None;
        }
        let loaded = unsafe { LoadedEffect::open(Path::new(library_path), id, sample_rate) }?;
        if unsafe { (*loaded.raw).unique_id != id } || !loaded.can_process() {
            return None;
        }
        let params = restored_parameters(&loaded, info, state)?;
        let port_updates = bind_port_updates(&loaded, &params);
        let inputs = unsafe { (*loaded.raw).num_inputs as usize };
        let outputs = unsafe { (*loaded.raw).num_outputs as usize };
        let has_midi_in = loaded.accepts_midi();
        loaded.host.restart.store(false, Ordering::Release);
        unsafe {
            command(loaded.raw, eff::MAINS, 1);
            command(loaded.raw, eff::START, 0);
        }
        Some(Self {
            loaded,
            display_name: info.name.clone(),
            audio_input_channels: inputs,
            audio_output_channels: outputs,
            has_midi_in,
            params,
            port_updates,
            sample_rate,
            gate: RtGate::new(),
            bypassed: AtomicBool::new(false),
            params_dirty: AtomicBool::new(false),
            parked: Cell::new(false),
            seen_position: Cell::new(0),
            position_moved: Cell::new(
                Instant::now()
                    .checked_sub(RT_IDLE_BEFORE_FLUSH)
                    .unwrap_or_else(Instant::now),
            ),
            audio: UnsafeCell::new(AudioState::new(inputs, outputs)),
        })
    }

    pub fn effect_ptr(&self) -> *mut Effect {
        self.loaded.raw
    }

    pub fn latency(&self) -> u32 {
        unsafe { (*self.loaded.raw).initial_delay }.max(0) as u32
    }

    pub fn set_bypassed(&self, bypassed: bool) {
        self.bypassed.store(bypassed, Ordering::Relaxed);
    }
    #[inline]
    pub fn is_bypassed(&self) -> bool {
        self.bypassed.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn needs_restart(&self) -> bool {
        self.loaded.host.restart.load(Ordering::Acquire)
    }
    pub fn is_parked(&self) -> bool {
        self.parked.get()
    }

    pub fn reset_state(&self) {
        if self.parked.get() {
            return;
        }
        let raw = self.loaded.raw;
        unsafe {
            command(raw, eff::STOP, 0);
            command(raw, eff::MAINS, 0);
            command(raw, eff::MAINS, 1);
            command(raw, eff::START, 0);
        }
    }

    pub fn restart(&self) -> bool {
        if self.parked.get() {
            return false;
        }
        if !self.gate.suspend(Duration::from_secs(1)) {
            return true;
        }
        self.loaded.host.restart.store(false, Ordering::Release);
        let raw = self.loaded.raw;
        unsafe {
            command(raw, eff::STOP, 0);
            command(raw, eff::MAINS, 0);
            if !self.loaded.valid_counts()
                || (*raw).num_inputs as usize != self.audio_input_channels
                || (*raw).num_outputs as usize != self.audio_output_channels
                || (*raw).num_params as usize != self.params.len()
            {
                self.parked.set(true);
                return false;
            }
            command(raw, eff::MAINS, 1);
            command(raw, eff::START, 0);
        }
        self.gate.resume();
        true
    }
}

fn restored_parameters(
    loaded: &LoadedEffect,
    info: &PluginInfo,
    state: Option<&[u8]>,
) -> Option<Vec<Vst2Param>> {
    let defaults = loaded.parameters();
    if let Some(blob) = state
        && !restore_state(loaded, blob)
    {
        log::warn!(
            "VST2: saved state for '{}' could not be restored; not loading it",
            info.name
        );
        return None;
    }
    if !loaded.valid_counts() {
        return None;
    }
    let mut params = loaded.parameters();
    for (p, default) in params.iter_mut().zip(&defaults) {
        p.default = default.default;
    }
    Some(params)
}

fn bind_port_updates(loaded: &LoadedEffect, params: &[Vst2Param]) -> SharedPortUpdates {
    let values: Vec<f32> = (0..params.len())
        .map(|i| loaded.parameter(i as i32))
        .collect();
    let port_updates = Arc::new(PortUpdates {
        control_inputs: values
            .iter()
            .enumerate()
            .map(|(i, v)| PortSlot {
                port_index: i,
                value: AtomicF32::new(*v),
            })
            .collect(),
        control_outputs: Vec::new(),
        atom_inputs: Vec::new(),
        atom_outputs: Vec::new(),
    });
    let _ = loaded
        .host
        .applied
        .set(values.iter().map(|v| AtomicF32::new(*v)).collect());
    let _ = loaded.host.slots.set(port_updates.clone());
    port_updates
}

impl Drop for Vst2PluginInstance {
    fn drop(&mut self) {
        super::ui::force_close_for_plugin(self.loaded.raw);
        unsafe {
            command(self.loaded.raw, eff::STOP, 0);
            command(self.loaded.raw, eff::MAINS, 0);
        }
    }
}

pub(super) unsafe fn host_data(effect: *mut Effect) -> &'static HostData {
    unsafe { &*((*effect).reserved1 as *const HostData) }
}

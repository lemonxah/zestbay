use std::cell::UnsafeCell;
use std::ffi::CString;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use pipewire::core::CoreRc;

use crate::midi::filter::ResolvedMappings;
use crate::midi::rt::{
    FilterMain, FilterPorts, FilterRt, FilterShared, add_midi_ports, new_filter_halves,
};
use crate::plugin::cpu_stats::global_cpu_tracker;
use crate::plugin::types::PluginInstanceId;

mod create;

const TEARDOWN_WAIT: Duration = Duration::from_secs(2);

pub struct RtZone<T>(UnsafeCell<T>);

impl<T> RtZone<T> {
    pub fn new(value: T) -> Self {
        Self(UnsafeCell::new(value))
    }

    pub fn get(&self) -> *mut T {
        self.0.get()
    }

    pub fn get_mut(&mut self) -> &mut T {
        self.0.get_mut()
    }
}

pub trait FilterProcessor {
    const FORMAT: &'static str;

    /// # Safety
    /// `instance` must point to a live instance of `Self`, and this must be called only from that instance's audio thread.
    unsafe fn process_cycle(
        instance: *const Self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        samples: usize,
        midi: &[crate::midi::processing::RawMidiEvent],
        midi_out: &mut crate::midi::processing::MidiSink,
        time: &crate::tempo::BlockTime,
    ) -> u64;

    fn reset(&self);
}

pub struct FilterNode<P: FilterProcessor> {
    filter: *mut pipewire::sys::pw_filter,
    _hook: Box<libspa::sys::spa_hook>,
    _events: Box<pipewire::sys::pw_filter_events>,
    _user_data: *mut FilterData<P>,
    _core: CoreRc,
    _instance: Rc<P>,
    main: FilterMain,
    pub instance_id: PluginInstanceId,
    pub display_name: String,
}

pub struct FilterConfig {
    pub instance_id: PluginInstanceId,
    pub display_name: String,
    pub audio_inputs: usize,
    pub audio_outputs: usize,
    pub has_midi_in: bool,
    pub midi_outputs: Vec<String>,
    pub midi_ports: bool,
    pub enabled: bool,
    pub hold: bool,
}

#[repr(C)]
struct PortData {
    index: u32,
}

struct FilterData<P> {
    shared: Arc<FilterShared>,
    rt: UnsafeCell<FilterRt>,
    instance_ptr: *const P,
}

impl<P: FilterProcessor> FilterNode<P> {
    pub fn node_id(&self) -> u32 {
        if self.filter.is_null() {
            return 0;
        }
        unsafe { pipewire::sys::pw_filter_get_node_id(self.filter) }
    }

    pub fn graph_rate(&self) -> u32 {
        self.main.graph_rate()
    }

    pub fn drain_events(&self, event_tx: &std::sync::mpsc::Sender<crate::pipewire::PwEvent>) {
        self.main
            .drain_events(event_tx, self.instance_id, &self.display_name, || {
                self.node_id()
            });
    }

    pub fn update_mappings(&self, mappings: Arc<ResolvedMappings>) {
        self.main.update_mappings(mappings);
    }

    pub fn set_learn_mode(&self, enabled: bool) {
        self.main.set_learn_mode(enabled);
    }

    pub fn set_enabled(&self, enabled: bool) {
        if enabled && !self.main.is_enabled() && self.main.pause_cycles(std::time::Duration::from_secs(1)) {
            self._instance.reset();
            self.main.resume_cycles();
        }
        self.main.set_enabled(enabled);
    }

    pub fn is_enabled(&self) -> bool {
        self.main.is_enabled()
    }

    pub fn set_delays(&self, inputs: &[u32], outputs: &[u32]) {
        self.main.set_delays(inputs, outputs);
    }

    pub fn announce_latency(&self, samples: u32) {
        let Some(bytes) = crate::pipewire::process_latency_pod(samples) else {
            return;
        };
        let Some(pod) = libspa::pod::Pod::from_bytes(&bytes) else {
            return;
        };
        let mut params = [pod.as_raw_ptr().cast_const()];
        unsafe {
            pipewire::sys::pw_filter_update_params(
                self.filter,
                std::ptr::null_mut(),
                params.as_mut_ptr(),
                1,
            );
        }
    }

    pub fn update_node_properties(&self, props: &[(String, String)]) {
        if self.filter.is_null() || props.is_empty() {
            return;
        }
        unsafe {
            let p = pipewire::sys::pw_properties_new(std::ptr::null::<std::os::raw::c_char>());
            if p.is_null() {
                return;
            }
            for (key, value) in props {
                let (Ok(key), Ok(value)) = (CString::new(key.as_str()), CString::new(value.as_str())) else {
                    continue;
                };
                pipewire::sys::pw_properties_set(p, key.as_ptr(), value.as_ptr());
            }
            pipewire::sys::pw_filter_update_properties(self.filter, std::ptr::null_mut(), &(*p).dict);
            pipewire::sys::pw_properties_free(p);
        }
    }

    pub fn set_hold(&self, hold: bool) {
        self.main.set_hold(hold);
    }

    pub fn is_held(&self) -> bool {
        self.main.is_held()
    }
}

impl<P: FilterProcessor> Drop for FilterNode<P> {
    fn drop(&mut self) {
        global_cpu_tracker().unregister(self.instance_id);

        if !self.main.stop_cycles(TEARDOWN_WAIT) {
            log::error!(
                "{} is still inside an audio cycle after {}s; waiting for PipeWire to stop it",
                self.display_name,
                TEARDOWN_WAIT.as_secs()
            );
        }

        if !self.filter.is_null() {
            unsafe {
                pipewire::sys::pw_filter_destroy(self.filter);
            }
            self.filter = std::ptr::null_mut();
        }

        if !self._user_data.is_null() {
            unsafe {
                drop(Box::from_raw(self._user_data));
            }
            self._user_data = std::ptr::null_mut();
        }
    }
}

unsafe extern "C" fn on_state_changed<P: FilterProcessor>(
    data: *mut std::ffi::c_void,
    _old: pipewire::sys::pw_filter_state,
    state: pipewire::sys::pw_filter_state,
    error: *const std::os::raw::c_char,
) {
    let state_str = match state {
        pipewire::sys::pw_filter_state_PW_FILTER_STATE_ERROR => "Error",
        pipewire::sys::pw_filter_state_PW_FILTER_STATE_UNCONNECTED => "Unconnected",
        pipewire::sys::pw_filter_state_PW_FILTER_STATE_CONNECTING => "Connecting",
        pipewire::sys::pw_filter_state_PW_FILTER_STATE_PAUSED => "Paused",
        pipewire::sys::pw_filter_state_PW_FILTER_STATE_STREAMING => "Streaming",
        _ => "Unknown",
    };
    if !error.is_null() {
        let err = unsafe { std::ffi::CStr::from_ptr(error) }.to_string_lossy();
        log::info!("{} filter state: {} ({})", P::FORMAT, state_str, err);
    } else {
        log::info!("{} filter state: {}", P::FORMAT, state_str);
    }

    if state == pipewire::sys::pw_filter_state_PW_FILTER_STATE_PAUSED
        || state == pipewire::sys::pw_filter_state_PW_FILTER_STATE_STREAMING
    {
        let fd = data as *const FilterData<P>;
        let shared = unsafe { &(*fd).shared };
        shared
            .ready
            .store(true, std::sync::atomic::Ordering::Release);
    }
}

unsafe extern "C" fn on_process<P: FilterProcessor>(
    data: *mut std::ffi::c_void,
    position: *mut libspa::sys::spa_io_position,
) {
    unsafe {
        let fd = &*(data as *const FilterData<P>);
        let rt = &mut *fd.rt.get();
        let instance_ptr = fd.instance_ptr;

        rt.run_cycle(
            position,
            |inputs, outputs, n_samples, midi_events, midi_out, time| {
                P::process_cycle(
                    instance_ptr,
                    inputs,
                    outputs,
                    n_samples,
                    midi_events,
                    midi_out,
                    time,
                )
            },
        );
    }
}

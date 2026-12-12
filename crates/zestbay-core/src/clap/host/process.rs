use clap_sys::events::{
    CLAP_EVENT_TRANSPORT, CLAP_TRANSPORT_HAS_BEATS_TIMELINE, CLAP_TRANSPORT_HAS_SECONDS_TIMELINE,
    CLAP_TRANSPORT_HAS_TEMPO, CLAP_TRANSPORT_HAS_TIME_SIGNATURE, clap_event_transport,
};

use super::*;

static STOPPED_TRANSPORT: clap_event_transport = clap_event_transport {
    header: clap_event_header {
        size: std::mem::size_of::<clap_event_transport>() as u32,
        time: 0,
        space_id: CLAP_CORE_EVENT_SPACE_ID,
        type_: CLAP_EVENT_TRANSPORT,
        flags: 0,
    },
    flags: CLAP_TRANSPORT_HAS_TEMPO
        | CLAP_TRANSPORT_HAS_BEATS_TIMELINE
        | CLAP_TRANSPORT_HAS_SECONDS_TIMELINE
        | CLAP_TRANSPORT_HAS_TIME_SIGNATURE,
    song_pos_beats: 0,
    song_pos_seconds: 0,
    tempo: 120.0,
    tempo_inc: 0.0,
    loop_start_beats: 0,
    loop_end_beats: 0,
    loop_start_seconds: 0,
    loop_end_seconds: 0,
    bar_start: 0,
    bar_number: 0,
    tsig_num: 4,
    tsig_denom: 4,
};

impl ClapPluginInstance {
    /// # Safety
    /// Call only from the audio thread that owns this instance, never from two threads at once, and only while the instance is alive.
    pub unsafe fn process(
        &self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        sample_count: usize,
        midi_events: &[crate::midi::processing::RawMidiEvent],
        midi_out: &mut crate::midi::processing::MidiSink,
    ) {
        threading::mark_audio_thread();
        let n = sample_count.min(MAX_BLOCK);
        if n == 0 {
            return;
        }
        if !self.gate.enter() {
            threading::passthrough(inputs, outputs, n);
            midi_out.thru(midi_events);
            return;
        }
        self.process_count.fetch_add(1, Ordering::Relaxed);
        self.host_data.flush_requested.store(false, Ordering::Relaxed);

        let bypassed = self.bypassed.load(Ordering::Relaxed);
        let sink: *mut crate::midi::processing::MidiSink = if bypassed {
            std::ptr::null_mut()
        } else {
            midi_out
        };
        let ran = unsafe { self.process_locked(inputs, outputs, n, midi_events, sink) };
        if !ran || bypassed {
            threading::passthrough(inputs, outputs, n);
            midi_out.thru(midi_events);
        }
        self.gate.leave();
    }

    unsafe fn process_locked(
        &self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        n: usize,
        midi_events: &[crate::midi::processing::RawMidiEvent],
        midi_out: *mut crate::midi::processing::MidiSink,
    ) -> bool {
        unsafe {
            let plugin = self.plugin;
            let plugin_ref = &*plugin;
            let rt = &mut *self.rt.get();
            let Self {
                params,
                id_index,
                cookies,
                port_updates,
                ..
            } = self;

            if !ensure_started(plugin, rt) {
                return false;
            }

            collect_param_events(params, cookies, &port_updates.control_inputs, rt);
            collect_midi_events(midi_events, n, rt);
            bind_audio_buffers(inputs, outputs, n, rt);

            let in_data = InputEvents {
                params: &rt.param_events,
                midi: &rt.midi_events,
            };
            let in_events = in_data.as_clap();
            let out_ctx = OutputEvents {
                id_index,
                slots: &port_updates.control_inputs,
                last_applied: rt.last_applied.as_mut_ptr(),
                midi: midi_out,
            };
            let out_events = out_ctx.as_clap();

            let process = clap_sys::process::clap_process {
                steady_time: -1,
                frames_count: n as u32,
                transport: &STOPPED_TRANSPORT,
                audio_inputs: if rt.in_bufs.is_empty() {
                    std::ptr::null()
                } else {
                    rt.in_bufs.as_ptr()
                },
                audio_outputs: if rt.out_bufs.is_empty() {
                    std::ptr::null_mut()
                } else {
                    rt.out_bufs.as_mut_ptr()
                },
                audio_inputs_count: rt.in_bufs.len() as u32,
                audio_outputs_count: rt.out_bufs.len() as u32,
                in_events: &in_events,
                out_events: &out_events,
            };

            if let Some(process_fn) = plugin_ref.process {
                process_fn(plugin, &process);
            }
            true
        }
    }
}

#[inline]
unsafe fn ensure_started(plugin: *const clap_plugin, rt: &mut RtState) -> bool {
    unsafe {
        let plugin_ref = &*plugin;
        if !rt.started {
            let ok = match plugin_ref.start_processing {
                Some(start) => start(plugin),
                None => true,
            };
            if !ok {
                return false;
            }
            rt.started = true;
        }
        true
    }
}

#[inline]
fn bind_audio_buffers(inputs: &[&[f32]], outputs: &mut [&mut [f32]], n: usize, rt: &mut RtState) {
    for (k, ptr) in rt.in_ptrs.iter_mut().enumerate() {
        *ptr = match inputs.get(k) {
            Some(s) if s.len() >= n => s.as_ptr() as *mut f32,
            _ => rt.silence.as_mut_ptr(),
        };
    }
    for (k, ptr) in rt.out_ptrs.iter_mut().enumerate() {
        *ptr = match outputs.get_mut(k) {
            Some(s) if s.len() >= n => s.as_mut_ptr(),
            _ => rt.scratch.as_mut_ptr(),
        };
    }
    for b in rt.out_bufs.iter_mut() {
        b.constant_mask = 0;
    }
}

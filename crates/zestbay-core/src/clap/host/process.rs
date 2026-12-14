use clap_sys::events::{
    CLAP_EVENT_TRANSPORT, CLAP_TRANSPORT_HAS_BEATS_TIMELINE, CLAP_TRANSPORT_HAS_SECONDS_TIMELINE,
    CLAP_TRANSPORT_HAS_TEMPO, CLAP_TRANSPORT_HAS_TIME_SIGNATURE, CLAP_TRANSPORT_IS_PLAYING,
    clap_event_transport,
};
use clap_sys::fixedpoint::{CLAP_BEATTIME_FACTOR, CLAP_SECTIME_FACTOR};

use super::*;
use crate::tempo::BlockTime;

fn fixed(value: f64, factor: i64) -> i64 {
    (value * factor as f64).round() as i64
}

pub(super) fn transport(time: &BlockTime) -> clap_event_transport {
    let mut flags = CLAP_TRANSPORT_HAS_TEMPO
        | CLAP_TRANSPORT_HAS_BEATS_TIMELINE
        | CLAP_TRANSPORT_HAS_SECONDS_TIMELINE
        | CLAP_TRANSPORT_HAS_TIME_SIGNATURE;
    if time.playing {
        flags |= CLAP_TRANSPORT_IS_PLAYING;
    }
    clap_event_transport {
        header: clap_event_header {
            size: std::mem::size_of::<clap_event_transport>() as u32,
            time: 0,
            space_id: CLAP_CORE_EVENT_SPACE_ID,
            type_: CLAP_EVENT_TRANSPORT,
            flags: 0,
        },
        flags,
        song_pos_beats: fixed(time.quarters(), CLAP_BEATTIME_FACTOR),
        song_pos_seconds: fixed(time.seconds(), CLAP_SECTIME_FACTOR),
        tempo: time.bpm,
        tempo_inc: 0.0,
        loop_start_beats: 0,
        loop_end_beats: 0,
        loop_start_seconds: 0,
        loop_end_seconds: 0,
        bar_start: fixed(time.bar_start_quarters(), CLAP_BEATTIME_FACTOR),
        bar_number: time.bar().clamp(0, i32::MAX as i64) as i32,
        tsig_num: time.beats_per_bar as u16,
        tsig_denom: time.beat_unit as u16,
    }
}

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
        time: &BlockTime,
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
        let ran = unsafe { self.process_locked(inputs, outputs, n, midi_events, sink, time) };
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
        time: &BlockTime,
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
            let transport = transport(time);

            let process = clap_sys::process::clap_process {
                steady_time: -1,
                frames_count: n as u32,
                transport: &transport,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempo::Meter;

    #[test]
    fn transport_carries_tempo_position_and_signature() {
        let meter = Meter {
            bpm: 120.0,
            beats_per_bar: 3,
            beat_unit: 4,
        };
        let t = transport(&BlockTime::at(48000 * 2, 48000.0, meter));
        assert_eq!(t.tempo, 120.0);
        assert_eq!(t.song_pos_beats, 4 * CLAP_BEATTIME_FACTOR);
        assert_eq!(t.song_pos_seconds, 2 * CLAP_SECTIME_FACTOR);
        assert_eq!(t.bar_number, 1);
        assert_eq!(t.bar_start, 3 * CLAP_BEATTIME_FACTOR);
        assert_eq!((t.tsig_num, t.tsig_denom), (3, 4));
        assert_ne!(t.flags & CLAP_TRANSPORT_IS_PLAYING, 0);
        assert_ne!(t.flags & CLAP_TRANSPORT_HAS_TEMPO, 0);
    }
}

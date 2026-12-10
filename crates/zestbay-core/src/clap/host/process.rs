use super::*;

impl ClapPluginInstance {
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
                port_updates,
                ..
            } = self;

            if !ensure_started(plugin, rt) {
                return false;
            }

            collect_param_events(params, &port_updates.control_inputs, rt);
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
                transport: std::ptr::null(),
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

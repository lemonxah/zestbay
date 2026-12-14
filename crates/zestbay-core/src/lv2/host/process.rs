use super::*;

impl Lv2PluginInstance {
    /// # Safety
    /// Call only from the audio thread that owns this instance, never from two threads at once, and only while the instance is alive.
    pub unsafe fn process(
        &self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        sample_count: usize,
        midi_events: &[crate::midi::processing::RawMidiEvent],
        midi_out: &mut crate::midi::processing::MidiSink,
        time: &crate::tempo::BlockTime,
    ) -> u64 {
        let rt = unsafe { &mut *self.rt.get() };
        let sample_count = sample_count.min(MAX_BLOCK);

        unsafe {
            self.connect_audio_inputs(rt, inputs, sample_count);
            self.connect_audio_outputs(rt, outputs, sample_count);
        }
        self.load_control_inputs(rt);
        self.apply_time_controls(rt, time);
        if self.sends_position {
            self.position.write(time, &mut rt.position_buf);
        }
        self.fill_atom_inputs(rt, midi_events);
        self.reset_atom_outputs(rt);

        let worker_ns = unsafe { run_cycle(rt, sample_count) };

        if self.bypassed.load(Ordering::Relaxed) {
            pass_audio_through(inputs, outputs, sample_count);
        }

        if self.bypassed.load(Ordering::Relaxed) {
            midi_out.thru(midi_events);
        } else {
            self.forward_midi_outputs(rt, midi_out);
        }

        self.publish_control_outputs(rt);
        self.publish_atom_outputs(rt);
        worker_ns
    }

    #[inline]
    unsafe fn connect_audio_inputs(&self, rt: &mut Lv2Rt, inputs: &[&[f32]], sample_count: usize) {
        for (i, &port_idx) in self.audio_input_indices.iter().enumerate() {
            let ptr = match inputs.get(i) {
                Some(buf) if buf.len() >= sample_count => buf.as_ptr(),
                _ => rt.dummy_audio_in.as_ptr(),
            };
            unsafe {
                rt.instance.instance_mut().connect_port(port_idx, ptr);
            }
        }
    }

    #[inline]
    unsafe fn connect_audio_outputs(
        &self,
        rt: &mut Lv2Rt,
        outputs: &mut [&mut [f32]],
        sample_count: usize,
    ) {
        for (i, &port_idx) in self.audio_output_indices.iter().enumerate() {
            let ptr = match outputs.get_mut(i) {
                Some(buf) if buf.len() >= sample_count => buf.as_mut_ptr(),
                _ => rt.dummy_audio_out.as_mut_ptr(),
            };
            unsafe {
                rt.instance.instance_mut().connect_port_mut(port_idx, ptr);
            }
        }
    }

    #[inline]
    fn load_control_inputs(&self, rt: &mut Lv2Rt) {
        for (mem, slot) in rt
            .control_in_mem
            .iter_mut()
            .zip(self.port_updates.control_inputs.iter())
        {
            let value = slot.value.load();
            if value.is_finite() {
                *mem = value;
            }
        }
    }

    #[inline]
    fn apply_time_controls(&self, rt: &mut Lv2Rt, time: &crate::tempo::BlockTime) {
        for &(k, control) in self.time_controls.iter() {
            if let Some(mem) = rt.control_in_mem.get_mut(k) {
                *mem = control.value(time);
            }
        }
    }

    #[inline]
    fn fill_atom_inputs(
        &self,
        rt: &mut Lv2Rt,
        midi_events: &[crate::midi::processing::RawMidiEvent],
    ) {
        let Lv2Rt {
            atom_in_bufs,
            position_buf,
            ..
        } = rt;
        for ((ab, shared), &wants_position) in atom_in_bufs
            .iter_mut()
            .zip(self.port_updates.atom_inputs.iter())
            .zip(self.position_ports.iter())
        {
            let position: &[u8] = if wants_position { &position_buf[..] } else { &[] };
            fill_atom_input(
                ab.bytes_mut(),
                self.atom_sequence_urid,
                self.midi_event_urid,
                position,
                shared,
                midi_events,
            );
        }
    }

    #[inline]
    fn reset_atom_outputs(&self, rt: &mut Lv2Rt) {
        for ab in &mut rt.atom_out_bufs {
            init_atom_output(ab.bytes_mut(), self.atom_chunk_urid);
        }
    }

    #[inline]
    fn forward_midi_outputs(&self, rt: &Lv2Rt, midi_out: &mut crate::midi::processing::MidiSink) {
        for (port, &slot) in self.midi_out_slots.iter().enumerate() {
            for_each_midi_event(
                rt.atom_out_bufs[slot].bytes(),
                self.atom_sequence_urid,
                self.midi_event_urid,
                |frame, data| midi_out.push(port, frame, data),
            );
        }
    }

    #[inline]
    fn publish_control_outputs(&self, rt: &Lv2Rt) {
        for (mem, slot) in rt
            .control_out_mem
            .iter()
            .zip(self.port_updates.control_outputs.iter())
        {
            slot.value.store(*mem);
        }
    }

    #[inline]
    fn publish_atom_outputs(&self, rt: &Lv2Rt) {
        for (ab, shared) in rt
            .atom_out_bufs
            .iter()
            .zip(self.port_updates.atom_outputs.iter())
        {
            if !shared.is_listening() {
                continue;
            }
            let bytes = ab.bytes();
            if let Some(total) = produced_sequence_len(bytes, self.atom_sequence_urid) {
                shared.write_rt(&bytes[..total]);
            }
        }
    }
}

#[inline]
unsafe fn run_cycle(rt: &mut Lv2Rt, sample_count: usize) -> u64 {
    let mut worker_ns = 0;
    let _rt = RtScope::enter();

    unsafe {
        rt.instance.run(sample_count);
    }

    if let Some(worker) = rt.worker.as_mut() {
        unsafe {
            worker.deliver_responses();
        }
        worker_ns = worker.drain_worker_ns();
    }
    worker_ns
}

#[inline]
fn pass_audio_through(inputs: &[&[f32]], outputs: &mut [&mut [f32]], sample_count: usize) {
    for (i, output) in outputs.iter_mut().enumerate() {
        if i < inputs.len() {
            let copy_len = output.len().min(inputs[i].len()).min(sample_count);
            output[..copy_len].copy_from_slice(&inputs[i][..copy_len]);
        } else {
            for sample in output.iter_mut().take(sample_count) {
                *sample = 0.0;
            }
        }
    }
}

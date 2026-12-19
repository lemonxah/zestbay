use super::*;
use crate::tempo::BlockTime;

pub fn block_chunks(n: usize, max: usize) -> impl Iterator<Item = (usize, usize)> {
    let max = max.max(1);
    (0..n.div_ceil(max)).map(move |i| {
        let start = i * max;
        (start, (n - start).min(max))
    })
}

#[inline]
pub fn available_frames(missing: bool, cap: usize, start: usize, len: usize) -> usize {
    if missing {
        0
    } else {
        cap.saturating_sub(start).min(len)
    }
}

unsafe fn dsp_buffer(
    port: *mut std::ffi::c_void,
    n_samples: usize,
    output: bool,
) -> (*mut f32, usize) {
    if port.is_null() {
        return (std::ptr::null_mut(), 0);
    }
    unsafe {
        let b = pipewire::sys::pw_filter_dequeue_buffer(port);
        if b.is_null() {
            return (std::ptr::null_mut(), 0);
        }
        let mut result = (std::ptr::null_mut(), 0);
        let sb = (*b).buffer;
        if !sb.is_null() && (*sb).n_datas > 0 && !(*sb).datas.is_null() {
            let d = &mut *(*sb).datas;
            if !d.data.is_null() {
                let cap = d.maxsize as usize / std::mem::size_of::<f32>();
                if output && !d.chunk.is_null() {
                    (*d.chunk).offset = 0;
                    (*d.chunk).size = (n_samples.min(cap) * std::mem::size_of::<f32>()) as u32;
                    (*d.chunk).stride = std::mem::size_of::<f32>() as i32;
                    (*d.chunk).flags = 0;
                }
                result = (d.data as *mut f32, cap);
            }
        }
        pipewire::sys::pw_filter_queue_buffer(port, b);
        result
    }
}

pub fn pass_through(inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
    for (i, output) in outputs.iter_mut().enumerate() {
        let m = output.len().min(frames);
        let copied = match inputs.get(i) {
            Some(input) => {
                let k = m.min(input.len());
                output[..k].copy_from_slice(&input[..k]);
                k
            }
            None => 0,
        };
        output[copied..m].fill(0.0);
    }
}

#[derive(Clone, Copy)]
struct CycleShape {
    n_samples: usize,
    n_midi_events: usize,
    held: bool,
    time: BlockTime,
}

impl FilterRt {
    /// # Safety
    /// `position` must be null or point to the `spa_io_position` PipeWire gave this filter, and this must be called from that filter's process callback.
    pub unsafe fn run_cycle<F>(
        &mut self,
        position: *mut libspa::sys::spa_io_position,
        process: F,
    ) where
        F: FnMut(&[&[f32]], &mut [&mut [f32]], usize, &[RawMidiEvent], &mut MidiSink, &BlockTime) -> u64,
    {
        if position.is_null() || !self.shared.gate.enter() {
            return;
        }
        crate::clap::threading::mark_audio_thread();
        unsafe { self.cycle(position, process) };
        self.shared.gate.leave();
    }

    unsafe fn cycle<F>(&mut self, position: *mut libspa::sys::spa_io_position, mut process: F)
    where
        F: FnMut(&[&[f32]], &mut [&mut [f32]], usize, &[RawMidiEvent], &mut MidiSink, &BlockTime) -> u64,
    {
        let (n_samples, rate) = unsafe {
            (
                (*position).clock.duration as usize,
                (*position).clock.rate.denom,
            )
        };
        if n_samples == 0 || n_samples > MAX_CYCLE {
            return;
        }
        self.publish_graph_rate(rate);
        self.delays.take_updates();

        let midi_in_buf = unsafe { midi_input(self.ports.midi_in) };
        let n_midi_events = self.collect_plugin_midi(midi_in_buf);
        self.apply_controller_mappings(midi_in_buf);

        if !self.shared.enabled.load(Ordering::Relaxed) {
            unsafe { self.silence_outputs(n_samples) };
            self.delays.forget();
            self.cpu_slot.signal.set_inputs_unknown(true);
            self.cpu_slot.record(0, 0, n_samples as u32, rate);
            return;
        }

        unsafe {
            self.forward_midi_input(midi_in_buf);
            self.acquire_audio_buffers(n_samples);
            self.hear_inputs(n_samples, n_midi_events > 0);
        }

        let held = self.shared.hold.load(Ordering::Relaxed);
        let time = unsafe { crate::tempo::cycle_time(position, rate) };
        let t0 = std::time::Instant::now();
        let mut worker_ns = 0u64;
        self.midi_sink.begin_cycle();
        let shape = CycleShape {
            n_samples,
            n_midi_events,
            held,
            time,
        };
        for (start, len) in block_chunks(n_samples, MAX_BLOCK) {
            worker_ns += unsafe { self.run_block(shape, start, len, &mut process) };
        }
        self.in_slices.clear();
        self.out_slices.clear();

        unsafe {
            self.write_plugin_midi_outputs();
            self.hear_outputs(n_samples);
        }

        let elapsed = t0.elapsed().as_nanos() as u64;
        self.cpu_slot
            .record(elapsed, worker_ns, n_samples as u32, rate);
    }

    #[inline]
    fn publish_graph_rate(&mut self, rate: u32) {
        if rate != 0 && rate != self.last_rate {
            self.last_rate = rate;
            self.shared.graph_rate.store(rate, Ordering::Relaxed);
        }
    }

    #[inline]
    fn collect_plugin_midi(&mut self, midi_in_buf: &[u8]) -> usize {
        if self.has_midi_in {
            extract_midi_events(midi_in_buf, &mut self.midi_events)
        } else {
            0
        }
    }

    #[inline]
    fn apply_controller_mappings(&mut self, midi_in_buf: &[u8]) {
        if !midi_in_buf.is_empty() {
            let (epoch, mappings) = self.shared.mappings.rt_enter();
            if !mappings.is_null() {
                process_midi_buffer(
                    midi_in_buf,
                    &mut self.midi_state,
                    &self.shared.learn,
                    unsafe { &*mappings },
                    &mut self.events,
                );
            }
            self.shared.mappings.rt_exit(epoch);
        }
    }

    #[inline]
    unsafe fn silence_outputs(&self, n_samples: usize) {
        unsafe {
            for &out in &self.ports.midi_outs {
                write_midi_sequence(out, &[]);
            }
            for port in &self.ports.outputs {
                let (p, cap) = dsp_buffer(*port, n_samples, true);
                if !p.is_null() {
                    std::ptr::write_bytes(p, 0, n_samples.min(cap));
                }
            }
        }
    }

    #[inline]
    unsafe fn forward_midi_input(&self, midi_in_buf: &[u8]) {
        if self.midi_sink.port_count() == 0
            && let Some(&out) = self.ports.midi_outs.first()
        {
            unsafe { write_midi_sequence(out, midi_in_buf) };
        }
    }

    #[inline]
    unsafe fn acquire_audio_buffers(&mut self, n_samples: usize) {
        unsafe {
            for (i, port) in self.ports.inputs.iter().enumerate() {
                let (p, cap) = dsp_buffer(*port, n_samples, false);
                self.in_bufs[i] = (p as *const f32, cap);
            }
            for (i, port) in self.ports.outputs.iter().enumerate() {
                self.out_bufs[i] = dsp_buffer(*port, n_samples, true);
            }
        }
    }

    #[inline]
    unsafe fn hear_inputs(&self, n_samples: usize, midi: bool) {
        let signal = &self.cpu_slot.signal;
        signal.set_inputs_unknown(false);
        signal.hear_midi(midi, false);
        for (i, &(p, cap)) in self.in_bufs.iter().enumerate() {
            if !p.is_null() {
                signal.hear_input(i, unsafe { std::slice::from_raw_parts(p, n_samples.min(cap)) });
            }
        }
    }

    #[inline]
    unsafe fn hear_outputs(&self, n_samples: usize) {
        let signal = &self.cpu_slot.signal;
        signal.hear_midi(false, (0..self.midi_sink.port_count()).any(|i| !self.midi_sink.output(i).is_empty()));
        for (i, &(p, cap)) in self.out_bufs.iter().enumerate() {
            if !p.is_null() {
                signal.hear_output(i, unsafe { std::slice::from_raw_parts(p, n_samples.min(cap)) });
            }
        }
    }

    #[inline]
    unsafe fn run_block<F>(
        &mut self,
        shape: CycleShape,
        start: usize,
        len: usize,
        process: &mut F,
    ) -> u64
    where
        F: FnMut(&[&[f32]], &mut [&mut [f32]], usize, &[RawMidiEvent], &mut MidiSink, &BlockTime) -> u64,
    {
        self.midi_sink.set_block(start, len);
        self.in_slices.clear();
        self.out_slices.clear();
        let scratch = self.scratch.as_mut_ptr();
        unsafe {
            self.map_block_inputs(scratch, start, len);
            self.map_block_outputs(scratch, start, len);
            self.delay_inputs(scratch, len);
        }

        let n_ev = chunk_midi_events(
            &self.midi_events[..shape.n_midi_events],
            start,
            len,
            shape.n_samples,
            &mut self.chunk_events,
        );
        let worker_ns = if shape.held {
            pass_through(&self.in_slices, &mut self.out_slices, len);
            self.midi_sink.thru(&self.chunk_events[..n_ev]);
            0
        } else {
            process(
                &self.in_slices,
                &mut self.out_slices,
                len,
                &self.chunk_events[..n_ev],
                &mut self.midi_sink,
                &shape.time.advanced(start),
            )
        };
        self.delay_outputs();
        self.out_slices.clear();

        unsafe { self.copy_back_short_outputs(scratch, start, len) };
        worker_ns
    }

    #[inline]
    unsafe fn map_block_inputs(&mut self, scratch: *mut f32, start: usize, len: usize) {
        for (i, &(p, cap)) in self.in_bufs.iter().enumerate() {
            let avail = available_frames(p.is_null(), cap, start, len);
            let s: &'static [f32] = unsafe {
                if avail == len {
                    std::slice::from_raw_parts(p.add(start), len)
                } else {
                    let region = scratch.add(i * MAX_BLOCK);
                    if avail > 0 {
                        std::ptr::copy_nonoverlapping(p.add(start), region, avail);
                    }
                    std::ptr::write_bytes(region.add(avail), 0, len - avail);
                    std::slice::from_raw_parts(region, len)
                }
            };
            self.in_slices.push(s);
        }
    }

    #[inline]
    unsafe fn delay_inputs(&mut self, scratch: *mut f32, len: usize) {
        for (i, slice) in self.in_slices.iter_mut().enumerate() {
            if let Some(line) = self.delays.input(i) {
                let region = unsafe { scratch.add(i * MAX_BLOCK) };
                let input = *slice;
                let out: &'static mut [f32] =
                    unsafe { std::slice::from_raw_parts_mut(region, len) };
                if std::ptr::eq(input.as_ptr(), region) {
                    line.run_in_place(out);
                } else {
                    line.run(input, out);
                }
                *slice = out;
            }
        }
    }

    #[inline]
    fn delay_outputs(&mut self) {
        for (i, slice) in self.out_slices.iter_mut().enumerate() {
            if let Some(line) = self.delays.output(i) {
                line.run_in_place(slice);
            }
        }
    }

    #[inline]
    unsafe fn map_block_outputs(&mut self, scratch: *mut f32, start: usize, len: usize) {
        let n_in = self.in_bufs.len();
        for (j, &(p, cap)) in self.out_bufs.iter().enumerate() {
            let avail = available_frames(p.is_null(), cap, start, len);
            let s: &'static mut [f32] = unsafe {
                if avail == len {
                    std::slice::from_raw_parts_mut(p.add(start), len)
                } else {
                    std::slice::from_raw_parts_mut(scratch.add((n_in + j) * MAX_BLOCK), len)
                }
            };
            self.out_slices.push(s);
        }
    }

    #[inline]
    unsafe fn copy_back_short_outputs(&self, scratch: *mut f32, start: usize, len: usize) {
        let n_in = self.in_bufs.len();
        for (j, &(p, cap)) in self.out_bufs.iter().enumerate() {
            let avail = available_frames(p.is_null(), cap, start, len);
            if avail > 0 && avail < len {
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        scratch.add((n_in + j) * MAX_BLOCK),
                        p.add(start),
                        avail,
                    );
                }
            }
        }
    }

    #[inline]
    unsafe fn write_plugin_midi_outputs(&self) {
        for i in 0..self.midi_sink.port_count() {
            if let Some(&port) = self.ports.midi_outs.get(i) {
                unsafe { write_midi_sequence(port, self.midi_sink.output(i)) };
            }
        }
    }
}

use super::*;

pub(super) struct AudioState {
    inputs: Vec<f32>,
    outputs: Vec<f32>,
    input_ptrs: Vec<*mut f32>,
    output_ptrs: Vec<*mut f32>,
    midi: Box<[MidiEvent; MAX_MIDI_EVENTS]>,
    events: Events<MAX_MIDI_EVENTS>,
}

impl AudioState {
    pub(super) fn new(inputs: usize, outputs: usize) -> Self {
        Self {
            inputs: vec![0.0; inputs * MAX_BLOCK],
            outputs: vec![0.0; outputs * MAX_BLOCK],
            input_ptrs: vec![std::ptr::null_mut(); inputs],
            output_ptrs: vec![std::ptr::null_mut(); outputs],
            midi: Box::new([MidiEvent::default(); MAX_MIDI_EVENTS]),
            events: Events {
                count: 0,
                reserved: 0,
                events: [std::ptr::null(); MAX_MIDI_EVENTS],
            },
        }
    }
}

#[inline]
fn channel_list(channels: &mut [*mut f32]) -> *mut *mut f32 {
    if channels.is_empty() {
        std::ptr::null_mut()
    } else {
        channels.as_mut_ptr()
    }
}

impl Vst2PluginInstance {
    /// # Safety
    /// Call only from the audio thread that owns this instance, never from two threads at once, and only while the instance is alive.
    pub unsafe fn process(
        &self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        n: usize,
        midi: &[RawMidiEvent],
        time: &crate::tempo::BlockTime,
    ) {
        threading::mark_audio_thread();
        let n = n.min(MAX_BLOCK);
        if n == 0 {
            return;
        }
        if !self.gate.enter() {
            threading::passthrough(inputs, outputs, n);
            return;
        }
        if self.needs_restart() {
            threading::passthrough(inputs, outputs, n);
            self.gate.leave();
            return;
        }
        self.loaded.host.time.store(time);
        let audio = unsafe { &mut *self.audio.get() };
        self.params_dirty.store(false, Ordering::Release);
        self.apply_parameters();
        let raw = self.loaded.raw;
        if self.needs_restart() {
            threading::passthrough(inputs, outputs, n);
            self.gate.leave();
            return;
        }
        self.load_inputs(audio, inputs, n);
        self.clear_outputs(audio, n);
        if self.has_midi_in {
            self.send_midi(audio, midi, n);
        }
        if !self.needs_restart() {
            unsafe {
                if let Some(process) = (*raw).process_replacing.or((*raw).process) {
                    process(
                        raw,
                        channel_list(&mut audio.input_ptrs),
                        channel_list(&mut audio.output_ptrs),
                        n as i32,
                    );
                }
            }
        }
        if self.is_bypassed() || self.needs_restart() {
            threading::passthrough(inputs, outputs, n);
        } else {
            self.store_outputs(audio, outputs, n);
        }
        self.loaded
            .host
            .position
            .fetch_add(n as u64, Ordering::Relaxed);
        self.gate.leave();
    }

    #[inline]
    fn load_inputs(&self, audio: &mut AudioState, inputs: &[&[f32]], n: usize) {
        for i in 0..self.audio_input_channels {
            let buf = &mut audio.inputs[i * MAX_BLOCK..i * MAX_BLOCK + n];
            buf.fill(0.0);
            if let Some(input) = inputs.get(i) {
                let count = input.len().min(n);
                buf[..count].copy_from_slice(&input[..count]);
            }
            audio.input_ptrs[i] = buf.as_mut_ptr();
        }
    }

    #[inline]
    fn clear_outputs(&self, audio: &mut AudioState, n: usize) {
        for i in 0..self.audio_output_channels {
            let buf = &mut audio.outputs[i * MAX_BLOCK..i * MAX_BLOCK + n];
            buf.fill(0.0);
            audio.output_ptrs[i] = buf.as_mut_ptr();
        }
    }

    #[inline]
    fn send_midi(&self, audio: &mut AudioState, midi: &[RawMidiEvent], n: usize) {
        audio.events.count = 0;
        for event in midi
            .iter()
            .filter(|e| (1..=3).contains(&e.size))
            .take(MAX_MIDI_EVENTS)
        {
            let i = audio.events.count as usize;
            audio.midi[i] = MidiEvent {
                kind: 1,
                byte_size: std::mem::size_of::<MidiEvent>() as i32,
                delta_frames: event.offset.min(n as u32 - 1) as i32,
                flags: 1,
                data: [event.data[0], event.data[1], event.data[2], 0],
                ..MidiEvent::default()
            };
            audio.events.events[i] = &audio.midi[i];
            audio.events.count += 1;
        }
        if audio.events.count > 0 {
            unsafe {
                dispatch(
                    self.loaded.raw,
                    eff::EVENTS,
                    0,
                    0,
                    (&mut audio.events as *mut Events<MAX_MIDI_EVENTS>).cast(),
                    0.0,
                );
            }
        }
    }

    #[inline]
    fn store_outputs(&self, audio: &AudioState, outputs: &mut [&mut [f32]], n: usize) {
        for (i, output) in outputs.iter_mut().enumerate() {
            let count = output.len().min(n);
            if i < self.audio_output_channels {
                output[..count]
                    .copy_from_slice(&audio.outputs[i * MAX_BLOCK..i * MAX_BLOCK + count]);
            } else {
                output[..count].fill(0.0);
            }
        }
    }
}

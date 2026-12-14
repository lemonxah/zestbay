use super::*;
use crate::tempo::BlockTime;

pub(super) fn process_context(time: &BlockTime) -> ProcessContext {
    use ProcessContext_::StatesAndFlags_::*;
    let mut ctx: ProcessContext = unsafe { std::mem::zeroed() };
    let mut state = kTempoValid
        | kTimeSigValid
        | kProjectTimeMusicValid
        | kBarPositionValid
        | kContTimeValid;
    if time.playing {
        state |= kPlaying;
    }
    ctx.state = state;
    ctx.sampleRate = time.sample_rate;
    ctx.projectTimeSamples = time.frame as i64;
    ctx.continousTimeSamples = time.frame as i64;
    ctx.projectTimeMusic = time.quarters();
    ctx.barPositionMusic = time.bar_start_quarters();
    ctx.tempo = time.bpm;
    ctx.timeSigNumerator = time.beats_per_bar as i32;
    ctx.timeSigDenominator = time.beat_unit as i32;
    ctx
}

pub(super) struct RtState {
    pub(super) block: u64,
    pub(super) midi_map: Option<MidiMap>,
    last_applied: Vec<f64>,
    pub(super) input_param_changes: InlineParameterChanges,
    output_param_changes: OutputParameterChanges,
    input_event_list: InlineEventList,
    output_event_list: InlineEventList,
    in_ptrs: Vec<*mut f32>,
    out_ptrs: Vec<*mut f32>,
    in_bufs: Vec<AudioBusBuffers>,
    out_bufs: Vec<AudioBusBuffers>,
    silence: Vec<f32>,
    scratch: Vec<f32>,
    context: ProcessContext,
}

impl RtState {
    pub(super) fn new(input_buses: &[usize], output_buses: &[usize], ids: &[ParamID], initial: Vec<f64>) -> Self {
        let n_in: usize = input_buses.iter().sum();
        let n_out: usize = output_buses.iter().sum();
        let mut rt = Self {
            block: 1,
            midi_map: None,
            last_applied: initial,
            input_param_changes: InlineParameterChanges::with_capacity(
                ids.len() + MIDI_CHANNELS * MIDI_CONTROLLERS,
            ),
            output_param_changes: OutputParameterChanges::new(ids),
            input_event_list: InlineEventList::new(),
            output_event_list: InlineEventList::new(),
            in_ptrs: vec![std::ptr::null_mut(); n_in],
            out_ptrs: vec![std::ptr::null_mut(); n_out],
            in_bufs: Vec::with_capacity(input_buses.len()),
            out_bufs: Vec::with_capacity(output_buses.len()),
            silence: vec![0.0; MAX_BLOCK],
            scratch: vec![0.0; MAX_BLOCK],
            context: process_context(&BlockTime::default()),
        };
        let mut off = 0;
        for &ch in input_buses {
            rt.in_bufs.push(bus_buffers(unsafe { rt.in_ptrs.as_mut_ptr().add(off) }, ch));
            off += ch;
        }
        let mut off = 0;
        for &ch in output_buses {
            rt.out_bufs.push(bus_buffers(unsafe { rt.out_ptrs.as_mut_ptr().add(off) }, ch));
            off += ch;
        }
        rt
    }

    #[inline]
    fn queue_changed_parameters(&mut self, slots: &[PortSlot], ids: &[ParamID]) {
        for (i, (slot, last)) in slots.iter().zip(self.last_applied.iter_mut()).enumerate() {
            let v = slot.value.load() as f64;
            if v != *last {
                if !self.input_param_changes.add_change(ids[i], v) {
                    break;
                }
                *last = v;
            }
        }
    }

    #[inline]
    fn bind_audio_buffers(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], n: usize) {
        for (k, ptr) in self.in_ptrs.iter_mut().enumerate() {
            *ptr = match inputs.get(k) {
                Some(s) if s.len() >= n => s.as_ptr() as *mut f32,
                _ => self.silence.as_mut_ptr(),
            };
        }
        for (k, ptr) in self.out_ptrs.iter_mut().enumerate() {
            *ptr = match outputs.get_mut(k) {
                Some(s) if s.len() >= n => s.as_mut_ptr(),
                _ => self.scratch.as_mut_ptr(),
            };
        }
        for b in self.in_bufs.iter_mut().chain(self.out_bufs.iter_mut()) {
            b.silenceFlags = 0;
        }
    }

    #[inline]
    fn process_data(&mut self, n: usize, time: &BlockTime) -> ProcessData {
        let mut process_data: ProcessData = unsafe { std::mem::zeroed() };
        process_data.processMode = ProcessModes_::kRealtime as i32;
        process_data.symbolicSampleSize = SymbolicSampleSizes_::kSample32 as i32;
        process_data.numSamples = n as i32;
        process_data.numInputs = self.in_bufs.len() as i32;
        process_data.numOutputs = self.out_bufs.len() as i32;
        process_data.inputs = if self.in_bufs.is_empty() {
            std::ptr::null_mut()
        } else {
            self.in_bufs.as_mut_ptr()
        };
        process_data.outputs = if self.out_bufs.is_empty() {
            std::ptr::null_mut()
        } else {
            self.out_bufs.as_mut_ptr()
        };
        process_data.inputParameterChanges =
            &mut self.input_param_changes as *mut InlineParameterChanges as *mut IParameterChanges;
        process_data.outputParameterChanges =
            &mut self.output_param_changes as *mut OutputParameterChanges as *mut IParameterChanges;
        process_data.inputEvents =
            &mut self.input_event_list as *mut InlineEventList as *mut IEventList;
        process_data.outputEvents =
            &mut self.output_event_list as *mut InlineEventList as *mut IEventList;
        self.context = process_context(time);
        process_data.processContext = &mut self.context;
        process_data
    }

    #[inline]
    fn publish_output_parameters(&mut self, slots: &[PortSlot]) {
        let out = &self.output_param_changes;
        for &q in &out.touched {
            let queue = &out.queues[q];
            if q >= slots.len() || queue.points == 0 {
                continue;
            }
            let v = queue.value.clamp(0.0, 1.0) as f32;
            slots[q].value.store(v);
            self.last_applied[q] = v as f64;
        }
    }
}

fn bus_buffers(ptrs: *mut *mut f32, channels: usize) -> AudioBusBuffers {
    let mut buf: AudioBusBuffers = unsafe { std::mem::zeroed() };
    buf.numChannels = channels as i32;
    buf.silenceFlags = 0;
    buf.__field0.channelBuffers32 = ptrs;
    buf
}

impl Vst3PluginInstance {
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
        let bypassed = self.bypassed.load(Ordering::Relaxed);
        let sink: *mut crate::midi::processing::MidiSink = if bypassed {
            std::ptr::null_mut()
        } else {
            midi_out
        };
        let active = self.active.load(Ordering::Acquire);
        if active {
            unsafe { self.process_locked(inputs, outputs, n, midi_events, sink, time) };
        }
        if !active || bypassed {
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
    ) {
        let rt = unsafe { &mut *self.rt.get() };
        let Self {
            shared, processor, ..
        } = self;
        let slots = &shared.port_updates.control_inputs;

        rt.input_param_changes.reset();
        rt.apply_midi_controllers(slots, midi_events, n);
        rt.queue_changed_parameters(slots, &shared.ids);
        rt.bind_audio_buffers(inputs, outputs, n);

        rt.input_event_list.fill_from_raw(midi_events);
        rt.output_event_list.reset();
        rt.output_param_changes.reset();

        let mut process_data = rt.process_data(n, time);

        rt.output_event_list.sink = midi_out;
        unsafe {
            processor.process(&mut process_data);
        }
        rt.output_event_list.sink = std::ptr::null_mut();

        rt.publish_output_parameters(slots);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rt_state_bus_views_point_into_flat_arrays() {
        let rt = RtState::new(&[2, 2], &[1], &[1, 2], vec![0.0, 0.0]);
        assert_eq!(rt.in_bufs.len(), 2);
        assert_eq!(rt.in_bufs[1].numChannels, 2);
        unsafe {
            assert_eq!(
                rt.in_bufs[1].__field0.channelBuffers32,
                rt.in_ptrs.as_ptr().add(2) as *mut *mut f32
            );
        }
        assert_eq!(rt.output_param_changes.queues.len(), 3);
        assert_eq!(rt.input_event_list.events.len(), MAX_MIDI_EVENTS);
    }

    #[test]
    fn process_context_reports_tempo_and_bar() {
        use ProcessContext_::StatesAndFlags_::*;
        let meter = crate::tempo::Meter {
            bpm: 90.0,
            beats_per_bar: 6,
            beat_unit: 8,
        };
        let ctx = process_context(&BlockTime::at(44100 * 4, 44100.0, meter));
        assert_eq!(ctx.tempo, 90.0);
        assert_eq!(ctx.projectTimeMusic, 6.0);
        assert_eq!(ctx.barPositionMusic, 6.0);
        assert_eq!((ctx.timeSigNumerator, ctx.timeSigDenominator), (6, 8));
        assert_eq!(ctx.projectTimeSamples, 44100 * 4);
        for flag in [kPlaying, kTempoValid, kTimeSigValid, kProjectTimeMusicValid, kBarPositionValid] {
            assert_ne!(ctx.state & flag, 0);
        }
    }
}

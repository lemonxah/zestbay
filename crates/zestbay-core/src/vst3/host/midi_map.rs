use super::*;

pub(super) const MIDI_CONTROLLERS: usize = ControllerNumbers_::kCountCtrlNumber as usize;
pub(super) const MIDI_CHANNELS: usize = 16;
const MIDI_UNASSIGNED: u16 = u16::MAX;

pub(super) struct MidiTarget {
    id: ParamID,
    slot: Option<usize>,
    block: u64,
    queue: usize,
}

pub(super) struct MidiMap {
    table: Vec<u16>,
    pub(super) targets: Vec<MidiTarget>,
}

impl MidiMap {
    pub(super) unsafe fn query(controller: &vst3::ComPtr<IEditController>, ids: &[ParamID]) -> Option<Self> {
        let mapping = controller.cast::<IMidiMapping>()?;
        let mut pairs = Vec::new();
        for channel in 0..MIDI_CHANNELS {
            for ctrl in 0..MIDI_CONTROLLERS {
                let mut id: ParamID = 0;
                let assigned = unsafe {
                    mapping.getMidiControllerAssignment(0, channel as i16, ctrl as CtrlNumber, &mut id)
                } == kResultOk;
                if assigned {
                    pairs.push((channel, ctrl, id));
                }
            }
        }
        Self::from_assignments(&pairs, ids)
    }

    fn from_assignments(pairs: &[(usize, usize, ParamID)], ids: &[ParamID]) -> Option<Self> {
        let mut table = vec![MIDI_UNASSIGNED; MIDI_CHANNELS * MIDI_CONTROLLERS];
        let mut targets: Vec<MidiTarget> = Vec::new();
        for &(channel, ctrl, id) in pairs {
            if channel >= MIDI_CHANNELS || ctrl >= MIDI_CONTROLLERS {
                continue;
            }
            let index = match targets.iter().position(|t| t.id == id) {
                Some(index) => index,
                None => {
                    targets.push(MidiTarget {
                        id,
                        slot: ids.iter().position(|&known| known == id),
                        block: 0,
                        queue: 0,
                    });
                    targets.len() - 1
                }
            };
            table[channel * MIDI_CONTROLLERS + ctrl] = index as u16;
        }
        (!targets.is_empty()).then_some(Self { table, targets })
    }
}

fn midi_controller_value(evt: &crate::midi::processing::RawMidiEvent) -> Option<(usize, f64)> {
    let size = evt.size as usize;
    if size < 2 {
        return None;
    }
    let data1 = (evt.data[1] & 0x7F) as u32;
    match evt.data[0] & 0xF0 {
        0xB0 if size >= 3 => Some((data1 as usize, (evt.data[2] & 0x7F) as f64 / 127.0)),
        0xD0 => Some((ControllerNumbers_::kAfterTouch as usize, data1 as f64 / 127.0)),
        0xE0 if size >= 3 => {
            let bend = (((evt.data[2] & 0x7F) as u32) << 7) | data1;
            Some((ControllerNumbers_::kPitchBend as usize, bend as f64 / 16383.0))
        }
        _ => None,
    }
}

impl RtState {
    pub(super) fn apply_midi_controllers(
        &mut self,
        slots: &[PortSlot],
        midi_events: &[crate::midi::processing::RawMidiEvent],
        n: usize,
    ) {
        self.block = self.block.wrapping_add(1).max(1);
        let Some(map) = self.midi_map.as_mut() else {
            return;
        };
        for evt in midi_events {
            let Some((ctrl, value)) = midi_controller_value(evt) else {
                continue;
            };
            let channel = (evt.data[0] & 0x0F) as usize;
            let index = map.table[channel * MIDI_CONTROLLERS + ctrl];
            let Some(target) = map.targets.get_mut(index as usize) else {
                continue;
            };
            if let Some(slot) = target.slot.and_then(|q| slots.get(q)) {
                slot.value.store(value as f32);
                continue;
            }
            let offset = (evt.offset as usize).min(n.saturating_sub(1)) as i32;
            if target.block == self.block {
                self.input_param_changes.update_change(target.queue, value, offset);
            } else if let Some(queue) = self.input_param_changes.add_change_at(target.id, value, offset) {
                target.block = self.block;
                target.queue = queue;
            }
        }
    }
}

impl Vst3PluginInstance {
    pub(super) fn reload_midi_map(&self) {
        use vst3::Steinberg::Vst::RestartFlags_::kMidiCCAssignmentChanged;
        if !self.has_midi_in || self.parked.get() {
            return;
        }
        let Some(ctrl) = &self.controller else {
            return;
        };
        let mut map = unsafe { MidiMap::query(ctrl, &self.shared.ids) };
        if !self.gate.suspend(Duration::from_millis(5)) {
            self.shared
                .restart_flags
                .fetch_or(kMidiCCAssignmentChanged, Ordering::AcqRel);
            return;
        }
        std::mem::swap(unsafe { &mut (*self.rt.get()).midi_map }, &mut map);
        self.gate.resume();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn midi(offset: u32, data: [u8; 3], size: u8) -> crate::midi::processing::RawMidiEvent {
        crate::midi::processing::RawMidiEvent { offset, data, size }
    }

    #[test]
    fn midi_controller_value_decodes_cc_pressure_and_bend() {
        assert_eq!(midi_controller_value(&midi(0, [0xB3, 64, 127], 3)), Some((64, 1.0)));
        assert_eq!(midi_controller_value(&midi(0, [0xB0, 1, 0], 3)), Some((1, 0.0)));
        assert_eq!(midi_controller_value(&midi(0, [0xD0, 127, 0], 2)), Some((128, 1.0)));
        assert_eq!(midi_controller_value(&midi(0, [0xE0, 0x7F, 0x7F], 3)), Some((129, 1.0)));
        assert_eq!(midi_controller_value(&midi(0, [0xE0, 0, 0], 3)), Some((129, 0.0)));
        let (ctrl, centre) = midi_controller_value(&midi(0, [0xE0, 0, 0x40], 3)).unwrap();
        assert_eq!(ctrl, 129);
        assert!((centre - 0.5).abs() < 1e-4);
        assert_eq!(midi_controller_value(&midi(0, [0x90, 60, 100], 3)), None);
        assert_eq!(midi_controller_value(&midi(0, [0xB0, 1, 0], 2)), None);
    }

    #[test]
    fn midi_controllers_become_parameter_changes() {
        let ids: [ParamID; 2] = [10, 11];
        let slots: Vec<PortSlot> = (0..2)
            .map(|i| PortSlot { port_index: i, value: AtomicF32::new(0.0) })
            .collect();
        let mut rt = RtState::new(&[2], &[2], &ids, vec![0.0, 0.0]);
        rt.midi_map = MidiMap::from_assignments(
            &[(0, 7, 11), (0, 64, 900), (1, 64, 900), (0, 129, 901), (99, 1, 5), (0, 999, 5)],
            &ids,
        );
        let map = rt.midi_map.as_ref().unwrap();
        assert_eq!(map.targets.len(), 3);
        assert_eq!(map.targets[0].slot, Some(1));
        assert_eq!(map.targets[1].slot, None);

        let events = [
            midi(3, [0xB0, 64, 127], 3),
            midi(5, [0xB0, 7, 127], 3),
            midi(9, [0xB1, 64, 0], 3),
            midi(900, [0xE0, 0x7F, 0x7F], 3),
            midi(0, [0xB0, 2, 50], 3),
            midi(0, [0x90, 60, 100], 3),
        ];
        rt.input_param_changes.reset();
        rt.apply_midi_controllers(&slots, &events, 64);

        assert_eq!(slots[1].value.load(), 1.0);
        assert_eq!(slots[0].value.load(), 0.0);
        let pc = &rt.input_param_changes;
        assert_eq!(pc.used_count, 2);
        assert_eq!((pc.queues[0].param_id, pc.queues[0].value, pc.queues[0].offset), (900, 0.0, 9));
        assert_eq!((pc.queues[1].param_id, pc.queues[1].value, pc.queues[1].offset), (901, 1.0, 63));

        rt.input_param_changes.reset();
        rt.apply_midi_controllers(&slots, &[midi(1, [0xB0, 64, 127], 3)], 64);
        let pc = &rt.input_param_changes;
        assert_eq!(pc.used_count, 1);
        assert_eq!((pc.queues[0].param_id, pc.queues[0].value, pc.queues[0].offset), (900, 1.0, 1));

        let queue = &mut rt.input_param_changes.queues[0] as *mut InlineParamValueQueue
            as *mut IParamValueQueue;
        let (mut offset, mut value) = (-1i32, -1.0f64);
        assert_eq!(unsafe { ipvq_get_point(queue, 0, &mut offset, &mut value) }, kResultOk);
        assert_eq!((offset, value), (1, 1.0));
    }

    #[test]
    fn midi_map_without_assignments_is_none() {
        assert!(MidiMap::from_assignments(&[], &[1, 2]).is_none());
        let mut rt = RtState::new(&[2], &[2], &[], Vec::new());
        rt.input_param_changes.reset();
        rt.apply_midi_controllers(&[], &[midi(0, [0xB0, 1, 1], 3)], 16);
        assert_eq!(rt.input_param_changes.used_count, 0);
    }
}

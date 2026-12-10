use super::*;

pub(super) const MAX_MIDI_EVENTS: usize = 512;

#[repr(C)]
pub(super) struct InlineEventList {
    vtbl: *const IEventListVtbl,
    pub(super) events: Vec<Event>,
    pub(super) used_count: i32,
    pub(super) sink: *mut crate::midi::processing::MidiSink,
}

static INLINE_EL_VTBL: IEventListVtbl = IEventListVtbl {
    base: FUnknownVtbl {
        queryInterface: iel_query_interface,
        addRef: iel_add_ref,
        release: iel_release,
    },
    getEventCount: iel_get_event_count,
    getEvent: iel_get_event,
    addEvent: iel_add_event,
};

unsafe extern "system" fn iel_query_interface(
    this: *mut FUnknown,
    iid: *const TUID,
    obj: *mut *mut std::ffi::c_void,
) -> tresult {
    unsafe {
        if iid.is_null() || obj.is_null() {
            return kInvalidArgument;
        }
        let iid_ref = &*iid;
        if *iid_ref == FUnknown_iid || *iid_ref == IEventList_iid {
            *obj = this as *mut std::ffi::c_void;
            return kResultOk;
        }
        *obj = std::ptr::null_mut();
        kNoInterface
    }
}

unsafe extern "system" fn iel_add_ref(_this: *mut FUnknown) -> uint32 {
    1
}

unsafe extern "system" fn iel_release(_this: *mut FUnknown) -> uint32 {
    1
}

unsafe extern "system" fn iel_get_event_count(this: *mut IEventList) -> int32 {
    unsafe {
        let el = this as *mut InlineEventList;
        (*el).used_count
    }
}

unsafe extern "system" fn iel_get_event(
    this: *mut IEventList,
    index: int32,
    e: *mut Event,
) -> tresult {
    unsafe {
        let el = this as *mut InlineEventList;
        if index < 0 || index >= (*el).used_count || e.is_null() {
            return kInvalidArgument;
        }
        *e = (&(*el).events)[index as usize];
        kResultOk
    }
}

unsafe extern "system" fn iel_add_event(this: *mut IEventList, e: *mut Event) -> tresult {
    unsafe {
        if this.is_null() || e.is_null() {
            return kInvalidArgument;
        }
        let el = this as *mut InlineEventList;
        if let Some(sink) = (*el).sink.as_mut() {
            push_midi_output(sink, &*e);
        }
        kResultOk
    }
}

#[inline]
fn unit_to_7bit(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 127.0).round() as u8
}

fn event_to_midi(e: &Event) -> Option<([u8; 3], usize)> {
    use Event_::EventTypes_ as T;
    let ch = |c: i16| c.clamp(0, 15) as u8;
    let key = |p: i16| (0..128).contains(&p).then_some(p as u8);
    unsafe {
        match e.r#type as u32 {
            t if t == T::kNoteOnEvent => {
                let ev = e.__field0.noteOn;
                Some(([0x90 | ch(ev.channel), key(ev.pitch)?, unit_to_7bit(ev.velocity).max(1)], 3))
            }
            t if t == T::kNoteOffEvent => {
                let ev = e.__field0.noteOff;
                Some(([0x80 | ch(ev.channel), key(ev.pitch)?, unit_to_7bit(ev.velocity)], 3))
            }
            t if t == T::kPolyPressureEvent => {
                let ev = e.__field0.polyPressure;
                Some(([0xA0 | ch(ev.channel), key(ev.pitch)?, unit_to_7bit(ev.pressure)], 3))
            }
            t if t == T::kLegacyMIDICCOutEvent => {
                let ev = e.__field0.midiCCOut;
                let c = (ev.channel as i16).clamp(0, 15) as u8;
                let v = (ev.value as u8) & 0x7F;
                let v2 = (ev.value2 as u8) & 0x7F;
                match ev.controlNumber as u32 {
                    n if n < 128 => Some(([0xB0 | c, n as u8, v], 3)),
                    n if n == ControllerNumbers_::kAfterTouch => Some(([0xD0 | c, v, 0], 2)),
                    n if n == ControllerNumbers_::kPitchBend => Some(([0xE0 | c, v, v2], 3)),
                    n if n == ControllerNumbers_::kCtrlProgramChange => {
                        Some(([0xC0 | c, v, 0], 2))
                    }
                    n if n == ControllerNumbers_::kCtrlPolyPressure => {
                        Some(([0xA0 | c, v, v2], 3))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

unsafe fn push_midi_output(sink: &mut crate::midi::processing::MidiSink, e: &Event) {
    let port = e.busIndex.max(0) as usize;
    let frame = e.sampleOffset.max(0) as u32;
    if e.r#type as u32 == Event_::EventTypes_::kDataEvent {
        let data = unsafe { e.__field0.data };
        if data.r#type == DataEvent_::DataTypes_::kMidiSysEx
            && !data.bytes.is_null()
            && data.size > 0
        {
            let bytes = unsafe { std::slice::from_raw_parts(data.bytes, data.size as usize) };
            sink.push(port, frame, bytes);
        }
    } else if let Some((msg, len)) = event_to_midi(e) {
        sink.push(port, frame, &msg[..len]);
    }
}

impl InlineEventList {
    pub(super) fn new() -> Self {
        Self {
            vtbl: &INLINE_EL_VTBL,
            events: vec![unsafe { std::mem::zeroed() }; MAX_MIDI_EVENTS],
            used_count: 0,
            sink: std::ptr::null_mut(),
        }
    }

    #[inline]
    pub(super) fn reset(&mut self) {
        self.used_count = 0;
    }

    fn next_slot(&mut self) -> Option<&mut Event> {
        let idx = self.used_count as usize;
        let evt = self.events.get_mut(idx)?;
        self.used_count += 1;
        Some(evt)
    }

    fn add_note_on(&mut self, sample_offset: i32, channel: i16, pitch: i16, velocity: f32) -> bool {
        let Some(evt) = self.next_slot() else {
            return false;
        };
        evt.busIndex = 0;
        evt.sampleOffset = sample_offset;
        evt.ppqPosition = 0.0;
        evt.flags = 0;
        evt.r#type = Event_::EventTypes_::kNoteOnEvent as u16;
        evt.__field0.noteOn = NoteOnEvent {
            channel,
            pitch,
            tuning: 0.0,
            velocity,
            length: 0,
            noteId: -1,
        };
        true
    }

    fn add_note_off(&mut self, sample_offset: i32, channel: i16, pitch: i16, velocity: f32) -> bool {
        let Some(evt) = self.next_slot() else {
            return false;
        };
        evt.busIndex = 0;
        evt.sampleOffset = sample_offset;
        evt.ppqPosition = 0.0;
        evt.flags = 0;
        evt.r#type = Event_::EventTypes_::kNoteOffEvent as u16;
        evt.__field0.noteOff = NoteOffEvent {
            channel,
            pitch,
            velocity,
            noteId: -1,
            tuning: 0.0,
        };
        true
    }

    fn add_poly_pressure(&mut self, sample_offset: i32, channel: i16, pitch: i16, pressure: f32) -> bool {
        let Some(evt) = self.next_slot() else {
            return false;
        };
        evt.busIndex = 0;
        evt.sampleOffset = sample_offset;
        evt.ppqPosition = 0.0;
        evt.flags = 0;
        evt.r#type = Event_::EventTypes_::kPolyPressureEvent as u16;
        evt.__field0.polyPressure = PolyPressureEvent {
            channel,
            pitch,
            pressure,
            noteId: -1,
        };
        true
    }

    pub(super) fn fill_from_raw(&mut self, midi_events: &[crate::midi::processing::RawMidiEvent]) {
        self.reset();
        for evt in midi_events {
            if evt.size < 3 {
                continue;
            }
            let status = evt.data[0];
            let msg_type = status & 0xF0;
            let channel = (status & 0x0F) as i16;
            let pitch = evt.data[1] as i16;
            let velocity_raw = evt.data[2];
            let offset = evt.offset as i32;

            match msg_type {
                0x90 => {
                    if velocity_raw == 0 {
                        self.add_note_off(offset, channel, pitch, 0.0);
                    } else {
                        self.add_note_on(offset, channel, pitch, velocity_raw as f32 / 127.0);
                    }
                }
                0x80 => {
                    self.add_note_off(offset, channel, pitch, velocity_raw as f32 / 127.0);
                }
                0xA0 => {
                    self.add_poly_pressure(offset, channel, pitch, velocity_raw as f32 / 127.0);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_list_new_is_empty() {
        let el = InlineEventList::new();
        assert_eq!(el.used_count, 0);
    }

    #[test]
    fn event_list_add_note_on() {
        let mut el = InlineEventList::new();
        assert!(el.add_note_on(0, 1, 60, 0.8));
        assert_eq!(el.used_count, 1);

        let evt = &el.events[0];
        assert_eq!(evt.r#type, Event_::EventTypes_::kNoteOnEvent as u16);
        assert_eq!(evt.sampleOffset, 0);
        unsafe {
            assert_eq!(evt.__field0.noteOn.channel, 1);
            assert_eq!(evt.__field0.noteOn.pitch, 60);
            assert!((evt.__field0.noteOn.velocity - 0.8).abs() < 1e-5);
        }
    }

    #[test]
    fn event_list_add_note_off() {
        let mut el = InlineEventList::new();
        assert!(el.add_note_off(128, 0, 72, 0.5));
        assert_eq!(el.used_count, 1);

        let evt = &el.events[0];
        assert_eq!(evt.r#type, Event_::EventTypes_::kNoteOffEvent as u16);
        assert_eq!(evt.sampleOffset, 128);
        unsafe {
            assert_eq!(evt.__field0.noteOff.channel, 0);
            assert_eq!(evt.__field0.noteOff.pitch, 72);
            assert!((evt.__field0.noteOff.velocity - 0.5).abs() < 1e-5);
        }
    }

    #[test]
    fn event_list_reset() {
        let mut el = InlineEventList::new();
        el.add_note_on(0, 0, 60, 0.5);
        el.add_note_off(0, 0, 60, 0.0);
        assert_eq!(el.used_count, 2);

        el.reset();
        assert_eq!(el.used_count, 0);
    }

    #[test]
    fn event_list_capacity_limit() {
        let mut el = InlineEventList::new();
        for i in 0..MAX_MIDI_EVENTS {
            assert!(el.add_note_on(i as i32, 0, 60, 0.5));
        }
        assert_eq!(el.used_count, MAX_MIDI_EVENTS as i32);
        assert!(!el.add_note_on(0, 0, 60, 0.5));
    }

    #[test]
    fn event_list_fill_from_raw_note_on() {
        let mut el = InlineEventList::new();
        let events = [crate::midi::processing::RawMidiEvent {
            offset: 10,
            data: [0x90, 60, 100],
            size: 3,
        }];
        el.fill_from_raw(&events);
        assert_eq!(el.used_count, 1);

        let evt = &el.events[0];
        assert_eq!(evt.r#type, Event_::EventTypes_::kNoteOnEvent as u16);
        assert_eq!(evt.sampleOffset, 10);
        unsafe {
            assert_eq!(evt.__field0.noteOn.channel, 0);
            assert_eq!(evt.__field0.noteOn.pitch, 60);
            assert!((evt.__field0.noteOn.velocity - 100.0 / 127.0).abs() < 1e-5);
        }
    }

    #[test]
    fn event_list_fill_from_raw_note_on_velocity_zero_is_note_off() {
        let mut el = InlineEventList::new();
        let events = [crate::midi::processing::RawMidiEvent {
            offset: 0,
            data: [0x90, 64, 0],
            size: 3,
        }];
        el.fill_from_raw(&events);
        assert_eq!(el.used_count, 1);

        let evt = &el.events[0];
        assert_eq!(evt.r#type, Event_::EventTypes_::kNoteOffEvent as u16);
        unsafe {
            assert_eq!(evt.__field0.noteOff.pitch, 64);
            assert!((evt.__field0.noteOff.velocity - 0.0).abs() < 1e-5);
        }
    }

    #[test]
    fn event_list_fill_from_raw_note_off() {
        let mut el = InlineEventList::new();
        let events = [crate::midi::processing::RawMidiEvent {
            offset: 20,
            data: [0x80, 72, 64],
            size: 3,
        }];
        el.fill_from_raw(&events);
        assert_eq!(el.used_count, 1);

        let evt = &el.events[0];
        assert_eq!(evt.r#type, Event_::EventTypes_::kNoteOffEvent as u16);
        unsafe {
            assert_eq!(evt.__field0.noteOff.pitch, 72);
            assert!((evt.__field0.noteOff.velocity - 64.0 / 127.0).abs() < 1e-5);
        }
    }

    #[test]
    fn event_list_fill_from_raw_channel_extraction() {
        let mut el = InlineEventList::new();
        let events = [crate::midi::processing::RawMidiEvent {
            offset: 0,
            data: [0x95, 60, 80],
            size: 3,
        }];
        el.fill_from_raw(&events);
        unsafe {
            assert_eq!(el.events[0].__field0.noteOn.channel, 5);
        }
    }

    #[test]
    fn event_list_fill_from_raw_cc_ignored() {
        let mut el = InlineEventList::new();
        let events = [crate::midi::processing::RawMidiEvent {
            offset: 0,
            data: [0xB0, 1, 64],
            size: 3,
        }];
        el.fill_from_raw(&events);
        assert_eq!(el.used_count, 0);
    }

    #[test]
    fn event_list_fill_from_raw_short_message_skipped() {
        let mut el = InlineEventList::new();
        let events = [crate::midi::processing::RawMidiEvent {
            offset: 0,
            data: [0x90, 60, 0],
            size: 2,
        }];
        el.fill_from_raw(&events);
        assert_eq!(el.used_count, 0);
    }

    #[test]
    fn event_list_fill_from_raw_mixed_events() {
        let mut el = InlineEventList::new();
        let events = [
            crate::midi::processing::RawMidiEvent {
                offset: 0,
                data: [0x90, 60, 100],
                size: 3,
            },
            crate::midi::processing::RawMidiEvent {
                offset: 48,
                data: [0xB0, 1, 64],
                size: 3,
            },
            crate::midi::processing::RawMidiEvent {
                offset: 96,
                data: [0x80, 60, 0],
                size: 3,
            },
        ];
        el.fill_from_raw(&events);
        assert_eq!(el.used_count, 2);
    }

    #[test]
    fn event_list_fill_from_raw_resets_first() {
        let mut el = InlineEventList::new();
        el.add_note_on(0, 0, 60, 0.5);
        el.add_note_on(0, 0, 64, 0.5);
        assert_eq!(el.used_count, 2);

        el.fill_from_raw(&[]);
        assert_eq!(el.used_count, 0);
    }
}

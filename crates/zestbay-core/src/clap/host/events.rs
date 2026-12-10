use super::*;

pub(super) fn collect_param_events(
    params: &[ClapParam],
    cookies: &[AtomicPtr<c_void>],
    slots: &[PortSlot],
    rt: &mut RtState,
) {
    rt.param_events.clear();
    let sources = params.iter().zip(cookies).zip(slots);
    for (((p, cookie), slot), last) in sources.zip(rt.last_applied.iter_mut()) {
        let v = slot.value.load() as f64;
        if v != *last {
            if rt.param_events.len() == rt.param_events.capacity() {
                break;
            }
            *last = v;
            rt.param_events.push(clap_event_param_value {
                header: event_header::<clap_event_param_value>(CLAP_EVENT_PARAM_VALUE, 0),
                param_id: p.id,
                cookie: cookie.load(Ordering::Acquire),
                note_id: -1,
                port_index: -1,
                channel: -1,
                key: -1,
                value: v,
            });
        }
    }
}

#[inline]
pub(super) fn collect_midi_events(
    midi_events: &[crate::midi::processing::RawMidiEvent],
    n: usize,
    rt: &mut RtState,
) {
    rt.midi_events.clear();
    for evt in midi_events.iter().take(MAX_MIDI_EVENTS) {
        rt.midi_events.push(clap_event_midi {
            header: event_header::<clap_event_midi>(
                CLAP_EVENT_MIDI,
                evt.offset.min(n as u32 - 1),
            ),
            port_index: 0,
            data: evt.data,
        });
    }
}

fn event_header<T>(type_: u16, time: u32) -> clap_event_header {
    clap_event_header {
        size: std::mem::size_of::<T>() as u32,
        time,
        space_id: CLAP_CORE_EVENT_SPACE_ID,
        type_,
        flags: 0,
    }
}

pub(super) struct InputEvents<'a> {
    pub(super) params: &'a [clap_event_param_value],
    pub(super) midi: &'a [clap_event_midi],
}

impl InputEvents<'_> {
    pub(super) fn as_clap(&self) -> clap_input_events {
        clap_input_events {
            ctx: self as *const Self as *mut c_void,
            size: Some(input_events_size),
            get: Some(input_events_get),
        }
    }
}

unsafe extern "C" fn input_events_size(list: *const clap_input_events) -> u32 {
    unsafe {
        let data = &*((*list).ctx as *const InputEvents);
        (data.params.len() + data.midi.len()) as u32
    }
}

unsafe extern "C" fn input_events_get(
    list: *const clap_input_events,
    index: u32,
) -> *const clap_event_header {
    unsafe {
        let data = &*((*list).ctx as *const InputEvents);
        let idx = index as usize;
        if let Some(e) = data.params.get(idx) {
            return &e.header;
        }
        match data.midi.get(idx - data.params.len()) {
            Some(e) => &e.header,
            None => std::ptr::null(),
        }
    }
}

pub(super) struct OutputEvents<'a> {
    pub(super) id_index: &'a [(clap_id, usize)],
    pub(super) slots: &'a [PortSlot],
    pub(super) last_applied: *mut f64,
    pub(super) midi: *mut crate::midi::processing::MidiSink,
}

fn note_event_to_midi(on: bool, ev: &clap_event_note) -> Option<[u8; 3]> {
    if !(0..128).contains(&ev.key) {
        return None;
    }
    let channel = ev.channel.clamp(0, 15) as u8;
    let velocity = (ev.velocity.clamp(0.0, 1.0) * 127.0).round() as u8;
    Some(if on {
        [0x90 | channel, ev.key as u8, velocity.max(1)]
    } else {
        [0x80 | channel, ev.key as u8, velocity]
    })
}

fn midi_message_len(status: u8) -> usize {
    match status & 0xF0 {
        0xC0 | 0xD0 => 2,
        0xF0 => match status {
            0xF1 | 0xF3 => 2,
            0xF2 => 3,
            _ => 1,
        },
        _ => 3,
    }
}

unsafe fn push_midi_output(sink: &mut crate::midi::processing::MidiSink, event: *const clap_event_header) {
    unsafe {
        let hdr = &*event;
        match hdr.type_ {
            CLAP_EVENT_NOTE_ON | CLAP_EVENT_NOTE_OFF => {
                let ev = event.cast::<clap_event_note>().read_unaligned();
                if let Some(msg) = note_event_to_midi(hdr.type_ == CLAP_EVENT_NOTE_ON, &ev) {
                    sink.push(ev.port_index.max(0) as usize, hdr.time, &msg);
                }
            }
            CLAP_EVENT_MIDI => {
                let ev = event.cast::<clap_event_midi>().read_unaligned();
                if ev.data[0] & 0x80 != 0 {
                    let len = midi_message_len(ev.data[0]);
                    sink.push(ev.port_index as usize, hdr.time, &ev.data[..len]);
                }
            }
            CLAP_EVENT_MIDI_SYSEX => {
                let ev = event.cast::<clap_event_midi_sysex>().read_unaligned();
                if !ev.buffer.is_null() && ev.size > 0 {
                    let data = std::slice::from_raw_parts(ev.buffer, ev.size as usize);
                    sink.push(ev.port_index as usize, hdr.time, data);
                }
            }
            _ => {}
        }
    }
}

impl OutputEvents<'_> {
    pub(super) fn as_clap(&self) -> clap_output_events {
        clap_output_events {
            ctx: self as *const Self as *mut c_void,
            try_push: Some(output_events_try_push),
        }
    }
}

unsafe extern "C" fn output_events_try_push(
    list: *const clap_output_events,
    event: *const clap_event_header,
) -> bool {
    unsafe {
        if list.is_null() || event.is_null() || (*list).ctx.is_null() {
            return false;
        }
        let ctx = &*((*list).ctx as *const OutputEvents);
        let hdr = &*event;
        if hdr.space_id == CLAP_CORE_EVENT_SPACE_ID
            && hdr.type_ != CLAP_EVENT_PARAM_VALUE
            && let Some(sink) = ctx.midi.as_mut()
        {
            push_midi_output(sink, event);
        }
        if hdr.space_id == CLAP_CORE_EVENT_SPACE_ID && hdr.type_ == CLAP_EVENT_PARAM_VALUE {
            let ev = event.cast::<clap_event_param_value>().read_unaligned();
            if let Ok(pos) = ctx.id_index.binary_search_by_key(&ev.param_id, |&(id, _)| id) {
                let idx = ctx.id_index[pos].1;
                if let Some(slot) = ctx.slots.get(idx) {
                    let v = ev.value as f32;
                    slot.value.store(v);
                    *ctx.last_applied.add(idx) = v as f64;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(id: u32, idx: usize) -> ClapParam {
        ClapParam {
            id,
            port_index: idx,
            name: String::new(),
            min: 0.0,
            max: 1.0,
            default: 0.0,
            is_toggle: false,
            step_count: 0,
        }
    }

    fn slots(vals: &[f32]) -> Vec<PortSlot> {
        vals.iter()
            .enumerate()
            .map(|(i, &v)| PortSlot {
                port_index: i,
                value: AtomicF32::new(v),
            })
            .collect()
    }

    #[test]
    fn param_events_only_for_changed_slots() {
        let params = vec![param(10, 0), param(20, 1)];
        let mut handles = [1u8, 2];
        let cookies = handles.each_mut().map(|h| AtomicPtr::new((h as *mut u8).cast::<c_void>()));
        let s = slots(&[0.25, 0.5]);
        let mut rt = RtState::new(&[], &[], vec![0.25, 0.5]);

        collect_param_events(&params, &cookies, &s, &mut rt);
        assert!(rt.param_events.is_empty());

        s[1].value.store(0.75);
        collect_param_events(&params, &cookies, &s, &mut rt);
        assert_eq!(rt.param_events.len(), 1);
        assert_eq!(rt.param_events[0].param_id, 20);
        assert_eq!(rt.param_events[0].value, 0.75);
        assert_eq!(rt.param_events[0].cookie, (&raw mut handles[1]).cast::<c_void>());

        collect_param_events(&params, &cookies, &s, &mut rt);
        assert!(rt.param_events.is_empty());
    }

    #[test]
    fn param_events_never_exceed_capacity() {
        let params = vec![param(1, 0), param(2, 1)];
        let cookies = [const { AtomicPtr::new(std::ptr::null_mut()) }; 2];
        let s = slots(&[1.0, 1.0]);
        let mut rt = RtState::new(&[], &[], vec![0.0, 0.0]);
        let cap = rt.param_events.capacity();
        collect_param_events(&params, &cookies, &s, &mut rt);
        assert_eq!(rt.param_events.len(), 2);
        assert_eq!(rt.param_events.capacity(), cap);
    }

    #[test]
    fn output_param_event_updates_slot_and_last_applied() {
        let s = slots(&[0.0, 0.0]);
        let mut last = vec![0.0f64, 0.0];
        let index = vec![(5u32, 1usize), (7u32, 0usize)];
        let ctx = OutputEvents {
            id_index: &index,
            slots: &s,
            last_applied: last.as_mut_ptr(),
            midi: std::ptr::null_mut(),
        };
        let out = ctx.as_clap();
        let ev = clap_event_param_value {
            header: event_header::<clap_event_param_value>(CLAP_EVENT_PARAM_VALUE, 0),
            param_id: 5,
            cookie: std::ptr::null_mut(),
            note_id: -1,
            port_index: -1,
            channel: -1,
            key: -1,
            value: 0.5,
        };
        assert!(unsafe { output_events_try_push(&out, &ev.header) });
        assert_eq!(s[1].value.load(), 0.5);
        assert_eq!(last[1], 0.5);
        assert_eq!(s[0].value.load(), 0.0);
    }

    #[test]
    fn output_note_and_midi_events_reach_their_ports() {
        use crate::midi::processing::MidiSink;
        let s = slots(&[]);
        let mut last: Vec<f64> = Vec::new();
        let mut sink = MidiSink::new(3);
        sink.begin_cycle();
        sink.set_block(0, 256);
        let ctx = OutputEvents {
            id_index: &[],
            slots: &s,
            last_applied: last.as_mut_ptr(),
            midi: &mut sink,
        };
        let out = ctx.as_clap();
        let note = clap_event_note {
            header: event_header::<clap_event_note>(CLAP_EVENT_NOTE_ON, 10),
            note_id: -1,
            port_index: 2,
            channel: 3,
            key: 60,
            velocity: 1.0,
        };
        let midi = clap_event_midi {
            header: event_header::<clap_event_midi>(CLAP_EVENT_MIDI, 20),
            port_index: 1,
            data: [0xC5, 7, 0],
        };
        let sysex_bytes = [0xF0u8, 0x7D, 0x01, 0xF7];
        let sysex = clap_event_midi_sysex {
            header: event_header::<clap_event_midi_sysex>(CLAP_EVENT_MIDI_SYSEX, 30),
            port_index: 0,
            buffer: sysex_bytes.as_ptr(),
            size: 4,
        };
        unsafe {
            assert!(output_events_try_push(&out, &note.header));
            assert!(output_events_try_push(&out, &midi.header));
            assert!(output_events_try_push(&out, &sysex.header));
        }
        assert_eq!(&sink.output(2)[32..35], &[0x93, 60, 127]);
        assert_eq!(&sink.output(1)[32..34], &[0xC5, 7]);
        assert_eq!(&sink.output(0)[32..36], &sysex_bytes);
        assert_eq!(sink.output(1).len(), 16 + 24);
    }
}

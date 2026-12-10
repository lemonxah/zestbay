use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawMidiEvent {
    pub offset: u32,
    pub data: [u8; 3],
    pub size: u8,
}

impl RawMidiEvent {
    pub const EMPTY: RawMidiEvent = RawMidiEvent {
        offset: 0,
        data: [0; 3],
        size: 0,
    };
}

pub const MAX_MIDI_EVENTS: usize = 256;

pub fn extract_midi_events(seq: &[u8], out: &mut [RawMidiEvent; MAX_MIDI_EVENTS]) -> usize {
    let mut count = 0usize;
    for control in controls(seq) {
        if count == MAX_MIDI_EVENTS {
            break;
        }
        let size = control.value.len();
        if control.kind == libspa::sys::SPA_CONTROL_Midi && (1..=3).contains(&size) {
            let mut event = RawMidiEvent {
                offset: control.offset,
                data: [0; 3],
                size: size as u8,
            };
            event.data[..size].copy_from_slice(control.value);
            out[count] = event;
            count += 1;
        }
    }
    count
}

pub fn chunk_midi_events(
    events: &[RawMidiEvent],
    start: usize,
    len: usize,
    total: usize,
    out: &mut [RawMidiEvent],
) -> usize {
    if len == 0 || total == 0 {
        return 0;
    }
    let end = start + len;
    let mut n = 0;
    for ev in events {
        let off = (ev.offset as usize).min(total - 1);
        if off >= start && off < end && n < out.len() {
            out[n] = RawMidiEvent {
                offset: (off - start) as u32,
                ..*ev
            };
            n += 1;
        }
    }
    n
}

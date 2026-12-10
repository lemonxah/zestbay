use super::*;

#[inline]
fn write_u32(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_ne_bytes());
}

#[inline]
fn read_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_ne_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[inline]
pub(super) fn init_atom_input(buf: &mut [u8], sequence_type_urid: u32) {
    assert!(buf.len() >= 16, "atom buffer too small");
    write_u32(buf, 0, 8);
    write_u32(buf, 4, sequence_type_urid);
    write_u32(buf, 8, 0);
    write_u32(buf, 12, 0);
}

#[inline]
pub(super) fn init_atom_output(buf: &mut [u8], chunk_type_urid: u32) {
    assert!(buf.len() >= 16, "atom buffer too small");
    write_u32(buf, 0, (buf.len() - 8) as u32);
    write_u32(buf, 4, chunk_type_urid);
}

#[inline]
pub(super) fn produced_sequence_len(buf: &[u8], sequence_type_urid: u32) -> Option<usize> {
    if buf.len() < 16 {
        return None;
    }
    let size = read_u32(buf, 0) as usize;
    let type_ = read_u32(buf, 4);
    let total = 8 + size;
    if type_ == sequence_type_urid && size > 8 && total <= buf.len() {
        Some(total)
    } else {
        None
    }
}

#[inline]
pub(super) fn for_each_midi_event(
    buf: &[u8],
    sequence_type_urid: u32,
    midi_event_urid: u32,
    mut f: impl FnMut(u32, &[u8]),
) {
    let Some(total) = produced_sequence_len(buf, sequence_type_urid) else {
        return;
    };
    let mut pos = 16;
    while pos + 16 <= total {
        let frames = i64::from_ne_bytes(buf[pos..pos + 8].try_into().unwrap());
        let size = read_u32(buf, pos + 8) as usize;
        let type_ = read_u32(buf, pos + 12);
        let body = pos + 16;
        if size > total - body {
            break;
        }
        if type_ == midi_event_urid && size > 0 {
            f(frames.clamp(0, u32::MAX as i64) as u32, &buf[body..body + size]);
        }
        pos = (body + size + 7) & !7;
    }
}

#[inline]
pub(super) fn fill_atom_input(
    buf: &mut [u8],
    sequence_type_urid: u32,
    midi_event_urid: u32,
    position_event: &[u8],
    ui_atoms: &AtomPortBuffer,
    midi_events: &[crate::midi::processing::RawMidiEvent],
) -> usize {
    init_atom_input(buf, sequence_type_urid);
    let cap = buf.len();
    let mut write_pos = 16usize;
    if cap >= write_pos + position_event.len() {
        buf[write_pos..write_pos + position_event.len()].copy_from_slice(position_event);
        write_pos += position_event.len();
    }
    let first = write_pos;

    while cap - write_pos >= 16 {
        match ui_atoms.pop_into_rt(&mut buf[write_pos + 8..]) {
            MsgPop::Data(len) => {
                if len < 8 {
                    continue;
                }
                let atom_total = 8 + read_u32(buf, write_pos + 8) as usize;
                if atom_total > len {
                    continue;
                }
                buf[write_pos..write_pos + 8].copy_from_slice(&0i64.to_ne_bytes());
                let event_end = write_pos + 8 + atom_total;
                let padded_end = (write_pos + 8 + atom_total + 7) & !7;
                buf[event_end..padded_end.min(cap)].fill(0);
                write_pos = padded_end;
            }
            MsgPop::TooLarge(_) => {
                if write_pos == first {
                    ui_atoms.discard_rt();
                    continue;
                }
                break;
            }
            MsgPop::Empty => break,
        }
    }

    for evt in midi_events {
        let midi_size = (evt.size as usize).min(evt.data.len());
        if midi_size == 0 {
            continue;
        }
        let padded_event_size = (16 + midi_size + 7) & !7;
        if write_pos + padded_event_size > cap {
            break;
        }
        buf[write_pos..write_pos + 8].copy_from_slice(&(evt.offset as i64).to_ne_bytes());
        write_u32(buf, write_pos + 8, midi_size as u32);
        write_u32(buf, write_pos + 12, midi_event_urid);
        buf[write_pos + 16..write_pos + 16 + midi_size].copy_from_slice(&evt.data[..midi_size]);
        buf[write_pos + 16 + midi_size..write_pos + padded_event_size].fill(0);
        write_pos += padded_event_size;
    }

    write_u32(buf, 0, (write_pos - 8) as u32);
    write_pos
}

pub struct AtomBuf {
    pub port_index: usize,
    data: Box<[u64]>,
}

impl AtomBuf {
    pub(super) fn new(port_index: usize, bytes: usize) -> Self {
        Self {
            port_index,
            data: vec![0u64; bytes.div_ceil(8)].into_boxed_slice(),
        }
    }

    #[inline]
    pub fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.data.as_ptr() as *const u8, self.data.len() * 8) }
    }

    #[inline]
    pub fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe {
            std::slice::from_raw_parts_mut(self.data.as_mut_ptr() as *mut u8, self.data.len() * 8)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::processing::RawMidiEvent;

    #[test]
    fn init_atom_input_is_empty_sequence() {
        let mut buf = vec![0xFFu8; 64];
        init_atom_input(&mut buf, 42);
        assert_eq!(read_u32(&buf, 0), 8);
        assert_eq!(read_u32(&buf, 4), 42);
        assert_eq!(read_u32(&buf, 8), 0);
        assert_eq!(read_u32(&buf, 12), 0);
    }

    #[test]
    fn init_atom_output_is_full_chunk() {
        let mut buf = vec![0xFFu8; 64];
        init_atom_output(&mut buf, 99);
        assert_eq!(read_u32(&buf, 0), 56);
        assert_eq!(read_u32(&buf, 4), 99);
    }

    #[test]
    #[should_panic(expected = "atom buffer too small")]
    fn init_atom_input_too_small() {
        let mut buf = vec![0u8; 8];
        init_atom_input(&mut buf, 1);
    }

    #[test]
    fn produced_sequence_requires_events() {
        let mut buf = vec![0u8; 64];
        init_atom_output(&mut buf, 7);
        assert_eq!(produced_sequence_len(&buf, 5), None);
        init_atom_input(&mut buf, 5);
        assert_eq!(produced_sequence_len(&buf, 5), None);
        write_u32(&mut buf, 0, 8 + 24);
        assert_eq!(produced_sequence_len(&buf, 5), Some(40));
        write_u32(&mut buf, 0, 1000);
        assert_eq!(produced_sequence_len(&buf, 5), None);
    }

    #[test]
    fn midi_events_are_read_from_output_sequence() {
        let mut buf = vec![0u8; 128];
        init_atom_input(&mut buf, 5);
        let mut pos = 16;
        for (frames, type_, body) in [
            (3i64, 2u32, &[0x90u8, 60, 100][..]),
            (10, 9, &[1, 2, 3, 4, 5, 6, 7, 8, 9][..]),
            (40, 2, &[0xC1, 4][..]),
        ] {
            buf[pos..pos + 8].copy_from_slice(&frames.to_ne_bytes());
            write_u32(&mut buf, pos + 8, body.len() as u32);
            write_u32(&mut buf, pos + 12, type_);
            buf[pos + 16..pos + 16 + body.len()].copy_from_slice(body);
            pos = (pos + 16 + body.len() + 7) & !7;
        }
        write_u32(&mut buf, 0, (pos - 8) as u32);

        let mut seen = Vec::new();
        for_each_midi_event(&buf, 5, 2, |frame, data| seen.push((frame, data.to_vec())));
        assert_eq!(seen, vec![(3, vec![0x90, 60, 100]), (40, vec![0xC1, 4])]);

        init_atom_output(&mut buf, 7);
        let mut count = 0;
        for_each_midi_event(&buf, 5, 2, |_, _| count += 1);
        assert_eq!(count, 0);
    }

    fn make_atom(type_: u32, body: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&(body.len() as u32).to_ne_bytes());
        v.extend_from_slice(&type_.to_ne_bytes());
        v.extend_from_slice(body);
        v
    }

    #[test]
    fn fill_atom_input_queues_all_ui_atoms_then_midi() {
        let ui = AtomPortBuffer::new(0);
        ui.write(&make_atom(77, &[1, 2, 3]));
        ui.write(&make_atom(78, &[4, 5, 6, 7, 8, 9, 10, 11]));
        let midi = [RawMidiEvent {
            offset: 5,
            data: [0x90, 60, 100],
            size: 3,
        }];
        let mut buf = vec![0u8; 256];
        let total = fill_atom_input(&mut buf, 1, 2, &[], &ui, &midi);

        assert_eq!(total, 16 + 24 + 24 + 24);
        assert_eq!(read_u32(&buf, 0) as usize, total - 8);
        assert_eq!(read_u32(&buf, 4), 1);
        assert_eq!(read_u32(&buf, 24), 3);
        assert_eq!(read_u32(&buf, 28), 77);
        assert_eq!(&buf[32..35], &[1, 2, 3]);
        assert_eq!(&buf[35..40], &[0, 0, 0, 0, 0]);
        assert_eq!(read_u32(&buf, 48), 8);
        assert_eq!(read_u32(&buf, 52), 78);
        assert_eq!(i64::from_ne_bytes(buf[64..72].try_into().unwrap()), 5);
        assert_eq!(read_u32(&buf, 72), 3);
        assert_eq!(read_u32(&buf, 76), 2);
        assert_eq!(&buf[80..83], &[0x90, 60, 100]);
        assert_eq!(ui.read(), None);
    }

    #[test]
    fn fill_atom_input_leaves_overflow_queued() {
        let ui = AtomPortBuffer::new(0);
        ui.write(&make_atom(1, &[0u8; 16]));
        ui.write(&make_atom(1, &[0u8; 16]));
        let mut buf = vec![0u8; 16 + 32 + 8];
        fill_atom_input(&mut buf, 1, 2, &[], &ui, &[]);
        assert_eq!(read_u32(&buf, 0), 8 + 32);
        assert!(ui.read().is_some());
    }

    #[test]
    fn fill_atom_input_drops_message_that_can_never_fit() {
        let ui = AtomPortBuffer::new(0);
        ui.write(&make_atom(1, &[0u8; 200]));
        ui.write(&make_atom(1, &[9u8; 4]));
        let mut buf = vec![0u8; 64];
        fill_atom_input(&mut buf, 1, 2, &[], &ui, &[]);
        assert_eq!(read_u32(&buf, 0), 8 + 24);
        assert_eq!(&buf[32..36], &[9, 9, 9, 9]);
    }

    #[test]
    fn atom_buf_is_aligned() {
        let ab = AtomBuf::new(0, 100);
        assert_eq!(ab.bytes().as_ptr() as usize % 8, 0);
        assert_eq!(ab.bytes().len(), 104);
    }
}

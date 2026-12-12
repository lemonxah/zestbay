const POD_HEADER_SIZE: usize = 8;
pub(super) const SEQ_HEADER_SIZE: usize = 16;
pub(super) const CONTROL_HEADER_SIZE: usize = 16;

pub fn pod_in_chunk(buffer: &[u8], offset: u32, size: u32) -> Option<&[u8]> {
    let offset = offset as usize;
    let size = size as usize;
    if size < POD_HEADER_SIZE || size > buffer.len() || buffer.len() - size < offset {
        return None;
    }
    let chunk = &buffer[offset..offset + size];
    let body = read_u32(chunk, 0) as usize;
    if body > size - POD_HEADER_SIZE {
        return None;
    }
    Some(&chunk[..POD_HEADER_SIZE + body])
}

/// # Safety
/// `port` must be null or a live PipeWire filter port, and this must be called from that filter's process callback; the returned slice is valid only until the buffer is requeued.
pub unsafe fn midi_input<'a>(port: *mut std::ffi::c_void) -> &'a [u8] {
    if port.is_null() {
        return &[];
    }
    unsafe {
        let b = pipewire::sys::pw_filter_dequeue_buffer(port);
        if b.is_null() {
            return &[];
        }
        let mut found: &[u8] = &[];
        let sb = (*b).buffer;
        if !sb.is_null() && (*sb).n_datas > 0 && !(*sb).datas.is_null() {
            let d = &*(*sb).datas;
            if !d.data.is_null() && !d.chunk.is_null() {
                let buffer = std::slice::from_raw_parts(d.data as *const u8, d.maxsize as usize);
                found = pod_in_chunk(buffer, (*d.chunk).offset, (*d.chunk).size).unwrap_or(&[]);
            }
        }
        pipewire::sys::pw_filter_queue_buffer(port, b);
        found
    }
}

pub struct Control<'a> {
    pub offset: u32,
    pub kind: u32,
    pub value: &'a [u8],
}

pub struct Controls<'a> {
    seq: &'a [u8],
    pos: usize,
    end: usize,
}

pub fn controls(seq: &[u8]) -> Controls<'_> {
    let valid = seq.len() >= SEQ_HEADER_SIZE && read_u32(seq, 4) == libspa::sys::SPA_TYPE_Sequence;
    let end = if valid {
        (POD_HEADER_SIZE + read_u32(seq, 0) as usize).min(seq.len())
    } else {
        0
    };
    Controls {
        seq,
        pos: SEQ_HEADER_SIZE,
        end,
    }
}

impl<'a> Iterator for Controls<'a> {
    type Item = Control<'a>;

    fn next(&mut self) -> Option<Control<'a>> {
        if self.end < CONTROL_HEADER_SIZE || self.pos > self.end - CONTROL_HEADER_SIZE {
            return None;
        }
        let start = self.pos + CONTROL_HEADER_SIZE;
        let size = read_u32(self.seq, self.pos + 8) as usize;
        if size > self.end - start {
            self.pos = self.end;
            return None;
        }
        let control = Control {
            offset: read_u32(self.seq, self.pos),
            kind: read_u32(self.seq, self.pos + 4),
            value: &self.seq[start..start + size],
        };
        self.pos = start + ((size + 7) & !7);
        Some(control)
    }
}

#[inline]
pub(super) fn read_u32(buf: &[u8], at: usize) -> u32 {
    u32::from_ne_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}

#[inline]
pub(super) fn write_u32(buf: &mut [u8], at: usize, v: u32) {
    buf[at..at + 4].copy_from_slice(&v.to_ne_bytes());
}

pub fn copy_sequence_bounded(input: &[u8], out: &mut [u8]) -> usize {
    if out.len() < SEQ_HEADER_SIZE {
        return 0;
    }
    let seq_type = libspa::sys::SPA_TYPE_Sequence;
    write_u32(out, 0, 8);
    write_u32(out, 4, seq_type);
    write_u32(out, 8, 0);
    write_u32(out, 12, 0);

    if input.len() < SEQ_HEADER_SIZE || read_u32(input, 4) != seq_type {
        return SEQ_HEADER_SIZE;
    }
    write_u32(out, 8, read_u32(input, 8));

    let end = (8 + read_u32(input, 0) as usize).min(input.len());
    let mut pos = SEQ_HEADER_SIZE;
    let mut written = SEQ_HEADER_SIZE;
    while pos + CONTROL_HEADER_SIZE <= end {
        let value_size = read_u32(input, pos + 8) as usize;
        let size = CONTROL_HEADER_SIZE + value_size;
        if size > end - pos {
            break;
        }
        let padded = (size + 7) & !7;
        if padded > out.len() - written {
            break;
        }
        out[written..written + size].copy_from_slice(&input[pos..pos + size]);
        out[written + size..written + padded].fill(0);
        written += padded;
        pos += padded;
    }
    write_u32(out, 0, (written - 8) as u32);
    written
}

/// # Safety
/// `out_port` must be null or a live PipeWire filter port, and this must be called from that filter's process callback.
pub unsafe fn write_midi_sequence(out_port: *mut std::ffi::c_void, seq: &[u8]) {
    if out_port.is_null() {
        return;
    }
    unsafe {
        let b = pipewire::sys::pw_filter_dequeue_buffer(out_port);
        if b.is_null() {
            return;
        }
        let sb = (*b).buffer;
        if !sb.is_null() && (*sb).n_datas > 0 && !(*sb).datas.is_null() {
            let d = &mut *(*sb).datas;
            if !d.data.is_null() {
                let out = std::slice::from_raw_parts_mut(d.data as *mut u8, d.maxsize as usize);
                let n = copy_sequence_bounded(seq, out);
                if !d.chunk.is_null() {
                    (*d.chunk).offset = 0;
                    (*d.chunk).size = n as u32;
                    (*d.chunk).stride = 1;
                    (*d.chunk).flags = 0;
                }
            }
        }
        pipewire::sys::pw_filter_queue_buffer(out_port, b);
    }
}

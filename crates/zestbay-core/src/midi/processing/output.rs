use super::*;
use super::sequence::{CONTROL_HEADER_SIZE, SEQ_HEADER_SIZE, write_u32};

pub const MIDI_OUT_CAPACITY: usize = 32 * 1024;

pub struct MidiOutBuffer {
    buf: Box<[u8]>,
    len: usize,
    last_offset: u32,
}

impl MidiOutBuffer {
    pub fn new(capacity: usize) -> Self {
        let mut b = Self {
            buf: vec![0u8; capacity.max(SEQ_HEADER_SIZE)].into_boxed_slice(),
            len: 0,
            last_offset: 0,
        };
        b.clear();
        b
    }

    pub fn clear(&mut self) {
        write_u32(&mut self.buf, 0, 8);
        write_u32(&mut self.buf, 4, libspa::sys::SPA_TYPE_Sequence);
        write_u32(&mut self.buf, 8, 0);
        write_u32(&mut self.buf, 12, 0);
        self.len = SEQ_HEADER_SIZE;
        self.last_offset = 0;
    }

    pub fn push(&mut self, offset: u32, data: &[u8]) -> bool {
        if data.is_empty() {
            return true;
        }
        let size = CONTROL_HEADER_SIZE + data.len();
        let padded = (size + 7) & !7;
        if padded > self.buf.len() - self.len {
            return false;
        }
        let offset = offset.max(self.last_offset);
        let at = self.len;
        write_u32(&mut self.buf, at, offset);
        write_u32(&mut self.buf, at + 4, libspa::sys::SPA_CONTROL_Midi);
        write_u32(&mut self.buf, at + 8, data.len() as u32);
        write_u32(&mut self.buf, at + 12, libspa::sys::SPA_TYPE_Bytes);
        self.buf[at + 16..at + size].copy_from_slice(data);
        self.buf[at + size..at + padded].fill(0);
        self.len += padded;
        self.last_offset = offset;
        write_u32(&mut self.buf, 0, (self.len - 8) as u32);
        true
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

pub struct MidiSink {
    outs: Vec<MidiOutBuffer>,
    block_start: u32,
    block_len: u32,
}

impl MidiSink {
    pub fn new(ports: usize) -> Self {
        Self {
            outs: (0..ports).map(|_| MidiOutBuffer::new(MIDI_OUT_CAPACITY)).collect(),
            block_start: 0,
            block_len: 0,
        }
    }

    pub fn port_count(&self) -> usize {
        self.outs.len()
    }

    pub fn begin_cycle(&mut self) {
        for o in &mut self.outs {
            o.clear();
        }
    }

    pub fn set_block(&mut self, start: usize, len: usize) {
        self.block_start = start as u32;
        self.block_len = len as u32;
    }

    pub fn push(&mut self, port: usize, frame: u32, data: &[u8]) {
        let frame = frame.min(self.block_len.saturating_sub(1));
        if let Some(o) = self.outs.get_mut(port) {
            o.push(self.block_start + frame, data);
        }
    }

    pub fn thru(&mut self, events: &[RawMidiEvent]) {
        for e in events {
            let n = (e.size as usize).min(e.data.len());
            self.push(0, e.offset, &e.data[..n]);
        }
    }

    pub fn output(&self, port: usize) -> &[u8] {
        self.outs.get(port).map_or(&[], |o| o.as_bytes())
    }
}

pub fn midi_out_port_names(plugin_names: &[String]) -> Vec<String> {
    if plugin_names.len() <= 1 {
        return vec!["midi_out".to_string()];
    }
    let mut used: Vec<String> = vec!["midi_in".to_string()];
    let mut out = Vec::with_capacity(plugin_names.len());
    for (i, name) in plugin_names.iter().enumerate() {
        let clean: String = name.chars().filter(|c| *c != '\0').collect();
        let clean = clean.trim();
        let base = if clean.is_empty() {
            format!("midi_out_{}", i + 1)
        } else {
            clean.to_string()
        };
        let mut candidate = base.clone();
        let mut n = 2;
        while used.iter().any(|u| u == &candidate) {
            candidate = format!("{} {}", base, n);
            n += 1;
        }
        used.push(candidate.clone());
        out.push(candidate);
    }
    out
}

use super::*;

fn controls(seq: &[u8]) -> Vec<(u32, Vec<u8>)> {
    let end = 8 + read_u32(seq, 0) as usize;
    let mut pos = SEQ_HEADER_SIZE;
    let mut v = Vec::new();
    while pos + CONTROL_HEADER_SIZE <= end {
        assert_eq!(read_u32(seq, pos + 4), libspa::sys::SPA_CONTROL_Midi);
        assert_eq!(read_u32(seq, pos + 12), libspa::sys::SPA_TYPE_Bytes);
        let n = read_u32(seq, pos + 8) as usize;
        v.push((read_u32(seq, pos), seq[pos + 16..pos + 16 + n].to_vec()));
        pos += (CONTROL_HEADER_SIZE + n + 7) & !7;
    }
    assert_eq!(pos, end);
    v
}

#[test]
fn midi_out_buffer_builds_sequence() {
    let mut b = MidiOutBuffer::new(256);
    assert_eq!(b.as_bytes().len(), SEQ_HEADER_SIZE);
    assert!(b.push(5, &[0x90, 60, 100]));
    assert!(b.push(9, &[0xF0, 1, 2, 3, 4, 5, 0xF7]));
    assert!(b.push(2, &[0x80, 60, 0]));
    assert_eq!(
        controls(b.as_bytes()),
        vec![
            (5, vec![0x90, 60, 100]),
            (9, vec![0xF0, 1, 2, 3, 4, 5, 0xF7]),
            (9, vec![0x80, 60, 0]),
        ]
    );
    let mut out = vec![0u8; 1024];
    let n = copy_sequence_bounded(b.as_bytes(), &mut out);
    assert_eq!(&out[..n], b.as_bytes());
    b.clear();
    assert!(controls(b.as_bytes()).is_empty());
}

#[test]
fn midi_out_buffer_drops_when_full() {
    let mut b = MidiOutBuffer::new(SEQ_HEADER_SIZE + 24);
    assert!(b.push(0, &[0x90, 60, 100]));
    assert!(!b.push(1, &[0x90, 61, 100]));
    assert_eq!(controls(b.as_bytes()).len(), 1);
}

#[test]
fn plugin_output_becomes_one_sequence_per_port() {
    let mut outs = MidiOutputs::new(2);
    outs.sink().begin_cycle();
    outs.sink().set_block(0, 64);
    outs.sink().push(1, 10, &[0x90, 60, 100]);
    outs.sink().set_block(64, 32);
    outs.sink().push(1, 3, &[0x80, 60, 0]);
    outs.sink().push(0, 500, &[0xB0, 7, 1]);
    outs.encode();
    assert_eq!(controls(outs.output(0)), vec![(95, vec![0xB0, 7, 1])]);
    assert_eq!(
        controls(outs.output(1)),
        vec![(10, vec![0x90, 60, 100]), (67, vec![0x80, 60, 0])]
    );
    outs.sink().begin_cycle();
    outs.encode();
    assert!(controls(outs.output(1)).is_empty());
    assert!(outs.output(2).is_empty());
}

#[test]
fn midi_out_port_names_rules() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(midi_out_port_names(&[]), s(&["midi_out"]));
    assert_eq!(midi_out_port_names(&s(&["Arp Out"])), s(&["midi_out"]));
    assert_eq!(
        midi_out_port_names(&s(&["MIDI Program 1", "MIDI Program 2"])),
        s(&["MIDI Program 1", "MIDI Program 2"])
    );
    assert_eq!(
        midi_out_port_names(&s(&["Out", "Out", "", "midi_in"])),
        s(&["Out", "Out 2", "midi_out_3", "midi_in 2"])
    );
}

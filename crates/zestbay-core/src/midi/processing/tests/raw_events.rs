use super::*;

#[test]
fn extracted_events_keep_their_offsets_and_skip_long_messages() {
    let seq = build_sequence(&[
        (5, &[0x90, 60, 100]),
        (9, &[0xF0, 1, 2, 3, 0xF7]),
        (700, &[0xC0, 4]),
    ]);
    let mut events = [RawMidiEvent::EMPTY; MAX_MIDI_EVENTS];
    assert_eq!(extract_midi_events(&seq, &mut events), 2);
    assert_eq!((events[0].offset, events[0].size), (5, 3));
    assert_eq!(events[0].data, [0x90, 60, 100]);
    assert_eq!((events[1].offset, events[1].size), (700, 2));
    assert_eq!(events[1].data, [0xC0, 4, 0]);
}

#[test]
fn more_events_than_fit_are_dropped_not_overrun() {
    let note: &[u8] = &[0x90, 60, 100];
    let many: Vec<(u32, &[u8])> = (0..MAX_MIDI_EVENTS as u32 + 50).map(|i| (i, note)).collect();
    let seq = build_sequence(&many);
    let mut events = [RawMidiEvent::EMPTY; MAX_MIDI_EVENTS];
    assert_eq!(extract_midi_events(&seq, &mut events), MAX_MIDI_EVENTS);
    assert_eq!(events[MAX_MIDI_EVENTS - 1].offset, MAX_MIDI_EVENTS as u32 - 1);
}

fn ev(offset: u32) -> RawMidiEvent {
    RawMidiEvent {
        offset,
        data: [0x90, 60, 100],
        size: 3,
        ..RawMidiEvent::EMPTY
    }
}

#[test]
fn chunk_events_split_and_rebase() {
    let events = [ev(0), ev(8191), ev(8192), ev(10000), ev(20000)];
    let mut out = [RawMidiEvent::EMPTY; MAX_MIDI_EVENTS];

    let n = chunk_midi_events(&events, 0, 8192, 12000, &mut out);
    assert_eq!(n, 2);
    assert_eq!(out[0].offset, 0);
    assert_eq!(out[1].offset, 8191);

    let n = chunk_midi_events(&events, 8192, 12000 - 8192, 12000, &mut out);
    assert_eq!(n, 3);
    assert_eq!(out[0].offset, 0);
    assert_eq!(out[1].offset, 10000 - 8192);
    assert_eq!(out[2].offset, 12000 - 1 - 8192);
}

#[test]
fn chunk_events_respects_output_capacity() {
    let events = [ev(0), ev(1), ev(2)];
    let mut out = [RawMidiEvent::EMPTY; 2];
    assert_eq!(chunk_midi_events(&events, 0, 16, 16, &mut out), 2);
}

#[test]
fn raw_midi_event_copy() {
    let evt = RawMidiEvent {
        offset: 42,
        data: [0x90, 60, 100],
        size: 3,
        ..RawMidiEvent::EMPTY
    };
    let copy = evt;
    assert_eq!(copy.offset, 42);
    assert_eq!(copy.data, [0x90, 60, 100]);
    assert_eq!(copy.size, 3);
}

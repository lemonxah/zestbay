use super::*;

#[test]
fn handle_message_pushes_parameter_event() {
    let (entry, pu) = make_entry(0.0, 1.0, MappingMode::Continuous, false);
    let mappings = ResolvedMappings::new(vec![entry]);
    let mut state = MidiProcessingState::new();
    let learn = LearnFlags::new();
    let (mut tx, mut rx) = rtrb::RingBuffer::new(4);

    handle_midi_message(&mut state, &learn, &mappings, &mut tx, [0xB0, 1, 127]);
    assert!((pu.control_inputs[0].value.load() - 1.0).abs() < 1e-6);
    assert_eq!(
        rx.pop(),
        Ok(RtEvent::ParameterChanged {
            instance_id: 1,
            port_index: 0,
            value: 1.0
        })
    );
    handle_midi_message(&mut state, &learn, &mappings, &mut tx, [0xB0, 2, 127]);
    assert!(rx.pop().is_err());
}

#[test]
fn handle_message_drops_when_queue_full() {
    let (entry, pu) = make_entry(0.0, 1.0, MappingMode::Continuous, false);
    let mappings = ResolvedMappings::new(vec![entry]);
    let mut state = MidiProcessingState::new();
    let learn = LearnFlags::new();
    let (mut tx, rx) = rtrb::RingBuffer::new(1);

    handle_midi_message(&mut state, &learn, &mappings, &mut tx, [0xB0, 1, 0]);
    handle_midi_message(&mut state, &learn, &mappings, &mut tx, [0xB0, 1, 127]);
    assert!((pu.control_inputs[0].value.load() - 1.0).abs() < 1e-6);
    assert_eq!(rx.slots(), 1);
}

#[test]
fn note_off_releases_momentary() {
    let (entry, pu) = make_entry_typed(
        0.0,
        1.0,
        MappingMode::Momentary,
        false,
        MidiMessageType::Note,
    );
    let mappings = ResolvedMappings::new(vec![entry]);
    let mut state = MidiProcessingState::new();
    let learn = LearnFlags::new();
    let (mut tx, _rx) = rtrb::RingBuffer::new(8);

    handle_midi_message(&mut state, &learn, &mappings, &mut tx, [0x90, 1, 20]);
    assert_eq!(pu.control_inputs[0].value.load(), 1.0);
    handle_midi_message(&mut state, &learn, &mappings, &mut tx, [0x80, 1, 100]);
    assert_eq!(pu.control_inputs[0].value.load(), 0.0);
}

#[test]
fn learn_captures_once() {
    let mappings = ResolvedMappings::empty();
    let mut state = MidiProcessingState::new();
    let learn = LearnFlags::new();
    learn.set(true);
    let (mut tx, mut rx) = rtrb::RingBuffer::new(8);

    handle_midi_message(&mut state, &learn, &mappings, &mut tx, [0x83, 60, 0]);
    assert!(rx.pop().is_err());
    handle_midi_message(&mut state, &learn, &mappings, &mut tx, [0x93, 60, 5]);
    handle_midi_message(&mut state, &learn, &mappings, &mut tx, [0xB0, 7, 5]);
    assert_eq!(
        rx.pop(),
        Ok(RtEvent::LearnCaptured {
            channel: 3,
            number: 60,
            message_type: MidiMessageType::Note
        })
    );
    assert!(rx.pop().is_err());
}

#[test]
fn learn_retries_when_queue_full() {
    let mappings = ResolvedMappings::empty();
    let mut state = MidiProcessingState::new();
    let learn = LearnFlags::new();
    learn.set(true);
    let (mut tx, mut rx) = rtrb::RingBuffer::new(1);
    tx.push(RtEvent::ParameterChanged {
        instance_id: 0,
        port_index: 0,
        value: 0.0,
    })
    .unwrap();

    handle_midi_message(&mut state, &learn, &mappings, &mut tx, [0xB0, 7, 5]);
    assert!(!learn.captured.load(Ordering::SeqCst));
    rx.pop().unwrap();
    handle_midi_message(&mut state, &learn, &mappings, &mut tx, [0xB0, 7, 5]);
    assert!(matches!(
        rx.pop(),
        Ok(RtEvent::LearnCaptured { number: 7, .. })
    ));
}

#[test]
fn a_mapped_controller_in_a_sequence_moves_its_parameter() {
    let (entry, updates) = make_entry(0.0, 1.0, MappingMode::Continuous, false);
    let mappings = ResolvedMappings::new(vec![entry]);
    let learn = LearnFlags::new();
    let mut state = MidiProcessingState::new();
    let (mut tx, rx) = rtrb::RingBuffer::new(8);
    let seq = build_sequence(&[(0, &[0xB0, 1, 127]), (4, &[0xB0, 1])]);
    process_midi_buffer(&seq, &mut state, &learn, &mappings, &mut tx);
    assert!((updates.control_inputs[0].value.load() - 1.0).abs() < 1e-6);
    assert_eq!(rx.slots(), 1);
}

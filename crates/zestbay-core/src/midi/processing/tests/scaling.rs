use super::*;

fn cc(entry: &ResolvedMappingEntry, state: &mut MidiProcessingState, value: u8) -> Option<f32> {
    compute_mapped_value(entry, state, MidiMessageType::Cc, 0, 1, value)
}

fn note(entry: &ResolvedMappingEntry, state: &mut MidiProcessingState, vel: u8) -> Option<f32> {
    compute_mapped_value(entry, state, MidiMessageType::Note, 0, 1, vel)
}

#[test]
fn continuous_min_value() {
    let (entry, _pu) = make_entry(0.0, 1.0, MappingMode::Continuous, false);
    let mut state = MidiProcessingState::new();
    let result = cc(&entry, &mut state, 0);
    assert!((result.unwrap() - 0.0).abs() < 1e-5);
}

#[test]
fn continuous_max_value() {
    let (entry, _pu) = make_entry(0.0, 1.0, MappingMode::Continuous, false);
    let mut state = MidiProcessingState::new();
    let result = cc(&entry, &mut state, 127);
    assert!((result.unwrap() - 1.0).abs() < 1e-5);
}

#[test]
fn continuous_mid_value() {
    let (entry, _pu) = make_entry(0.0, 1.0, MappingMode::Continuous, false);
    let mut state = MidiProcessingState::new();
    let result = cc(&entry, &mut state, 64);
    let expected = 64.0 / 127.0;
    assert!((result.unwrap() - expected).abs() < 1e-5);
}

#[test]
fn continuous_custom_range() {
    let (entry, _pu) = make_entry(20.0, 20000.0, MappingMode::Continuous, false);
    let mut state = MidiProcessingState::new();

    let at_zero = cc(&entry, &mut state, 0).unwrap();
    assert!((at_zero - 20.0).abs() < 1e-3);

    let at_max = cc(&entry, &mut state, 127).unwrap();
    assert!((at_max - 20000.0).abs() < 1e-3);
}

#[test]
fn continuous_logarithmic() {
    let (entry, _pu) = make_entry(20.0, 20000.0, MappingMode::Continuous, true);
    let mut state = MidiProcessingState::new();

    let at_zero = cc(&entry, &mut state, 0).unwrap();
    assert!((at_zero - 20.0).abs() < 1e-3);

    let at_max = cc(&entry, &mut state, 127).unwrap();
    assert!((at_max - 20000.0).abs() < 1.0);

    let at_mid = cc(&entry, &mut state, 64).unwrap();
    let linear_mid = (20.0 + 20000.0) / 2.0;
    assert!(at_mid < linear_mid);
}

#[test]
fn continuous_stepped_param_rounds() {
    let (mut entry, _pu) = make_entry(0.0, 4.0, MappingMode::Continuous, false);
    entry.step_count = 4;
    let mut state = MidiProcessingState::new();

    for v in 0..=127u8 {
        let out = cc(&entry, &mut state, v).unwrap();
        assert_eq!(out, out.round(), "value {} gave {}", v, out);
    }
    assert_eq!(cc(&entry, &mut state, 0), Some(0.0));
    assert_eq!(cc(&entry, &mut state, 127), Some(4.0));
    assert_eq!(cc(&entry, &mut state, 64), Some(2.0));
}

#[test]
fn continuous_toggle_param_snaps() {
    let (mut entry, _pu) = make_entry(0.0, 1.0, MappingMode::Continuous, false);
    entry.is_toggle = true;
    let mut state = MidiProcessingState::new();
    assert_eq!(cc(&entry, &mut state, 30), Some(0.0));
    assert_eq!(cc(&entry, &mut state, 100), Some(1.0));
    assert_eq!(note(&entry, &mut state, 5), Some(1.0));
    assert_eq!(note(&entry, &mut state, 0), Some(0.0));
}

#[test]
fn momentary_above_threshold() {
    let (entry, _pu) = make_entry(0.0, 1.0, MappingMode::Momentary, false);
    let mut state = MidiProcessingState::new();
    assert_eq!(cc(&entry, &mut state, 64), Some(1.0));
}

#[test]
fn momentary_at_threshold() {
    let (entry, _pu) = make_entry(0.0, 1.0, MappingMode::Momentary, false);
    let mut state = MidiProcessingState::new();
    assert_eq!(cc(&entry, &mut state, 63), Some(0.0));
}

#[test]
fn momentary_zero() {
    let (entry, _pu) = make_entry(0.0, 1.0, MappingMode::Momentary, false);
    let mut state = MidiProcessingState::new();
    assert_eq!(cc(&entry, &mut state, 0), Some(0.0));
}

#[test]
fn momentary_max() {
    let (entry, _pu) = make_entry(0.0, 1.0, MappingMode::Momentary, false);
    let mut state = MidiProcessingState::new();
    assert_eq!(cc(&entry, &mut state, 127), Some(1.0));
}

#[test]
fn momentary_note_soft_hit_is_on() {
    let (entry, _pu) = make_entry_typed(
        0.0,
        1.0,
        MappingMode::Momentary,
        false,
        MidiMessageType::Note,
    );
    let mut state = MidiProcessingState::new();
    assert_eq!(note(&entry, &mut state, 1), Some(1.0));
    assert_eq!(note(&entry, &mut state, 40), Some(1.0));
    assert_eq!(note(&entry, &mut state, 0), Some(0.0));
}

#[test]
fn toggle_first_press_turns_on() {
    let (entry, pu) = make_entry(0.0, 1.0, MappingMode::Toggle, false);
    pu.control_inputs[0].value.store(0.0);
    let mut state = MidiProcessingState::new();
    assert_eq!(cc(&entry, &mut state, 127), Some(1.0));
}

#[test]
fn toggle_second_press_turns_off() {
    let (entry, pu) = make_entry(0.0, 1.0, MappingMode::Toggle, false);
    pu.control_inputs[0].value.store(1.0);
    let mut state = MidiProcessingState::new();
    assert_eq!(cc(&entry, &mut state, 127), Some(0.0));
}

#[test]
fn toggle_hold_returns_none() {
    let (entry, _pu) = make_entry(0.0, 1.0, MappingMode::Toggle, false);
    let mut state = MidiProcessingState::new();
    cc(&entry, &mut state, 127);
    assert_eq!(cc(&entry, &mut state, 127), None);
}

#[test]
fn toggle_release_returns_none() {
    let (entry, _pu) = make_entry(0.0, 1.0, MappingMode::Toggle, false);
    let mut state = MidiProcessingState::new();
    assert_eq!(cc(&entry, &mut state, 0), None);
}

#[test]
fn toggle_press_release_press_toggles_twice() {
    let (entry, pu) = make_entry(0.0, 1.0, MappingMode::Toggle, false);
    pu.control_inputs[0].value.store(0.0);
    let mut state = MidiProcessingState::new();

    assert_eq!(cc(&entry, &mut state, 127), Some(1.0));
    pu.control_inputs[0].value.store(1.0);
    assert_eq!(cc(&entry, &mut state, 0), None);
    assert_eq!(cc(&entry, &mut state, 127), Some(0.0));
}

#[test]
fn toggle_note_soft_hit_toggles() {
    let (entry, pu) =
        make_entry_typed(0.0, 1.0, MappingMode::Toggle, false, MidiMessageType::Note);
    let mut state = MidiProcessingState::new();
    assert_eq!(note(&entry, &mut state, 10), Some(1.0));
    pu.control_inputs[0].value.store(1.0);
    assert_eq!(note(&entry, &mut state, 0), None);
    assert_eq!(note(&entry, &mut state, 3), Some(0.0));
}

#[test]
fn toggle_state_is_per_type_channel_number() {
    let (entry, pu) = make_entry(0.0, 1.0, MappingMode::Toggle, false);
    let mut state = MidiProcessingState::new();
    assert!(compute_mapped_value(&entry, &mut state, MidiMessageType::Cc, 0, 1, 127).is_some());
    pu.control_inputs[0].value.store(1.0);
    assert!(compute_mapped_value(&entry, &mut state, MidiMessageType::Cc, 1, 1, 127).is_some());
    assert!(
        compute_mapped_value(&entry, &mut state, MidiMessageType::Note, 0, 1, 127).is_some()
    );
    assert!(compute_mapped_value(&entry, &mut state, MidiMessageType::Cc, 0, 1, 127).is_none());
}

use super::*;

pub fn process_midi_buffer(
    seq: &[u8],
    state: &mut MidiProcessingState,
    learn: &LearnFlags,
    mappings: &ResolvedMappings,
    events: &mut rtrb::Producer<RtEvent>,
) {
    for control in controls(seq) {
        if control.kind == libspa::sys::SPA_CONTROL_Midi
            && let [status, number, value, ..] = *control.value
        {
            handle_midi_message(state, learn, mappings, events, [status, number, value]);
        }
    }
}

pub fn handle_midi_message(
    state: &mut MidiProcessingState,
    learn: &LearnFlags,
    mappings: &ResolvedMappings,
    events: &mut rtrb::Producer<RtEvent>,
    msg: [u8; 3],
) {
    let status = msg[0];
    let channel = status & 0x0F;
    let (message_type, number, value) = match status & 0xF0 {
        0xB0 => (MidiMessageType::Cc, msg[1], msg[2]),
        0x90 => (MidiMessageType::Note, msg[1], msg[2]),
        0x80 => (MidiMessageType::Note, msg[1], 0),
        _ => return,
    };

    if learn.mode.load(Ordering::Acquire) {
        learn.capture(events, message_type, channel, number, value);
        return;
    }

    let Some(entry) = mappings.find_any_device(channel, number, message_type) else {
        return;
    };

    let Some(new_value) = compute_mapped_value(entry, state, message_type, channel, number, value)
    else {
        return;
    };

    set_mapped_parameter(entry, events, new_value);
}

#[inline]
fn set_mapped_parameter(
    entry: &ResolvedMappingEntry,
    events: &mut rtrb::Producer<RtEvent>,
    new_value: f32,
) {
    if let Some(slot) = entry
        .port_updates
        .control_inputs
        .iter()
        .find(|s| s.port_index == entry.port_index)
    {
        slot.value.store(new_value);
    }

    push_event(
        events,
        RtEvent::ParameterChanged {
            instance_id: entry.instance_id,
            port_index: entry.port_index,
            value: new_value,
        },
    );
}

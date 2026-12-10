use super::*;

const TOGGLE_SLOTS: usize = 2 * 16 * 128;

#[inline]
fn toggle_index(message_type: MidiMessageType, channel: u8, number: u8) -> usize {
    let t = match message_type {
        MidiMessageType::Cc => 0,
        MidiMessageType::Note => 1,
    };
    (t * 16 + (channel & 0x0F) as usize) * 128 + (number & 0x7F) as usize
}

pub struct MidiProcessingState {
    toggle_prev: [bool; TOGGLE_SLOTS],
}

impl MidiProcessingState {
    pub fn new() -> Self {
        Self {
            toggle_prev: [false; TOGGLE_SLOTS],
        }
    }
}

#[inline]
pub(crate) fn is_pressed(message_type: MidiMessageType, value: u8) -> bool {
    match message_type {
        MidiMessageType::Note => value > 0,
        MidiMessageType::Cc => value > 63,
    }
}

#[inline]
pub(crate) fn compute_mapped_value(
    entry: &ResolvedMappingEntry,
    state: &mut MidiProcessingState,
    message_type: MidiMessageType,
    channel: u8,
    number: u8,
    value: u8,
) -> Option<f32> {
    let pressed = is_pressed(message_type, value);
    match entry.mode {
        MappingMode::Continuous => {
            if entry.is_toggle {
                return Some(if pressed { entry.max } else { entry.min });
            }
            let t = value as f32 / 127.0;
            if entry.step_count > 0 {
                let steps = entry.step_count as f32;
                return Some(entry.min + (t * steps).round() / steps * (entry.max - entry.min));
            }
            if entry.is_logarithmic {
                Some(entry.min * (entry.max / entry.min).powf(t))
            } else {
                Some(entry.min + t * (entry.max - entry.min))
            }
        }
        MappingMode::Toggle => {
            let idx = toggle_index(message_type, channel, number);
            let prev = state.toggle_prev[idx];
            state.toggle_prev[idx] = pressed;

            if pressed && !prev {
                let slot = entry
                    .port_updates
                    .control_inputs
                    .iter()
                    .find(|s| s.port_index == entry.port_index)?;
                let current = slot.value.load();
                let mid = (entry.min + entry.max) / 2.0;
                if current > mid {
                    Some(entry.min)
                } else {
                    Some(entry.max)
                }
            } else {
                None
            }
        }
        MappingMode::Momentary => {
            if pressed {
                Some(entry.max)
            } else {
                Some(entry.min)
            }
        }
    }
}

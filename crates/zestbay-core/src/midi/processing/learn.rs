use super::*;

pub struct LearnFlags {
    pub mode: AtomicBool,
    pub captured: AtomicBool,
}

impl LearnFlags {
    pub fn new() -> Self {
        Self {
            mode: AtomicBool::new(false),
            captured: AtomicBool::new(false),
        }
    }

    pub fn set(&self, enabled: bool) {
        self.captured.store(false, Ordering::SeqCst);
        self.mode.store(enabled, Ordering::SeqCst);
    }

    #[inline]
    pub(super) fn capture(
        &self,
        events: &mut rtrb::Producer<RtEvent>,
        message_type: MidiMessageType,
        channel: u8,
        number: u8,
        value: u8,
    ) {
        if message_type == MidiMessageType::Note && value == 0 {
            return;
        }
        if !self.captured.swap(true, Ordering::SeqCst) {
            let ok = push_event(
                events,
                RtEvent::LearnCaptured {
                    channel,
                    number,
                    message_type,
                },
            );
            if !ok {
                self.captured.store(false, Ordering::SeqCst);
            }
        }
    }
}

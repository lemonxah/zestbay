use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const IDLE: Duration = Duration::from_millis(1000);
pub const LINGER: Duration = Duration::from_millis(3000);

pub struct Gate {
    pending: AtomicBool,
    linger_until: AtomicU64,
    last: AtomicU64,
}

impl Gate {
    pub const fn new() -> Self {
        Self {
            pending: AtomicBool::new(true),
            linger_until: AtomicU64::new(0),
            last: AtomicU64::new(0),
        }
    }

    fn request(&self) {
        self.pending.store(true, Ordering::Release);
    }

    fn linger(&self, now: u64) {
        self.linger_until.fetch_max(now + LINGER.as_millis() as u64, Ordering::AcqRel);
    }

    fn due(&self, now: u64) -> bool {
        let pending = self.pending.swap(false, Ordering::AcqRel);
        let lingering = now < self.linger_until.load(Ordering::Acquire);
        let idle_over = now.saturating_sub(self.last.load(Ordering::Acquire)) >= IDLE.as_millis() as u64;
        let due = pending || lingering || idle_over;
        if due {
            self.last.store(now, Ordering::Release);
        }
        due
    }
}

static GATE: Gate = Gate::new();

fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

pub fn request() {
    GATE.request();
}

pub fn linger() {
    GATE.linger(now());
}

pub fn due() -> bool {
    GATE.due(now())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn polls(gate: &Gate, from: u64, to: u64) -> usize {
        (from..to).step_by(100).filter(|t| gate.due(*t)).count()
    }

    #[test]
    fn nothing_to_do_means_one_poll_a_second() {
        let gate = Gate::new();
        assert!(gate.due(0));
        assert_eq!(polls(&gate, 100, 10_100), 10);
    }

    #[test]
    fn a_request_is_served_at_the_next_tick_and_only_once() {
        let gate = Gate::new();
        assert!(gate.due(0));
        assert!(!gate.due(100));
        gate.request();
        assert!(gate.due(200));
        assert!(!gate.due(300));
    }

    #[test]
    fn work_that_settles_later_keeps_the_pace_up_for_a_while() {
        let gate = Gate::new();
        assert!(gate.due(0));
        gate.linger(0);
        assert_eq!(polls(&gate, 100, 3000), 29);
        assert!(!gate.due(3000));
    }
}

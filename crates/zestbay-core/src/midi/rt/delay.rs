use super::*;

pub const MAX_DELAY: usize = 1 << 17;

const FADE: usize = 256;

pub struct DelayLine {
    history: Box<[f32]>,
    mask: usize,
    written: usize,
    tap: usize,
    target: usize,
    fade_left: usize,
}

impl DelayLine {
    pub fn with_room_for(delay: usize) -> Self {
        let capacity = (delay.min(MAX_DELAY) + MAX_BLOCK).next_power_of_two();
        Self {
            history: vec![0.0; capacity].into_boxed_slice(),
            mask: capacity - 1,
            written: 0,
            tap: 0,
            target: 0,
            fade_left: 0,
        }
    }

    pub fn room(&self) -> usize {
        self.history.len() - MAX_BLOCK
    }

    pub fn set_delay(&mut self, delay: usize) {
        self.target = delay.min(self.room());
    }

    pub fn adopt(&mut self, old: &DelayLine) {
        let kept = old.written.min(old.history.len()).min(self.history.len());
        for back in 1..=kept {
            let sample = old.history[old.written.wrapping_sub(back) & old.mask];
            self.history[kept - back] = sample;
        }
        self.written = kept;
        self.tap = old.tap;
        self.target = old.target;
        self.fade_left = old.fade_left;
    }

    fn forget(&mut self) {
        self.written = 0;
        self.fade_left = 0;
        self.tap = self.target;
    }

    fn record(&mut self, block: &[f32]) -> usize {
        let start = self.written;
        for (i, &sample) in block.iter().enumerate() {
            self.history[(start + i) & self.mask] = sample;
        }
        self.written += block.len();
        start
    }

    #[inline]
    fn sample(&self, at: usize, delay: usize) -> f32 {
        if at < delay {
            return 0.0;
        }
        self.history[(at - delay) & self.mask]
    }

    fn start_fade_if_due(&mut self, start: usize) {
        if self.fade_left == 0 && self.tap != self.target && start >= self.target {
            self.fade_left = FADE;
        }
    }

    fn play(&mut self, start: usize, out: &mut [f32]) {
        self.start_fade_if_due(start);
        for (i, sample) in out.iter_mut().enumerate() {
            let at = start + i;
            let current = self.sample(at, self.tap);
            *sample = if self.fade_left > 0 {
                let next = self.sample(at, self.target);
                let mix = self.fade_left as f32 / FADE as f32;
                self.fade_left -= 1;
                if self.fade_left == 0 {
                    self.tap = self.target;
                }
                current * mix + next * (1.0 - mix)
            } else {
                current
            };
        }
    }

    pub fn run(&mut self, input: &[f32], out: &mut [f32]) {
        let start = self.record(input);
        self.play(start, out);
    }

    pub fn run_in_place(&mut self, block: &mut [f32]) {
        let start = self.record(block);
        self.play(start, block);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DelayedPort {
    Input(usize),
    Output(usize),
}

pub struct DelayUpdate {
    pub port: DelayedPort,
    pub delay: usize,
    pub line: Option<Box<DelayLine>>,
}

pub const DELAY_QUEUE: usize = 64;

pub struct DelayBank {
    inputs: Vec<Option<Box<DelayLine>>>,
    outputs: Vec<Option<Box<DelayLine>>>,
    updates: rtrb::Consumer<DelayUpdate>,
    retired: rtrb::Producer<Box<DelayLine>>,
}

pub struct DelayControl {
    updates: rtrb::Producer<DelayUpdate>,
    retired: rtrb::Consumer<Box<DelayLine>>,
    inputs: Vec<PortState>,
    outputs: Vec<PortState>,
}

#[derive(Clone, Copy, Default)]
struct PortState {
    wanted: usize,
    sent: usize,
    room: usize,
}

pub fn delay_halves(inputs: usize, outputs: usize) -> (DelayControl, DelayBank) {
    let (update_tx, update_rx) = rtrb::RingBuffer::new(DELAY_QUEUE);
    let (retired_tx, retired_rx) = rtrb::RingBuffer::new(DELAY_QUEUE);
    let empty = |n| std::iter::repeat_with(|| None).take(n).collect();
    (
        DelayControl {
            updates: update_tx,
            retired: retired_rx,
            inputs: vec![PortState::default(); inputs],
            outputs: vec![PortState::default(); outputs],
        },
        DelayBank {
            inputs: empty(inputs),
            outputs: empty(outputs),
            updates: update_rx,
            retired: retired_tx,
        },
    )
}

impl DelayControl {
    pub fn set(&mut self, inputs: &[u32], outputs: &[u32]) {
        for (states, delays) in [(&mut self.inputs, inputs), (&mut self.outputs, outputs)] {
            for (i, state) in states.iter_mut().enumerate() {
                let delay = delays.get(i).copied().unwrap_or(0);
                state.wanted = (delay as usize).min(MAX_DELAY);
            }
        }
        self.pump();
    }

    pub fn pump(&mut self) {
        while self.retired.pop().is_ok() {}
        let Self {
            updates,
            inputs,
            outputs,
            ..
        } = self;
        for (i, state) in inputs.iter_mut().enumerate() {
            send(updates, state, DelayedPort::Input(i));
        }
        for (i, state) in outputs.iter_mut().enumerate() {
            send(updates, state, DelayedPort::Output(i));
        }
    }
}

fn send(updates: &mut rtrb::Producer<DelayUpdate>, state: &mut PortState, port: DelayedPort) {
    if state.wanted == state.sent || updates.slots() == 0 {
        return;
    }
    let line = (state.wanted > state.room).then(|| {
        let line = Box::new(DelayLine::with_room_for(state.wanted));
        state.room = line.room();
        line
    });
    let update = DelayUpdate {
        port,
        delay: state.wanted,
        line,
    };
    if updates.push(update).is_ok() {
        state.sent = state.wanted;
    }
}

impl DelayBank {
    pub fn take_updates(&mut self) {
        while self.retired.slots() > 0 {
            let Ok(update) = self.updates.pop() else {
                return;
            };
            let slot = match update.port {
                DelayedPort::Input(i) => self.inputs.get_mut(i),
                DelayedPort::Output(i) => self.outputs.get_mut(i),
            };
            let Some(slot) = slot else { continue };
            if let Some(mut line) = update.line {
                if let Some(old) = slot.take() {
                    line.adopt(&old);
                    let _ = self.retired.push(old);
                }
                *slot = Some(line);
            }
            if let Some(line) = slot {
                line.set_delay(update.delay);
            }
        }
    }

    pub fn forget(&mut self) {
        let lines = self.inputs.iter_mut().chain(&mut self.outputs);
        lines.flatten().for_each(|line| line.forget());
    }

    pub fn input(&mut self, index: usize) -> Option<&mut DelayLine> {
        self.inputs.get_mut(index)?.as_deref_mut()
    }

    pub fn output(&mut self, index: usize) -> Option<&mut DelayLine> {
        self.outputs.get_mut(index)?.as_deref_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(from: usize, len: usize) -> Vec<f32> {
        (from..from + len).map(|i| i as f32 + 1.0).collect()
    }

    fn run(line: &mut DelayLine, blocks: usize, size: usize, from: usize) -> Vec<f32> {
        let mut heard = Vec::new();
        for b in 0..blocks {
            let mut block = ramp(from + b * size, size);
            line.run_in_place(&mut block);
            heard.extend(block);
        }
        heard
    }

    #[test]
    fn a_line_settles_on_exactly_its_delay() {
        for size in [32, 128, 1000, MAX_BLOCK] {
            let mut line = DelayLine::with_room_for(500);
            line.set_delay(500);
            let total = 4 * MAX_BLOCK / size + 4;
            let heard = run(&mut line, total, size, 0);
            let last = heard.len();
            assert_eq!(heard[last - 1], (last - 500) as f32, "block size {size}");
        }
    }

    #[test]
    fn nothing_goes_silent_while_a_delay_starts_or_stops() {
        let mut line = DelayLine::with_room_for(4096);
        line.set_delay(4096);
        let heard = run(&mut line, 200, 64, 0);
        assert!(heard.iter().all(|&s| s > 0.0));
        assert_eq!(*heard.last().unwrap(), (200 * 64 - 4096) as f32);
        line.set_delay(0);
        let heard = run(&mut line, 20, 64, 200 * 64);
        assert!(heard.iter().all(|&s| s > 0.0));
        assert_eq!(*heard.last().unwrap(), (220 * 64) as f32);
    }

    #[test]
    fn a_change_never_jumps() {
        let mut line = DelayLine::with_room_for(700);
        let mut heard = run_flat(&mut line, 4, 0);
        line.set_delay(700);
        heard.extend(run_flat(&mut line, 8, 4 * 256));
        let biggest = heard.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(biggest < 0.05, "jumped by {biggest}");
    }

    fn run_flat(line: &mut DelayLine, blocks: usize, from: usize) -> Vec<f32> {
        let mut heard = Vec::new();
        for b in 0..blocks {
            let mut block: Vec<f32> = (0..256)
                .map(|i| ((from + b * 256 + i) as f32 * 0.01).sin())
                .collect();
            line.run_in_place(&mut block);
            heard.extend(block);
        }
        heard
    }

    #[test]
    fn a_bigger_line_keeps_what_the_old_one_heard() {
        let mut old = DelayLine::with_room_for(100);
        old.set_delay(100);
        run(&mut old, 400, 64, 0);
        let mut new = DelayLine::with_room_for(20_000);
        new.adopt(&old);
        let heard = run(&mut new, 1, 64, 400 * 64);
        assert_eq!(heard[0], (400 * 64 - 100 + 1) as f32);
    }

    #[test]
    fn audio_from_before_a_pause_is_never_heard_again() {
        let mut line = DelayLine::with_room_for(300);
        line.set_delay(300);
        run(&mut line, 40, 64, 0);
        line.forget();
        let heard = run(&mut line, 10, 64, 100_000);
        assert!(heard[..300].iter().all(|&s| s == 0.0));
        assert_eq!(heard[300], 100_001.0);
    }

    #[test]
    fn settings_reach_the_audio_side_and_old_lines_come_back_to_be_freed() {
        let (mut control, mut bank) = delay_halves(1, 2);
        control.set(&[0], &[0, 300]);
        bank.take_updates();
        assert!(bank.input(0).is_none());
        assert!(bank.output(0).is_none());
        assert_eq!(bank.output(1).unwrap().target, 300);
        control.set(&[0], &[0, 50_000]);
        bank.take_updates();
        assert_eq!(bank.output(1).unwrap().target, 50_000);
        assert_eq!(control.retired.slots(), 1);
        control.pump();
        assert_eq!(control.retired.slots(), 0);
    }

    #[test]
    fn a_full_queue_is_caught_up_later() {
        let ports = DELAY_QUEUE + 10;
        let (mut control, mut bank) = delay_halves(0, ports);
        control.set(&[], &vec![100; ports]);
        bank.take_updates();
        control.pump();
        bank.take_updates();
        assert!((0..ports).all(|i| bank.output(i).is_some_and(|line| line.target == 100)));
    }
}

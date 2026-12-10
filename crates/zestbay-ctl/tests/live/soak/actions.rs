use super::*;

pub(super) const ACTIONS: [&str; 10] = ["add", "remove", "crash", "parameters", "PipeWire restart", "connect", "bypass", "app restart", "period", "sample rate"];
const WEIGHTS: [u64; 10] = [6, 3, 4, 3, 2, 4, 2, 1, 3, 1];
const PERIODS: [u64; 4] = [64, 128, 256, 1024];

impl Soak {
    pub(super) fn choose(&mut self, others: &[String], most: usize) -> usize {
        let total: u64 = WEIGHTS.iter().sum();
        let mut roll = self.dice.roll(total);
        let mut action = 0;
        while roll >= WEIGHTS[action] {
            roll -= WEIGHTS[action];
            action += 1;
        }
        if others.is_empty() && matches!(action, 1 | 2 | 3 | 5 | 6) {
            action = 0;
        }
        if action == 0 && others.len() >= most {
            action = 1;
        }
        action
    }

    pub(super) fn act(&mut self, action: usize, others: &[String]) {
        let what = ACTIONS[action];
        match action {
            0 => self.add_one(what),
            1 => self.remove_one(others, what),
            2 => self.crash_one(others, what),
            3 => self.flood_parameters(others, what),
            4 => self.restart_pipewire(what),
            5 => self.connect_two(others, what),
            6 => self.bypass_one(others, what),
            7 => self.restart_app(what),
            8 => self.change_period(),
            _ => self.change_rate(what),
        }
    }

    fn add_one(&mut self, what: &str) {
        let (uri, format) = self.kinds[self.dice.roll(self.kinds.len() as u64) as usize].clone();
        self.sandbox.add(&uri, format.as_deref());
        self.undisturbed(what);
    }

    fn remove_one(&mut self, others: &[String], what: &str) {
        let name = self.pick(others);
        self.sandbox.call(Request::PluginRemove { plugin: name });
        self.undisturbed(what);
    }

    fn crash_one(&mut self, others: &[String], what: &str) {
        let name = self.pick(others);
        if self.sandbox.up(&name) {
            self.sandbox.crash(&name);
        }
        self.undisturbed(what);
    }

    fn flood_parameters(&mut self, others: &[String], what: &str) {
        let name = self.pick(others);
        let first = self
            .sandbox
            .try_call(Request::Params { plugin: name.clone() })
            .map(|reply| reply["params"][0].clone())
            .unwrap_or_default();
        if !first.is_null() {
            for step in 0..30 {
                let value = if step % 2 == 0 { &first["max"] } else { &first["min"] };
                self.sandbox.set_param(&name, &first["index"].to_string(), &value.to_string());
            }
        }
        self.undisturbed(what);
    }

    fn restart_pipewire(&mut self, what: &str) {
        self.sandbox.kill_pipewire();
        std::thread::sleep(Duration::from_millis(self.dice.roll(3000)));
        self.sandbox.start_pipewire();
        if self.rate != 48000 {
            self.sandbox.set_clock(self.rate, 256);
        }
        self.rebuilt(what);
    }

    fn connect_two(&mut self, others: &[String], what: &str) {
        let (from, to) = (self.pick(others), self.pick(others));
        if let (Some(output), Some(input)) = (self.sandbox.node_id(&from), self.sandbox.node_id(&to))
            && from != to
        {
            let _ = self.sandbox.try_call(Request::Connect {
                output: output.to_string(),
                input: input.to_string(),
            });
        }
        self.undisturbed(what);
    }

    fn bypass_one(&mut self, others: &[String], what: &str) {
        let name = self.pick(others);
        for action in [PluginAction::Bypass, PluginAction::Unbypass] {
            self.sandbox.call(Request::PluginState {
                plugin: name.clone(),
                action,
            });
        }
        self.undisturbed(what);
    }

    fn restart_app(&mut self, what: &str) {
        let before: BTreeSet<String> = self
            .sandbox
            .plugins()
            .iter()
            .filter_map(|p| p["name"].as_str().map(String::from))
            .collect();
        let wires = self.sandbox.audio_wires();
        self.sandbox.stop_app();
        self.sandbox.start_app();
        self.sandbox.wait("the session to be restored", Duration::from_secs(180), |s| {
            let now: BTreeSet<String> = s
                .plugins()
                .iter()
                .filter_map(|p| p["name"].as_str().map(String::from))
                .collect();
            now == before
        });
        self.rebuilt(what);
        self.sandbox.wait("the wires to be restored", Duration::from_secs(60), |s| {
            s.audio_wires() == wires
        });
    }

    fn change_period(&mut self) {
        let period = PERIODS[self.dice.roll(PERIODS.len() as u64) as usize];
        self.sandbox.set_clock(self.rate, period);
        self.period_changed(period);
    }

    fn change_rate(&mut self, what: &str) {
        self.rate = if self.rate == 48000 { 96000 } else { 48000 };
        self.sandbox.set_clock(self.rate, 256);
        self.controller.restart(&self.sandbox);
        self.rebuilt(what);
    }
}

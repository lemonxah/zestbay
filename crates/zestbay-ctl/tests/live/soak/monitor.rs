use super::*;

impl Soak {
    pub(super) fn period_changed(&mut self, period: u64) {
        self.settle();
        let pid = self.anchor.pid;
        self.sandbox
            .wait(&format!("the monitored audio to settle at a period of {period}"), SETTLE, |s| {
                s.report_of(pid)
                    .is_some_and(|report| report.last_block == period && report.locked())
            });
        let now = self.sandbox.report_of(pid).unwrap();
        let lost = now.lost - self.anchor.lost;
        let silent = now.zeroed - self.anchor.zeroed;
        let largest = self.anchor.last_block.max(period);
        if now.breaks - self.anchor.breaks > 2
            || lost > largest
            || silent > self.anchor.last_block + period
            || now.repeated != self.anchor.repeated
        {
            self.sandbox.fail(&format!(
                "a period change cost more than one lost and one silent block of audio\nbefore {:?}\nnow    {now:?}",
                self.anchor
            ));
        }
        if lost > 0 {
            self.period_drops += 1;
        }
        self.late += now.late - self.anchor.late;
        self.cycles += now.cycles - self.anchor.cycles;
        self.anchor = now;
    }

    fn settle(&mut self) {
        self.sandbox
            .wait("every plugin to be running", Duration::from_secs(120), |s| {
                s.plugins().iter().all(|p| {
                    let name = p["name"].as_str().unwrap_or_default();
                    if p["state"] == "stopped" {
                        let _ = s.try_call(Request::PluginState {
                            plugin: name.to_string(),
                            action: PluginAction::Start,
                        });
                        return false;
                    }
                    s.up(name)
                })
            });
    }

    pub(super) fn rebuilt(&mut self, what: &str) {
        self.settle();
        let rate = self.rate;
        self.sandbox
            .wait(&format!("the monitored audio to come back after {what}"), Duration::from_secs(120), |s| {
                s.report(CHECK_NAME)
                    .is_some_and(|report| report.locked() && report.rate == rate)
            });
        self.anchor = self.sandbox.report(CHECK_NAME).unwrap();
        self.controller.keep_playing(&self.sandbox);
    }

    pub(super) fn undisturbed(&mut self, what: &str) {
        self.settle();
        let now = self
            .sandbox
            .report_of(self.anchor.pid)
            .unwrap_or_else(|| self.sandbox.fail(&format!("the monitored checker is gone after {what}")));
        if !now.locked()
            || now.events != self.anchor.events
            || now.silent != self.anchor.silent
            || now.breaks != self.anchor.breaks
        {
            self.sandbox.fail(&format!(
                "the monitored audio was disturbed by {what}\nbefore {:?}\nnow    {now:?}",
                self.anchor
            ));
        }
        self.late += now.late - self.anchor.late;
        self.cycles += now.cycles - self.anchor.cycles;
        self.anchor = now;
    }

    pub(super) fn controller_is_heard(&mut self, what: &str) {
        self.controller.keep_playing(&self.sandbox);
        let pid = self.anchor.pid;
        let seen = self.sandbox.report_of(pid).map_or(0, |report| report.changes);
        let started = Instant::now();
        while self.sandbox.report_of(pid).is_none_or(|report| report.changes <= seen) {
            if started.elapsed() > Duration::from_secs(30) {
                self.sandbox
                    .fail(&format!("the MIDI controller no longer moves its parameter after {what}"));
            }
            self.controller.keep_playing(&self.sandbox);
            std::thread::sleep(Duration::from_millis(300));
        }
        if let Some(report) = self.sandbox.report_of(pid) {
            self.anchor.changes = report.changes;
        }
    }
}

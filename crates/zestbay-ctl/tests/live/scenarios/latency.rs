use super::*;
use probe::*;

const LATE: &str = "urn:zestbay:test:late";
const LATE_NAME: &str = "Late Test Plugin";

impl Sandbox {
    fn cancels(&self) -> bool {
        let Some(before) = self.report(CHECK_NAME) else { return false };
        std::thread::sleep(Duration::from_millis(500));
        let Some(after) = self.report(CHECK_NAME) else { return false };
        let heard = CHANNELS * (after.frames - before.frames);
        heard > before.rate / 4 && after.silent - before.silent >= heard
    }

    fn timing(&self, name: &str, key: &str) -> u64 {
        self.plugin(name).and_then(|p| p[key].as_u64()).unwrap_or(0)
    }
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn two_routes_through_different_plugins_arrive_together() {
    let sandbox = Sandbox::start("latency", "silent");
    for uri in [SOURCE, LATE, UTILITY, CHECK] {
        sandbox.add(uri, None);
    }
    sandbox.wait("every plugin to run", STARTUP, |s| {
        [SOURCE_NAME, LATE_NAME, FIRST, CHECK_NAME].iter().all(|name| s.up(name))
    });
    sandbox.connect(SOURCE_NAME, FIRST);
    sandbox.connect(FIRST, CHECK_NAME);
    sandbox.locked(CHECK_NAME);
    assert_eq!(sandbox.timing(FIRST, "delay"), 0, "a single route was held back");
    sandbox.connect(SOURCE_NAME, LATE_NAME);
    sandbox.connect(LATE_NAME, CHECK_NAME);
    sandbox.wait("the inverted copy to cancel the original", SETTLE, |s| s.cancels());
    assert_eq!(sandbox.timing(LATE_NAME, "latency"), 1000);
    assert_eq!(sandbox.timing(FIRST, "delay"), 1000);
    sandbox.stays("both routes stay together", Duration::from_secs(3), |s| s.cancels());
    sandbox.set_param(LATE_NAME, "delay", "3321");
    sandbox.wait("a new latency to be followed", SETTLE, |s| {
        s.timing(FIRST, "delay") == 3321 && s.cancels()
    });
    sandbox.wait("PipeWire to be told the latency", SETTLE, |s| {
        s.node_latency(LATE_NAME) == Some(3321)
    });
    for period in [64u64, 2048, 1024] {
        sandbox.set_clock(48000, period);
        sandbox.wait(&format!("both routes to agree at a period of {period}"), SETTLE, |s| {
            s.report(CHECK_NAME).is_some_and(|r| r.last_block == period) && s.cancels()
        });
    }
    sandbox.crash(LATE_NAME);
    sandbox.wait("both routes to agree after a restart", STARTUP, |s| {
        s.up(LATE_NAME) && s.timing(LATE_NAME, "latency") == 3321 && s.cancels()
    });
    sandbox.crash(FIRST);
    sandbox.wait("the waiting plugin to wait again after a restart", STARTUP, |s| {
        s.up(FIRST) && s.cancels()
    });
    let switch = |action: PluginAction| {
        sandbox.call(Request::PluginState {
            plugin: LATE_NAME.to_string(),
            action,
        });
    };
    switch(PluginAction::Bypass);
    sandbox.wait("a bypassed plugin to be waited for no longer", SETTLE, |s| {
        s.timing(FIRST, "delay") == 0 && s.report(CHECK_NAME).is_some_and(|r| r.locked())
    });
    switch(PluginAction::Unbypass);
    sandbox.wait("both routes to agree again", SETTLE, |s| s.cancels());
}

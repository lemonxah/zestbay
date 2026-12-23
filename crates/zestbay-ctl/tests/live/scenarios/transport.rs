use super::*;
use probe::*;
use serde_json::json;
use zestbay_ctl::Switch;

impl Sandbox {
    fn transport(&self, command: &str) {
        let script = "{ printf '%s\\n' \"$0\"; sleep 0.5; printf 'quit\\n'; } | timeout -s KILL 5 pw-jack jack_transport";
        let status = self.command("sh").args(["-c", script, command]).status().unwrap();
        assert!(status.success() || status.code() == Some(1), "jack_transport {command} failed: {status}");
    }

    fn transport_shown(&self) -> Value {
        self.try_call(Request::Tempo { bpm: None, signature: None, follow: None, tap: false })
            .map(|tempo| tempo["transport"].clone())
            .unwrap_or(Value::Null)
    }

    fn sees(&self, name: &str, what: &str, speed: f64, transport: Value) {
        let started = Instant::now();
        while !(self.report(name).is_some_and(|r| r.speed == speed) && self.transport_shown() == transport) {
            if started.elapsed() > SETTLE {
                let seen = self.report(name).map(|r| (r.speed, r.beat));
                self.fail(&format!("Timed out waiting for {what}: plugin saw {seen:?}, ZestBay shows {}", self.transport_shown()));
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }

    fn beat(&self, name: &str) -> f64 {
        self.report(name).unwrap().beat
    }
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn plugins_follow_another_apps_transport_and_run_freely_without_one() {
    let sandbox = Sandbox::start("transport", "silent");
    let name = sandbox.add(SOURCE, None);
    let check = sandbox.add(CHECK, None);
    sandbox.wait("the probes to run", STARTUP, |s| s.up(&name) && s.up(&check));
    sandbox.connect(&name, &check);
    sandbox.locked(&check);
    sandbox.sees(&name, "the free clock with no transport", 1.0, Value::Null);

    sandbox.transport("play");
    sandbox.sees(&name, "the transport to roll", 1.0, json!("playing"));
    sandbox.transport("stop");
    sandbox.sees(&name, "the transport to stop", 0.0, json!("stopped"));
    let held = sandbox.beat(&name);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(sandbox.beat(&name), held, "a stopped transport still moved the beat");

    sandbox.call(Request::Tempo { bpm: None, signature: None, follow: Some(Switch::Off), tap: false });
    sandbox.wait("plugins to ignore the transport", SETTLE, |s| s.report(&name).is_some_and(|r| r.speed == 1.0));
    sandbox.call(Request::Tempo { bpm: None, signature: None, follow: Some(Switch::On), tap: false });
    sandbox.wait("plugins to follow it again", SETTLE, |s| s.report(&name).is_some_and(|r| r.speed == 0.0));

    sandbox.transport("locate 0");
    sandbox.sees(&name, "a transport back at the start to count as unused", 1.0, Value::Null);
}

use super::*;

const EARPHONES: &str = "Test Earphones";
const OTHER: &str = "Test Other Clock";

impl Sandbox {
    fn fake_sink(&self, name: &str, priority: u32, extra: &str) {
        let props = format!(
            "{{ factory.name=support.null-audio-sink node.name=\"{name}\" node.description=\"{name}\" \
             media.class=Audio/Sink audio.position=[FL FR] object.linger=true \
             adapter.auto-port-config={{ mode=dsp monitor=true position=preserve }} \
             priority.driver={priority} {extra} }}"
        );
        let status = self
            .command("pw-cli")
            .args(["create-node", "adapter", &props])
            .stdout(Stdio::null())
            .status()
            .expect("pw-cli must be installed for this test");
        assert!(status.success(), "could not create {name}");
        self.wait(&format!("{name} to have ports"), SETTLE, |s| {
            s.port("-i", &format!("{name}:playback_FR")).is_some()
        });
    }

    fn earphones(&self) {
        self.fake_sink(
            EARPHONES,
            100,
            "clock.name=test.earphones audio.rate=48000 api.alsa.disable-tsched=true \
             api.alsa.period-size=1024 api.alsa.period-num=3",
        );
    }

    fn remove_node(&self, name: &str) {
        let _ = self
            .command("pw-cli")
            .args(["destroy", name])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        self.wait(&format!("{name} to go"), SETTLE, |s| !s.node_names().contains(name));
    }

    fn setting(&self, key: &str) -> Option<String> {
        let output = self
            .command("pw-metadata")
            .args(["-n", "settings", "0", key])
            .output()
            .expect("pw-metadata must be installed for this test");
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .find_map(|line| line.split_once("value:'")?.1.split_once('\''))
            .map(|(value, _)| value.to_string())
    }

    fn set_max(&self, frames: u32) {
        let status = self
            .command("pw-metadata")
            .args(["-n", "settings", "0", "clock.max-quantum", &frames.to_string()])
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn max_is(&self, frames: &str) -> bool {
        self.setting("clock.max-quantum").as_deref() == Some(frames)
    }

    fn join_clocks(&self) {
        for channel in ["FL", "FR"] {
            self.link(
                &format!("{OTHER}:monitor_{channel}"),
                &format!("{EARPHONES}:playback_{channel}"),
            );
        }
    }
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn a_device_with_a_small_buffer_limits_the_quantum_only_while_at_risk() {
    let mut sandbox = Sandbox::start("quantum", "silent");
    sandbox.set_max(4096);
    sandbox.fake_sink(OTHER, 3000, "clock.name=test.other");
    sandbox.earphones();
    sandbox.stays("an unlinked device changes nothing", Duration::from_secs(3), |s| s.max_is("4096"));

    sandbox.join_clocks();
    sandbox.wait("the quantum to be limited", SETTLE, |s| s.max_is("1024"));
    assert_eq!(sandbox.setting("zestbay.max-quantum").as_deref(), Some("4096 1024"));
    assert!(sandbox.log().contains("Maximum quantum limited to 1024"));

    sandbox.stop_app();
    assert!(sandbox.max_is("1024"), "quitting lifted the limit while the device was at risk");
    sandbox.start_app();
    sandbox.stays("a restarted ZestBay keeps the limit", Duration::from_secs(3), |s| s.max_is("1024"));

    sandbox.remove_node(EARPHONES);
    sandbox.wait("the old maximum to return", SETTLE, |s| s.max_is("4096"));
    assert_eq!(sandbox.setting("zestbay.max-quantum"), None);

    sandbox.earphones();
    sandbox.join_clocks();
    sandbox.wait("the quantum to be limited again", SETTLE, |s| s.max_is("1024"));
    sandbox.set_max(2048);
    sandbox.stays("a maximum set by hand is kept", Duration::from_secs(4), |s| s.max_is("2048"));
    sandbox.stop_app();
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn the_quantum_guard_can_be_switched_off() {
    let mut sandbox = Sandbox::start("quantum-off", "silent");
    sandbox.stop_app();
    fs::write(
        sandbox.root.join("config/zestbay/preferences.json"),
        serde_json::json!({ "guard_quantum": false }).to_string(),
    )
    .unwrap();
    sandbox.start_app();
    sandbox.set_max(4096);
    sandbox.fake_sink(OTHER, 3000, "clock.name=test.other");
    sandbox.earphones();
    sandbox.join_clocks();
    sandbox.stays("the maximum is left alone", Duration::from_secs(4), |s| s.max_is("4096"));
    sandbox.stop_app();
}

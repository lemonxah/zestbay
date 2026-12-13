use super::*;

const PUSH_TO_TALK: &str = "urn:zestins:push-to-talk";

impl Sandbox {
    fn output_read(&self, plugin: &str, param: &str) -> Option<f64> {
        self.try_call(Request::Param {
            plugin: plugin.to_string(),
            param: param.to_string(),
            value: None,
        })
        .ok()
        .and_then(|reply| reply["param"]["value"].as_f64())
    }

    fn live_in_pipewire(&self, plugin: &str, on: bool) -> bool {
        self.node_property(plugin, "zestbay.output.live").as_deref() == Some(if on { "1" } else { "0" })
    }

    fn live_in_zbctl(&self, plugin: &str, on: bool) -> bool {
        self.output_read(plugin, "live") == Some(if on { 1.0 } else { 0.0 })
    }

    fn wait_for_live(&self, plugin: &str, on: bool, when: &str) {
        let state = if on { "on" } else { "off" };
        self.wait(&format!("zbctl to show Live {state} {when}"), SETTLE, |s| s.live_in_zbctl(plugin, on));
        self.wait(&format!("PipeWire to show Live {state} {when}"), SETTLE, |s| s.live_in_pipewire(plugin, on));
    }
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn a_plugin_output_reaches_pipewire_and_zbctl() {
    let sandbox = Sandbox::start("outputs", "silent");
    let chain = sandbox.probe_chain(&[(PUSH_TO_TALK.to_string(), None)]);
    let talk = chain[1].clone();
    sandbox.wait_for_live(&talk, false, "at the start");
    sandbox.set_param(&talk, "talk", "on");
    sandbox.wait_for_live(&talk, true, "while Talk is on");
    sandbox.set_param(&talk, "talk", "off");
    sandbox.wait_for_live(&talk, false, "after the tail");
    let refused = sandbox.try_call(Request::Param {
        plugin: talk.clone(),
        param: "live".to_string(),
        value: Some("1".to_string()),
    });
    assert!(refused.is_err(), "setting an output was accepted: {refused:?}");
}

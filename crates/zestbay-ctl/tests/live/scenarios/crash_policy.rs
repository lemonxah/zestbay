use super::*;

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn silent_policy_leaves_a_crashed_plugin_unconnected() {
    let sandbox = Sandbox::start("silent", "silent");
    let chain = sandbox.chain();
    sandbox.crash_twice(MIDDLE);
    sandbox.wait("the plugin to be stopped", SETTLE, |s| s.state(MIDDLE) == "stopped");
    sandbox.wait("its wires to be gone", SETTLE, |s| s.audio_wires().is_empty());
    sandbox.stays("nothing is connected around it", Duration::from_secs(4), |s| {
        s.audio_wires().is_empty()
    });
    start(&sandbox, MIDDLE);
    sandbox.wait("the restarted plugin to run", SETTLE, |s| s.up(MIDDLE));
    sandbox.wait("the chain to be wired again", SETTLE, |s| s.audio_wires() == chain);
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn bypass_policy_brings_a_crashed_plugin_back_with_its_processing_off() {
    let sandbox = Sandbox::start("bypass", "bypass");
    let chain = sandbox.chain();
    sandbox.crash_twice(MIDDLE);
    sandbox.wait("the plugin to come back bypassed", SETTLE, |s| {
        s.state(MIDDLE) == "crash bypass" && s.node_id(MIDDLE).is_some()
    });
    sandbox.wait("the chain to be wired again", SETTLE, |s| s.audio_wires() == chain);
    assert!(
        sandbox.log().contains("is held after crashing"),
        "the plugin host never reported that it is holding the plugin"
    );
    start(&sandbox, MIDDLE);
    sandbox.wait("the plugin to run again", SETTLE, |s| s.state(MIDDLE) == "running");
    sandbox.stays("the chain stays wired", Duration::from_secs(3), |s| {
        s.audio_wires() == chain
    });
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn direct_policy_connects_around_a_crashed_plugin_until_it_runs_again() {
    let sandbox = Sandbox::start("direct", "direct");
    let chain = sandbox.chain();
    sandbox.crash_twice(MIDDLE);
    sandbox.wait("the plugin to be stopped", SETTLE, |s| s.state(MIDDLE) == "stopped");
    sandbox.wait("its neighbours to be connected directly", SETTLE, |s| {
        s.audio_wires() == around_wires()
    });
    start(&sandbox, MIDDLE);
    sandbox.wait("the restarted plugin to run", SETTLE, |s| s.up(MIDDLE));
    sandbox.wait("the chain to replace the direct wires", SETTLE, |s| {
        s.audio_wires() == chain
    });
    assert_eq!(sandbox.saved_wires(), chain, "the direct wires were saved as the user's own");
}

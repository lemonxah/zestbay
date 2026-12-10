use super::*;

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn a_stalled_plugin_host_does_not_stall_the_app() {
    let sandbox = Sandbox::start("stalled", "silent");
    let chain = sandbox.chain();
    let pid = sandbox.stall(MIDDLE);
    let started = Instant::now();
    for step in 0..200 {
        sandbox.call(Request::Param {
            plugin: MIDDLE.to_string(),
            param: "gain".to_string(),
            value: Some((step % 40 - 30).to_string()),
        });
    }
    sandbox.call(Request::Ping);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "200 parameter changes for a stalled plugin took {:?}",
        started.elapsed()
    );
    assert_eq!(process_state(pid), Some('T'), "the host did not stay stopped");
    assert!(sandbox.up(FIRST) && sandbox.up(LAST), "the other plugins stopped running");
    sandbox.resume(pid);
    sandbox.stays("the plugin carries on in the same process", Duration::from_secs(4), |s| {
        s.state(MIDDLE) == "running" && s.host_pid(MIDDLE) == Some(pid) && s.audio_wires() == chain
    });
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn a_stalled_plugin_can_still_be_removed() {
    let sandbox = Sandbox::start("unstick", "silent");
    sandbox.chain();
    let pid = sandbox.stall(MIDDLE);
    sandbox.call(Request::PluginRemove {
        plugin: MIDDLE.to_string(),
    });
    sandbox.wait("the stalled host to be ended", SETTLE, |_| !is_plugin_host(pid));
    sandbox.wait("the plugin and its node to be gone", SETTLE, |s| {
        s.plugin(MIDDLE).is_none() && !s.node_names().contains(MIDDLE)
    });
    assert!(sandbox.up(FIRST) && sandbox.up(LAST), "the other plugins stopped running");
}

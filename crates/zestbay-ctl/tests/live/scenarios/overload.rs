use super::*;

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn an_overloaded_plugin_is_counted_and_the_app_keeps_working() {
    let sandbox = Sandbox::start("overload", "silent");
    for uri in [SLOW, UTILITY] {
        sandbox.call(Request::PluginAdd {
            query: uri.to_string(),
            format: None,
        });
    }
    sandbox.wait("both plugins to run", STARTUP, |s| s.up(SLOW_NAME) && s.up(FIRST));
    sandbox.call(Request::Connect {
        output: sandbox.node_id(SLOW_NAME).unwrap().to_string(),
        input: sandbox.node_id(FIRST).unwrap().to_string(),
    });
    sandbox.wait("the slow plugin to process audio", SETTLE, |s| {
        s.node_state(SLOW_NAME) == "running"
    });
    sandbox.stays("a light plugin is never over budget", Duration::from_secs(4), |s| {
        s.overruns(SLOW_NAME) == 0
    });
    sandbox.set_param(SLOW_NAME, "busy", "40");
    sandbox.wait("the overruns to be counted", SETTLE, |s| s.overruns(SLOW_NAME) >= 20);
    assert!(sandbox.up(FIRST), "the other plugin stopped running");
    assert_eq!(sandbox.overruns(FIRST), 0, "the wrong plugin was blamed");
    sandbox.wait("the overruns to be logged", SETTLE, |s| {
        s.log().contains("took longer than its audio cycle")
    });
    sandbox.set_param(SLOW_NAME, "busy", "0");
    std::thread::sleep(Duration::from_secs(3));
    let settled = sandbox.overruns(SLOW_NAME);
    sandbox.stays("a plugin that is light again stops overrunning", Duration::from_secs(4), |s| {
        s.overruns(SLOW_NAME) == settled && s.up(SLOW_NAME) && s.state(SLOW_NAME) == "running"
    });
}

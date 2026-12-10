use super::*;
use probe::*;

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn the_last_parameter_value_sent_is_the_one_the_plugin_keeps() {
    let mut sandbox = Sandbox::start("lastvalue", "silent");
    sandbox.add(CHECK, None);
    sandbox.add(SOURCE, None);
    sandbox.wait("the plugins to run", STARTUP, |s| s.up(CHECK_NAME) && s.up(SOURCE_NAME));
    sandbox.connect(SOURCE_NAME, CHECK_NAME);
    let before = sandbox.locked(CHECK_NAME);
    for value in 1..=60 {
        sandbox.set_param(CHECK_NAME, "probe", &value.to_string());
    }
    sandbox.wait("the last value to arrive", SETTLE, |s| {
        s.report_of(before.pid).is_some_and(|report| report.last_value == 60.0)
    });
    let flooded = sandbox.report_of(before.pid).unwrap();
    assert_eq!(flooded.regressions, 0, "an older value was applied after a newer one");
    assert!(flooded.changes >= 1 && flooded.changes <= 60, "{} changes for 60 values", flooded.changes);
    eprintln!("{} of 60 values reached the plugin", flooded.changes);
    sandbox.stays("the value does not move afterwards", Duration::from_secs(2), |s| {
        s.report_of(before.pid).is_some_and(|report| report.last_value == 60.0)
    });
    sandbox.crash(CHECK_NAME);
    sandbox.wait("the crashed plugin to come back with its value", STARTUP, |s| {
        s.report(CHECK_NAME)
            .is_some_and(|report| report.pid != before.pid && report.last_value == 60.0)
    });
    sandbox.kill_pipewire();
    std::thread::sleep(Duration::from_secs(1));
    for value in [70, 77] {
        sandbox.set_param(CHECK_NAME, "probe", &value.to_string());
    }
    sandbox.start_pipewire();
    sandbox.wait("the value set during the outage to arrive", STARTUP, |s| {
        s.up(CHECK_NAME) && s.report(CHECK_NAME).is_some_and(|report| report.last_value == 77.0)
    });
    sandbox.stays("the value set during the outage stays", Duration::from_secs(6), |s| {
        s.report(CHECK_NAME).is_some_and(|report| report.last_value == 77.0)
    });
}

use super::*;
use zestbay_ctl::VdevKind;

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn plugins_and_wires_survive_a_pipewire_restart() {
    let mut sandbox = Sandbox::start("restart", "silent");
    let chain = sandbox.chain();
    sandbox.kill_pipewire();
    std::thread::sleep(Duration::from_secs(7));
    sandbox.start_pipewire();
    sandbox.wait("the plugins to come back", STARTUP, |s| {
        [FIRST, MIDDLE, LAST].iter().all(|name| s.up(name))
    });
    sandbox.wait("the chain to be wired again", STARTUP, |s| s.audio_wires() == chain);
    sandbox.stays("the saved wires are untouched", Duration::from_secs(8), |s| {
        s.saved_wires() == chain
    });
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn wires_survive_a_pipewire_that_comes_straight_back() {
    let mut sandbox = Sandbox::start("quick", "silent");
    let chain = sandbox.chain();
    sandbox.kill_pipewire();
    sandbox.start_pipewire();
    sandbox.wait("the plugins to come back", STARTUP, |s| {
        [FIRST, MIDDLE, LAST].iter().all(|name| s.up(name))
    });
    sandbox.wait("the chain to be wired again", STARTUP, |s| s.audio_wires() == chain);
    sandbox.stays("the saved wires are untouched", Duration::from_secs(10), |s| {
        s.saved_wires() == chain
    });
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn a_session_opened_during_an_outage_does_not_inherit_plugins() {
    let mut sandbox = Sandbox::start("ghosts", "silent");
    sandbox.chain();
    sandbox.call(Request::SessionCreate {
        name: "empty".to_string(),
    });
    sandbox.kill_pipewire();
    std::thread::sleep(Duration::from_secs(2));
    sandbox.call(Request::SessionSwitch {
        name: "empty".to_string(),
    });
    sandbox.wait("the empty session to open", SETTLE, |s| {
        s.try_call(Request::Sessions)
            .is_ok_and(|v| v["current"] == "empty")
    });
    sandbox.start_pipewire();
    sandbox.wait("ZestBay to see the new PipeWire", STARTUP, |s| {
        s.try_call(Request::Nodes)
            .is_ok_and(|v| v.as_array().is_some_and(|nodes| !nodes.is_empty()))
    });
    sandbox.stays("no plugin of the old session comes back", Duration::from_secs(12), |s| {
        s.plugins().is_empty() && !s.node_names().iter().any(|name| name.starts_with(FIRST))
    });
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn a_plugin_left_stopped_stays_stopped_across_a_pipewire_restart() {
    let mut sandbox = Sandbox::start("parked", "silent");
    let chain = sandbox.chain();
    sandbox.crash_twice(MIDDLE);
    sandbox.wait("the plugin to be stopped", SETTLE, |s| s.state(MIDDLE) == "stopped");
    sandbox.kill_pipewire();
    std::thread::sleep(Duration::from_secs(3));
    sandbox.start_pipewire();
    sandbox.wait("the other plugins to come back", STARTUP, |s| {
        s.up(FIRST) && s.up(LAST)
    });
    sandbox.stays("the stopped plugin is not started", Duration::from_secs(8), |s| {
        s.state(MIDDLE) == "stopped" && !s.node_names().contains(MIDDLE)
    });
    start(&sandbox, MIDDLE);
    sandbox.wait("the restarted plugin to run", SETTLE, |s| s.up(MIDDLE));
    sandbox.wait("the chain to be wired again", SETTLE, |s| s.audio_wires() == chain);
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn a_plugin_removed_during_an_outage_stays_removed() {
    let mut sandbox = Sandbox::start("removed", "silent");
    sandbox.chain();
    sandbox.kill_pipewire();
    std::thread::sleep(Duration::from_secs(2));
    sandbox.call(Request::PluginRemove {
        plugin: MIDDLE.to_string(),
    });
    sandbox.start_pipewire();
    sandbox.wait("the other plugins to come back", STARTUP, |s| {
        s.up(FIRST) && s.up(LAST)
    });
    sandbox.stays("the removed plugin does not return", Duration::from_secs(8), |s| {
        s.plugin(MIDDLE).is_none() && !s.node_names().contains(MIDDLE)
    });
    assert!(
        sandbox.audio_wires().is_empty(),
        "wires of the removed plugin came back: {:?}",
        sandbox.audio_wires()
    );
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn virtual_devices_survive_repeated_pipewire_restarts() {
    let mut sandbox = Sandbox::start("vdevs", "silent");
    let names = ["Game", "Music", "Voice", "Mic"];
    for name in names {
        sandbox.call(Request::VdevAdd {
            name: name.to_string(),
            kind: VdevKind::Sink,
            channels: 2,
        });
    }
    let all_there = |s: &Sandbox| {
        s.try_call(Request::Nodes).is_ok_and(|v| {
            let text = v.to_string();
            names.iter().all(|name| text.contains(&format!("\"{name}\"")))
        })
    };
    sandbox.wait("the virtual devices to appear", SETTLE, all_there);
    for _ in 0..12 {
        sandbox.kill_pipewire();
        std::thread::sleep(Duration::from_millis(400));
        sandbox.start_pipewire();
        sandbox.wait("the virtual devices to come back", STARTUP, all_there);
    }
    sandbox.stop_app();
}

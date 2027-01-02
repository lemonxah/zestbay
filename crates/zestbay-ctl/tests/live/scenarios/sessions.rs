use super::*;

fn open_session(sandbox: &Sandbox) -> String {
    sandbox
        .try_call(Request::Sessions)
        .ok()
        .and_then(|v| v["current"].as_str().map(String::from))
        .unwrap_or_default()
}

fn carries_the_chain(sandbox: &Sandbox, session: &str, chain: &BTreeSet<Wire>) {
    sandbox.wait(&format!("the session {session} to open"), STARTUP, |s| open_session(s) == session);
    sandbox.wait("its plugins to run", STARTUP, |s| {
        [FIRST, MIDDLE, LAST].iter().all(|name| s.up(name))
    });
    sandbox.wait("its chain to be wired", STARTUP, |s| s.audio_wires() == *chain);
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn the_open_session_can_be_duplicated_and_renamed() {
    let mut sandbox = Sandbox::start("sessions", "silent");
    let chain = sandbox.chain();
    let hosts = || [FIRST, MIDDLE, LAST].map(|name| sandbox.host_pid(name));
    let before = hosts();
    let folder = |name: &str| sandbox.root.join("config/zestbay/sessions").join(name);

    sandbox.call(Request::SessionDuplicate {
        name: "default".to_string(),
        new_name: "backup".to_string(),
    });
    sandbox.wait("the duplicate to be written", SETTLE, |_| folder("backup/plugins.json").is_file());
    sandbox.stays("the open session keeps running", Duration::from_secs(3), |s| {
        open_session(s) == "default" && s.audio_wires() == chain
    });
    assert_eq!(hosts(), before, "duplicating restarted a plugin");

    sandbox.call(Request::SessionRename {
        name: "default".to_string(),
        new_name: "studio".to_string(),
    });
    carries_the_chain(&sandbox, "studio", &chain);
    sandbox.stays("the old folder stays away", Duration::from_secs(5), |_| {
        folder("studio").is_dir() && !folder("default").exists()
    });

    sandbox.call(Request::SessionSwitch {
        name: "backup".to_string(),
    });
    carries_the_chain(&sandbox, "backup", &chain);
    sandbox.call(Request::SessionRename {
        name: "studio".to_string(),
        new_name: "archive".to_string(),
    });
    assert!(folder("archive/plugins.json").is_file() && !folder("studio").exists());

    sandbox.call(Request::SessionRename {
        name: "backup".to_string(),
        new_name: "stage".to_string(),
    });
    carries_the_chain(&sandbox, "stage", &chain);
    sandbox.stop_app();
    sandbox.start_app();
    carries_the_chain(&sandbox, "stage", &chain);
}

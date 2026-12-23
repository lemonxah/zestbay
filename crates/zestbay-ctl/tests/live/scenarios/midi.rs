use super::*;
use probe::*;

fn midi_file() -> Vec<u8> {
    let mut track = Vec::new();
    for step in 0..4000u32 {
        let note = 60 + (step % 12) as u8;
        let wait = if step == 0 { 0 } else { 12 };
        track.extend_from_slice(&[wait, 0x90, note, 100, 12, 0x80, note, 0]);
    }
    track.extend_from_slice(&[0, 0xFF, 0x2F, 0]);
    let mut file = b"MThd".to_vec();
    file.extend_from_slice(&6u32.to_be_bytes());
    file.extend_from_slice(&0u16.to_be_bytes());
    file.extend_from_slice(&1u16.to_be_bytes());
    file.extend_from_slice(&480u16.to_be_bytes());
    file.extend_from_slice(b"MTrk");
    file.extend_from_slice(&(track.len() as u32).to_be_bytes());
    file.extend_from_slice(&track);
    file
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn midi_passes_through_a_plugin() {
    let sandbox = Sandbox::start("midi", "silent");
    sandbox.call(Request::PluginAdd {
        query: UTILITY.to_string(),
        format: None,
    });
    sandbox.wait("the plugin to run", STARTUP, |s| s.up(FIRST));
    let song = sandbox.root.join("notes.mid");
    fs::write(&song, midi_file()).unwrap();
    let _player = sandbox.tool("pw-midiplay", &[&song.to_string_lossy()], "midiplay.log");
    let _dump = sandbox.tool("pw-mididump", &[], "mididump.log");
    sandbox.wait("the MIDI tools to appear", SETTLE, |s| {
        s.port("-o", "pw-midiplay:").is_some() && s.port("-i", "midi-dump:").is_some()
    });
    let source = sandbox.port("-o", "pw-midiplay:").unwrap();
    let sink = sandbox.port("-i", "midi-dump:").unwrap();
    sandbox.link(&source, &format!("{FIRST}:midi_in"));
    sandbox.link(&format!("{FIRST}:midi_out"), &sink);
    let dump = sandbox.root.join("mididump.log");
    sandbox.wait("notes to come out of the plugin", SETTLE, |_| {
        fs::read_to_string(&dump)
            .unwrap_or_default()
            .matches("Note On")
            .count()
            >= 20
    });
}

fn play_controller(sandbox: &Sandbox, file: &str, values: &[u8]) -> Tool {
    let path = sandbox.root.join(file);
    fs::write(&path, controller_file(1440, 24, values)).unwrap();
    let player = sandbox.tool("pw-midiplay", &[&path.to_string_lossy()], "midiplay.log");
    sandbox.wait("the MIDI player to appear", SETTLE, |s| s.port("-o", "pw-midiplay:").is_some());
    sandbox.link(&sandbox.port("-o", "pw-midiplay:").unwrap(), &format!("{CHECK_NAME}:midi_in"));
    player
}

fn every_change_arrives_after_the_rate_changes(sandbox: &Sandbox) {
    sandbox.set_clock(96000, 256);
    sandbox.wait("the plugins to run at 96000 Hz", Duration::from_secs(60), |s| {
        s.report(CHECK_NAME).is_some_and(|report| report.rate == 96000 && report.locked())
    });
    std::thread::sleep(Duration::from_millis(500));
    let reloaded = sandbox.report(CHECK_NAME).unwrap();
    let mut second: Vec<u8> = (0..399u32).map(|step| (1 + (step * 37 + 5) % 126) as u8).collect();
    second.push(0);
    let _player = play_controller(sandbox, "second.mid", &second);
    sandbox.wait("the last controller value to arrive at 96000 Hz", Duration::from_secs(60), |s| {
        s.report_of(reloaded.pid)
            .is_some_and(|report| report.last_value == controller_value(0))
    });
    std::thread::sleep(Duration::from_millis(300));
    let last = sandbox.report_of(reloaded.pid).unwrap();
    assert_eq!(
        last.changes - reloaded.changes,
        second.len() as u64,
        "not every controller change reached the plugin after the sample rate changed"
    );
    assert_eq!(last.events, reloaded.events, "the audio had a gap while the controller moved at 96000 Hz");
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn every_midi_controller_change_reaches_the_plugin() {
    let sandbox = Sandbox::start("controller", "silent");
    sandbox.add(CHECK, None);
    sandbox.add(SOURCE, None);
    sandbox.wait("the plugins to run", STARTUP, |s| s.up(CHECK_NAME) && s.up(SOURCE_NAME));
    sandbox.connect(SOURCE_NAME, CHECK_NAME);
    sandbox.set_clock(48000, 256);
    let before = sandbox.locked(CHECK_NAME);
    sandbox.call(Request::PluginLearn {
        plugin: Some(CHECK_NAME.to_string()),
        param: Some("probe".to_string()),
    });
    let teach: Vec<u8> = (0..160u32).map(|step| (step % 2 * 100) as u8).collect();
    let teacher = play_controller(&sandbox, "teach.mid", &teach);
    sandbox.wait("the controller to be assigned", STARTUP, |s| {
        s.report_of(before.pid).is_some_and(|report| report.changes >= 3)
    });
    drop(teacher);
    sandbox.wait("the first MIDI player to be gone", SETTLE, |s| s.port("-o", "pw-midiplay:").is_none());
    std::thread::sleep(Duration::from_millis(500));
    let assigned = sandbox.report_of(before.pid).unwrap();
    let mut sweep: Vec<u8> = (0..399u32).map(|step| ((step * 37 + 5) % 127) as u8).collect();
    sweep.push(127);
    let player = play_controller(&sandbox, "sweep.mid", &sweep);
    sandbox.wait("the last controller value to arrive", Duration::from_secs(60), |s| {
        s.report_of(before.pid)
            .is_some_and(|report| report.last_value == controller_value(127))
    });
    std::thread::sleep(Duration::from_millis(300));
    let after = sandbox.report_of(before.pid).unwrap();
    assert_eq!(
        after.changes - assigned.changes,
        sweep.len() as u64,
        "not every controller change reached the plugin"
    );
    assert_eq!(after.events, before.events, "the audio had a gap while the controller moved");
    drop(player);
    sandbox.wait("the second MIDI player to be gone", SETTLE, |s| s.port("-o", "pw-midiplay:").is_none());
    every_change_arrives_after_the_rate_changes(&sandbox);
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn a_program_that_starts_takes_the_default_midi_device() {
    let sandbox = Sandbox::start("midi-default", "silent");
    let song = sandbox.root.join("notes.mid");
    fs::write(&song, midi_file()).unwrap();
    let _player = sandbox.tool("pw-midiplay", &[&song.to_string_lossy()], "midiplay.log");
    sandbox.wait("the player to be the default MIDI device", SETTLE, |s| {
        s.try_call(Request::Default { node: Some("pw-midiplay".into()), clear: false })
            .is_ok_and(|reply| reply["midiName"] == "pw-midiplay")
    });
    let _dump = sandbox.tool("pw-mididump", &[], "mididump.log");
    let dump = sandbox.root.join("mididump.log");
    sandbox.wait("notes to reach the program nobody wired", SETTLE, |_| {
        fs::read_to_string(&dump).unwrap_or_default().matches("Note On").count() >= 20
    });
    let shown = sandbox.call(Request::Default { node: None, clear: false });
    assert!(shown["midi"].as_str().is_some_and(|key| key.ends_with(":pw-midiplay")), "{shown}");
    assert!(shown["key"].is_null(), "{shown}");
}

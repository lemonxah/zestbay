use super::*;
use probe::*;

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn audio_passes_through_every_plugin_format_without_a_gap_at_any_period() {
    let sandbox = Sandbox::start("signal", "silent");
    let mut between: Vec<(String, Option<String>)> = sandbox
        .installed_formats()
        .into_iter()
        .map(|(uri, format)| (uri, Some(format)))
        .collect();
    between.push((UTILITY.to_string(), None));
    sandbox.probe_chain(&between);
    let pid = sandbox.locked(CHECK_NAME).pid;
    let (before, after) = sandbox.steady(pid, "at the default period", Duration::from_secs(5));
    let frames = after.frames - before.frames;
    assert!(
        frames >= 4 * after.rate,
        "only {frames} frames arrived in five seconds at {} Hz",
        after.rate
    );
    for period in [256u64, 64, 128, 1024] {
        sandbox.set_clock(48000, period);
        sandbox.wait(&format!("the tone to settle at a period of {period}"), SETTLE, |s| {
            s.report_of(pid)
                .is_some_and(|report| report.last_block == period && report.locked())
        });
        sandbox.steady(pid, &format!("at a period of {period}"), Duration::from_secs(2));
    }
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn a_stall_and_a_break_in_the_chain_are_noticed() {
    let sandbox = Sandbox::start("noticed", "silent");
    let chain = sandbox.probe_chain(&[(CHECK.to_string(), None)]);
    let (middle, end) = (&chain[1], &chain[2]);
    let before = sandbox.locked(end);
    let stalled = sandbox.stall(middle);
    std::thread::sleep(Duration::from_millis(400));
    sandbox.resume(stalled);
    sandbox.wait("the stall to be counted", SETTLE, |s| {
        s.report_of(before.pid).is_some_and(|report| {
            report.late > before.late && report.events > before.events && report.lost > before.lost
        })
    });
    let stalled = sandbox.report_of(before.pid).unwrap();
    assert!(
        stalled.max_gap_ns >= 300_000_000,
        "a 400 ms stall showed as a gap of only {} ns",
        stalled.max_gap_ns
    );
    assert!(
        stalled.lost - before.lost >= stalled.rate / 5,
        "a 400 ms stall lost only {} samples",
        stalled.lost - before.lost
    );
    let errors: u64 = sandbox.top().iter().map(|row| row.errors).sum();
    assert!(errors > 0, "PipeWire counted no missed cycle during the stall");
    sandbox.wait("the tone to come back after the stall", SETTLE, |s| {
        s.report_of(before.pid).is_some_and(|report| report.locked())
    });
    let switch = |action: PluginAction| {
        sandbox.call(Request::PluginState {
            plugin: middle.clone(),
            action,
        });
    };
    switch(PluginAction::Disable);
    sandbox.wait("the silence to be counted", SETTLE, |s| {
        s.report_of(before.pid).is_some_and(|report| {
            report.events > stalled.events && !report.locked() && report.silent > stalled.silent
        })
    });
    switch(PluginAction::Enable);
    sandbox.wait("the tone to come back after the silence", SETTLE, |s| {
        s.report_of(before.pid).is_some_and(|report| report.locked())
    });
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn changes_elsewhere_do_not_disturb_a_running_chain() {
    let sandbox = Sandbox::start("apart", "silent");
    sandbox.probe_chain(&[]);
    let before = sandbox.locked(CHECK_NAME);
    let undisturbed = |what: &str| {
        std::thread::sleep(Duration::from_secs(1));
        let now = sandbox
            .report_of(before.pid)
            .unwrap_or_else(|| sandbox.fail(&format!("the checker is gone after {what}")));
        if now.events != before.events || now.silent != before.silent || !now.locked() {
            sandbox.fail(&format!("the audio was disturbed after {what}: {now:?}"));
        }
    };
    let first = sandbox.add(UTILITY, None);
    sandbox.wait("the first unrelated plugin to run", STARTUP, |s| s.up(&first));
    undisturbed("adding a plugin");
    let second = sandbox.add(UTILITY, None);
    sandbox.wait("the second unrelated plugin to run", STARTUP, |s| s.up(&second));
    sandbox.connect(&first, &second);
    undisturbed("connecting two other plugins");
    for step in 0..40 {
        sandbox.set_param(&first, "gain", &(step % 40 - 30).to_string());
    }
    undisturbed("changing parameters of another plugin");
    sandbox.crash(&first);
    undisturbed("another plugin crashing");
    sandbox.wait("the crashed plugin to come back", STARTUP, |s| s.up(&first));
    undisturbed("the crashed plugin coming back");
    sandbox.call(Request::PluginRemove {
        plugin: second.clone(),
    });
    undisturbed("removing a plugin");
    let slow = sandbox.add(SLOW, None);
    sandbox.wait("the slow plugin to run", STARTUP, |s| s.up(&slow));
    sandbox.connect(&slow, &first);
    sandbox.set_param(&slow, "busy", "40");
    sandbox.wait("the slow plugin to overrun", SETTLE, |s| s.overruns(&slow) > 10);
    undisturbed("another plugin overrunning");
    sandbox.set_param(&slow, "busy", "0");
    undisturbed("the overrun ending");
    let after = sandbox.report_of(before.pid).unwrap();
    let cycles = after.cycles - before.cycles;
    let late = after.late - before.late;
    eprintln!("{late} of {cycles} cycles were late");
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn a_sample_rate_change_brings_the_audio_back() {
    let sandbox = Sandbox::start("rate", "silent");
    sandbox.probe_chain(&[(UTILITY.to_string(), None)]);
    let before = sandbox.locked(CHECK_NAME);
    assert_eq!(before.rate, 48000);
    let wires = sandbox.audio_wires();
    sandbox.set_clock(96000, 256);
    sandbox.wait("the chain to run at the new rate", STARTUP, |s| {
        s.report(CHECK_NAME)
            .is_some_and(|report| report.rate == 96000 && report.locked())
    });
    assert_eq!(sandbox.audio_wires(), wires, "the wires changed with the sample rate");
    let now = sandbox.report(CHECK_NAME).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let later = sandbox.report_of(now.pid).unwrap();
    assert!(later.locked() && later.events == now.events, "the audio had a gap at 96 kHz");
    assert_eq!(later.last_block, 256);
}

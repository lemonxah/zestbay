use super::*;

const SINK: ObjectId = 222;
const MIC: ObjectId = 220;

fn read(props: &[(&str, &str)]) -> Timing {
    let map: HashMap<&str, &str> = props.iter().copied().collect();
    Timing::read(true, |key| map.get(key).copied())
}

fn earphones() -> Vec<(&'static str, &'static str)> {
    vec![
        ("media.class", "Audio/Sink"),
        ("node.description", "Earphones"),
        ("node.driver-id", "220"),
        ("clock.name", "api.alsa.5"),
        ("audio.rate", "48000"),
        ("api.alsa.disable-tsched", "true"),
        ("api.alsa.period-size", "1024"),
        ("api.alsa.period-num", "3"),
    ]
}

fn mic() -> Timing {
    read(&[("media.class", "Audio/Source"), ("clock.name", "api.alsa.7")])
}

fn graph(sink: Timing) -> HashMap<ObjectId, Timing> {
    HashMap::from([(SINK, sink), (MIC, mic())])
}

fn without(key: &str) -> Vec<(&'static str, &'static str)> {
    earphones().into_iter().filter(|(k, _)| *k != key).collect()
}

fn with(key: &'static str, value: &'static str) -> Vec<(&'static str, &'static str)> {
    let mut props = without(key);
    props.push((key, value));
    props
}

fn limit(props: &[(&str, &str)]) -> Option<u32> {
    worst(&graph(read(props)), 48000).map(|risk| risk.limit)
}

fn risk(limit: u32) -> Risk {
    Risk { device: "Earphones".into(), limit }
}

fn clock(max: u32) -> ClockSettings {
    ClockSettings {
        rate: Some(48000),
        min: Some(16),
        max: Some(max),
        forced: None,
        mark: None,
        ..ClockSettings::default()
    }
}

fn limited(before: u32, limit: u32) -> ClockSettings {
    ClockSettings {
        mark: Some(Mark { before, limit }),
        ..clock(limit)
    }
}

#[test]
fn a_small_buffer_following_another_clock_is_at_risk() {
    assert_eq!(
        worst(&graph(read(&earphones())), 48000),
        Some(risk(1024))
    );
}

#[test]
fn devices_pipewire_already_protects_are_left_alone() {
    assert_eq!(limit(&with("node.max-latency", "1536/48000")), None);
    assert_eq!(limit(&without("api.alsa.disable-tsched")), None);
    assert_eq!(limit(&with("api.alsa.disable-tsched", "false")), None);
}

#[test]
fn a_device_on_its_own_clock_is_not_at_risk() {
    assert_eq!(limit(&with("node.driver-id", "222")), None);
    assert_eq!(limit(&without("node.driver-id")), None);
    assert_eq!(limit(&with("clock.name", "api.alsa.7")), None);
}

#[test]
fn a_driver_without_a_clock_name_counts_as_another_clock() {
    let mut nodes = graph(read(&earphones()));
    nodes.get_mut(&MIC).unwrap().clock = None;
    assert_eq!(worst(&nodes, 48000), Some(risk(1024)));
    nodes.get_mut(&SINK).unwrap().clock = None;
    assert_eq!(worst(&nodes, 48000), Some(risk(1024)));
}

#[test]
fn unknown_drivers_sleeping_devices_and_mics_are_ignored() {
    assert_eq!(limit(&with("node.driver-id", "999")), None);
    assert_eq!(limit(&with("media.class", "Audio/Source")), None);
    assert_eq!(limit(&without("api.alsa.period-num")), None);
    let mut nodes = graph(read(&earphones()));
    nodes.get_mut(&SINK).unwrap().live = false;
    assert_eq!(worst(&nodes, 48000), None);
}

#[test]
fn the_limit_is_half_the_buffer_rounded_down_to_a_power_of_two() {
    assert_eq!(limit(&with("api.alsa.period-num", "4")), Some(2048));
    assert_eq!(limit(&with("api.alsa.period-size", "256")), Some(256));
    assert_eq!(limit(&with("api.alsa.period-size", "0")), None);
    assert_eq!(limit(&with("api.alsa.period-size", "4294967295")), None);
}

#[test]
fn the_limit_is_counted_at_the_rate_of_the_graph() {
    assert_eq!(limit(&with("audio.rate", "96000")), Some(512));
    assert_eq!(limit(&without("audio.rate")), Some(1024));
}

#[test]
fn the_smallest_buffer_decides() {
    let mut nodes = graph(read(&earphones()));
    nodes.insert(5, Timing { name: "Dongle".into(), ..read(&with("api.alsa.period-size", "256")) });
    assert_eq!(
        worst(&nodes, 48000),
        Some(Risk { device: "Dongle".into(), limit: 256 })
    );
}

#[test]
fn a_risk_lowers_the_maximum_and_remembers_it() {
    let mut guard = Guard::default();
    assert_eq!(
        guard.step(Instant::now(), true, &clock(2048), Some(&risk(1024))),
        Some(Step::Limit(Mark { before: 2048, limit: 1024 }))
    );
    assert_eq!(
        guard.step(Instant::now(), true, &limited(2048, 1024), Some(&risk(1024))),
        None
    );
}

#[test]
fn a_maximum_that_is_already_safe_is_left_alone() {
    let mut guard = Guard::default();
    for max in [512, 1024] {
        assert_eq!(guard.step(Instant::now(), true, &clock(max), Some(&risk(1024))), None);
    }
    assert_eq!(guard.step(Instant::now(), true, &clock(8192), None), None);
}

#[test]
fn nothing_is_done_before_the_settings_are_known() {
    let mut guard = Guard::default();
    let unknown = ClockSettings::default();
    assert_eq!(guard.step(Instant::now(), true, &unknown, Some(&risk(1024))), None);
    assert_eq!(guard.step(Instant::now(), false, &unknown, None), None);
}

#[test]
fn a_limit_pipewire_could_not_honour_is_not_set() {
    let mut guard = Guard::default();
    let forced = ClockSettings { forced: Some(2048), ..clock(2048) };
    assert_eq!(guard.step(Instant::now(), true, &forced, Some(&risk(1024))), None);
    let floor = ClockSettings { min: Some(2048), ..clock(8192) };
    assert_eq!(guard.step(Instant::now(), true, &floor, Some(&risk(1024))), None);
}

#[test]
fn the_old_maximum_returns_once_the_risk_has_been_gone_a_while() {
    let mut guard = Guard::default();
    let t0 = Instant::now();
    let held = limited(2048, 1024);
    assert_eq!(guard.step(t0, true, &held, None), None);
    assert_eq!(guard.step(t0 + Duration::from_secs(5), true, &held, Some(&risk(1024))), None);
    let t1 = t0 + Duration::from_secs(6);
    assert_eq!(guard.step(t1, true, &held, None), None);
    assert_eq!(guard.step(t1 + Duration::from_secs(9), true, &held, None), None);
    assert_eq!(guard.step(t1 + LIFT_DELAY, true, &held, None), Some(Step::Restore(2048)));
}

#[test]
fn the_limit_follows_the_devices_that_remain() {
    let mut guard = Guard::default();
    let t0 = Instant::now();
    assert_eq!(
        guard.step(t0, true, &limited(4096, 1024), Some(&risk(256))),
        Some(Step::Limit(Mark { before: 4096, limit: 256 }))
    );
    let held = limited(4096, 256);
    assert_eq!(guard.step(t0, true, &held, Some(&risk(1024))), None);
    assert_eq!(
        guard.step(t0 + LIFT_DELAY, true, &held, Some(&risk(1024))),
        Some(Step::Limit(Mark { before: 4096, limit: 1024 }))
    );
}

#[test]
fn switching_the_guard_off_restores_at_once() {
    let mut guard = Guard::default();
    let now = Instant::now();
    assert_eq!(
        guard.step(now, false, &limited(2048, 1024), Some(&risk(1024))),
        Some(Step::Restore(2048))
    );
    assert_eq!(guard.step(now, false, &clock(2048), Some(&risk(1024))), None);
}

#[test]
fn a_maximum_someone_else_sets_is_respected() {
    let mut guard = Guard::default();
    let now = Instant::now();
    let changed = ClockSettings { max: Some(4096), ..limited(2048, 1024) };
    assert_eq!(guard.step(now, true, &changed, Some(&risk(1024))), Some(Step::Forget));
    assert_eq!(guard.step(now, true, &clock(4096), Some(&risk(1024))), None);
    assert_eq!(guard.step(now, false, &clock(4096), Some(&risk(1024))), None);
    assert_eq!(
        guard.step(now, true, &clock(4096), Some(&risk(1024))),
        Some(Step::Limit(Mark { before: 4096, limit: 1024 }))
    );
    assert_eq!(guard.step(now, false, &changed, None), Some(Step::Forget));
}

#[test]
fn settings_are_read_from_pipewire() {
    let mut settings = ClockSettings::default();
    for (key, value) in [
        ("clock.rate", "48000"),
        ("clock.min-quantum", "16"),
        ("clock.max-quantum", "1024"),
        ("clock.force-quantum", "0"),
        ("log.level", "2"),
    ] {
        settings.set(Some(key), Some(value));
    }
    assert_eq!(settings, clock(1024));
    let mark = Mark { before: 2048, limit: 1024 };
    settings.set(Some(MARK_KEY), Some(&mark.text()));
    assert_eq!(settings.mark, Some(mark));
    settings.set(Some(MARK_KEY), Some("nonsense"));
    assert_eq!(settings.mark, None);
    settings.set(None, None);
    assert_eq!(settings, ClockSettings::default());
}

#[test]
fn the_rate_and_quantum_settings_are_read() {
    let mut clock = ClockSettings::default();
    clock.set(Some("clock.quantum"), Some("1024"));
    clock.set(Some("clock.force-rate"), Some("96000"));
    clock.set(Some("clock.allowed-rates"), Some("[ 44100, 48000 ]"));
    assert_eq!(clock.quantum, Some(1024));
    assert_eq!(clock.forced_rate, Some(96000));
    assert_eq!(clock.allowed_rates, vec![44100, 48000]);
    clock.set(Some("clock.force-rate"), Some("0"));
    assert_eq!(clock.forced_rate, None);
}

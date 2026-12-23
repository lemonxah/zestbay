use std::io::Cursor;

use libspa::pod::serialize::PodSerializer;
use libspa::pod::{Object, Property, Value};
use libspa::utils::Fraction;

use super::*;

fn info(xruns: i32) -> Property {
    Property::new(
        spa_sys::SPA_PROFILER_info,
        Value::Struct(vec![
            Value::Long(10),
            Value::Float(0.1),
            Value::Float(0.1),
            Value::Float(0.1),
            Value::Int(xruns),
        ]),
    )
}

fn clock(quantum: i64, rate: u32) -> Property {
    Property::new(
        spa_sys::SPA_PROFILER_clock,
        Value::Struct(vec![
            Value::Int(0),
            Value::Int(40),
            Value::String("clock".into()),
            Value::Long(0),
            Value::Fraction(Fraction { num: 1, denom: rate }),
            Value::Long(0),
            Value::Long(quantum),
            Value::Long(0),
            Value::Double(1.0),
            Value::Long(0),
            Value::Int(0),
            Value::Int(0),
            Value::Long(0),
        ]),
    )
}

fn block(key: u32, id: i32, name: &str) -> Property {
    timed_block(key, id, name, [0, 0, 0], 0)
}

fn timed_block(key: u32, id: i32, name: &str, [signal, awake, finish]: [i64; 3], xruns: i32) -> Property {
    Property::new(
        key,
        Value::Struct(vec![
            Value::Int(id),
            Value::String(name.into()),
            Value::Long(0),
            Value::Long(signal),
            Value::Long(awake),
            Value::Long(finish),
            Value::Int(0),
            Value::Fraction(Fraction { num: 128, denom: 48000 }),
            Value::Int(xruns),
            Value::Bool(false),
        ]),
    )
}

fn profile(objects: Vec<Vec<Property>>) -> Vec<u8> {
    let value = Value::Struct(
        objects
            .into_iter()
            .map(|properties| {
                Value::Object(Object {
                    type_: spa_sys::SPA_TYPE_OBJECT_Profiler,
                    id: 0,
                    properties,
                })
            })
            .collect(),
    );
    PodSerializer::serialize(Cursor::new(Vec::new()), &value)
        .unwrap()
        .0
        .into_inner()
}

fn read_with(bytes: &[u8], detail: bool) -> Vec<Sample> {
    let mut out = Vec::new();
    read_profile(Pod::from_bytes(bytes).unwrap(), detail, &mut out);
    out
}

fn read(bytes: &[u8]) -> Vec<Sample> {
    read_with(bytes, false)
}

#[test]
fn a_driver_cycle_gives_its_quantum_rate_and_xruns() {
    let bytes = profile(vec![vec![
        info(3),
        clock(256, 48000),
        block(spa_sys::SPA_PROFILER_driverBlock, 40, "alsa_output.usb"),
        block(spa_sys::SPA_PROFILER_followerBlock, 41, "firefox"),
        block(spa_sys::SPA_PROFILER_followerBlock, 42, "zestbay-eq"),
    ]]);
    assert_eq!(
        read(&bytes),
        vec![Sample {
            id: 40,
            name: "alsa_output.usb".into(),
            quantum: 256,
            rate: 48000,
            xruns: Some(3),
            followers: 2,
            nodes: Vec::new(),
        }]
    );
}

#[test]
fn detail_reads_every_node_in_the_cycle() {
    let bytes = profile(vec![vec![
        info(3),
        clock(256, 48000),
        timed_block(spa_sys::SPA_PROFILER_driverBlock, 40, "usb", [1000, 3000, 9000], 2),
        timed_block(spa_sys::SPA_PROFILER_followerBlock, 41, "firefox", [1000, 1500, 400], 1),
    ]]);
    let nodes = &read_with(&bytes, true)[0].nodes;
    assert_eq!(nodes.len(), 2);
    assert_eq!((nodes[0].id, nodes[0].quantum, nodes[0].rate), (40, 256, 48000));
    assert_eq!((nodes[0].wait_ns, nodes[0].busy_ns, nodes[0].xruns), (Some(2000), Some(6000), Some(2)));
    assert_eq!((nodes[1].id, nodes[1].quantum, nodes[1].rate), (41, 128, 48000));
    assert_eq!((nodes[1].wait_ns, nodes[1].busy_ns), (Some(500), None));
    assert!(read_with(&bytes, false)[0].nodes.is_empty());
}

#[test]
fn every_cycle_in_a_flush_is_read() {
    let cycle = |q| vec![info(0), clock(q, 44100), block(spa_sys::SPA_PROFILER_driverBlock, 7, "dummy")];
    let bytes = profile(vec![cycle(128), cycle(512)]);
    let quanta: Vec<u32> = read(&bytes).iter().map(|s| s.quantum).collect();
    assert_eq!(quanta, vec![128, 512]);
}

#[test]
fn an_object_without_a_driver_block_is_skipped() {
    let bytes = profile(vec![vec![info(1), clock(256, 48000)]]);
    assert!(read(&bytes).is_empty());
}

#[test]
fn an_older_info_without_xruns_still_reads() {
    let old_info = Property::new(
        spa_sys::SPA_PROFILER_info,
        Value::Struct(vec![Value::Long(1), Value::Float(0.0), Value::Float(0.0), Value::Float(0.0)]),
    );
    let bytes = profile(vec![vec![old_info, clock(64, 96000), block(spa_sys::SPA_PROFILER_driverBlock, 9, "d")]]);
    let samples = read(&bytes);
    assert_eq!(samples[0].xruns, None);
    assert_eq!(samples[0].quantum, 64);
}

fn sample(id: u32, xruns: u32, followers: u32) -> Sample {
    Sample {
        id,
        name: format!("driver {id}"),
        quantum: 256,
        rate: 48000,
        xruns: Some(xruns),
        followers,
        nodes: Vec::new(),
    }
}

fn raw(id: u32, xruns: u32) -> RawTiming {
    RawTiming {
        id,
        name: format!("node {id}"),
        quantum: 256,
        rate: 48000,
        wait_ns: Some(1_000),
        busy_ns: Some(2_666_666),
        xruns: Some(xruns),
        detached: false,
    }
}

fn cycle(driver: u32, followers: &[(u32, u32)], now: Instant) -> (Sample, Instant) {
    let mut s = sample(driver, 0, followers.len() as u32);
    s.nodes.push(raw(driver, 0));
    s.nodes.extend(followers.iter().map(|(id, x)| raw(*id, *x)));
    (s, now)
}

#[test]
fn the_graph_lists_each_driver_then_its_followers() {
    let now = Instant::now();
    let mut watch = ClockWatch::default();
    let (a, t) = cycle(10, &[(12, 0), (11, 0)], now);
    watch.note(a, t);
    let (b, t) = cycle(20, &[(21, 0)], now);
    watch.note(b, t);
    let ids: Vec<u32> = watch.graph(now).iter().map(|n| n.id).collect();
    assert_eq!(ids, vec![10, 11, 12, 20, 21]);
    let rows = watch.graph(now);
    assert!(rows[0].is_driver() && !rows[1].is_driver());
    assert_eq!(rows[1].driver, 10);
    assert!((rows[1].busy_share().unwrap() - 0.5).abs() < 1e-3);
}

#[test]
fn node_xruns_count_from_first_sight_and_reset_with_the_rest() {
    let now = Instant::now();
    let mut watch = ClockWatch::default();
    let (s, t) = cycle(10, &[(11, 4)], now);
    watch.note(s, t);
    let (s, t) = cycle(10, &[(11, 7)], now);
    watch.note(s, t);
    let xruns = |watch: &mut ClockWatch| watch.graph(now).iter().find(|n| n.id == 11).unwrap().xruns;
    assert_eq!(xruns(&mut watch), 3);
    watch.reset_xruns();
    assert_eq!(xruns(&mut watch), 0);
    let (s, t) = cycle(10, &[(11, 8)], now);
    watch.note(s, t);
    assert_eq!(xruns(&mut watch), 1);
}

#[test]
fn quiet_nodes_drop_out_of_the_graph() {
    let start = Instant::now();
    let mut watch = ClockWatch::default();
    let (s, t) = cycle(10, &[(11, 0)], start);
    watch.note(s, t);
    assert!(watch.graph(start + STALE).is_empty());
}

#[test]
fn xruns_count_from_the_first_sight_of_each_driver() {
    let now = Instant::now();
    let mut watch = ClockWatch::default();
    watch.note(sample(1, 10, 0), now);
    watch.note(sample(2, 4, 0), now);
    assert_eq!(watch.xruns(), 0);
    watch.note(sample(1, 12, 0), now);
    watch.note(sample(2, 5, 0), now);
    assert_eq!(watch.xruns(), 3);
}

#[test]
fn a_restarted_driver_counts_from_zero() {
    let now = Instant::now();
    let mut watch = ClockWatch::default();
    watch.note(sample(1, 10, 0), now);
    watch.note(sample(1, 2, 0), now);
    assert_eq!(watch.xruns(), 2);
}

#[test]
fn reset_clears_the_count_but_keeps_counting() {
    let now = Instant::now();
    let mut watch = ClockWatch::default();
    watch.note(sample(1, 0, 0), now);
    watch.note(sample(1, 5, 0), now);
    watch.reset_xruns();
    assert_eq!(watch.xruns(), 0);
    watch.note(sample(1, 6, 0), now);
    assert_eq!(watch.xruns(), 1);
}

#[test]
fn the_busiest_driver_comes_first_and_idle_ones_drop_out() {
    let start = Instant::now();
    let mut watch = ClockWatch::default();
    watch.note(sample(5, 0, 1), start);
    watch.note(sample(3, 0, 6), start + STALE);
    let drivers = watch.drivers(start + STALE);
    assert_eq!(drivers.iter().map(|d| d.id).collect::<Vec<_>>(), vec![3]);
    watch.note(sample(5, 0, 6), start + STALE);
    let drivers = watch.drivers(start + STALE);
    assert_eq!(drivers.iter().map(|d| d.id).collect::<Vec<_>>(), vec![3, 5]);
}

#[test]
fn rates_read_like_people_say_them() {
    assert_eq!(rate_text(48000), "48 kHz");
    assert_eq!(rate_text(44100), "44.1 kHz");
    assert_eq!(rate_text(88200), "88.2 kHz");
    assert_eq!(rate_text(22050), "22.05 kHz");
    assert_eq!(rate_text(11025), "11.025 kHz");
}

#[test]
fn allowed_rates_parse_with_or_without_commas() {
    assert_eq!(parse_rates("[ 48000 ]"), vec![48000]);
    assert_eq!(parse_rates("[ 44100, 48000 96000 ]"), vec![44100, 48000, 96000]);
    assert!(parse_rates("[ ]").is_empty());
}

#[test]
fn quantum_choices_stay_inside_the_limits() {
    let status = ClockStatus {
        min_quantum: Some(32),
        max_quantum: Some(1024),
        ..ClockStatus::default()
    };
    assert_eq!(status.quantum_choices(), vec![32, 64, 128, 256, 512, 1024]);
    let forced = ClockStatus {
        forced_quantum: Some(96),
        ..status
    };
    assert!(forced.quantum_choices().contains(&96));
}

#[test]
fn rate_choices_add_the_allowed_and_forced_rates() {
    let status = ClockStatus {
        allowed_rates: vec![48000, 32000],
        forced_rate: Some(22050),
        ..ClockStatus::default()
    };
    let rates = status.rate_choices();
    assert_eq!(rates.first(), Some(&22050));
    assert!(rates.contains(&32000));
    assert_eq!(rates.iter().filter(|r| **r == 48000).count(), 1);
}

#[test]
fn the_running_driver_wins_over_the_settings() {
    let mut status = ClockStatus {
        rate: Some(48000),
        quantum: Some(1024),
        ..ClockStatus::default()
    };
    assert_eq!((status.running_quantum(), status.running_rate()), (1024, 48000));
    status.forced_quantum = Some(128);
    assert_eq!(status.running_quantum(), 128);
    status.drivers.push(DriverClock {
        id: 1,
        name: "d".into(),
        quantum: 256,
        rate: 96000,
        followers: 0,
    });
    assert_eq!((status.running_quantum(), status.running_rate()), (256, 96000));
    assert!((status.drivers[0].latency_ms() - 2.6666).abs() < 1e-3);
}

use super::*;

fn meter(bpm: f64, beats_per_bar: u32, beat_unit: u32) -> Meter {
    Meter {
        bpm,
        beats_per_bar,
        beat_unit,
    }
}

fn bar(flags: u32, bpm: f64, num: f32, denom: f32) -> libspa::sys::spa_io_segment_bar {
    let mut bar: libspa::sys::spa_io_segment_bar = unsafe { std::mem::zeroed() };
    bar.flags = flags;
    bar.bpm = bpm;
    bar.signature_num = num;
    bar.signature_denom = denom;
    bar
}

#[test]
fn sanitizing_clamps_tempo_and_signature() {
    let t = Tempo {
        bpm: 5000.0,
        beats_per_bar: 0,
        beat_unit: 3,
        follow_graph: false,
    }
    .sanitized();
    assert_eq!(t.bpm, MAX_BPM);
    assert_eq!(t.beats_per_bar, 1);
    assert_eq!(t.beat_unit, 4);
    assert!(!t.follow_graph);
    assert_eq!(meter(f64::NAN, 7, 8).sanitized(), meter(DEFAULT_BPM, 7, 8));
    assert_eq!(meter(1.0, 99, 16).sanitized(), meter(MIN_BPM, MAX_BEATS_PER_BAR, 16));
}

#[test]
fn saved_tempo_fills_in_missing_fields() {
    let t: Tempo = serde_json::from_str(r#"{"bpm": 90.5}"#).unwrap();
    assert_eq!(
        t,
        Tempo {
            bpm: 90.5,
            ..Tempo::default()
        }
    );
}

#[test]
fn position_in_four_four() {
    let t = BlockTime::at(48000 * 3, 48000.0, meter(120.0, 4, 4));
    assert_eq!(t.seconds(), 3.0);
    assert_eq!(t.quarters(), 6.0);
    assert_eq!(t.bar(), 1);
    assert_eq!(t.bar_start_quarters(), 4.0);
    assert_eq!(t.bar_beat(), 2.0);
    assert_eq!(t.beats(), 6.0);
    assert_eq!(t.unit_bpm(), 120.0);
    assert!(t.playing);
}

#[test]
fn position_in_six_eight_counts_eighths() {
    let t = BlockTime::at(44100 * 2, 44100.0, meter(90.0, 6, 8));
    assert_eq!(t.quarters_per_bar(), 3.0);
    assert_eq!(t.quarters(), 3.0);
    assert_eq!(t.bar(), 1);
    assert_eq!(t.bar_beat(), 0.0);
    assert_eq!(t.beats(), 6.0);
    assert_eq!(t.unit_bpm(), 180.0);
}

#[test]
fn advancing_moves_only_the_frame() {
    let t = BlockTime::at(100, 48000.0, meter(140.0, 3, 4));
    let later = t.advanced(256);
    assert_eq!(later.frame, 356);
    assert_eq!(later.bpm, 140.0);
    assert_eq!(later.beats_per_bar, 3);
}

#[test]
fn bad_sample_rate_falls_back() {
    assert_eq!(BlockTime::at(0, 0.0, Meter::default()).sample_rate, 48000.0);
}

#[test]
fn graph_bar_needs_the_valid_flag() {
    let valid = libspa::sys::SPA_IO_SEGMENT_BAR_FLAG_VALID;
    assert_eq!(meter_from_bar(&bar(0, 128.0, 4.0, 4.0)), None);
    assert_eq!(meter_from_bar(&bar(valid, 0.0, 4.0, 4.0)), None);
    assert_eq!(meter_from_bar(&bar(valid, 128.0, 7.0, 8.0)), Some(meter(128.0, 7, 8)));
    assert_eq!(meter_from_bar(&bar(valid, 128.0, 0.0, f32::NAN)), Some(meter(128.0, 4, 4)));
}

#[test]
fn tap_tempo_averages_recent_taps() {
    let mut tap = TapTempo::default();
    let start = Instant::now();
    assert_eq!(tap.tap(start), None);
    assert_eq!(tap.tap(start + Duration::from_millis(500)), Some(120.0));
    assert_eq!(tap.tap(start + Duration::from_millis(1000)), Some(120.0));
    assert_eq!(tap.tap(start + Duration::from_millis(1600)), Some(112.5));
}

#[test]
fn tap_tempo_starts_over_after_a_pause() {
    let mut tap = TapTempo::default();
    let start = Instant::now();
    tap.tap(start);
    tap.tap(start + Duration::from_millis(500));
    assert_eq!(tap.tap(start + Duration::from_secs(5)), None);
    assert_eq!(tap.tap(start + Duration::from_millis(5400)), Some(150.0));
}

#[test]
fn tap_tempo_keeps_only_the_last_taps() {
    let mut tap = TapTempo::default();
    let start = Instant::now();
    for i in 0..3 {
        tap.tap(start + Duration::from_millis(i * 1000));
    }
    let mut last = None;
    for i in 0..5 {
        last = tap.tap(start + Duration::from_millis(3000 + i * 500));
    }
    assert_eq!(last, Some(120.0));
}

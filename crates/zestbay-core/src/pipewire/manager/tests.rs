use super::*;

fn add(instance_id: u64) -> InternalOp {
    InternalOp::AddPlugin(Box::new(AddRequest {
        plugin_uri: "urn:test".into(),
        instance_id,
        display_name: format!("Plugin {instance_id}"),
        format: "LV2".into(),
        scan_info: None,
        stable_id: format!("sid-{instance_id}"),
        lv2_state: Vec::new(),
        plugin_state: None,
        params: Vec::new(),
        bypassed: false,
        enabled: true,
        hold: false,
        sample_rate: None,
    }))
}

#[test]
fn removing_a_plugin_cancels_its_queued_add_only() {
    let mut ops: VecDeque<InternalOp> = VecDeque::new();
    ops.push_back(add(1));
    ops.push_back(InternalOp::RemovePlugin { instance_id: 9 });
    ops.push_back(add(2));
    ops.push_back(add(1));
    assert_eq!(cancel_queued_adds(&mut ops, 1), 2);
    assert_eq!(ops.len(), 2);
    assert!(matches!(ops[0], InternalOp::RemovePlugin { instance_id: 9 }));
    assert!(matches!(&ops[1], InternalOp::AddPlugin(req) if req.instance_id == 2));
    assert_eq!(cancel_queued_adds(&mut ops, 7), 0);
}

#[test]
fn restart_loop_guard_gives_up_on_rapid_repeats() {
    let t0 = Instant::now();
    let mut g = RestartLoopGuard::default();
    assert!(g.allow(t0));
    assert!(g.allow(t0 + Duration::from_secs(3)));
    assert!(g.allow(t0 + Duration::from_secs(6)));
    assert!(!g.allow(t0 + Duration::from_secs(9)));
}

#[test]
fn restart_loop_guard_resets_after_a_quiet_window() {
    let t0 = Instant::now();
    let mut g = RestartLoopGuard::default();
    assert!(g.allow(t0));
    assert!(g.allow(t0 + Duration::from_secs(5)));
    assert!(g.allow(t0 + Duration::from_secs(9)));
    let later = t0 + Duration::from_secs(9) + RESTART_LOOP_WINDOW;
    assert!(g.allow(later));
    assert!(g.allow(later + Duration::from_secs(1)));
    assert!(g.allow(later + Duration::from_secs(2)));
    assert!(!g.allow(later + Duration::from_secs(3)));
}

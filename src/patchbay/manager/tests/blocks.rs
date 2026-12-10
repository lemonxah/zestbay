use super::*;

#[test]
fn blocked_link_removed_even_when_not_exclusive() {
    let (graph, out, _, sp_in) = setup();
    graph.insert_link(link(100, &out, &sp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.exclusive = false;
    pb.add_rule(block("App", "Speakers"));
    assert_eq!(disconnects(&pb.scan()), vec![100]);
}

#[test]
fn blocked_link_removed_with_loop_guard() {
    let (graph, out, _, sp_in) = setup();
    graph.insert_link(link(100, &out, &sp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(block("App", "Speakers"));
    for _ in 0..MAX_DESTROYS_PER_WINDOW {
        assert_eq!(disconnects(&pb.scan()), vec![100]);
    }
    assert!(disconnects(&pb.scan()).is_empty());
}

#[test]
fn block_beats_connect_rule() {
    let (graph, _, _, _) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(AutoConnectRule::new("App", None, "Speakers", None, None));
    pb.add_rule(block("App", "Speakers"));
    assert!(connects(&pb.scan()).is_empty());
}

#[test]
fn block_beats_default_target() {
    let (graph, _, _, _) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    pb.set_default_target(Some("Speakers".into()));
    pb.add_rule(block("App", "Speakers"));
    assert!(connects(&pb.scan()).is_empty());
}

#[test]
fn block_rule_alone_does_not_govern_other_links() {
    let (graph, out, hp_in, _) = setup();
    graph.insert_link(link(100, &out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(block("App", "Speakers"));
    assert!(disconnects(&pb.scan()).is_empty());
}

#[test]
fn wildcard_block() {
    let (graph, out, hp_in, sp_in) = setup();
    graph.insert_link(link(100, &out, &hp_in));
    graph.insert_link(link(101, &out, &sp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(block("App", "*"));
    let mut d = disconnects(&pb.scan());
    d.sort();
    assert_eq!(d, vec![100, 101]);
}

#[test]
fn disabled_block_is_ignored() {
    let (graph, out, _, sp_in) = setup();
    graph.insert_link(link(100, &out, &sp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    let rule = block("App", "Speakers");
    let id = rule.id.clone();
    pb.add_rule(rule);
    pb.toggle_rule(&id);
    assert!(disconnects(&pb.scan()).is_empty());
}

#[test]
fn block_pair_replaces_connect_rules_and_stays() {
    let (graph, out, _, sp_in) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    let app = graph.get_node(1).unwrap();
    let sp = graph.get_node(3).unwrap();
    assert!(pb.learn_from_link(&app, &sp, &out, &sp_in));
    assert!(pb.block_pair(&app, &sp));
    assert_eq!(pb.rules().len(), 1);
    assert!(pb.rules()[0].is_block());
    assert!(!pb.block_pair(&app, &sp));
    assert!(!pb.learn_from_link(&app, &sp, &out, &sp_in));
    assert_eq!(pb.rules().len(), 1);
    assert!(pb.is_blocked(&app, &sp, &out, &sp_in));
}

#[test]
fn wildcard_block_blocks_every_target() {
    let (graph, out, hp_in, sp_in) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(block("App", "*"));
    let app = graph.get_node(1).unwrap();
    let hp = graph.get_node(2).unwrap();
    let sp = graph.get_node(3).unwrap();
    assert!(pb.is_blocked(&app, &hp, &out, &hp_in));
    assert!(pb.is_blocked(&app, &sp, &out, &sp_in));
    assert!(!pb.learn_from_link(&app, &sp, &out, &sp_in));
}

#[test]
fn blocked_pairs_lists_present_node_pairs() {
    let (graph, _, _, _) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    let rule = block("App", "Speakers");
    let id = rule.id.clone();
    pb.add_rule(rule);
    pb.add_rule(block("Missing", "Speakers"));
    assert_eq!(pb.blocked_pairs(), vec![(1, 3, id.clone())]);
    pb.toggle_rule(&id);
    assert!(pb.blocked_pairs().is_empty());
}

#[test]
fn unlearn_leaves_block_rules() {
    let (graph, out, _, sp_in) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    let app = graph.get_node(1).unwrap();
    let sp = graph.get_node(3).unwrap();
    pb.block_pair(&app, &sp);
    assert!(!pb.unlearn_from_link(&app, &sp, &out, &sp_in));
    assert_eq!(pb.rules().len(), 1);
}

#[test]
fn snapshot_keeps_block_rules() {
    let (graph, out, hp_in, _) = setup();
    graph.insert_link(link(100, &out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(block("App", "Speakers"));
    pb.snapshot_current_connections();
    assert_eq!(pb.rules().iter().filter(|r| r.is_block()).count(), 1);
    assert_eq!(pb.rules().len(), 2);
}

#[test]
fn old_rules_json_defaults_to_connect() {
    let json = r#"{"id":"x","source_pattern":"App","source_node_type":null,
            "target_pattern":"Speakers","target_node_type":null,"target_node_id":null,
            "port_mappings":[],"enabled":true}"#;
    let rule: AutoConnectRule = serde_json::from_str(json).unwrap();
    assert_eq!(rule.action, RuleAction::Connect);
}

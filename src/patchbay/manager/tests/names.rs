use super::*;

#[test]
fn plain_rule_does_not_match_node_with_media_name() {
    let (graph, out, hp_in, sp_in) = setup();
    graph.set_node_media_name(1, "Song - YouTube");
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(AutoConnectRule::new("App", None, "Speakers", None, None));
    pb.add_rule(AutoConnectRule::new("App \u{2014} *YouTube", None, "Headphones", None, None));
    let cmds = connects(&pb.scan());
    assert!(cmds.contains(&(out.id, hp_in.id)));
    assert!(!cmds.contains(&(out.id, sp_in.id)));
}

#[test]
fn rename_node_moves_rules_and_merges_twins() {
    let (graph, _, _, _) = setup();
    let mut pb = PatchbayManager::new(graph);
    let mut old = AutoConnectRule::new(
        "App",
        Some(NodeType::StreamOutput),
        "Meter (2 ch)",
        Some(NodeType::Plugin),
        Some(5),
    );
    old.add_port_mapping("output_FL".into(), "input_0".into());
    let mut twin = AutoConnectRule::new(
        "App",
        Some(NodeType::StreamOutput),
        "Headphones in meter",
        Some(NodeType::Plugin),
        None,
    );
    twin.add_port_mapping("output_FR".into(), "input_1".into());
    let from_meter = AutoConnectRule::new(
        "Meter (2 ch)",
        Some(NodeType::Plugin),
        "Headphones",
        Some(NodeType::Sink),
        Some(2),
    );
    let sink_named_alike = AutoConnectRule::new(
        "App",
        Some(NodeType::StreamOutput),
        "Meter (2 ch)",
        Some(NodeType::Sink),
        None,
    );
    pb.set_rules(vec![old, twin, from_meter, sink_named_alike]);
    assert!(pb.rename_node("Meter (2 ch)", "Headphones in meter"));
    assert_eq!(pb.rules().len(), 3);
    assert_eq!(pb.rules()[0].target_pattern, "Headphones in meter");
    assert_eq!(pb.rules()[0].port_mappings.len(), 2);
    assert_eq!(pb.rules()[1].source_pattern, "Headphones in meter");
    assert_eq!(pb.rules()[2].target_pattern, "Meter (2 ch)");
    assert!(!pb.rename_node("Nothing", "Else"));
}

#[test]
fn forgetting_a_plugin_node_drops_only_its_rules() {
    let (graph, _, _, _) = setup();
    let mut pb = PatchbayManager::new(graph);
    pb.set_rules(vec![
        AutoConnectRule::new("App", None, "Meter (2 ch)", Some(NodeType::Plugin), None),
        AutoConnectRule::new("Meter (2 ch)", Some(NodeType::Plugin), "Headphones", None, None),
        AutoConnectRule::new("App", None, "Headphones", None, None),
    ]);
    let present = HashSet::from(["Meter (4 ch)".to_string()]);
    assert!(!pb.forget_absent_plugin_nodes(|n| n == "Meter (4 ch)", &present));
    assert!(pb.forget_absent_plugin_nodes(|n| n == "Meter (2 ch)", &HashSet::new()));
    assert_eq!(pb.rules().len(), 1);
    assert_eq!(pb.rules()[0].target_pattern, "Headphones");
}

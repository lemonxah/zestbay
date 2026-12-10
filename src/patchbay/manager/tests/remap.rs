use super::*;

#[test]
fn remap_targets_moves_mapped_rules_to_subgraph_edge() {
    let (graph, _, _, _) = setup();
    let mut pb = PatchbayManager::new(graph);
    let mut learned =
        AutoConnectRule::new("Firefox", None, "EQ", Some(NodeType::Plugin), Some(7));
    learned.add_port_mapping("output_FL".into(), "in_l".into());
    learned.add_port_mapping("output_FR".into(), "in_r".into());
    pb.add_rule(learned);
    pb.add_rule(AutoConnectRule::new("Gate", None, "EQ", None, None));
    pb.add_rule(AutoConnectRule::new("Spotify", None, "EQ", None, None));
    let map = endpoint_map(&[
        ("EQ", "in_l", "Chain In", "in_FL"),
        ("EQ", "in_r", "Chain In", "in_FR"),
    ]);
    let skip: HashSet<String> = ["Gate".to_string(), "EQ".to_string()].into();
    assert!(pb.remap_rules(&map, true, &skip));
    let rules = pb.rules();
    assert_eq!(rules.len(), 3);
    let ff = rules
        .iter()
        .find(|r| r.source_pattern == "Firefox")
        .unwrap();
    assert_eq!(ff.target_pattern, "Chain In");
    assert_eq!(ff.target_node_id, None);
    assert_eq!(
        ff.port_mappings
            .iter()
            .map(|m| m.input_port_name.as_str())
            .collect::<Vec<_>>(),
        ["in_FL", "in_FR"]
    );
    assert!(
        rules
            .iter()
            .any(|r| r.source_pattern == "Gate" && r.target_pattern == "EQ")
    );
    assert!(
        rules
            .iter()
            .any(|r| r.source_pattern == "Spotify" && r.target_pattern == "Chain In")
    );
}

#[test]
fn remap_sources_fans_out_on_ungroup() {
    let (graph, _, _, _) = setup();
    let mut pb = PatchbayManager::new(graph);
    let mut r = AutoConnectRule::new("Chain Out", None, "Headset", None, None);
    r.add_port_mapping("out_MONO".into(), "playback_FL".into());
    pb.add_rule(r);
    let map = endpoint_map(&[("Chain Out", "out_MONO", "Comp", "output_0")]);
    assert!(pb.remap_rules(&map, false, &HashSet::new()));
    let r = &pb.rules()[0];
    assert_eq!(
        (
            r.source_pattern.as_str(),
            r.port_mappings[0].output_port_name.as_str()
        ),
        ("Comp", "output_0")
    );
}

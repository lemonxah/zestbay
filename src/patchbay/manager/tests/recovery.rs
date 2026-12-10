use super::*;

#[test]
fn missing_meter_is_routed_around() {
    let (graph, out, hp_in, sp_in) = setup();
    graph.insert_link(link(100, &out, &sp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    rules_through_meter(&mut pb);
    pb.set_default_target(Some("Speakers".into()));
    pb.set_pass_through_nodes(HashSet::from(["Headphones in meter".to_string()]));
    let cmds = pb.scan();
    assert_eq!(connects(&cmds), vec![(out.id, hp_in.id)]);
    assert_eq!(disconnects(&cmds), vec![100]);
}

#[test]
fn route_around_missing_meter_is_kept() {
    let (graph, out, hp_in, _) = setup();
    graph.insert_link(link(100, &out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    rules_through_meter(&mut pb);
    pb.set_default_target(Some("Speakers".into()));
    pb.set_pass_through_nodes(HashSet::from(["Headphones in meter".to_string()]));
    assert!(pb.scan().is_empty());
}

#[test]
fn present_meter_is_used_instead_of_route_around() {
    let (graph, out, hp_in, _) = setup();
    let (m_in, m_out) = meter(&graph);
    graph.insert_link(link(100, &out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    rules_through_meter(&mut pb);
    pb.set_pass_through_nodes(HashSet::from(["Headphones in meter".to_string()]));
    let cmds = pb.scan();
    let made = connects(&cmds);
    assert!(made.contains(&(out.id, m_in.id)));
    assert!(made.contains(&(m_out.id, hp_in.id)));
    assert!(!made.contains(&(out.id, hp_in.id)));
    assert_eq!(disconnects(&cmds), vec![100]);
}

#[test]
fn missing_effect_plugin_is_not_routed_around() {
    let (graph, out, _, sp_in) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    rules_through_meter(&mut pb);
    pb.set_default_target(Some("Speakers".into()));
    assert_eq!(connects(&pb.scan()), vec![(out.id, sp_in.id)]);
}

#[test]
fn route_around_follows_channel_through_meter() {
    let (graph, out, hp_in, _) = setup();
    let out_fr = port(11, 1, "output_FR", PortDirection::Output, MediaType::Audio);
    let hp_fr = port(21, 2, "playback_FR", PortDirection::Input, MediaType::Audio);
    graph.insert_port(out_fr.clone());
    graph.insert_port(hp_fr.clone());
    let mut pb = PatchbayManager::new(graph.clone());
    let mut into = mapped_rule(
        "App",
        NodeType::StreamOutput,
        "Headphones in meter",
        NodeType::Plugin,
        "output_FL",
        "input_1",
    );
    into.add_port_mapping("output_FR".into(), "input_0".into());
    pb.add_rule(into);
    let mut onward = mapped_rule(
        "Headphones in meter",
        NodeType::Plugin,
        "Headphones",
        NodeType::Sink,
        "output_0",
        "playback_FL",
    );
    onward.add_port_mapping("output_1".into(), "playback_FR".into());
    pb.add_rule(onward);
    pb.set_pass_through_nodes(HashSet::from(["Headphones in meter".to_string()]));
    let mut made = connects(&pb.scan());
    made.sort();
    assert_eq!(made, vec![(out.id, hp_fr.id), (out_fr.id, hp_in.id)]);
}

#[test]
fn source_waiting_for_its_plugin_does_not_fall_back_to_default() {
    let (graph, out, hp_in, _) = setup();
    graph.insert_link(link(100, &out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(AutoConnectRule::new(
        "App",
        None,
        "Equalizer",
        Some(NodeType::Plugin),
        None,
    ));
    pb.set_default_target(Some("Speakers".into()));
    pb.set_awaited_nodes(HashSet::from(["Equalizer".to_string()]));
    let cmds = pb.scan();
    assert!(connects(&cmds).is_empty());
    assert_eq!(disconnects(&cmds), vec![100]);
}

#[test]
fn failed_plugin_set_to_stay_silent_leaves_its_source_unconnected() {
    let (graph, _, _, _) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    rules_through_equalizer(&mut pb);
    pb.set_default_target(Some("Speakers".into()));
    failed(&mut pb, false);
    assert!(connects(&pb.scan()).is_empty());
}

#[test]
fn failed_plugin_set_to_direct_connects_its_source_to_its_destination() {
    let (graph, out, hp_in, _) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    rules_through_equalizer(&mut pb);
    pb.set_default_target(Some("Speakers".into()));
    failed(&mut pb, true);
    assert_eq!(connects(&pb.scan()), vec![(out.id, hp_in.id)]);
}

#[test]
fn failed_plugin_without_a_known_destination_stays_silent() {
    let (graph, _, _, _) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(mapped_rule(
        "App",
        NodeType::StreamOutput,
        "Equalizer",
        NodeType::Plugin,
        "output_FL",
        "input_0",
    ));
    pb.set_default_target(Some("Speakers".into()));
    failed(&mut pb, true);
    assert!(connects(&pb.scan()).is_empty());
}

#[test]
fn plugin_that_runs_again_takes_its_audio_back() {
    let (graph, out, hp_in, _) = setup();
    graph.insert_node(node(6, "Equalizer", NodeType::Plugin));
    let eq_in = port(60, 6, "input_0", PortDirection::Input, MediaType::Audio);
    let eq_out = port(61, 6, "output_0", PortDirection::Output, MediaType::Audio);
    graph.insert_port(eq_in.clone());
    graph.insert_port(eq_out.clone());
    graph.insert_link(link(100, &out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    rules_through_equalizer(&mut pb);
    let cmds = pb.scan();
    let mut made = connects(&cmds);
    made.sort();
    assert_eq!(made, vec![(out.id, eq_in.id), (eq_out.id, hp_in.id)]);
    assert_eq!(disconnects(&cmds), vec![100]);
}

#[test]
fn waiting_for_meter_still_routes_around_it() {
    let (graph, out, hp_in, _) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    rules_through_meter(&mut pb);
    pb.set_default_target(Some("Speakers".into()));
    pb.set_pass_through_nodes(HashSet::from(["Headphones in meter".to_string()]));
    pb.set_awaited_nodes(HashSet::from(["Headphones in meter".to_string()]));
    assert_eq!(connects(&pb.scan()), vec![(out.id, hp_in.id)]);
}

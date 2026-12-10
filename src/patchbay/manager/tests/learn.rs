use super::*;

#[test]
fn learned_rule_uses_full_name_with_media_name() {
    let (graph, out, hp_in, _) = setup();
    graph.set_node_media_name(1, "Song - YouTube");
    let mut pb = PatchbayManager::new(graph.clone());
    let app = graph.get_node(1).unwrap();
    let hp = graph.get_node(2).unwrap();
    assert!(pb.learn_from_link(&app, &hp, &out, &hp_in));
    assert_eq!(pb.rules()[0].source_pattern, "App \u{2014} Song - YouTube");
    assert!(pb.rules()[0].matches_source(&app));
}

#[test]
fn unlearn_keeps_user_auto_match_rules() {
    let (graph, out, hp_in, _) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(AutoConnectRule::new("Other", None, "Speakers", None, None));
    pb.add_rule(AutoConnectRule::new("App", None, "Headphones", None, None));
    let app = graph.get_node(1).unwrap();
    let hp = graph.get_node(2).unwrap();
    pb.unlearn_from_link(&app, &hp, &out, &hp_in);
    assert_eq!(pb.rules().len(), 2);
}

#[test]
fn unlearn_removes_learned_rule_emptied_by_it() {
    let (graph, out, hp_in, _) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(AutoConnectRule::new("Other", None, "Speakers", None, None));
    let app = graph.get_node(1).unwrap();
    let hp = graph.get_node(2).unwrap();
    assert!(pb.learn_from_link(&app, &hp, &out, &hp_in));
    assert_eq!(pb.rules().len(), 2);
    assert!(pb.unlearn_from_link(&app, &hp, &out, &hp_in));
    assert_eq!(pb.rules().len(), 1);
    assert_eq!(pb.rules()[0].source_pattern, "Other");
}

#[test]
fn learn_rejects_media_type_mismatch() {
    let (graph, out, _, _) = setup();
    let midi_in = port(21, 2, "midi_in", PortDirection::Input, MediaType::Midi);
    graph.insert_port(midi_in.clone());
    let mut pb = PatchbayManager::new(graph.clone());
    let app = graph.get_node(1).unwrap();
    let hp = graph.get_node(2).unwrap();
    assert!(!pb.learn_from_link(&app, &hp, &out, &midi_in));
    assert!(pb.rules().is_empty());
}

#[test]
fn learned_rule_cleaned_to_zero_is_removed() {
    let (graph, out, _, _) = setup();
    let midi_in = port(21, 2, "midi_in", PortDirection::Input, MediaType::Midi);
    graph.insert_port(midi_in);
    let mut pb = PatchbayManager::new(graph.clone());
    let mut rule = AutoConnectRule::new(
        "App",
        Some(NodeType::StreamOutput),
        "Headphones",
        Some(NodeType::Sink),
        Some(2),
    );
    rule.add_port_mapping(out.name.clone(), "midi_in".into());
    let user = AutoConnectRule::new("App", None, "Speakers", None, None);
    pb.set_rules(vec![rule, user]);
    let cmds = pb.scan();
    assert_eq!(pb.rules().len(), 1);
    assert_eq!(pb.rules()[0].target_pattern, "Speakers");
    assert!(!connects(&cmds).contains(&(10, 20)));
}

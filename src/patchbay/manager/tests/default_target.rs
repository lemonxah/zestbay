use super::*;

#[test]
fn default_target_routes_without_rules() {
    let (graph, _, hp_in, _) = setup();
    let mut pb = PatchbayManager::new(graph.clone());
    pb.set_default_target(Some("Headphones".into()));
    let cmds = pb.scan();
    assert_eq!(connects(&cmds), vec![(10, hp_in.id)]);
}

#[test]
fn exclusive_default_target_removes_other_links() {
    let (graph, out, hp_in, sp_in) = setup();
    graph.insert_link(link(100, &out, &hp_in));
    graph.insert_link(link(101, &out, &sp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.set_default_target(Some("Speakers".into()));
    assert_eq!(disconnects(&pb.scan()), vec![100]);
    pb.exclusive = false;
    assert!(disconnects(&pb.scan()).is_empty());
}

#[test]
fn default_target_absent_keeps_links() {
    let (graph, out, hp_in, _) = setup();
    graph.insert_link(link(100, &out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.set_default_target(Some("Missing".into()));
    assert!(disconnects(&pb.scan()).is_empty());
}

#[test]
fn no_rules_no_default_does_nothing() {
    let (graph, out, _, sp_in) = setup();
    graph.insert_link(link(100, &out, &sp_in));
    let mut pb = PatchbayManager::new(graph);
    assert!(pb.scan().is_empty());
}

#[test]
fn rules_whose_targets_are_gone_fall_back_to_default() {
    let (graph, out, hp_in, sp_in) = setup();
    graph.insert_link(link(100, &out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(AutoConnectRule::new(
        "App",
        None,
        "Meter (2 ch)",
        Some(NodeType::Plugin),
        None,
    ));
    pb.set_default_target(Some("Speakers".into()));
    let cmds = pb.scan();
    assert_eq!(connects(&cmds), vec![(10, sp_in.id)]);
    assert_eq!(disconnects(&cmds), vec![100]);
}

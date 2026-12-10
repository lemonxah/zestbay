use super::*;

#[test]
fn default_target_routes_through_snapped_meter() {
    let (graph, _, hp_in, _) = setup();
    let (m_in, m_out) = meter(&graph);
    graph.insert_link(link(200, &m_out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.set_default_target(Some("Headphones".into()));
    pb.set_port_redirects(HashMap::from([(hp_in.id, m_in.id)]), HashSet::new());
    let cmds = pb.scan();
    assert_eq!(connects(&cmds), vec![(10, m_in.id)]);
    assert!(disconnects(&cmds).is_empty());
}

#[test]
fn link_through_snapped_meter_counts_as_link_to_its_port() {
    let (graph, out, hp_in, _) = setup();
    let (m_in, m_out) = meter(&graph);
    graph.insert_link(link(200, &m_out, &hp_in));
    graph.insert_link(link(201, &out, &m_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.set_default_target(Some("Headphones".into()));
    pb.set_port_redirects(HashMap::from([(hp_in.id, m_in.id)]), HashSet::new());
    assert!(pb.scan().is_empty());
    pb.set_port_redirects(HashMap::new(), HashSet::new());
    assert_eq!(disconnects(&pb.scan()), vec![201]);
}

#[test]
fn wires_on_a_snapped_meter_waiting_for_its_port_are_kept() {
    let (graph, out, _, _) = setup();
    let (m_in, _) = meter(&graph);
    graph.insert_link(link(201, &out, &m_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.set_default_target(Some("Headphones".into()));
    pb.set_port_redirects(HashMap::new(), HashSet::from([m_in.id]));
    assert!(disconnects(&pb.scan()).is_empty());
}

#[test]
fn exclusive_moves_direct_link_onto_snapped_meter() {
    let (graph, out, hp_in, _) = setup();
    let (m_in, m_out) = meter(&graph);
    graph.insert_link(link(200, &m_out, &hp_in));
    graph.insert_link(link(202, &out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.set_default_target(Some("Headphones".into()));
    pb.set_port_redirects(HashMap::from([(hp_in.id, m_in.id)]), HashSet::new());
    let cmds = pb.scan();
    assert_eq!(connects(&cmds), vec![(10, m_in.id)]);
    assert_eq!(disconnects(&cmds), vec![202]);
    pb.exclusive = false;
    assert!(pb.scan().is_empty());
}

#[test]
fn meter_snapped_to_ruled_source_keeps_its_wires() {
    let (graph, out, hp_in, _) = setup();
    let (m_in, m_out) = meter(&graph);
    graph.insert_link(link(200, &out, &m_in));
    graph.insert_link(link(201, &m_out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(AutoConnectRule::new("App", None, "Headphones", None, None));
    pb.set_port_redirects(HashMap::from([(out.id, m_out.id)]), HashSet::new());
    assert!(pb.scan().is_empty());
}

#[test]
fn block_applies_through_snapped_meter() {
    let (graph, out, hp_in, _) = setup();
    let (m_in, m_out) = meter(&graph);
    graph.insert_link(link(200, &m_out, &hp_in));
    graph.insert_link(link(201, &out, &m_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(
        AutoConnectRule::new("App", None, "Headphones", None, None)
            .with_action(RuleAction::Block),
    );
    pb.set_port_redirects(HashMap::from([(hp_in.id, m_in.id)]), HashSet::new());
    assert!(pb.blocking_rule_for_ports(out.id, m_in.id).is_some());
    assert_eq!(disconnects(&pb.scan()), vec![201]);
}

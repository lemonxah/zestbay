use super::*;

#[test]
fn subgraph_internal_wiring_is_neither_learned_nor_removed() {
    let (graph, out, _, _) = setup();
    graph.insert_node(edge(5, "Chain In", crate::pipewire::SubgraphRole::In));
    let in_out = port(50, 5, "out_FL", PortDirection::Output, MediaType::Audio);
    graph.insert_port(in_out.clone());
    graph.insert_node(node(6, "Gate", NodeType::Plugin));
    let gate_in = port(60, 6, "input_0", PortDirection::Input, MediaType::Audio);
    graph.insert_port(gate_in.clone());
    graph.insert_link(link(100, &in_out, &gate_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(AutoConnectRule::new(
        "Chain In", None, "Speakers", None, None,
    ));
    assert!(!disconnects(&pb.scan()).contains(&100));
    let (e, g) = (graph.get_node(5).unwrap(), graph.get_node(6).unwrap());
    assert!(!pb.learn_from_link(&e, &g, &in_out, &gate_in));
    let _ = out;
}

#[test]
fn internal_side_of_device_subgraph_is_not_routable() {
    let mut n = node(9, "Chain In (internal)", NodeType::StreamOutput);
    n.subgraph = Some(crate::pipewire::SubgraphTag {
        id: "sg".into(),
        role: crate::pipewire::SubgraphRole::In,
        side: crate::pipewire::SubgraphSide::Internal,
    });
    assert!(!PatchbayManager::is_routable_node(&n));
    n.subgraph.as_mut().unwrap().side = crate::pipewire::SubgraphSide::External;
    assert!(PatchbayManager::is_routable_node(&n));
}

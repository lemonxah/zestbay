use super::*;

#[test]
fn links_from_unruled_sources_are_not_removed() {
    let (graph, out, hp_in, _) = setup();
    graph.insert_node(node(4, "Other", NodeType::StreamOutput));
    let other_out = port(40, 4, "output_FL", PortDirection::Output, MediaType::Audio);
    graph.insert_port(other_out.clone());
    graph.insert_link(link(100, &other_out, &hp_in));
    graph.insert_link(link(101, &out, &hp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(AutoConnectRule::new(
        "App",
        None,
        "Headphones",
        None,
        Some(2),
    ));
    let cmds = pb.scan();
    assert!(disconnects(&cmds).is_empty());
}

#[test]
fn ruled_source_links_kept_while_target_absent() {
    let (graph, out, _, sp_in) = setup();
    graph.remove_node(2);
    graph.remove_port(20);
    graph.insert_link(link(100, &out, &sp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(AutoConnectRule::new("App", None, "Headphones", None, None));
    assert!(disconnects(&pb.scan()).is_empty());
}

#[test]
fn ruled_source_unauthorized_link_removed_with_loop_guard() {
    let (graph, out, _, sp_in) = setup();
    graph.insert_link(link(100, &out, &sp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.add_rule(AutoConnectRule::new("App", None, "Headphones", None, None));
    for _ in 0..MAX_DESTROYS_PER_WINDOW {
        assert_eq!(disconnects(&pb.scan()), vec![100]);
    }
    assert!(disconnects(&pb.scan()).is_empty());
    assert!(disconnects(&pb.scan()).is_empty());
}

#[test]
fn non_exclusive_keeps_unauthorized_links_but_still_connects() {
    let (graph, out, hp_in, sp_in) = setup();
    graph.insert_link(link(100, &out, &sp_in));
    let mut pb = PatchbayManager::new(graph.clone());
    pb.exclusive = false;
    pb.add_rule(AutoConnectRule::new("App", None, "Headphones", None, None));
    let cmds = pb.scan();
    assert!(disconnects(&cmds).is_empty());
    assert_eq!(connects(&cmds), vec![(out.id, hp_in.id)]);
}

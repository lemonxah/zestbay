use super::*;

const PIANO: ObjectId = 100;
const PIANO_SECOND: ObjectId = 101;

fn midi_port(id: ObjectId, node_id: ObjectId, name: &str, dir: PortDirection) -> Port {
    port(id, node_id, name, dir, MediaType::Midi)
}

fn bridge_port(id: ObjectId, name: &str, dir: PortDirection, client: u32, device: &str) -> Port {
    Port {
        port_group: Some(format!("client_{client}")),
        port_alias: Some(format!("{device}:{name}")),
        ..midi_port(id, 1, name, dir)
    }
}

fn studio() -> (Arc<GraphState>, PatchbayManager) {
    let graph = GraphState::new();
    let mut bridge = node(1, "Midi-Bridge", NodeType::Duplex);
    bridge.is_bridge = true;
    bridge.media_type = Some(MediaType::Midi);
    graph.insert_node(bridge);
    for p in [
        bridge_port(90, "Through (capture)", PortDirection::Output, 14, "Through"),
        bridge_port(91, "Through (playback)", PortDirection::Input, 14, "Through"),
        bridge_port(PIANO, "MIDI 1 (capture)", PortDirection::Output, 28, "Piano"),
        bridge_port(PIANO_SECOND, "MIDI 2 (capture)", PortDirection::Output, 28, "Piano"),
        bridge_port(102, "MIDI 1 (playback)", PortDirection::Input, 28, "Piano"),
    ] {
        graph.insert_port(p);
    }
    add_synth(&graph, 2, 20, "Old Synth");
    let mut pb = PatchbayManager::new(graph.clone());
    pb.set_default_midi(Some("Piano".into()));
    (graph, pb)
}

fn add_synth(graph: &GraphState, id: ObjectId, port_id: ObjectId, name: &str) {
    graph.insert_node(node(id, name, NodeType::Plugin));
    graph.insert_port(midi_port(port_id, id, "midi_in", PortDirection::Input));
}

#[test]
fn a_new_synth_takes_the_default_device_once() {
    let (graph, mut pb) = studio();
    add_synth(&graph, 3, 30, "Synth");
    assert_eq!(connects(&pb.scan()), vec![(PIANO, 30)]);
    assert!(pb.scan().is_empty());
}

#[test]
fn a_new_app_takes_it_from_alsa_and_from_pipewire() {
    let (graph, mut pb) = studio();
    let mut app = node(3, "keys", NodeType::Duplex);
    app.node_type = None;
    app.media_type = None;
    graph.insert_node(app);
    graph.insert_port(midi_port(30, 3, "midi_input", PortDirection::Input));
    graph.insert_port(bridge_port(31, "in", PortDirection::Input, 130, "Alsa Synth"));
    graph.insert_port(bridge_port(32, "playback", PortDirection::Input, 32, "Drum Machine"));
    let mut made = connects(&pb.scan());
    made.sort();
    assert_eq!(made, vec![(PIANO, 30), (PIANO, 31)]);
}

#[test]
fn effects_and_inputs_that_have_a_source_are_left_alone() {
    let (graph, mut pb) = studio();
    add_synth(&graph, 3, 30, "Gate");
    graph.insert_port(port(31, 3, "in", PortDirection::Input, MediaType::Audio));
    add_synth(&graph, 4, 40, "Linked");
    graph.insert_link(Link { id: 200, output_node_id: 1, output_port_id: 90, input_node_id: 4, input_port_id: 40, active: true });
    add_synth(&graph, 5, 50, "Restored");
    pb.set_midi_state(false, HashSet::from([50]));
    assert!(pb.scan().is_empty());
}

#[test]
fn plugins_that_come_back_are_not_new() {
    let (graph, mut pb) = studio();
    graph.cleanup_node(2);
    graph.remove_node(2);
    assert!(pb.scan().is_empty());
    add_synth(&graph, 6, 60, "Old Synth");
    assert!(pb.scan().is_empty());
    graph.cleanup_node(6);
    graph.remove_node(6);
    pb.forget_midi_plugin("Old Synth");
    assert!(pb.scan().is_empty());
    add_synth(&graph, 7, 70, "Old Synth");
    assert_eq!(connects(&pb.scan()), vec![(PIANO, 70)]);
}

#[test]
fn what_appears_during_a_restore_is_not_new() {
    let (graph, mut pb) = studio();
    pb.set_midi_state(true, HashSet::new());
    add_synth(&graph, 3, 30, "First");
    assert!(pb.scan().is_empty());
    pb.set_midi_state(false, HashSet::new());
    add_synth(&graph, 4, 40, "Last");
    assert!(pb.scan().is_empty());
    add_synth(&graph, 5, 50, "New");
    assert_eq!(connects(&pb.scan()), vec![(PIANO, 50)]);
}

#[test]
fn exclusive_rules_for_the_bridge_keep_the_default_link() {
    let (graph, mut pb) = studio();
    let mut rule = AutoConnectRule::new("Midi-Bridge", None, "Old Synth", None, None);
    rule.add_port_mapping("MIDI 1 (capture)".into(), "midi_in".into());
    pb.add_rule(rule);
    add_synth(&graph, 3, 30, "Synth");
    let mut made = connects(&pb.scan());
    made.sort();
    assert_eq!(made, vec![(PIANO, 20), (PIANO, 30)]);
    graph.insert_link(Link { id: 200, output_node_id: 1, output_port_id: PIANO, input_node_id: 3, input_port_id: 30, active: true });
    assert!(disconnects(&pb.scan()).is_empty());
    pb.set_default_midi(None);
    assert!(disconnects(&pb.scan()).is_empty());
}

#[test]
fn a_blocked_pair_stays_apart() {
    let (graph, mut pb) = studio();
    pb.add_rule(block("Midi-Bridge", "Synth"));
    add_synth(&graph, 3, 30, "Synth");
    assert!(connects(&pb.scan()).is_empty());
}

#[test]
fn a_saved_default_waits_for_the_first_scan() {
    let (graph, mut pb) = studio();
    pb.expect_midi_to_return();
    add_synth(&graph, 3, 30, "Already Running");
    assert!(pb.scan().is_empty());
    add_synth(&graph, 4, 40, "New");
    assert_eq!(connects(&pb.scan()), vec![(PIANO, 40)]);
}

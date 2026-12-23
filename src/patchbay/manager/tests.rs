use super::*;
use crate::pipewire::PortDirection;

mod blocks;
mod default_target;
mod exclusive;
mod learn;
mod meters;
mod midi;
mod names;
mod recovery;
mod remap;
mod subgraphs;

fn node(id: ObjectId, name: &str, node_type: NodeType) -> Node {
    Node {
        id,
        name: name.to_string(),
        description: name.to_string(),
        media_type: Some(MediaType::Audio),
        node_type: Some(node_type),
        is_virtual: false,
        is_jack: false,
        is_bridge: false,
        ready: true,
        subgraph: None,
        vdev_id: None,
        link_group: None,
        media_name: String::new(),
        volume: None,
        hw_volume: None,
        device_id: None,
    }
}

fn port(
    id: ObjectId,
    node_id: ObjectId,
    name: &str,
    dir: PortDirection,
    mt: MediaType,
) -> Port {
    Port {
        id,
        node_id,
        name: name.to_string(),
        direction: dir,
        media_type: Some(mt),
        channel: None,
        physical_index: None,
        port_group: None,
        port_alias: None,
    }
}

fn link(id: ObjectId, out: &Port, inp: &Port) -> Link {
    Link {
        id,
        output_node_id: out.node_id,
        output_port_id: out.id,
        input_node_id: inp.node_id,
        input_port_id: inp.id,
        active: true,
    }
}

fn setup() -> (Arc<GraphState>, Port, Port, Port) {
    let graph = GraphState::new();
    graph.insert_node(node(1, "App", NodeType::StreamOutput));
    graph.insert_node(node(2, "Headphones", NodeType::Sink));
    graph.insert_node(node(3, "Speakers", NodeType::Sink));
    let out = port(10, 1, "output_FL", PortDirection::Output, MediaType::Audio);
    let hp_in = port(20, 2, "playback_FL", PortDirection::Input, MediaType::Audio);
    let sp_in = port(30, 3, "playback_FL", PortDirection::Input, MediaType::Audio);
    graph.insert_port(out.clone());
    graph.insert_port(hp_in.clone());
    graph.insert_port(sp_in.clone());
    (graph, out, hp_in, sp_in)
}

fn disconnects(cmds: &[PwCommand]) -> Vec<ObjectId> {
    cmds.iter()
        .filter_map(|c| match c {
            PwCommand::Disconnect { link_id } => Some(*link_id),
            _ => None,
        })
        .collect()
}

fn connects(cmds: &[PwCommand]) -> Vec<(ObjectId, ObjectId)> {
    cmds.iter()
        .filter_map(|c| match c {
            PwCommand::Connect {
                output_port_id,
                input_port_id,
            } => Some((*output_port_id, *input_port_id)),
            _ => None,
        })
        .collect()
}

fn block(source: &str, target: &str) -> AutoConnectRule {
    AutoConnectRule::new(source, None, target, None, None).with_action(RuleAction::Block)
}

fn endpoint_map(entries: &[(&str, &str, &str, &str)]) -> EndpointMap {
    let mut m = EndpointMap::default();
    for (on, op, nn, np) in entries {
        m.add((on, op), (nn, np));
    }
    m
}

fn edge(id: ObjectId, name: &str, role: crate::pipewire::SubgraphRole) -> Node {
    let mut n = node(id, name, NodeType::Duplex);
    n.subgraph = Some(crate::pipewire::SubgraphTag {
        id: "sg".into(),
        role,
        side: crate::pipewire::SubgraphSide::Both,
    });
    n
}

fn meter(graph: &GraphState) -> (Port, Port) {
    graph.insert_node(node(5, "Headphones in meter", NodeType::Plugin));
    let m_in = port(50, 5, "input_0", PortDirection::Input, MediaType::Audio);
    let m_out = port(51, 5, "output_0", PortDirection::Output, MediaType::Audio);
    graph.insert_port(m_in.clone());
    graph.insert_port(m_out.clone());
    (m_in, m_out)
}

fn mapped_rule(
    source: &str,
    source_type: NodeType,
    target: &str,
    target_type: NodeType,
    out: &str,
    inp: &str,
) -> AutoConnectRule {
    let mut rule = AutoConnectRule::new(source, Some(source_type), target, Some(target_type), None);
    rule.add_port_mapping(out.into(), inp.into());
    rule
}

fn rules_through_meter(pb: &mut PatchbayManager) {
    pb.add_rule(mapped_rule(
        "App",
        NodeType::StreamOutput,
        "Headphones in meter",
        NodeType::Plugin,
        "output_FL",
        "input_0",
    ));
    pb.add_rule(mapped_rule(
        "Headphones in meter",
        NodeType::Plugin,
        "Headphones",
        NodeType::Sink,
        "output_0",
        "playback_FL",
    ));
}

fn rules_through_equalizer(pb: &mut PatchbayManager) {
    pb.add_rule(mapped_rule(
        "App",
        NodeType::StreamOutput,
        "Equalizer",
        NodeType::Plugin,
        "output_FL",
        "input_0",
    ));
    pb.add_rule(mapped_rule(
        "Equalizer",
        NodeType::Plugin,
        "Headphones",
        NodeType::Sink,
        "output_0",
        "playback_FL",
    ));
}

fn failed(pb: &mut PatchbayManager, around: bool) {
    let names = HashSet::from(["Equalizer".to_string()]);
    pb.set_awaited_nodes(names.clone());
    pb.set_pass_through_nodes(if around { names } else { HashSet::new() });
}

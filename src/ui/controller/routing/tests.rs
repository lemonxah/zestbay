use super::*;
use crate::pipewire::MediaType;

const SOURCE: u32 = 1;
const TARGET: u32 = 2;
const PLUGIN: u32 = 3;

fn node(id: u32, node_type: NodeType) -> Node {
    Node {
        id,
        name: format!("node-{id}"),
        description: String::new(),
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

struct Scene {
    graph: std::sync::Arc<GraphState>,
    next_id: u32,
}

impl Scene {
    fn new(sources: &[&str], targets: &[&str], plugin_inputs: usize, plugin_outputs: usize) -> Self {
        let mut scene = Scene { graph: GraphState::new(), next_id: 100 };
        scene.graph.insert_node(node(SOURCE, NodeType::Source));
        scene.graph.insert_node(node(TARGET, NodeType::Sink));
        scene.graph.insert_node(node(PLUGIN, NodeType::Plugin));
        for channel in sources {
            scene.port(SOURCE, format!("capture_{channel}"), PortDirection::Output, Some(channel));
        }
        for channel in targets {
            scene.port(TARGET, format!("playback_{channel}"), PortDirection::Input, Some(channel));
        }
        for i in 0..plugin_inputs {
            scene.port(PLUGIN, format!("input_{i}"), PortDirection::Input, None);
        }
        for i in 0..plugin_outputs {
            scene.port(PLUGIN, format!("output_{i}"), PortDirection::Output, None);
        }
        scene
    }

    fn port(&mut self, node_id: u32, name: String, direction: PortDirection, channel: Option<&str>) {
        self.next_id += 1;
        self.graph.insert_port(Port {
            id: self.next_id,
            node_id,
            name,
            direction,
            media_type: Some(MediaType::Audio),
            channel: channel.map(String::from),
            physical_index: None,
            port_group: None,
            port_alias: None,
        });
    }

    fn id(&self, name: &str) -> u32 {
        [SOURCE, TARGET, PLUGIN]
            .iter()
            .flat_map(|n| self.graph.get_ports_for_node(*n))
            .find(|p| p.name == name)
            .unwrap()
            .id
    }

    fn wire(&mut self, from: &str, to: &str) -> u32 {
        self.next_id += 1;
        self.graph.insert_link(crate::pipewire::Link {
            id: self.next_id,
            output_node_id: SOURCE,
            output_port_id: self.id(&format!("capture_{from}")),
            input_node_id: TARGET,
            input_port_id: self.id(&format!("playback_{to}")),
            active: true,
        });
        self.next_id
    }

    fn inserted(&self, link_id: u32) -> Vec<String> {
        let plan = plan_insert_on_link(&self.graph, link_id, PLUGIN).unwrap_or_else(|e| panic!("{e}"));
        let name = |id: u32| self.graph.get_port(id).unwrap().name;
        let mut wires: Vec<String> = plan
            .new_connections()
            .iter()
            .map(|(out, inp)| format!("{} > {}", name(*out), name(*inp)))
            .collect();
        wires.sort();
        wires
    }
}

#[test]
fn a_stereo_wire_keeps_left_and_right() {
    let mut s = Scene::new(&["FL", "FR"], &["FL", "FR"], 2, 2);
    s.wire("FL", "FL");
    let link = s.wire("FR", "FR");
    assert_eq!(
        s.inserted(link),
        ["capture_FL > input_0", "capture_FR > input_1", "output_0 > playback_FL", "output_1 > playback_FR"]
    );
}

#[test]
fn wires_crossed_on_purpose_stay_crossed() {
    let mut s = Scene::new(&["FL", "FR"], &["FL", "FR"], 2, 2);
    s.wire("FL", "FR");
    let link = s.wire("FR", "FL");
    assert_eq!(
        s.inserted(link),
        ["capture_FL > input_0", "capture_FR > input_1", "output_0 > playback_FR", "output_1 > playback_FL"]
    );
}

#[test]
fn a_single_wire_from_right_to_left_passes_through_one_channel() {
    let mut s = Scene::new(&["FL", "FR"], &["FL", "FR"], 2, 2);
    let link = s.wire("FR", "FL");
    assert_eq!(s.inserted(link), ["capture_FR > input_1", "output_1 > playback_FL"]);
}

#[test]
fn front_left_and_right_of_a_surround_output_keep_their_sides() {
    let surround = ["FL", "FR", "FC", "LFE", "RL", "RR"];
    let mut s = Scene::new(&surround, &surround, 2, 2);
    s.wire("FL", "FL");
    let link = s.wire("FR", "FR");
    assert_eq!(
        s.inserted(link),
        ["capture_FL > input_0", "capture_FR > input_1", "output_0 > playback_FL", "output_1 > playback_FR"]
    );
}

#[test]
fn later_channels_of_an_interface_do_not_share_one_side() {
    let aux = ["AUX0", "AUX1", "AUX2", "AUX3"];
    let mut s = Scene::new(&aux, &["FL", "FR"], 2, 2);
    s.wire("AUX2", "FL");
    let link = s.wire("AUX3", "FR");
    assert_eq!(
        s.inserted(link),
        ["capture_AUX2 > input_0", "capture_AUX3 > input_1", "output_0 > playback_FL", "output_1 > playback_FR"]
    );
}

#[test]
fn later_channels_stay_out_of_a_sidechain_input() {
    let aux = ["AUX0", "AUX1", "AUX2", "AUX3"];
    let mut s = Scene::new(&aux, &["FL", "FR"], 4, 2);
    s.wire("AUX2", "FL");
    let link = s.wire("AUX3", "FR");
    assert_eq!(
        s.inserted(link),
        ["capture_AUX2 > input_0", "capture_AUX3 > input_1", "output_0 > playback_FL", "output_1 > playback_FR"]
    );
}

#[test]
fn a_mono_source_reaches_both_sides() {
    let mut s = Scene::new(&["MONO"], &["FL", "FR"], 2, 2);
    s.wire("MONO", "FL");
    let link = s.wire("MONO", "FR");
    assert_eq!(
        s.inserted(link),
        ["capture_MONO > input_0", "capture_MONO > input_1", "output_0 > playback_FL", "output_1 > playback_FR"]
    );
    let mut s = Scene::new(&["MONO"], &["FL", "FR"], 1, 2);
    s.wire("MONO", "FL");
    let link = s.wire("MONO", "FR");
    assert_eq!(
        s.inserted(link),
        ["capture_MONO > input_0", "output_0 > playback_FL", "output_1 > playback_FR"]
    );
}

#[test]
fn a_stereo_source_into_a_mono_input_keeps_both_sides() {
    let mut s = Scene::new(&["FL", "FR"], &["MONO"], 2, 2);
    s.wire("FL", "MONO");
    let link = s.wire("FR", "MONO");
    assert_eq!(
        s.inserted(link),
        ["capture_FL > input_0", "capture_FR > input_1", "output_0 > playback_MONO", "output_1 > playback_MONO"]
    );
}

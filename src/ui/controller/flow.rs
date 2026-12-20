use std::collections::{HashMap, HashSet};

use super::*;
use crate::pipewire::{Link, MediaType, Node, Port, PortDirection};
use crate::plugin::cpu_stats::global_cpu_tracker;
use crate::plugin::signal::{MIDI_PORT, PluginSignal};

const MAX_PASSES: usize = 16;

#[derive(Debug, PartialEq)]
struct Pair {
    inputs: Vec<u32>,
    output: u32,
    exact: bool,
}

struct Question {
    graph: Arc<GraphState>,
    changes: u64,
    stopped: HashSet<u32>,
    signals: Vec<(u32, PluginSignal)>,
}

impl PartialEq for Question {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.graph, &other.graph)
            && self.changes == other.changes
            && self.signals == other.signals
            && self.stopped == other.stopped
    }
}

pub(super) struct Answer {
    question: Question,
    links: HashSet<u32>,
}

impl AppController {
    pub fn flowing_links(mut self: Pin<&mut Self>) -> HashSet<u32> {
        let Some(question) = self.flow_question() else {
            return HashSet::new();
        };
        if let Some(known) = self.rust().flow_answer.as_ref().filter(|known| known.question == question) {
            return known.links.clone();
        }
        let links = question.answer();
        self.as_mut().rust_mut().flow_answer = Some(Answer { question, links: links.clone() });
        links
    }

    fn flow_question(&self) -> Option<Question> {
        let graph = self.rust().graph.clone()?;
        let plugins = self.rust().plugin_manager.as_ref()?;
        let mut signals: Vec<(u32, PluginSignal)> = global_cpu_tracker()
            .signals(Instant::now())
            .into_iter()
            .filter_map(|(id, signal)| Some((plugins.get_instance(id)?.pw_node_id?, signal)))
            .collect();
        signals.sort_by_key(|(node, _)| *node);
        Some(Question { changes: graph.change_counter(), stopped: graph.stopped_nodes(), graph, signals })
    }
}

impl Question {
    fn answer(&self) -> HashSet<u32> {
        let graph = &self.graph;
        let mut heard = HashMap::new();
        let mut ports_by_node = graph.get_ports_by_node();
        for (node, signal) in &self.signals {
            for port in ports_by_node.get(node).into_iter().flatten() {
                if let Some(on) = port_signal(port, signal) {
                    heard.insert(port.id, on);
                }
            }
        }
        let links = graph.get_all_links();
        let fed: HashSet<u32> = links.iter().map(|l| l.input_port_id).collect();
        let nodes: Vec<(Node, Vec<Port>)> = graph
            .get_all_nodes()
            .into_iter()
            .map(|node| {
                let ports = ports_by_node.remove(&node.id).unwrap_or_default();
                (node, ports)
            })
            .collect();
        for (node, ports) in &nodes {
            let quiet = self.stopped.contains(&node.id) || is_muted(node);
            for port in ports {
                let silent = if port.direction == PortDirection::Input { !fed.contains(&port.id) } else { quiet && !is_monitor(port) };
                if silent {
                    heard.entry(port.id).or_insert(false);
                }
            }
        }
        let mut pairs: Vec<Pair> = nodes.iter().flat_map(|(_, ports)| monitor_pairs(ports)).collect();
        pairs.extend(loopback_pairs(&nodes));
        spread(&links, &pairs, &mut heard);
        links
            .iter()
            .filter(|l| match heard.get(&l.output_port_id) {
                Some(on) => *on,
                None => !self.stopped.contains(&l.input_node_id),
            })
            .map(|l| l.id)
            .collect()
    }
}

fn is_muted(node: &Node) -> bool {
    node.volume.as_ref().is_some_and(|v| v.mute || (!v.channels.is_empty() && v.level() == 0.0))
}

fn is_monitor(port: &Port) -> bool {
    port.name.starts_with("monitor_")
}

fn port_signal(port: &Port, signal: &PluginSignal) -> Option<bool> {
    let input = port.direction == PortDirection::Input;
    let index = if port.media_type == Some(MediaType::Midi) {
        MIDI_PORT
    } else {
        let prefix = if input { "input_" } else { "output_" };
        port.name.strip_prefix(prefix)?.parse().ok().filter(|i| *i != MIDI_PORT)?
    };
    if input { signal.input(index) } else { signal.output(index) }
}

fn monitor_pairs(ports: &[Port]) -> Vec<Pair> {
    let channel = |p: &Port| p.name.split_once('_').map(|(_, c)| c.to_string());
    ports
        .iter()
        .filter(|p| p.direction == PortDirection::Output && is_monitor(p))
        .filter_map(|m| {
            let input = ports.iter().find(|p| p.direction == PortDirection::Input && channel(p) == channel(m))?;
            Some(Pair { inputs: vec![input.id], output: m.id, exact: true })
        })
        .collect()
}

fn loopback_pairs(nodes: &[(Node, Vec<Port>)]) -> Vec<Pair> {
    let mut groups: HashMap<&str, Vec<&(Node, Vec<Port>)>> = HashMap::new();
    for entry in nodes {
        if let Some(group) = entry.0.link_group.as_deref() {
            groups.entry(group).or_default().push(entry);
        }
    }
    let mut pairs = Vec::new();
    for (group, members) in groups {
        let [a, b] = members[..] else { continue };
        let exact = !group.starts_with("filter-chain") && !is_muted(&a.0) && !is_muted(&b.0);
        for (from, to) in [(a, b), (b, a)] {
            let inputs: Vec<&Port> = from.1.iter().filter(|p| p.direction == PortDirection::Input).collect();
            for output in to.1.iter().filter(|p| p.direction == PortDirection::Output && !is_monitor(p)) {
                let same: Vec<u32> =
                    inputs.iter().filter(|p| p.channel.is_some() && p.channel == output.channel).map(|p| p.id).collect();
                let inputs = if same.is_empty() { inputs.iter().map(|p| p.id).collect() } else { same };
                if !inputs.is_empty() {
                    pairs.push(Pair { inputs, output: output.id, exact });
                }
            }
        }
    }
    pairs
}

fn mixed(parts: &[Option<bool>]) -> Option<bool> {
    if parts.contains(&Some(true)) {
        Some(true)
    } else if parts.iter().all(|p| *p == Some(false)) {
        Some(false)
    } else {
        None
    }
}

fn spread(links: &[Link], pairs: &[Pair], heard: &mut HashMap<u32, bool>) {
    let mut sources: HashMap<u32, Vec<u32>> = HashMap::new();
    for l in links {
        sources.entry(l.input_port_id).or_default().push(l.output_port_id);
    }
    for _ in 0..MAX_PASSES {
        let before = heard.len();
        for (input, outs) in &sources {
            match heard.get(input).copied() {
                Some(false) => {
                    for out in outs {
                        heard.entry(*out).or_insert(false);
                    }
                }
                Some(true) => {
                    let mut maybe = outs.iter().filter(|o| heard.get(o) != Some(&false));
                    if let (Some(only), None) = (maybe.next(), maybe.next()) {
                        heard.entry(*only).or_insert(true);
                    }
                }
                None => {
                    let known: Vec<Option<bool>> = outs.iter().map(|o| heard.get(o).copied()).collect();
                    if let Some(on) = mixed(&known) {
                        heard.insert(*input, on);
                    }
                }
            }
        }
        for pair in pairs {
            let known: Vec<Option<bool>> = pair.inputs.iter().map(|i| heard.get(i).copied()).collect();
            if let Some(on) = mixed(&known).filter(|on| pair.exact || !on) {
                heard.entry(pair.output).or_insert(on);
            }
            if let (true, [input], Some(on)) = (pair.exact, &pair.inputs[..], heard.get(&pair.output).copied()) {
                heard.entry(*input).or_insert(on);
            }
        }
        if heard.len() == before {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(id: u32, output_port_id: u32, input_port_id: u32) -> Link {
        Link { id, output_node_id: 0, output_port_id, input_node_id: 0, input_port_id, active: true }
    }

    fn pair(inputs: &[u32], output: u32) -> Pair {
        Pair { inputs: inputs.to_vec(), output, exact: true }
    }

    #[test]
    fn loopbacks_sharing_an_input_are_told_apart_by_what_feeds_them() {
        let links = [link(1, 31, 90), link(2, 41, 90), link(3, 51, 90), link(4, 10, 50)];
        let pairs = [pair(&[30], 31), pair(&[40], 41), pair(&[50], 51)];
        let mut heard = HashMap::from([(90, true), (30, false), (10, false)]);
        spread(&links, &pairs, &mut heard);
        assert_eq!([31, 41, 51].map(|p| heard.get(&p).copied()), [Some(false), Some(true), Some(false)]);
    }

    #[test]
    fn a_filter_only_passes_silence_along() {
        let filter = Pair { exact: false, ..pair(&[30], 31) };
        let mut heard = HashMap::from([(30, true)]);
        spread(&[], std::slice::from_ref(&filter), &mut heard);
        assert_eq!(heard.get(&31), None);
        let mut heard = HashMap::from([(30, false)]);
        spread(&[], &[filter], &mut heard);
        assert_eq!(heard.get(&31), Some(&false));
    }

    #[test]
    fn a_plugin_input_tells_about_the_app_feeding_it() {
        let mut heard = HashMap::from([(20, false), (21, true)]);
        spread(&[link(1, 10, 20), link(2, 11, 21)], &[], &mut heard);
        assert_eq!((heard.get(&10), heard.get(&11)), (Some(&false), Some(&true)));
    }

    #[test]
    fn a_mixed_input_does_not_say_which_source_is_playing() {
        let mut heard = HashMap::from([(20, true)]);
        spread(&[link(1, 10, 20), link(2, 11, 20)], &[], &mut heard);
        assert_eq!((heard.get(&10), heard.get(&11)), (None, None));
        let mut heard = HashMap::from([(20, false)]);
        spread(&[link(1, 10, 20), link(2, 11, 20)], &[], &mut heard);
        assert_eq!((heard.get(&10), heard.get(&11)), (Some(&false), Some(&false)));
    }

    #[test]
    fn silence_is_followed_back_through_a_virtual_sink() {
        let links = [link(1, 10, 30), link(2, 31, 40)];
        let mut heard = HashMap::from([(40, false)]);
        spread(&links, &[pair(&[30], 31)], &mut heard);
        assert_eq!(heard.get(&10), Some(&false));
    }

    #[test]
    fn sound_is_followed_forward_through_a_virtual_sink() {
        let links = [link(1, 10, 30), link(2, 31, 40)];
        let mut heard = HashMap::from([(10, true)]);
        spread(&links, &[pair(&[30], 31)], &mut heard);
        assert_eq!((heard.get(&31), heard.get(&40)), (Some(&true), Some(&true)));
    }

    #[test]
    fn the_remembered_answer_follows_every_change() {
        let graph = GraphState::new();
        let node = |id: u32, mute: bool| Node {
            id,
            name: format!("node {id}"),
            description: String::new(),
            media_type: Some(MediaType::Audio),
            node_type: None,
            is_virtual: false,
            is_jack: false,
            is_bridge: false,
            ready: true,
            subgraph: None,
            vdev_id: None,
            link_group: None,
            media_name: String::new(),
            volume: Some(crate::pipewire::NodeVolume { channels: vec![1.0], mute }),
            hw_volume: None,
            device_id: None,
        };
        let port = |id: u32, node_id: u32, direction: PortDirection| Port {
            id,
            node_id,
            name: format!("port {id}"),
            direction,
            media_type: Some(MediaType::Audio),
            channel: None,
            physical_index: None,
            port_group: None,
            port_alias: None,
        };
        let wire = |id: u32| Link { output_node_id: 1, input_node_id: 2, ..link(id, 10, 20) };
        graph.insert_node(node(1, false));
        graph.insert_node(node(2, false));
        graph.insert_port(port(10, 1, PortDirection::Output));
        graph.insert_port(port(20, 2, PortDirection::Input));
        graph.insert_link(wire(5));

        let mut controller = AppController::default();
        let mut this = Pin::new(&mut controller);
        this.as_mut().rust_mut().graph = Some(graph.clone());
        this.as_mut().rust_mut().plugin_manager = Some(PluginManager::new());
        let mut flowing = || {
            let first = this.as_mut().flowing_links();
            assert_eq!(first, this.as_mut().flowing_links());
            first
        };
        assert_eq!(flowing(), HashSet::from([5]));
        graph.set_node_running(1, false);
        assert_eq!(flowing(), HashSet::new());
        graph.set_node_running(1, true);
        assert_eq!(flowing(), HashSet::from([5]));
        graph.set_node_volume(1, node(1, true).volume);
        assert_eq!(flowing(), HashSet::new());
        graph.set_node_volume(1, node(1, false).volume);
        graph.insert_link(wire(6));
        assert_eq!(flowing(), HashSet::from([5, 6]));
        graph.remove_link(5);
        assert_eq!(flowing(), HashSet::from([6]));
        this.as_mut().rust_mut().graph = Some(GraphState::new());
        assert_eq!(this.as_mut().flowing_links(), HashSet::new());
    }
}

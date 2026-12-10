use super::*;
use crate::midi::rt::MAX_DELAY;
use crate::pipewire::alignment::{Flow, Graph, Plan, PortDelays, PortPlace, Stage, Wire, plan, stereo_pair};

impl Host {
    pub(super) fn tick_latency(&self, now: Instant) {
        if now.duration_since(self.last_latency_report.get()) < LATENCY_INTERVAL {
            return;
        }
        self.last_latency_report.set(now);
        self.report_latencies();
        if !self.isolated {
            self.align_plugins();
        }
    }

    fn report_latencies(&self) {
        let current = self.local_latencies();
        let mut known = self.latencies.borrow_mut();
        if !self.isolated {
            let remote = self.remote.borrow();
            known.retain(|id, _| current.contains_key(id) || remote.contains_key(id));
        }
        for (instance_id, samples) in current {
            if known.insert(instance_id, samples) == Some(samples) || !self.isolated {
                continue;
            }
            self.announce_latency(instance_id, samples);
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::LatencyChanged {
                    instance_id,
                    samples,
                }));
        }
    }

    fn local_latencies(&self) -> HashMap<u64, u32> {
        let mut found = HashMap::new();
        let mut note = |id: u64, bypassed: bool, samples: u32| {
            let silent = bypassed || self.plugin_held(id);
            found.insert(id, if silent { 0 } else { samples.min(MAX_DELAY as u32) });
        };
        for (id, inst) in self.lv2_instances.borrow().iter() {
            note(*id, inst.is_bypassed(), inst.latency());
        }
        for (id, inst) in self.clap_instances.borrow().iter() {
            note(*id, inst.is_bypassed(), inst.latency());
        }
        for (id, inst) in self.vst3_instances.borrow().iter() {
            note(*id, inst.is_bypassed(), inst.latency());
        }
        for (id, inst) in self.vst2_instances.borrow().iter() {
            note(*id, inst.is_bypassed(), inst.latency());
        }
        for (id, inst) in self.ladspa_instances.borrow().iter() {
            note(*id, inst.is_bypassed(), inst.latency());
        }
        found
    }

    fn announce_latency(&self, instance_id: u64, samples: u32) {
        if let Some(f) = self.lv2_filters.borrow().get(&instance_id) {
            f.announce_latency(samples);
        } else if let Some(f) = self.clap_filters.borrow().get(&instance_id) {
            f.announce_latency(samples);
        } else if let Some(f) = self.vst3_filters.borrow().get(&instance_id) {
            f.announce_latency(samples);
        } else if let Some(f) = self.vst2_filters.borrow().get(&instance_id) {
            f.announce_latency(samples);
        } else if let Some(f) = self.ladspa_filters.borrow().get(&instance_id) {
            f.announce_latency(samples);
        }
    }

    pub(super) fn set_plugin_delays(&self, instance_id: u64, inputs: &[u32], outputs: &[u32]) {
        if let Some(f) = self.lv2_filters.borrow().get(&instance_id) {
            f.set_delays(inputs, outputs);
        } else if let Some(f) = self.clap_filters.borrow().get(&instance_id) {
            f.set_delays(inputs, outputs);
        } else if let Some(f) = self.vst3_filters.borrow().get(&instance_id) {
            f.set_delays(inputs, outputs);
        } else if let Some(f) = self.vst2_filters.borrow().get(&instance_id) {
            f.set_delays(inputs, outputs);
        } else if let Some(f) = self.ladspa_filters.borrow().get(&instance_id) {
            f.set_delays(inputs, outputs);
        }
    }

    pub(super) fn align_afresh(&self, instance_id: u64) {
        self.sent_delays.borrow_mut().remove(&instance_id);
        *self.alignment_basis.borrow_mut() = None;
    }

    fn align_plugins(&self) {
        let wanted = crate::plugin::ALIGN_LATENCY.load(std::sync::atomic::Ordering::Relaxed);
        let plugins = self.plugin_nodes();
        let latencies: HashMap<ObjectId, u32> = {
            let known = self.latencies.borrow();
            plugins
                .iter()
                .map(|(node, id)| (*node, known.get(id).copied().unwrap_or(0)))
                .collect()
        };
        let basis = AlignmentBasis {
            graph: self.graph.change_counter(),
            wanted,
            rate: self.current_rate(),
            latencies,
        };
        if self.alignment_basis.borrow().as_ref() == Some(&basis) {
            return;
        }
        let plan = if wanted {
            plan(&signal_graph(&self.graph, &basis.latencies), MAX_DELAY as u32)
        } else {
            Plan::default()
        };
        self.send_delays(&plugins, &plan);
        self.graph.set_alignment(Alignment {
            rate: basis.rate,
            latency: basis.latencies.clone(),
            delay: plan.delays.iter().map(|(node, d)| (*node, d.largest())).collect(),
            uneven: plan.uneven,
        });
        *self.alignment_basis.borrow_mut() = Some(basis);
    }

    fn plugin_nodes(&self) -> HashMap<ObjectId, u64> {
        let mut ids: HashSet<u64> = self.remote.borrow().keys().copied().collect();
        ids.extend(self.meta.borrow().keys());
        ids.into_iter()
            .filter_map(|id| Some((self.plugin_node_id(id)?, id)))
            .collect()
    }

    fn send_delays(&self, plugins: &HashMap<ObjectId, u64>, plan: &Plan) {
        let mut due = Vec::new();
        {
            let mut sent = self.sent_delays.borrow_mut();
            sent.retain(|id, (node, _)| plugins.get(node) == Some(id));
            for (node, id) in plugins {
                let delays = plan.delays.get(node).cloned().unwrap_or_default();
                let had = sent.get(id).map(|(_, d)| d.clone()).unwrap_or_default();
                if delays == had {
                    continue;
                }
                sent.insert(*id, (*node, delays.clone()));
                due.push((*id, delays));
            }
        }
        for (instance_id, PortDelays { inputs, outputs }) in due {
            log::debug!("Aligning instance {instance_id}: inputs {inputs:?}, outputs {outputs:?}");
            self.handle_command(PwCommand::SetPluginDelays {
                instance_id,
                inputs,
                outputs,
            });
        }
    }
}

#[derive(PartialEq)]
pub(super) struct AlignmentBasis {
    graph: u64,
    wanted: bool,
    rate: u32,
    latencies: HashMap<ObjectId, u32>,
}

fn signal_graph(state: &GraphState, latencies: &HashMap<ObjectId, u32>) -> Graph {
    let mut graph = Graph::default();
    let mut groups: HashMap<String, (Vec<ObjectId>, Vec<ObjectId>)> = HashMap::new();
    for node in state.get_all_nodes() {
        let plugin = latencies.get(&node.id).copied();
        let flow = match (plugin, node.node_type) {
            (Some(latency), _) => Flow::Plugin { latency },
            (None, Some(NodeType::Sink)) => Flow::Through,
            (None, Some(NodeType::StreamInput)) => Flow::Listens,
            (None, Some(NodeType::Duplex)) if node.subgraph.is_some() => Flow::Through,
            _ => Flow::Ends,
        };
        if let Some(group) = node.link_group.filter(|_| plugin.is_none()) {
            let (takes, gives) = groups.entry(group).or_default();
            match node.node_type {
                Some(NodeType::Sink | NodeType::StreamInput) => takes.push(node.id),
                Some(NodeType::Source | NodeType::StreamOutput) => gives.push(node.id),
                _ => {}
            }
        }
        let mut stage = Stage {
            flow,
            inputs: Vec::new(),
            outputs: Vec::new(),
            feeds: Vec::new(),
        };
        for port in state.get_ports_for_node(node.id) {
            if port.media_type == Some(MediaType::Midi) {
                continue;
            }
            let (slots, prefix) = match port.direction {
                PortDirection::Input => (&mut stage.inputs, "input_"),
                PortDirection::Output => (&mut stage.outputs, "output_"),
            };
            if plugin.is_some() {
                let Some(index) = port.name.strip_prefix(prefix).and_then(|n| n.parse().ok()) else {
                    continue;
                };
                if slots.len() <= index {
                    slots.resize(index + 1, ObjectId::MAX);
                }
                slots[index] = port.id;
            }
            let place = PortPlace {
                node: node.id,
                pair: stereo_pair(&port.name, port.channel.as_deref()),
            };
            graph.places.insert(port.id, place);
        }
        graph.stages.insert(node.id, stage);
    }
    for (takes, gives) in groups.into_values() {
        for node in takes.iter().filter(|_| !gives.is_empty()) {
            if let Some(stage) = graph.stages.get_mut(node) {
                stage.flow = Flow::Through;
                stage.feeds.extend(&gives);
            }
        }
    }
    graph.wires = state
        .get_all_links()
        .iter()
        .map(|link| Wire {
            from: link.output_port_id,
            to: link.input_port_id,
        })
        .collect();
    graph
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: ObjectId, node_type: NodeType, link_group: Option<&str>) -> Node {
        Node {
            id,
            name: format!("node {id}"),
            description: String::new(),
            media_type: Some(MediaType::Audio),
            node_type: Some(node_type),
            is_virtual: false,
            is_jack: false,
            is_bridge: false,
            ready: true,
            subgraph: None,
            vdev_id: None,
            link_group: link_group.map(String::from),
            media_name: String::new(),
            volume: None,
            hw_volume: None,
            device_id: None,
        }
    }

    fn port(id: ObjectId, node_id: ObjectId, name: &str, direction: PortDirection) -> Port {
        Port {
            id,
            node_id,
            name: name.into(),
            direction,
            media_type: Some(MediaType::Audio),
            channel: None,
            physical_index: None,
            port_group: None,
            port_alias: None,
        }
    }

    #[test]
    fn a_dry_route_through_a_virtual_device_is_matched_to_the_plugin_beside_it() {
        use PortDirection::{Input, Output};
        let state = GraphState::new();
        state.insert_node(node(1, NodeType::StreamOutput, None));
        state.insert_node(node(2, NodeType::Plugin, None));
        state.insert_node(node(3, NodeType::Sink, Some("loopback-1")));
        state.insert_node(node(4, NodeType::StreamOutput, Some("loopback-1")));
        state.insert_node(node(5, NodeType::Plugin, None));
        for p in [
            port(10, 1, "output_FL", Output),
            port(20, 2, "input_0", Input),
            port(21, 2, "output_0", Output),
            port(30, 3, "playback_FL", Input),
            port(40, 4, "output_FL", Output),
            port(50, 5, "input_0", Input),
            port(51, 5, "input_1", Input),
        ] {
            state.insert_port(p);
        }
        for (id, from, to) in [(1, 10, 20), (2, 21, 30), (3, 40, 50), (4, 10, 51)] {
            state.insert_link(Link {
                id,
                output_node_id: from / 10,
                output_port_id: from,
                input_node_id: to / 10,
                input_port_id: to,
                active: true,
            });
        }
        let latencies = HashMap::from([(2, 256), (5, 0)]);
        let found = plan(&signal_graph(&state, &latencies), 10_000);
        assert_eq!(found.delays[&5].inputs, vec![0, 256]);
        assert!(!found.delays.contains_key(&2));
    }
}

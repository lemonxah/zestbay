use super::*;
use std::collections::BTreeSet;

pub(in crate::ui::qobject_bridge) fn plan_bridge_on_remove(
    graph: &GraphState,
    node_id: u32,
) -> Vec<(u32, u32)> {
    use crate::pipewire::MediaType;
    let audio_ports = |dir: PortDirection| -> Vec<Port> {
        let mut ports: Vec<Port> = graph
            .get_ports_for_node(node_id)
            .into_iter()
            .filter(|p| p.direction == dir && p.media_type == Some(MediaType::Audio))
            .collect();
        ports.sort_by(|a, b| crate::pipewire::state::natural_cmp(&a.name, &b.name));
        ports
    };
    let inputs = audio_ports(PortDirection::Input);
    let outputs = audio_ports(PortDirection::Output);
    if inputs.is_empty() || inputs.len() != outputs.len() {
        return Vec::new();
    }

    let links = graph.get_all_links();
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    for (inp, out) in inputs.iter().zip(outputs.iter()) {
        let feeds: Vec<_> = links
            .iter()
            .filter(|l| l.input_port_id == inp.id && l.output_node_id != node_id)
            .collect();
        let fed: Vec<_> = links
            .iter()
            .filter(|l| l.output_port_id == out.id && l.input_node_id != node_id)
            .collect();
        for up in &feeds {
            for down in &fed {
                let pair = (up.output_port_id, down.input_port_id);
                let wired = links
                    .iter()
                    .any(|l| l.output_port_id == pair.0 && l.input_port_id == pair.1);
                if up.output_node_id != down.input_node_id && !wired && !pairs.contains(&pair) {
                    pairs.push(pair);
                }
            }
        }
    }
    pairs
}

pub(in crate::ui::qobject_bridge) struct InsertRewire {
    pub(in crate::ui::qobject_bridge) upstream_out: u32,
    pub(in crate::ui::qobject_bridge) plugin_in: u32,
    pub(in crate::ui::qobject_bridge) plugin_out: u32,
    pub(in crate::ui::qobject_bridge) downstream_in: u32,
}

pub(in crate::ui::qobject_bridge) struct InsertPlan {
    pub(in crate::ui::qobject_bridge) upstream_node_id: u32,
    pub(in crate::ui::qobject_bridge) downstream_node_id: u32,
    pub(in crate::ui::qobject_bridge) links_to_remove: Vec<u32>,
    pub(in crate::ui::qobject_bridge) rewires: Vec<InsertRewire>,
}

impl InsertPlan {
    pub(in crate::ui::qobject_bridge) fn new_connections(&self) -> Vec<(u32, u32)> {
        let mut connections = Vec::new();
        for r in &self.rewires {
            for pair in [(r.upstream_out, r.plugin_in), (r.plugin_out, r.downstream_in)] {
                if !connections.contains(&pair) {
                    connections.push(pair);
                }
            }
        }
        connections
    }
}

struct ReplacedLink {
    upstream_out: u32,
    upstream_channel: usize,
    downstream_in: u32,
    downstream_channel: usize,
}

pub(in crate::ui::qobject_bridge) fn plan_insert_on_link(
    graph: &GraphState,
    link_id: u32,
    node_id: u32,
) -> Result<InsertPlan, String> {
    let link = graph
        .get_link(link_id)
        .ok_or_else(|| format!("link {} not found", link_id))?;
    let node = graph
        .get_node(node_id)
        .ok_or_else(|| format!("node {} not found", node_id))?;
    if link.output_node_id == node_id || link.input_node_id == node_id {
        return Err(format!(
            "node {} is already part of link {}",
            node_id, link_id
        ));
    }
    if node.node_type != Some(NodeType::Plugin) {
        return Err(format!("node {} is not a plugin", node_id));
    }

    let (node_inputs, node_outputs) = sorted_audio_ports_of_inserted(graph, node_id)?;

    let upstream_node_id = link.output_node_id;
    let downstream_node_id = link.input_node_id;
    let upstream_ports = sorted_ports(audio_ports_of(graph, upstream_node_id, PortDirection::Output));
    let downstream_ports = sorted_ports(audio_ports_of(graph, downstream_node_id, PortDirection::Input));

    let upstream_idx = upstream_ports
        .iter()
        .position(|p| p.id == link.output_port_id);
    let downstream_idx = downstream_ports
        .iter()
        .position(|p| p.id == link.input_port_id);
    let (Some(upstream_idx), Some(downstream_idx)) = (upstream_idx, downstream_idx) else {
        return Err(format!("link {} is not an audio link", link_id));
    };

    let (mut links_to_remove, mut replaced) = parallel_audio_links(
        graph,
        upstream_node_id,
        downstream_node_id,
        &upstream_ports,
        &downstream_ports,
    );
    if links_to_remove.is_empty() {
        links_to_remove.push(link_id);
        replaced.push(ReplacedLink {
            upstream_out: link.output_port_id,
            upstream_channel: upstream_idx,
            downstream_in: link.input_port_id,
            downstream_channel: downstream_idx,
        });
    }

    let rewires = rewires_through(&replaced, &node_inputs, &node_outputs);
    Ok(InsertPlan {
        upstream_node_id,
        downstream_node_id,
        links_to_remove,
        rewires,
    })
}

fn audio_ports_of(graph: &GraphState, nid: u32, dir: PortDirection) -> Vec<Port> {
    use crate::pipewire::MediaType;
    graph
        .get_ports_for_node(nid)
        .into_iter()
        .filter(|p| p.direction == dir && p.media_type == Some(MediaType::Audio))
        .collect()
}

fn sorted_audio_ports_of_inserted(
    graph: &GraphState,
    node_id: u32,
) -> Result<(Vec<Port>, Vec<Port>), String> {
    let mut node_inputs = audio_ports_of(graph, node_id, PortDirection::Input);
    let mut node_outputs = audio_ports_of(graph, node_id, PortDirection::Output);
    if node_inputs.is_empty() || node_outputs.is_empty() {
        return Err(format!("node {} has no audio input/output ports", node_id));
    }
    node_inputs.sort_by(|a, b| crate::pipewire::state::natural_cmp(&a.name, &b.name));
    node_outputs.sort_by(|a, b| crate::pipewire::state::natural_cmp(&a.name, &b.name));
    Ok((node_inputs, node_outputs))
}

fn parallel_audio_links(
    graph: &GraphState,
    upstream_node_id: u32,
    downstream_node_id: u32,
    upstream_ports: &[Port],
    downstream_ports: &[Port],
) -> (Vec<u32>, Vec<ReplacedLink>) {
    let mut links_to_remove = Vec::new();
    let mut replaced = Vec::new();
    for existing in graph.get_all_links() {
        if existing.output_node_id == upstream_node_id
            && existing.input_node_id == downstream_node_id
        {
            let u_idx = upstream_ports
                .iter()
                .position(|p| p.id == existing.output_port_id);
            let d_idx = downstream_ports
                .iter()
                .position(|p| p.id == existing.input_port_id);
            if let (Some(ui), Some(di)) = (u_idx, d_idx) {
                links_to_remove.push(existing.id);
                replaced.push(ReplacedLink {
                    upstream_out: existing.output_port_id,
                    upstream_channel: ui,
                    downstream_in: existing.input_port_id,
                    downstream_channel: di,
                });
            }
        }
    }
    (links_to_remove, replaced)
}

fn lane_count(inputs: usize, outputs: usize) -> usize {
    if inputs.min(outputs) == 1 {
        inputs.max(outputs)
    } else {
        inputs.min(outputs)
    }
}

fn lane_of_each_link(replaced: &[ReplacedLink], lanes: usize) -> Vec<usize> {
    let sources: BTreeSet<usize> = replaced.iter().map(|l| l.upstream_channel).collect();
    let targets: BTreeSet<usize> = replaced.iter().map(|l| l.downstream_channel).collect();
    let by_source = sources.len() >= targets.len();
    let channels = if by_source { sources } else { targets };
    let keeps_channels = channels.iter().all(|c| *c < lanes);
    replaced
        .iter()
        .map(|l| {
            let channel = if by_source { l.upstream_channel } else { l.downstream_channel };
            let lane = if keeps_channels { channel } else { channels.range(..channel).count() };
            lane.min(lanes - 1)
        })
        .collect()
}

fn rewires_through(
    replaced: &[ReplacedLink],
    node_inputs: &[Port],
    node_outputs: &[Port],
) -> Vec<InsertRewire> {
    let lanes = lane_count(node_inputs.len(), node_outputs.len());
    replaced
        .iter()
        .zip(lane_of_each_link(replaced, lanes))
        .map(|(link, lane)| InsertRewire {
            upstream_out: link.upstream_out,
            plugin_in: node_inputs[lane.min(node_inputs.len() - 1)].id,
            plugin_out: node_outputs[lane.min(node_outputs.len() - 1)].id,
            downstream_in: link.downstream_in,
        })
        .collect()
}

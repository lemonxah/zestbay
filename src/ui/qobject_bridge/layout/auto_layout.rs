use super::*;
use crate::layout;
use std::collections::HashSet;

type NodeRow = (u32, String, &'static str, f64, f64);
type PortRow = (u32, u32, usize, bool);
type LinkRow = (u32, u32, u32, u32, u32);
type BridgeGroupNode = (u32, u32, String, String);

struct NodeSizes(HashMap<String, Vec<f64>>);

impl NodeSizes {
    fn parse(json: &str) -> Self {
        Self(serde_json::from_str(json).unwrap_or_default())
    }

    fn size_of(&self, id: u32) -> Option<(f64, f64)> {
        self.0
            .get(&id.to_string())
            .filter(|s| s.len() >= 2 && s[0].is_finite() && s[1].is_finite())
            .map(|s| (s[0], s[1]))
    }
}

#[derive(Default)]
struct LayoutInput {
    nodes: Vec<NodeRow>,
    ports: Vec<PortRow>,
    links: Vec<LinkRow>,
    included: HashSet<u32>,
}

impl qobject::AppController {
    pub fn auto_layout(
        mut self: Pin<&mut Self>,
        node_sizes_json: QString,
        pinned_positions_json: QString,
        grid_size: f64,
    ) -> QString {
        let sizes_str: String = node_sizes_json.to_string();
        let sizes = NodeSizes::parse(&sizes_str);

        let pinned_str: String = pinned_positions_json.to_string();
        let pinned_raw: HashMap<String, Vec<f64>> =
            serde_json::from_str(&pinned_str).unwrap_or_default();

        let graph = match self.rust().graph.clone() {
            Some(g) => g,
            None => return QString::from("{}"),
        };

        let mut all_nodes = graph.get_all_nodes();
        all_nodes.sort_by_key(|n| n.id);
        let mut all_links = graph.get_all_links();
        all_links.sort_by_key(|l| l.id);

        let mut input = LayoutInput::default();
        let bridge_vids = self.as_mut().layout_bridge_virtual_ids(&graph, &all_nodes);
        collect_graph_nodes(&graph, &all_nodes, &bridge_vids, &sizes, &mut input);
        self.layout_collect_view_nodes(&sizes, &mut input);
        self.layout_collect_links(&all_links, &mut input);

        let config = self.layout_config();
        let pinned_by_id = pinned_positions(&pinned_raw, &input.included);
        log_layout_input(&input, &pinned_by_id);

        let LayoutInput {
            nodes,
            ports,
            links,
            included,
        } = input;
        let positions = solve_positions(nodes, ports, links, config, &pinned_by_id, grid_size);

        let json = positions_json(&positions, &included);
        log::info!("auto_layout: computed {} positions", positions.len());
        QString::from(&json)
    }

    fn layout_bridge_virtual_ids(
        mut self: Pin<&mut Self>,
        graph: &GraphState,
        all_nodes: &[Node],
    ) -> Vec<BridgeGroupNode> {
        let mut bridge_vids: Vec<(u32, u32, String, String)> = Vec::new();
        for n in all_nodes.iter().filter(|n| n.ready && n.is_bridge) {
            let groups = graph.get_bridge_port_groups(n.id);
            for (group, device_name) in &groups {
                let vid = self
                    .as_mut()
                    .rust_mut()
                    .bridge_split
                    .get_or_create_virtual_id(n.id, group);
                bridge_vids.push((n.id, vid, group.clone(), device_name.clone()));
            }
        }
        bridge_vids
    }

    fn layout_collect_view_nodes(&self, sizes: &NodeSizes, input: &mut LayoutInput) {
        let mut view_nodes: Vec<(u32, sgui::ViewNode)> = self
            .rust()
            .subgraphs
            .vm
            .nodes
            .iter()
            .map(|(id, vn)| (*id, vn.clone()))
            .collect();
        view_nodes.sort_by_key(|(id, _)| *id);
        for (vid, vn) in &view_nodes {
            let Some((w, h)) = sizes.size_of(*vid) else {
                continue;
            };
            let type_str = match vn.kind {
                ViewNodeKind::Card => "Duplex",
                ViewNodeKind::Input => "Source",
                ViewNodeKind::Output => "Sink",
            };
            input.nodes.push((*vid, vn.subgraph.clone(), type_str, w, h));
            input.included.insert(*vid);
            let mut ports = vn.ports.clone();
            sort_ports_for_layout(&mut ports, false);
            add_ports_to_layout(&ports, *vid, &mut input.ports);
        }
    }

    fn layout_collect_links(&self, all_links: &[crate::pipewire::Link], input: &mut LayoutInput) {
        for l in all_links {
            let out_node = self
                .rust()
                .subgraphs
                .vm
                .port_owner
                .get(&l.output_port_id)
                .copied()
                .or_else(|| {
                    self.rust()
                        .bridge_split
                        .resolve_port_virtual_node(l.output_port_id)
                })
                .unwrap_or(l.output_node_id);
            let in_node = self
                .rust()
                .subgraphs
                .vm
                .port_owner
                .get(&l.input_port_id)
                .copied()
                .or_else(|| {
                    self.rust()
                        .bridge_split
                        .resolve_port_virtual_node(l.input_port_id)
                })
                .unwrap_or(l.input_node_id);

            if input.included.contains(&out_node) && input.included.contains(&in_node) {
                input.links.push((l.id, out_node, l.output_port_id, in_node, l.input_port_id));
            }
        }
    }

    fn layout_config(&self) -> layout::graph::LayoutConfig {
        let spacing = f64::from(self.rust().prefs.node_spacing_px);
        layout::graph::LayoutConfig {
            margin_x: spacing * 2.5,
            margin_y: spacing,
            max_column_nodes: self.rust().prefs.column_wrap as usize,
            ..Default::default()
        }
    }
}

fn collect_graph_nodes(
    graph: &GraphState,
    all_nodes: &[Node],
    bridge_vids: &[BridgeGroupNode],
    sizes: &NodeSizes,
    input: &mut LayoutInput,
) {
    for n in all_nodes.iter().filter(|n| n.ready) {
        let has_groups = n.is_bridge && bridge_vids.iter().any(|(rid, ..)| *rid == n.id);
        if has_groups {
            add_bridge_group_nodes(graph, n, bridge_vids, sizes, input);
        } else {
            add_graph_node(graph, n, sizes, input);
        }
    }
}

fn add_bridge_group_nodes(
    graph: &GraphState,
    n: &Node,
    bridge_vids: &[BridgeGroupNode],
    sizes: &NodeSizes,
    input: &mut LayoutInput,
) {
    for (real_id, vid, group, device_name) in bridge_vids {
        if *real_id != n.id {
            continue;
        }
        let Some((w, h)) = sizes.size_of(*vid) else {
            continue;
        };

        let mut group_ports = graph.get_ports_for_bridge_group(n.id, group);
        let type_str = bridge_group_type(&group_ports);

        input.nodes.push((*vid, device_name.clone(), type_str, w, h));
        input.included.insert(*vid);
        sort_ports_for_layout(&mut group_ports, true);
        add_ports_to_layout(&group_ports, *vid, &mut input.ports);
    }
}

fn bridge_group_type(group_ports: &[Port]) -> &'static str {
    let has_inputs = group_ports
        .iter()
        .any(|p| p.direction == PortDirection::Input);
    let has_outputs = group_ports
        .iter()
        .any(|p| p.direction == PortDirection::Output);
    if has_inputs && has_outputs {
        "Duplex"
    } else if has_outputs {
        "Source"
    } else if has_inputs {
        "Sink"
    } else {
        "Duplex"
    }
}

fn add_graph_node(graph: &GraphState, n: &Node, sizes: &NodeSizes, input: &mut LayoutInput) {
    let Some((w, h)) = sizes.size_of(n.id) else {
        return;
    };
    let type_str = node_type_str(n);
    input.nodes.push((n.id, n.display_name().to_string(), type_str, w, h));
    input.included.insert(n.id);

    let mut ports = graph.get_ports_for_node(n.id);
    sort_ports_for_layout(&mut ports, false);
    add_ports_to_layout(&ports, n.id, &mut input.ports);
}

fn pinned_positions(
    pinned_raw: &HashMap<String, Vec<f64>>,
    included: &HashSet<u32>,
) -> HashMap<u32, (f64, f64)> {
    let mut pinned_by_id: HashMap<u32, (f64, f64)> = HashMap::new();
    for (key, pos) in pinned_raw {
        if pos.len() >= 2
            && let Ok(id) = key.parse::<u32>()
            && included.contains(&id)
        {
            pinned_by_id.insert(id, (pos[0], pos[1]));
        }
    }
    pinned_by_id
}

fn log_layout_input(input: &LayoutInput, pinned_by_id: &HashMap<u32, (f64, f64)>) {
    for &(id, ref name, type_str, w, h) in &input.nodes {
        let pin_tag = if pinned_by_id.contains_key(&id) {
            " [PINNED]"
        } else {
            ""
        };
        log::debug!(
            "  node {}: {}({}) {}x{}{}",
            id,
            name,
            type_str,
            w as i32,
            h as i32,
            pin_tag
        );
    }
    log::info!(
        "auto_layout: {} nodes ({} pinned), {} links",
        input.nodes.len(),
        pinned_by_id.len(),
        input.links.len()
    );
}

fn solve_positions(
    layout_nodes: Vec<NodeRow>,
    layout_ports: Vec<PortRow>,
    layout_links: Vec<LinkRow>,
    config: layout::graph::LayoutConfig,
    pinned_by_id: &HashMap<u32, (f64, f64)>,
    grid_size: f64,
) -> layout::LayoutResult {
    let sizes_by_id: HashMap<u32, (f64, f64)> = layout_nodes
        .iter()
        .map(|&(id, _, _, w, h)| (id, (w, h)))
        .collect();
    let gap = config.margin_y;
    let mut positions = layout::sugiyama_layout(
        layout_nodes,
        layout_ports,
        layout_links,
        config,
        pinned_by_id,
    );
    layout::snap_to_grid(&mut positions, &sizes_by_id, pinned_by_id, grid_size, gap);
    positions
}

fn positions_json(positions: &layout::LayoutResult, included: &HashSet<u32>) -> String {
    let mut result: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    for (node_id, (x, y)) in positions {
        if included.contains(node_id) && x.is_finite() && y.is_finite() {
            result.insert(node_id.to_string(), serde_json::json!([x, y]));
        }
    }

    serde_json::to_string(&serde_json::Value::Object(result)).unwrap_or_else(|_| "{}".to_string())
}

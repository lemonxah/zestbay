use super::*;

pub(super) enum Endpoint {
    Port(Port),
    Node(Node),
}

fn port_matches(p: &Port, want: &str) -> bool {
    let eq = |s: &str| s.eq_ignore_ascii_case(want);
    eq(&p.name)
        || p.channel.as_deref().is_some_and(eq)
        || eq(&port_label(p))
        || p.port_alias.as_deref().is_some_and(|a| {
            eq(a) || a.split_once(':').is_some_and(|(_, rest)| eq(rest.trim()))
        })
}

fn ambiguous(what: &str, query: &str, names: Vec<String>) -> String {
    let mut list = names;
    list.sort();
    list.truncate(12);
    format!(
        "\"{query}\" matches more than one {what}: {}. Use an id or a more exact name.",
        list.join(", ")
    )
}

pub(super) fn pick<T: Clone>(
    what: &str,
    query: &str,
    tiers: Vec<Vec<T>>,
    label: impl Fn(&T) -> String,
) -> Result<T, String> {
    for tier in tiers {
        match tier.len() {
            0 => continue,
            1 => return Ok(tier[0].clone()),
            _ => return Err(ambiguous(what, query, tier.iter().map(&label).collect())),
        }
    }
    Err(format!("no {what} matches \"{query}\""))
}

fn find_in(list: &[crate::plugin::ParameterValue], param: &str) -> Option<crate::plugin::ParameterValue> {
    let want = crate::osc::slug(param);
    list.iter()
        .find(|p| p.symbol == param)
        .or_else(|| list.iter().find(|p| p.symbol.eq_ignore_ascii_case(param)))
        .or_else(|| list.iter().find(|p| !p.name.is_empty() && p.name.eq_ignore_ascii_case(param)))
        .or_else(|| list.iter().find(|p| !p.name.is_empty() && crate::osc::slug(&p.name) == want))
        .or_else(|| param.parse::<usize>().ok().and_then(|i| list.iter().find(|p| p.port_index == i)))
        .cloned()
}

pub(super) fn find_param(info: &crate::plugin::PluginInstanceInfo, param: &str) -> Result<crate::plugin::ParameterValue, String> {
    find_in(&info.parameters, param).ok_or_else(|| format!("{} has no parameter \"{param}\"", info.display_name))
}

pub(super) fn find_output(info: &crate::plugin::PluginInstanceInfo, param: &str) -> Option<crate::plugin::ParameterValue> {
    find_in(&info.outputs, param)
}

fn plays_role(n: &Node, d: PortDirection) -> bool {
    match n.node_type {
        Some(NodeType::Sink) | Some(NodeType::StreamInput) => d == PortDirection::Input,
        Some(NodeType::Source) | Some(NodeType::StreamOutput) => d == PortDirection::Output,
        _ => true,
    }
}

fn is_device(n: &Node) -> bool {
    matches!(
        n.node_type,
        Some(NodeType::Sink) | Some(NodeType::Source) | Some(NodeType::Duplex) | Some(NodeType::Plugin)
    )
}

impl qobject::AppController {
    pub(super) fn graph_state(&self) -> Result<Arc<GraphState>, String> {
        self.rust()
            .graph
            .clone()
            .ok_or_else(|| "ZestBay is still starting up.".to_string())
    }

    pub(super) fn node_key(&self, n: &Node) -> String {
        layout_key(n, self.rust().plugin_manager.as_ref())
    }

    pub(super) fn resolve_node(&self, graph: &GraphState, query: &str) -> Result<Node, String> {
        self.resolve_node_for(graph, query, None)
    }

    fn resolve_node_for(&self, graph: &GraphState, query: &str, role: Option<PortDirection>) -> Result<Node, String> {
        let nodes: Vec<Node> = graph.get_all_nodes().into_iter().filter(|n| n.ready).collect();
        let q = query.trim();
        if let Ok(id) = q.parse::<u32>()
            && let Some(n) = nodes.iter().find(|n| n.id == id)
        {
            return Ok(n.clone());
        }
        let want = crate::osc::slug(q);
        let lower = q.to_lowercase();
        let tier = |f: &dyn Fn(&Node) -> bool| -> Vec<Node> { nodes.iter().filter(|n| f(n)).cloned().collect() };
        let tiers = vec![
            tier(&|n| self.node_key(n) == q || n.display_name() == q),
            tier(&|n| {
                self.node_key(n).eq_ignore_ascii_case(q)
                    || n.display_name().eq_ignore_ascii_case(q)
                    || n.name.eq_ignore_ascii_case(q)
            }),
            tier(&|n| !want.is_empty() && crate::osc::slug(n.display_name()) == want),
            tier(&|n| {
                n.display_name().to_lowercase().contains(&lower) || n.name.to_lowercase().contains(&lower)
            }),
        ];
        for candidates in tiers {
            match candidates.len() {
                0 => continue,
                1 => return Ok(candidates[0].clone()),
                _ => {
                    if let Some(d) = role {
                        let by_role: Vec<&Node> = candidates.iter().filter(|n| plays_role(n, d)).collect();
                        if by_role.len() == 1 {
                            return Ok(by_role[0].clone());
                        }
                    }
                    let devices: Vec<&Node> = candidates.iter().filter(|n| is_device(n)).collect();
                    if role.is_none() && devices.len() == 1 {
                        return Ok(devices[0].clone());
                    }
                    return Err(ambiguous(
                        "node",
                        q,
                        candidates
                            .iter()
                            .map(|n| format!("{} ({}, id {})", n.display_name(), type_label(n.node_type), n.id))
                            .collect(),
                    ));
                }
            }
        }
        Err(format!("no node matches \"{q}\""))
    }

    pub(super) fn resolve_endpoint(&self, graph: &GraphState, query: &str, dir: Option<PortDirection>) -> Result<Endpoint, String> {
        let q = query.trim();
        if let Ok(id) = q.parse::<u32>() {
            if let Some(p) = graph.get_port(id) {
                return Ok(Endpoint::Port(p));
            }
            if let Some(n) = graph.get_node(id).filter(|n| n.ready) {
                return Ok(Endpoint::Node(n));
            }
        }
        let mut errors = Vec::new();
        for (pos, _) in q.rmatch_indices(':') {
            let (node_part, port_part) = (&q[..pos], &q[pos + 1..]);
            if node_part.is_empty() || port_part.is_empty() {
                continue;
            }
            match self.resolve_node_for(graph, node_part, dir) {
                Ok(node) => {
                    let ports: Vec<Port> = graph
                        .get_ports_for_node(node.id)
                        .into_iter()
                        .filter(|p| dir.is_none_or(|d| p.direction == d))
                        .filter(|p| port_matches(p, port_part))
                        .collect();
                    match ports.len() {
                        1 => return Ok(Endpoint::Port(ports[0].clone())),
                        0 => errors.push(format!("{} has no {}port \"{port_part}\"", node.display_name(), dir.map(|d| format!("{} ", direction_label(d).to_lowercase())).unwrap_or_default())),
                        _ => errors.push(ambiguous("port", port_part, ports.iter().map(|p| format!("{} ({})", port_label(p), p.id)).collect())),
                    }
                }
                Err(e) if e.starts_with('"') => errors.push(e),
                Err(_) => {}
            }
        }
        match self.resolve_node_for(graph, q, dir) {
            Ok(n) => Ok(Endpoint::Node(n)),
            Err(e) => Err(errors.into_iter().next().unwrap_or(e)),
        }
    }

    pub(super) fn resolve_plugin(&self, query: &str) -> Result<u64, String> {
        let mgr = self
            .rust()
            .plugin_manager
            .as_ref()
            .ok_or_else(|| "ZestBay is still starting up.".to_string())?;
        let q = query.trim();
        let rows: Vec<(u64, &crate::plugin::PluginInstanceInfo)> =
            mgr.active_instances().iter().map(|(id, i)| (*id, i)).collect();
        let want = crate::osc::slug(q);
        let lower = q.to_lowercase();
        let number = q.parse::<u64>().ok();
        let tier = |f: &dyn Fn(u64, &crate::plugin::PluginInstanceInfo) -> bool| -> Vec<u64> {
            let mut ids: Vec<u64> = rows.iter().filter(|(id, i)| f(*id, i)).map(|(id, _)| *id).collect();
            ids.sort();
            ids
        };
        let tiers = vec![
            tier(&|_, i| i.stable_id == q || i.display_name == q),
            tier(&|id, i| number.is_some_and(|n| i.pw_node_id.map(u64::from) == Some(n) || id == n)),
            tier(&|_, i| i.display_name.eq_ignore_ascii_case(q)),
            tier(&|_, i| !want.is_empty() && crate::osc::slug(&i.display_name) == want),
            tier(&|_, i| i.display_name.to_lowercase().contains(&lower)),
        ];
        let label = |id: &u64| {
            mgr.get_instance(*id)
                .map(|i| format!("{} ({})", i.display_name, crate::osc::slug(&i.display_name)))
                .unwrap_or_default()
        };
        pick("plugin", q, tiers, label)
    }

    pub(super) fn plugin_info(&self, id: u64) -> Result<crate::plugin::PluginInstanceInfo, String> {
        self.rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| m.get_instance(id))
            .cloned()
            .ok_or_else(|| "That plugin is gone.".to_string())
    }

    pub(super) fn running_node(&self, id: u64) -> Result<u32, String> {
        let info = self.plugin_info(id)?;
        info.pw_node_id
            .ok_or_else(|| format!("{} is not running right now.", info.display_name))
    }

    pub(super) fn default_key(self: &mut Pin<&mut Self>) -> String {
        self.as_mut().get_default_node().to_string()
    }

    pub(super) fn resolve_vdev(&self, query: &str) -> Result<VirtualDevice, String> {
        let q = query.trim();
        let vdevs = self.rust().subgraphs.vdevs.clone();
        let tiers = vec![
            vdevs.iter().filter(|v| v.id == q || v.name == q).cloned().collect(),
            vdevs.iter().filter(|v| v.name.eq_ignore_ascii_case(q)).cloned().collect(),
            vdevs
                .iter()
                .filter(|v| v.name.to_lowercase().contains(&q.to_lowercase()))
                .cloned()
                .collect(),
        ];
        pick("virtual device", q, tiers, |v: &VirtualDevice| format!("{} ({})", v.name, v.id))
    }

    pub(super) fn resolve_subgraph(&self, query: &str) -> Result<SubgraphDef, String> {
        let q = query.trim();
        let defs = self.rust().subgraphs.defs.clone();
        let lower = q.to_lowercase();
        let tiers = vec![
            defs.iter().filter(|d| d.id == q || d.name == q).cloned().collect(),
            defs.iter().filter(|d| d.name.eq_ignore_ascii_case(q) || crate::osc::slug(&d.name) == q).cloned().collect(),
            defs.iter().filter(|d| d.name.to_lowercase().contains(&lower)).cloned().collect(),
        ];
        pick("subgraph", q, tiers, |d: &SubgraphDef| format!("{} ({})", d.name, d.id))
    }

    pub(super) fn resolve_rule(&self, query: &str) -> Result<String, String> {
        let q = query.trim();
        let ids: Vec<String> = self
            .rust()
            .patchbay
            .as_ref()
            .map(|p| p.rules().iter().map(|r| r.id.clone()).collect())
            .unwrap_or_default();
        let tiers = vec![
            ids.iter().filter(|id| *id == q).cloned().collect(),
            ids.iter().filter(|id| id.starts_with(q)).cloned().collect(),
        ];
        pick("rule", q, tiers, |id: &String| id.clone())
    }
}

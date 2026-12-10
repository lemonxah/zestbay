use super::*;

pub(super) struct Route<'a> {
    pub(super) target: &'a Node,
    pub(super) port_mappings: Vec<PortMapping>,
}

#[derive(Default)]
pub(super) struct Routing<'a> {
    pub(super) awaiting: bool,
    pub(super) routes: Vec<Route<'a>>,
}

impl PatchbayManager {
    pub(super) fn routing_for<'a>(&self, source: &Node, nodes: &'a [Node]) -> Routing<'a> {
        let mut routing = Routing::default();
        for rule in self
            .rules
            .iter()
            .filter(|r| r.enabled && !r.is_block() && r.matches_source(source))
        {
            let mut visited = HashSet::new();
            self.follow_rule(
                rule,
                rule.port_mappings.clone(),
                source.id,
                nodes,
                &mut visited,
                &mut routing,
            );
        }
        routing
    }

    fn follow_rule<'a>(
        &self,
        rule: &AutoConnectRule,
        port_mappings: Vec<PortMapping>,
        source_id: ObjectId,
        nodes: &'a [Node],
        visited: &mut HashSet<String>,
        routing: &mut Routing<'a>,
    ) {
        if let Some(target) = self.find_matching_target(rule, nodes, source_id) {
            routing.routes.push(Route {
                target,
                port_mappings,
            });
            return;
        }
        let missing = rule.target_pattern.as_str();
        if self.awaited_nodes.contains(missing) {
            routing.awaiting = true;
        }
        if !self.pass_through_nodes.contains(missing)
            || visited.len() >= MAX_PASS_THROUGH_HOPS
            || !visited.insert(missing.to_string())
        {
            return;
        }
        for onward in self.rules.iter().filter(|r| {
            r.enabled
                && !r.is_block()
                && r.source_pattern == missing
                && r.source_node_type.is_none_or(|t| t == NodeType::Plugin)
        }) {
            if let Some(mappings) = compose_through(&port_mappings, &onward.port_mappings) {
                self.follow_rule(onward, mappings, source_id, nodes, visited, routing);
            }
        }
    }

    pub(super) fn generate_connections(
        &self,
        port_mappings: &[PortMapping],
        target: &Node,
        source_ports: &[Port],
    ) -> Vec<(ObjectId, ObjectId)> {
        let mut commands = Vec::new();
        let target_ports = self.graph.get_input_ports(target.id);

        if port_mappings.is_empty() {
            for source_port in source_ports {
                if let Some(target_port) = self.find_matching_port(source_port, &target_ports) {
                    commands.push((source_port.id, target_port.id));
                }
            }
        } else {
            for mapping in port_mappings {
                let out_port = source_ports
                    .iter()
                    .find(|p| p.name == mapping.output_port_name);
                let in_port = target_ports
                    .iter()
                    .find(|p| p.name == mapping.input_port_name);

                if let (Some(out_port), Some(in_port)) = (out_port, in_port) {
                    if let (Some(out_mt), Some(in_mt)) = (out_port.media_type, in_port.media_type)
                        && out_mt != in_mt
                    {
                        continue;
                    }
                    commands.push((out_port.id, in_port.id));
                }
            }
        }

        commands
    }

    pub(super) fn find_matching_port<'a>(&self, source: &Port, targets: &'a [Port]) -> Option<&'a Port> {
        let compatible: Vec<&Port> = targets
            .iter()
            .filter(|p| match (source.media_type, p.media_type) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            })
            .collect();

        if compatible.is_empty() {
            return None;
        }

        if let Some(ref channel) = source.channel
            && let Some(target) = compatible
                .iter()
                .find(|p| p.channel.as_ref() == Some(channel))
        {
            return Some(target);
        }

        if let Some(target) = compatible.iter().find(|p| p.name == source.name) {
            return Some(target);
        }

        let source_index = source.physical_index.unwrap_or(0);
        compatible
            .iter()
            .find(|p| p.physical_index.unwrap_or(0) == source_index)
            .copied()
            .or_else(|| compatible.first().copied())
    }

    pub(super) fn default_target_node<'a>(&self, nodes: &'a [Node], exclude: ObjectId) -> Option<&'a Node> {
        let name = self.default_target.as_deref()?;
        nodes.iter().find(|n| {
            n.id != exclude
                && n.ready
                && n.node_type.map(|t| t.has_inputs()).unwrap_or(false)
                && n.display_name() == name
        })
    }

    fn find_matching_target<'a>(
        &self,
        rule: &AutoConnectRule,
        nodes: &'a [Node],
        exclude_node_id: ObjectId,
    ) -> Option<&'a Node> {
        if let Some(target_id) = rule.target_node_id
            && target_id != exclude_node_id
            && let Some(node) = nodes.iter().find(|n| n.id == target_id && n.ready)
            && node.node_type.map(|t| t.has_inputs()).unwrap_or(false)
        {
            return Some(node);
        }

        nodes.iter().find(|n| {
            n.id != exclude_node_id
                && n.ready
                && n.node_type.map(|t| t.has_inputs()).unwrap_or(false)
                && rule.matches_target(n)
        })
    }
}

fn pass_through_output(input_port_name: &str) -> Option<String> {
    input_port_name
        .strip_prefix("input_")
        .map(|index| format!("output_{index}"))
}

fn compose_through(into: &[PortMapping], onward: &[PortMapping]) -> Option<Vec<PortMapping>> {
    if into.is_empty() || onward.is_empty() {
        return Some(Vec::new());
    }
    let mut composed = Vec::new();
    for first in into {
        let Some(through) = pass_through_output(&first.input_port_name) else {
            continue;
        };
        for second in onward.iter().filter(|m| m.output_port_name == through) {
            let mapping = PortMapping {
                output_port_name: first.output_port_name.clone(),
                input_port_name: second.input_port_name.clone(),
            };
            if !composed.contains(&mapping) {
                composed.push(mapping);
            }
        }
    }
    (!composed.is_empty()).then_some(composed)
}

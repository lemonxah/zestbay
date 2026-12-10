use super::*;

impl PatchbayManager {
    pub fn learn_from_link(
        &mut self,
        source_node: &Node,
        target_node: &Node,
        output_port: &Port,
        input_port: &Port,
    ) -> bool {
        if source_node.id == target_node.id {
            return false;
        }
        if !Self::is_routable_node(source_node) || !Self::is_routable_node(target_node) {
            return false;
        }
        if Self::is_subgraph_internal(source_node, target_node) {
            return false;
        }
        if let (Some(a), Some(b)) = (output_port.media_type, input_port.media_type)
            && a != b
        {
            return false;
        }
        if self.is_blocked(source_node, target_node, output_port, input_port) {
            return false;
        }

        let source_name = source_node.full_name().into_owned();

        let existing = self.rules.iter_mut().find(|r| {
            !r.is_block()
                && r.source_pattern == source_name
                && r.matches_target(target_node)
        });

        if let Some(rule) = existing {
            let changed = rule.add_port_mapping(output_port.name.clone(), input_port.name.clone());
            if changed {
                self.rules_dirty = true;
            }
            return changed;
        }

        let mut rule = AutoConnectRule::new(
            source_name,
            source_node.node_type,
            target_node.full_name(),
            target_node.node_type,
            Some(target_node.id),
        );
        rule.add_port_mapping(output_port.name.clone(), input_port.name.clone());
        self.rules.push(rule);
        self.rules_dirty = true;
        true
    }

    pub fn unlearn_from_link(
        &mut self,
        source_node: &Node,
        target_node: &Node,
        output_port: &Port,
        input_port: &Port,
    ) -> bool {
        if !Self::is_routable_node(source_node) || !Self::is_routable_node(target_node) {
            return false;
        }

        let mut changed = false;
        let mut emptied: Vec<String> = Vec::new();

        for rule in &mut self.rules {
            if rule.is_block() || !rule.matches_source(source_node) {
                continue;
            }
            if !rule.matches_target(target_node) {
                continue;
            }

            let before = rule.port_mappings.len();
            rule.port_mappings.retain(|m| {
                !(m.output_port_name == output_port.name && m.input_port_name == input_port.name)
            });
            if rule.port_mappings.len() != before {
                changed = true;
                if rule.port_mappings.is_empty() {
                    emptied.push(rule.id.clone());
                }
            }
        }

        if !emptied.is_empty() {
            self.rules.retain(|r| !emptied.contains(&r.id));
        }

        if changed {
            self.rules_dirty = true;
        }
        changed
    }

    pub fn snapshot_current_connections(&mut self) {
        use std::collections::HashMap;

        let links = self.graph.get_all_links();

        let mut rule_map: HashMap<(String, String, Option<NodeType>, ObjectId), AutoConnectRule> =
            HashMap::new();

        for link in &links {
            let source = self.graph.get_node(link.output_node_id);
            let target = self.graph.get_node(link.input_node_id);
            let out_port = self.graph.get_port(link.output_port_id);
            let in_port = self.graph.get_port(link.input_port_id);

            if let (Some(source), Some(target), Some(out_port), Some(in_port)) =
                (source, target, out_port, in_port)
            {
                if source.id == target.id {
                    continue;
                }
                if !Self::is_routable_node(&source) || !Self::is_routable_node(&target) {
                    continue;
                }
                let key = (
                    source.full_name().into_owned(),
                    target.full_name().into_owned(),
                    target.node_type,
                    target.id,
                );

                let rule = rule_map.entry(key).or_insert_with(|| {
                    AutoConnectRule::new(
                        source.full_name(),
                        source.node_type,
                        target.full_name(),
                        target.node_type,
                        Some(target.id),
                    )
                });

                rule.add_port_mapping(out_port.name.clone(), in_port.name.clone());
            }
        }

        let mut rules: Vec<AutoConnectRule> = self
            .rules
            .iter()
            .filter(|r| r.is_block())
            .cloned()
            .collect();
        rules.extend(rule_map.into_values());
        self.rules = rules;
        self.rules_dirty = true;
    }

    pub(super) fn clean_incompatible_mappings(&mut self) {
        let nodes = self.graph.get_all_nodes();
        let mut dirty = false;
        let mut emptied: Vec<String> = Vec::new();

        for rule in &mut self.rules {
            if rule.port_mappings.is_empty() {
                continue;
            }

            let target = nodes
                .iter()
                .find(|n| n.ready && rule.matches_target(n));
            let Some(target) = target else { continue };

            let source = nodes
                .iter()
                .find(|n| n.ready && rule.matches_source(n));
            let Some(source) = source else { continue };

            let source_ports = self.graph.get_output_ports(source.id);
            let target_ports = self.graph.get_input_ports(target.id);

            let before = rule.port_mappings.len();
            rule.port_mappings
                .retain(|m| mapping_is_compatible(m, &source_ports, &target_ports));
            if rule.port_mappings.len() != before {
                dirty = true;
                if rule.port_mappings.is_empty() {
                    emptied.push(rule.id.clone());
                }
            }
        }

        if !emptied.is_empty() {
            self.rules.retain(|r| !emptied.contains(&r.id));
        }
        if dirty {
            self.rules_dirty = true;
        }
    }
}

fn mapping_is_compatible(m: &PortMapping, source_ports: &[Port], target_ports: &[Port]) -> bool {
    let out_port = source_ports.iter().find(|p| p.name == m.output_port_name);
    let in_port = target_ports.iter().find(|p| p.name == m.input_port_name);
    if let (Some(op), Some(ip)) = (out_port, in_port) {
        match (op.media_type, ip.media_type) {
            (Some(a), Some(b)) if a != b => {
                log::info!(
                    "Removing incompatible port mapping: {} ({:?}) -> {} ({:?})",
                    m.output_port_name,
                    a,
                    m.input_port_name,
                    b,
                );
                false
            }
            _ => true,
        }
    } else {
        true
    }
}

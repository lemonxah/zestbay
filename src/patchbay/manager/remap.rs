use super::*;

#[derive(Debug, Default, Clone)]
pub struct EndpointMap {
    pub ports: HashMap<(String, String), Vec<(String, String)>>,
    pub nodes: HashMap<String, Vec<String>>,
}

impl EndpointMap {
    pub fn add(&mut self, from: (&str, &str), to: (&str, &str)) {
        let list = self
            .ports
            .entry((from.0.to_string(), from.1.to_string()))
            .or_default();
        let to_owned = (to.0.to_string(), to.1.to_string());
        if !list.contains(&to_owned) {
            list.push(to_owned);
        }
        let nodes = self.nodes.entry(from.0.to_string()).or_default();
        if !nodes.iter().any(|n| n == to.0) {
            nodes.push(to.0.to_string());
        }
    }
}

impl PatchbayManager {
    pub fn remap_rules(
        &mut self,
        map: &EndpointMap,
        targets: bool,
        skip: &HashSet<String>,
    ) -> bool {
        let mut out: Vec<AutoConnectRule> = Vec::with_capacity(self.rules.len());
        let mut changed = false;
        for rule in std::mem::take(&mut self.rules) {
            if remap_rule(rule, map, targets, skip, &mut out) {
                changed = true;
            }
        }
        self.rules = out;
        if changed {
            self.rules_dirty = true;
        }
        changed
    }
}

fn remap_rule(
    rule: AutoConnectRule,
    map: &EndpointMap,
    targets: bool,
    skip: &HashSet<String>,
    out: &mut Vec<AutoConnectRule>,
) -> bool {
    let (node, other) = if targets {
        (rule.target_pattern.clone(), rule.source_pattern.clone())
    } else {
        (rule.source_pattern.clone(), rule.target_pattern.clone())
    };
    let Some(new_nodes) = map.nodes.get(&node) else {
        out.push(rule);
        return false;
    };
    if skip.contains(&other) {
        out.push(rule);
        return false;
    }

    if rule.port_mappings.is_empty() {
        for n in new_nodes {
            let r = retarget(&rule, n, Vec::new(), targets);
            if !out.iter().any(|o| same_rule(o, &r)) {
                out.push(r);
            }
        }
        return true;
    }

    let (by_node, keep) = split_port_mappings(&rule, &node, map, targets);
    if by_node.is_empty() {
        out.push(rule);
        return false;
    }
    for (n, mappings) in by_node {
        out.push(retarget(&rule, &n, mappings, targets));
    }
    if !keep.is_empty() {
        let mut r = rule;
        r.port_mappings = keep;
        out.push(r);
    }
    true
}

fn retarget(
    rule: &AutoConnectRule,
    new_node: &str,
    mappings: Vec<PortMapping>,
    targets: bool,
) -> AutoConnectRule {
    let mut r = AutoConnectRule::new(
        rule.source_pattern.clone(),
        rule.source_node_type,
        rule.target_pattern.clone(),
        rule.target_node_type,
        rule.target_node_id,
    )
    .with_action(rule.action);
    r.enabled = rule.enabled;
    if targets {
        r.target_pattern = new_node.to_string();
        r.target_node_type = None;
        r.target_node_id = None;
    } else {
        r.source_pattern = new_node.to_string();
        r.source_node_type = None;
    }
    r.port_mappings = mappings;
    r
}

fn split_port_mappings(
    rule: &AutoConnectRule,
    node: &str,
    map: &EndpointMap,
    targets: bool,
) -> (BTreeMap<String, Vec<PortMapping>>, Vec<PortMapping>) {
    let mut by_node: BTreeMap<String, Vec<PortMapping>> = BTreeMap::new();
    let mut keep: Vec<PortMapping> = Vec::new();
    for m in &rule.port_mappings {
        let port = if targets {
            &m.input_port_name
        } else {
            &m.output_port_name
        };
        match map.ports.get(&(node.to_string(), port.clone())) {
            Some(dests) => {
                for (n, p) in dests {
                    let pm = if targets {
                        PortMapping {
                            output_port_name: m.output_port_name.clone(),
                            input_port_name: p.clone(),
                        }
                    } else {
                        PortMapping {
                            output_port_name: p.clone(),
                            input_port_name: m.input_port_name.clone(),
                        }
                    };
                    let list = by_node.entry(n.clone()).or_default();
                    if !list.contains(&pm) {
                        list.push(pm);
                    }
                }
            }
            None => keep.push(m.clone()),
        }
    }
    (by_node, keep)
}

fn same_rule(a: &AutoConnectRule, b: &AutoConnectRule) -> bool {
    a.source_pattern == b.source_pattern
        && a.target_pattern == b.target_pattern
        && a.action == b.action
        && a.port_mappings == b.port_mappings
}

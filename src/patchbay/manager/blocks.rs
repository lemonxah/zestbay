use super::*;

impl PatchbayManager {
    pub fn block_pair(&mut self, source: &Node, target: &Node) -> bool {
        if source.id == target.id {
            return false;
        }
        let source_name = source.full_name().into_owned();
        let target_name = target.full_name().into_owned();
        let mut changed = false;

        let before = self.rules.len();
        self.rules.retain(|r| {
            r.is_block() || r.source_pattern != source_name || r.target_pattern != target_name
        });
        changed |= self.rules.len() != before;

        let existing = self.rules.iter_mut().find(|r| {
            r.is_block()
                && r.port_mappings.is_empty()
                && r.matches_source(source)
                && r.matches_target(target)
        });
        match existing {
            Some(rule) if rule.enabled => {}
            Some(rule) => {
                rule.enabled = true;
                changed = true;
            }
            None => {
                self.rules.push(
                    AutoConnectRule::new(
                        source_name,
                        source.node_type,
                        target_name,
                        target.node_type,
                        Some(target.id),
                    )
                    .with_action(RuleAction::Block),
                );
                changed = true;
            }
        }

        if changed {
            self.rules_dirty = true;
        }
        changed
    }

    pub fn blocking_rule(
        &self,
        source: &Node,
        target: &Node,
        out: &Port,
        inp: &Port,
    ) -> Option<&AutoConnectRule> {
        self.rules.iter().find(|r| {
            r.enabled
                && r.is_block()
                && r.matches_source(source)
                && r.matches_target(target)
                && r.covers_ports(&out.name, &inp.name)
        })
    }

    pub fn is_blocked(&self, source: &Node, target: &Node, out: &Port, inp: &Port) -> bool {
        self.blocking_rule(source, target, out, inp).is_some()
    }

    pub fn blocked_pairs(&self) -> Vec<(ObjectId, ObjectId, String)> {
        let blocks: Vec<&AutoConnectRule> = self
            .rules
            .iter()
            .filter(|r| r.enabled && r.is_block())
            .collect();
        if blocks.is_empty() {
            return Vec::new();
        }
        let nodes = self.graph.get_all_nodes();
        let mut pairs = Vec::new();
        for rule in blocks {
            for source in nodes
                .iter()
                .filter(|n| n.ready && rule.matches_source(n))
            {
                if self.graph.get_output_ports(source.id).is_empty() {
                    continue;
                }
                for target in nodes.iter().filter(|n| {
                    n.ready
                        && n.id != source.id
                        && rule.matches_target(n)
                }) {
                    if self.graph.get_input_ports(target.id).is_empty() {
                        continue;
                    }
                    if !pairs
                        .iter()
                        .any(|(s, t, _)| *s == source.id && *t == target.id)
                    {
                        pairs.push((source.id, target.id, rule.id.clone()));
                    }
                }
            }
        }
        pairs
    }

    pub(super) fn ports_blocked(&self, output_port_id: ObjectId, input_port_id: ObjectId) -> bool {
        self.blocking_rule_for_ports(output_port_id, input_port_id)
            .is_some()
    }

    pub fn blocking_rule_for_ports(
        &self,
        output_port_id: ObjectId,
        input_port_id: ObjectId,
    ) -> Option<&AutoConnectRule> {
        self.blocking_rule_between(output_port_id, input_port_id)
            .or_else(|| {
                let logical_out = self.logical_port(output_port_id);
                let logical_in = self.logical_port(input_port_id);
                if (logical_out, logical_in) == (output_port_id, input_port_id) {
                    return None;
                }
                self.blocking_rule_between(logical_out, logical_in)
            })
    }

    fn blocking_rule_between(
        &self,
        output_port_id: ObjectId,
        input_port_id: ObjectId,
    ) -> Option<&AutoConnectRule> {
        let out = self.graph.get_port(output_port_id)?;
        let inp = self.graph.get_port(input_port_id)?;
        let source = self.graph.get_node(out.node_id)?;
        let target = self.graph.get_node(inp.node_id)?;
        self.blocking_rule(&source, &target, &out, &inp)
    }

    pub(super) fn link_blocked(&self, link: &Link) -> bool {
        self.ports_blocked(link.output_port_id, link.input_port_id)
    }
}

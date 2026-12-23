use super::*;

impl PatchbayManager {
    pub fn rename_node(&mut self, old: &str, new: &str) -> bool {
        if old == new {
            return false;
        }
        self.rename_midi_plugin(old, new);
        let is_plugin = |t: Option<NodeType>| matches!(t, None | Some(NodeType::Plugin));
        let mut changed = false;
        for rule in &mut self.rules {
            if rule.source_pattern == old && is_plugin(rule.source_node_type) {
                rule.source_pattern = new.to_string();
                changed = true;
            }
            if rule.target_pattern == old && is_plugin(rule.target_node_type) {
                rule.target_pattern = new.to_string();
                changed = true;
            }
        }
        if !changed {
            return false;
        }
        let mut merged: Vec<AutoConnectRule> = Vec::with_capacity(self.rules.len());
        for rule in std::mem::take(&mut self.rules) {
            let twin = merged.iter_mut().find(|m| {
                m.source_pattern == rule.source_pattern
                    && m.source_node_type == rule.source_node_type
                    && m.target_pattern == rule.target_pattern
                    && m.target_node_type == rule.target_node_type
                    && m.action == rule.action
                    && m.enabled == rule.enabled
                    && m.port_mappings.is_empty() == rule.port_mappings.is_empty()
            });
            match twin {
                Some(existing) => {
                    for mapping in rule.port_mappings {
                        if !existing.port_mappings.contains(&mapping) {
                            existing.port_mappings.push(mapping);
                        }
                    }
                    if existing.target_node_id.is_none() {
                        existing.target_node_id = rule.target_node_id;
                    }
                }
                None => merged.push(rule),
            }
        }
        self.rules = merged;
        self.rules_dirty = true;
        true
    }

    pub fn forget_plugin_node(&mut self, name: &str) -> bool {
        let is_plugin = |t: Option<NodeType>| t == Some(NodeType::Plugin);
        let before = self.rules.len();
        self.rules.retain(|r| {
            !((r.source_pattern == name && is_plugin(r.source_node_type))
                || (r.target_pattern == name && is_plugin(r.target_node_type)))
        });
        let changed = self.rules.len() != before;
        if changed {
            self.rules_dirty = true;
        }
        changed
    }

    pub fn forget_absent_plugin_nodes(
        &mut self,
        is_candidate: impl Fn(&str) -> bool,
        present: &HashSet<String>,
    ) -> bool {
        let is_plugin = |t: Option<NodeType>| t == Some(NodeType::Plugin);
        let stale = |pattern: &str, node_type: Option<NodeType>| {
            is_plugin(node_type) && is_candidate(pattern) && !present.contains(pattern)
        };
        let before = self.rules.len();
        self.rules.retain(|r| {
            !(stale(&r.source_pattern, r.source_node_type)
                || stale(&r.target_pattern, r.target_node_type))
        });
        let changed = self.rules.len() != before;
        if changed {
            self.rules_dirty = true;
        }
        changed
    }

    pub fn refresh_target_ids(&mut self) {
        let nodes = self.graph.get_all_nodes();
        let mut dirty = false;

        for rule in &mut self.rules {
            if let Some(old_id) = rule.target_node_id {
                let id_still_valid = nodes.iter().any(|n| {
                    n.id == old_id
                        && n.ready
                        && pattern_matches_node(&rule.target_pattern, n)
                });

                if !id_still_valid {
                    let new_match = nodes.iter().find(|n| {
                        n.ready
                            && n.node_type.map(|t| t.has_inputs()).unwrap_or(false)
                            && pattern_matches_node(&rule.target_pattern, n)
                            && (rule.target_node_type.is_none()
                                || n.node_type == rule.target_node_type)
                    });

                    let new_id = new_match.map(|n| n.id);
                    if rule.target_node_id != new_id {
                        log::info!(
                            "Rule '{}→{}': updating stale target_node_id {:?} → {:?}",
                            rule.source_pattern,
                            rule.target_pattern,
                            rule.target_node_id,
                            new_id,
                        );
                        rule.target_node_id = new_id;
                        dirty = true;
                    }
                }
            }
        }

        if dirty {
            self.rules_dirty = true;
        }
    }
}

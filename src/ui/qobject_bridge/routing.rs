use super::*;

mod channel_order;
mod insert_on_link;
mod plans;
#[cfg(test)]
mod tests;

pub(super) use channel_order::*;
pub(super) use plans::*;

impl qobject::AppController {
    pub fn connect_ports(mut self: Pin<&mut Self>, output_port_id: u32, input_port_id: u32) {
        if let Some(ref graph) = self.rust().graph {
            let out_port = graph.get_port(output_port_id);
            let in_port = graph.get_port(input_port_id);
            if let (Some(op), Some(ip)) = (&out_port, &in_port)
                && op.node_id == ip.node_id
            {
                let same_group = match (&op.port_group, &ip.port_group) {
                    (Some(og), Some(ig)) => og == ig,
                    _ => true,
                };
                if same_group {
                    log::warn!(
                        "Rejected self-loop connect: ports {} and {} belong to the same node/device",
                        output_port_id,
                        input_port_id
                    );
                    return;
                }
            }
        }

        let reason = self.as_mut().blocked_reason(output_port_id, input_port_id);
        if !reason.is_empty() {
            log::info!("Connect refused, blocked by rule: {}", reason);
            return;
        }

        if let Some(ref tx) = self.rust().cmd_tx {
            log::info!("Connect request: {} -> {}", output_port_id, input_port_id);
            let _ = tx.send(PwCommand::Connect {
                output_port_id,
                input_port_id,
            });
        }

        let learned = if !self.rust().prefs.auto_learn_rules {
            false
        } else {
            self.as_mut()
                .link_learn_from_connect(output_port_id, input_port_id)
        };

        if learned {
            save_rules(self.rust().patchbay.as_ref());
            self.as_mut().rules_changed();
        }

        self.as_mut().rust_mut().links_dirty = true;
        if self.rust().links_dirty_since.is_none() {
            self.as_mut().rust_mut().links_dirty_since = Some(Instant::now());
        }
    }

    pub fn disconnect_link(mut self: Pin<&mut Self>, link_id: u32) {
        let link_info = self.rust().graph.as_ref().and_then(|g| g.get_link(link_id));

        if let Some(ref tx) = self.rust().cmd_tx {
            log::info!("Disconnect request: {}", link_id);
            let _ = tx.send(PwCommand::Disconnect { link_id });
        }

        if let Some(link) = link_info
            && self.rust().prefs.auto_learn_rules
        {
            let unlearned = self.as_mut().link_unlearn_from_disconnect(&link);

            if unlearned {
                save_rules(self.rust().patchbay.as_ref());
                self.as_mut().rules_changed();
            }
        }

        self.as_mut().rust_mut().links_dirty = true;
        if self.rust().links_dirty_since.is_none() {
            self.as_mut().rust_mut().links_dirty_since = Some(Instant::now());
        }
    }

    fn link_learn_from_connect(
        mut self: Pin<&mut Self>,
        output_port_id: u32,
        input_port_id: u32,
    ) -> bool {
        let graph = self.rust().graph.clone();
        if let Some(ref graph) = graph {
            if let (Some(out_port), Some(in_port)) = (
                graph.get_port(output_port_id),
                graph.get_port(input_port_id),
            ) {
                if let (Some(source_node), Some(target_node)) = (
                    graph.get_node(out_port.node_id),
                    graph.get_node(in_port.node_id),
                ) {
                    if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
                        let changed = patchbay.learn_from_link(
                            &source_node,
                            &target_node,
                            &out_port,
                            &in_port,
                        );
                        if changed {
                            log::info!(
                                "Auto-learned rule: {}:{} -> {}:{}",
                                source_node.display_name(),
                                out_port.name,
                                target_node.display_name(),
                                in_port.name,
                            );
                        }
                        changed
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        }
    }

    fn link_unlearn_from_disconnect(
        mut self: Pin<&mut Self>,
        link: &crate::pipewire::Link,
    ) -> bool {
        let graph = self.rust().graph.clone();
        if let Some(ref graph) = graph {
            if let (Some(out_port), Some(in_port)) = (
                graph.get_port(link.output_port_id),
                graph.get_port(link.input_port_id),
            ) {
                if let (Some(source_node), Some(target_node)) = (
                    graph.get_node(link.output_node_id),
                    graph.get_node(link.input_node_id),
                ) {
                    if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
                        let changed = patchbay.unlearn_from_link(
                            &source_node,
                            &target_node,
                            &out_port,
                            &in_port,
                        );
                        if changed {
                            log::info!(
                                "Unlearned rule: {}:{} -> {}:{}",
                                source_node.display_name(),
                                out_port.name,
                                target_node.display_name(),
                                in_port.name,
                            );
                        }
                        changed
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        }
    }

    pub fn block_link(self: Pin<&mut Self>, link_id: u32) {
        let link = self.rust().graph.as_ref().and_then(|g| g.get_link(link_id));
        if let Some(link) = link {
            self.block_nodes(link.output_node_id, link.input_node_id);
        }
    }

    pub fn block_ports(self: Pin<&mut Self>, output_port_id: u32, input_port_id: u32) {
        let nodes = self.rust().graph.as_ref().and_then(|g| {
            Some((
                g.get_port(output_port_id)?.node_id,
                g.get_port(input_port_id)?.node_id,
            ))
        });
        if let Some((source_id, target_id)) = nodes {
            self.block_nodes(source_id, target_id);
        }
    }

    pub fn blocked_reason(
        mut self: Pin<&mut Self>,
        output_port_id: u32,
        input_port_id: u32,
    ) -> QString {
        self.as_mut().refresh_meter_redirects();
        let Some(patchbay) = self.rust().patchbay.as_ref().filter(|pb| pb.enabled) else {
            return QString::default();
        };
        match patchbay.blocking_rule_for_ports(output_port_id, input_port_id) {
            Some(rule) => QString::from(&format!(
                "{} \u{2192} {}",
                rule.source_pattern, rule.target_pattern
            )),
            None => QString::default(),
        }
    }

    pub fn get_blocked_pairs_json(self: Pin<&mut Self>) -> QString {
        let Some(patchbay) = self.rust().patchbay.as_ref().filter(|pb| pb.enabled) else {
            return QString::from("[]");
        };
        let pairs: Vec<serde_json::Value> = patchbay
            .blocked_pairs()
            .into_iter()
            .map(|(source, target, rule_id)| {
                let label = patchbay
                    .rules()
                    .iter()
                    .find(|r| r.id == rule_id)
                    .map(|r| format!("{} \u{2192} {}", r.source_pattern, r.target_pattern))
                    .unwrap_or_default();
                let owner = &self.rust().subgraphs.vm.real_owner;
                serde_json::json!({
                    "source": owner.get(&source).copied().unwrap_or(source),
                    "target": owner.get(&target).copied().unwrap_or(target),
                    "ruleId": rule_id,
                    "label": label,
                })
            })
            .collect();
        QString::from(&serde_json::to_string(&pairs).unwrap_or_else(|_| "[]".into()))
    }

    pub(super) fn block_nodes(mut self: Pin<&mut Self>, source_id: u32, target_id: u32) {
        let Some(graph) = self.rust().graph.clone() else {
            return;
        };
        let (Some(source), Some(target)) = (graph.get_node(source_id), graph.get_node(target_id))
        else {
            return;
        };
        if source.id == target.id {
            return;
        }

        let changed = self
            .as_mut()
            .rust_mut()
            .patchbay
            .as_mut()
            .is_some_and(|pb| pb.block_pair(&source, &target));
        if changed {
            log::info!(
                "Blocked: {} -> {}",
                source.display_name(),
                target.display_name()
            );
            save_rules(self.rust().patchbay.as_ref());
        }
        self.as_mut().rules_changed();

        if let Some(ref tx) = self.rust().cmd_tx {
            for link in graph
                .get_all_links()
                .iter()
                .filter(|l| l.output_node_id == source.id && l.input_node_id == target.id)
            {
                let _ = tx.send(PwCommand::Disconnect { link_id: link.id });
            }
        }

        self.as_mut().rust_mut().links_dirty = true;
        if self.rust().links_dirty_since.is_none() {
            self.as_mut().rust_mut().links_dirty_since = Some(Instant::now());
        }
    }
}

impl qobject::AppController {
    pub(super) fn connect_bridge(mut self: Pin<&mut Self>, pairs: &[(u32, u32)]) {
        for &(out_port, in_port) in pairs {
            log::info!("Bridging removed plugin: {} -> {}", out_port, in_port);
            self.as_mut().connect_ports(out_port, in_port);
        }
    }
}

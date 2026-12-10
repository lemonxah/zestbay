use super::*;

type ReplacedLinkEnds = (Node, Node, Port, Port);
type NewLinkData = (Node, Node, Port, Port, Node, Node, Port, Port);

impl qobject::AppController {
    pub fn insert_on_link_preview_json(
        self: Pin<&mut Self>,
        link_id: u32,
        node_id: u32,
    ) -> QString {
        let Some(ref graph) = self.rust().graph else {
            return QString::from("");
        };
        let Ok(plan) = plan_insert_on_link(graph, link_id, node_id) else {
            return QString::from("");
        };
        let add = plan.new_connections();
        let json = serde_json::json!({ "remove": plan.links_to_remove, "add": add });
        QString::from(&json.to_string())
    }

    pub fn insert_node_on_link(mut self: Pin<&mut Self>, link_id: u32, node_id: u32) {
        let graph = self.rust().graph.clone();
        let Some(ref graph) = graph else { return };

        let plan = match plan_insert_on_link(graph, link_id, node_id) {
            Ok(plan) => plan,
            Err(why) => {
                log::warn!("insert_node_on_link: {}", why);
                return;
            }
        };

        self.link_insert_send_rewiring(&plan);

        let upstream_node_id = plan.upstream_node_id;
        let downstream_node_id = plan.downstream_node_id;
        log::info!(
            "insert_node_on_link: inserted node {} on {} links between nodes {} and {}",
            node_id,
            plan.links_to_remove.len(),
            upstream_node_id,
            downstream_node_id
        );

        let (rule_data, new_link_data) = link_ends_around_insert(graph, &plan, node_id);

        let mut rules_changed = false;
        if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
            if unlearn_replaced_links(patchbay, &rule_data) {
                rules_changed = true;
            }
            if learn_inserted_links(patchbay, &new_link_data) {
                rules_changed = true;
            }
        }

        if rules_changed {
            save_rules(self.rust().patchbay.as_ref());
        }

        self.as_mut().rust_mut().links_dirty = true;
        if self.rust().links_dirty_since.is_none() {
            self.as_mut().rust_mut().links_dirty_since = Some(Instant::now());
        }
    }

    fn link_insert_send_rewiring(&self, plan: &InsertPlan) {
        if let Some(ref tx) = self.rust().cmd_tx {
            for lid in &plan.links_to_remove {
                let _ = tx.send(PwCommand::Disconnect { link_id: *lid });
            }
            for (output_port_id, input_port_id) in plan.new_connections() {
                let _ = tx.send(PwCommand::Connect { output_port_id, input_port_id });
            }
        }
    }
}

fn link_ends_around_insert(
    graph: &GraphState,
    plan: &InsertPlan,
    node_id: u32,
) -> (Vec<ReplacedLinkEnds>, Vec<NewLinkData>) {
    let upstream_node_id = plan.upstream_node_id;
    let downstream_node_id = plan.downstream_node_id;
    let mut rule_data: Vec<(Node, Node, Port, Port)> = Vec::new();
    let mut new_link_data: Vec<NewLinkData> = Vec::new();

    for r in &plan.rewires {
        if let (Some(source_node), Some(target_node), Some(out_port), Some(in_port)) = (
            graph.get_node(upstream_node_id),
            graph.get_node(downstream_node_id),
            graph.get_port(r.upstream_out),
            graph.get_port(r.downstream_in),
        ) {
            rule_data.push((source_node, target_node, out_port, in_port));
        }

        if let (Some(up_node), Some(ins_node), Some(up_port), Some(ins_in_port)) = (
            graph.get_node(upstream_node_id),
            graph.get_node(node_id),
            graph.get_port(r.upstream_out),
            graph.get_port(r.plugin_in),
        ) && let (Some(ins_node2), Some(dn_node), Some(ins_out_port), Some(dn_port)) = (
            graph.get_node(node_id),
            graph.get_node(downstream_node_id),
            graph.get_port(r.plugin_out),
            graph.get_port(r.downstream_in),
        ) {
            new_link_data.push((
                up_node,
                ins_node,
                up_port,
                ins_in_port,
                ins_node2,
                dn_node,
                ins_out_port,
                dn_port,
            ));
        }
    }
    (rule_data, new_link_data)
}

fn unlearn_replaced_links(
    patchbay: &mut PatchbayManager,
    rule_data: &[ReplacedLinkEnds],
) -> bool {
    let mut rules_changed = false;
    for (source_node, target_node, out_port, in_port) in rule_data {
        if patchbay.unlearn_from_link(source_node, target_node, out_port, in_port) {
            log::info!(
                "insert_node_on_link: unlearned rule {}:{} -> {}:{}",
                source_node.display_name(),
                out_port.name,
                target_node.display_name(),
                in_port.name,
            );
            rules_changed = true;
        }
    }
    rules_changed
}

fn learn_inserted_links(
    patchbay: &mut PatchbayManager,
    new_link_data: &[NewLinkData],
) -> bool {
    let mut rules_changed = false;
    for (
        up_node,
        ins_node,
        up_port,
        ins_in_port,
        ins_node2,
        dn_node,
        ins_out_port,
        dn_port,
    ) in new_link_data
    {
        if patchbay.learn_from_link(up_node, ins_node, up_port, ins_in_port) {
            log::info!(
                "insert_node_on_link: learned rule {}:{} -> {}:{}",
                up_node.display_name(),
                up_port.name,
                ins_node.display_name(),
                ins_in_port.name,
            );
            rules_changed = true;
        }
        if patchbay.learn_from_link(ins_node2, dn_node, ins_out_port, dn_port) {
            log::info!(
                "insert_node_on_link: learned rule {}:{} -> {}:{}",
                ins_node2.display_name(),
                ins_out_port.name,
                dn_node.display_name(),
                dn_port.name,
            );
            rules_changed = true;
        }
    }
    rules_changed
}

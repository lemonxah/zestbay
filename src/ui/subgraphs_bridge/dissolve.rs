use super::*;

impl qobject::AppController {
    pub fn ungroup_subgraph(mut self: Pin<&mut Self>, subgraph_id: QString) {
        let id = subgraph_id.to_string();
        let Some(def) = self.rust().subgraphs.find(&id).cloned() else { return };
        let Some(graph) = self.rust().graph.clone() else { return };
        log::info!("Ungrouping subgraph '{}'", def.name);

        let nodes = graph.get_all_nodes();
        let edges = Subgraphs::edges(&nodes, &id).all();
        let links: Vec<NamedLink> = sgui::named_links_touching(&graph, &edges).into_iter().map(|(_, l)| l).collect();
        let direct = sg::plan_ungroup(&def, &links);

        let (targets, sources) = ungrouping_endpoint_maps(&def, &links);
        self.as_mut().remap_rules_with(&targets, &sources, &HashSet::new());

        for (key, _) in def.node_specs() {
            self.send_owned(key, None);
        }
        for name in sg::edge_node_names(&def) {
            self.as_mut().forget_plugin_links(&name);
        }
        self.as_mut().rust_mut().subgraphs.dissolve(&id);
        self.persist_subgraphs();
        if def.bypassed || def.off {
            self.sync_subgraph_switches();
        }
        self.as_mut().queue_links(&direct);
        self.as_mut().subgraphs_changed();
        self.as_mut().graph_changed();
    }

    pub fn delete_subgraph(mut self: Pin<&mut Self>, subgraph_id: QString) {
        let id = subgraph_id.to_string();
        let removed = self.as_mut().rust_mut().subgraphs.remove_tree(&id);
        let Some(def) = removed.iter().find(|d| d.id == id) else { return };
        let members: Vec<&String> = removed.iter().flat_map(|d| d.members.iter()).collect();
        log::info!(
            "Deleting subgraph '{}' with {} plugins and {} nested subgraphs",
            def.name,
            members.len(),
            removed.len() - 1
        );
        let instances: Vec<u64> = members
            .iter()
            .filter_map(|m| self.rust().plugin_manager.as_ref()?.instance_id_for_stable_id(m))
            .collect();
        if let Some(ref tx) = self.rust().cmd_tx {
            for instance_id in instances {
                let _ = tx.send(PwCommand::RemovePlugin { instance_id });
            }
        }
        for gone in &removed {
            for (key, _) in gone.node_specs() {
                self.send_owned(key, None);
            }
            for name in sg::edge_node_names(gone) {
                self.as_mut().forget_plugin_links(&name);
            }
        }
        self.persist_subgraphs();
        self.as_mut().subgraphs_changed();
        self.as_mut().graph_changed();
    }
}

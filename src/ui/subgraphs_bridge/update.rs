use super::*;

impl qobject::AppController {
    pub fn update_subgraph(mut self: Pin<&mut Self>, subgraph_id: QString, config_json: QString) {
        let id = subgraph_id.to_string();
        let cfg: serde_json::Value = serde_json::from_str(&config_json.to_string()).unwrap_or_default();
        let Some(old) = self.rust().subgraphs.find(&id).cloned() else { return };
        let Some(graph) = self.rust().graph.clone() else { return };

        let new = self.subgraph_def_with_config(&old, &cfg);
        if new == old {
            return;
        }
        log::info!("Updating subgraph '{}'", new.name);

        let nodes = graph.get_all_nodes();
        let edges = Subgraphs::edges(&nodes, &id).all();
        let pairs: HashMap<PlanEnd, PlanEnd> = sg::edge_endpoint_map(&old, &new).into_iter().collect();
        let old_names = sg::edge_node_names(&old);
        let map_end = |e: &PlanEnd| -> Option<PlanEnd> {
            if old_names.contains(&e.node) { pairs.get(e).cloned() } else { Some(e.clone()) }
        };
        let carried: Vec<NamedLink> = sgui::named_links_touching(&graph, &edges)
            .into_iter()
            .filter_map(|(_, l)| Some(NamedLink { out: map_end(&l.out)?, inp: map_end(&l.inp)? }))
            .collect();

        let rules_map = updated_endpoint_map(&old, &new, &pairs);
        self.as_mut().remap_rules_with(&rules_map, &rules_map, &HashSet::new());

        for name in &old_names {
            self.as_mut().forget_plugin_links(name);
        }
        if let Some(def) = self.as_mut().rust_mut().subgraphs.find_mut(&id) {
            *def = new.clone();
        }
        self.as_mut().sync_subgraph_nodes(&new);
        self.persist_subgraphs();
        self.as_mut().queue_links(&carried);
        self.as_mut().subgraphs_changed();
        self.as_mut().graph_changed();
    }
}

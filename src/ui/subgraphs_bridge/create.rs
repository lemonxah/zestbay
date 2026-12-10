use super::*;

impl qobject::AppController {
    pub(super) fn fresh_subgraph_id(&self, pending: &[SubgraphDef]) -> String {
        let base = sg::new_id("sg");
        let used = |id: &str| self.rust().subgraphs.find(id).is_some() || pending.iter().any(|d| d.id == id);
        if !used(&base) {
            return base;
        }
        (2..).map(|i| format!("{base}-{i}")).find(|id| !used(id)).unwrap_or(base)
    }

    fn groupable_plugins(&self, ids: &[u32]) -> Vec<(u32, String, String)> {
        let Some(mgr) = self.rust().plugin_manager.as_ref() else { return Vec::new() };
        let sgs = &self.rust().subgraphs;
        let mut out: Vec<(u32, String, String)> = mgr
            .active_instances()
            .values()
            .filter_map(|i| {
                let node = i.pw_node_id?;
                let owner = sgs.owner_of(&i.stable_id).map(|d| d.id.as_str());
                (ids.contains(&node) && owner == sgs.view.as_deref())
                    .then(|| (node, i.stable_id.clone(), i.display_name.clone()))
            })
            .collect();
        out.sort_by_key(|(n, ..)| *n);
        out
    }

    pub(super) fn subgraph_names(&self, except: Option<&str>) -> Vec<String> {
        self.rust()
            .subgraphs
            .defs
            .iter()
            .filter(|d| Some(d.id.as_str()) != except)
            .map(|d| d.name.clone())
            .collect()
    }

    pub fn infer_subgraph_io(self: Pin<&mut Self>, node_ids_json: QString) -> QString {
        let ids: Vec<u32> = serde_json::from_str(&node_ids_json.to_string()).unwrap_or_default();
        let plugins = self.groupable_plugins(&ids);
        let Some(graph) = self.rust().graph.clone() else { return QString::from("{}") };
        let set: HashSet<u32> = plugins.iter().map(|(n, ..)| *n).collect();
        let io = sg::infer_io(&sgui::plan_links(&graph, &set));
        let name = sg::unique_name("Chain", &self.subgraph_names(None));
        QString::from(&serde_json::json!({
            "plugins": plugins.len(),
            "pluginNames": plugins.iter().map(|(.., n)| n).collect::<Vec<_>>(),
            "name": name,
            "inputs": io.inputs,
            "outputs": io.outputs,
            "midiIn": io.midi_in,
            "midiOut": io.midi_out,
        }).to_string())
    }

    pub fn create_subgraph(mut self: Pin<&mut Self>, node_ids_json: QString, config_json: QString) -> QString {
        let ids: Vec<u32> = serde_json::from_str(&node_ids_json.to_string()).unwrap_or_default();
        let cfg: serde_json::Value = serde_json::from_str(&config_json.to_string()).unwrap_or_default();
        let plugins = self.groupable_plugins(&ids);
        let Some(graph) = self.rust().graph.clone() else { return QString::default() };
        if plugins.is_empty() && !ids.is_empty() {
            log::warn!("create_subgraph: no plugins to group among {:?}", ids);
            return QString::default();
        }

        let def = self.subgraph_def_from_config(&cfg, &plugins);
        log::info!(
            "Creating subgraph '{}' from {} plugins{}",
            def.name,
            plugins.len(),
            def.parent.as_ref().map(|p| format!(" inside {p}")).unwrap_or_default()
        );

        let set: HashSet<u32> = plugins.iter().map(|(n, ..)| *n).collect();
        let plan = sg::plan_group(&def, &sgui::plan_links(&graph, &set));

        let member_names: HashSet<String> = plugins.iter().map(|(.., n)| n.clone()).collect();
        let (targets, sources) = grouping_endpoint_maps(&def, &plan, &member_names);
        self.as_mut().remap_rules_with(&targets, &sources, &member_names);

        self.as_mut().sync_subgraph_nodes(&def);
        let id = def.id.clone();
        self.as_mut().rust_mut().subgraphs.adopt(def);
        self.persist_subgraphs();
        self.as_mut().queue_links(&plan.connects);
        let disconnects: Vec<(u32, u32)> = plan
            .disconnects
            .iter()
            .filter_map(|id| graph.get_link(*id))
            .map(|l| (l.output_port_id, l.input_port_id))
            .collect();
        if !plan.connects.is_empty() || !disconnects.is_empty() {
            self.as_mut().rust_mut().subgraphs.jobs.push(sgui::Job {
                connects: plan.connects,
                disconnects,
                remove_keys: Vec::new(),
                started: Instant::now(),
            });
        }
        self.as_mut().subgraphs_changed();
        self.as_mut().graph_changed();
        QString::from(&id)
    }
}

use super::*;

impl qobject::AppController {
    pub(in crate::ui::qobject_bridge) fn member_nodes(&self) -> HashMap<String, u32> {
        self.rust()
            .plugin_manager
            .as_ref()
            .map(|mgr| {
                mgr.active_instances()
                    .values()
                    .filter_map(|i| i.pw_node_id.map(|n| (i.stable_id.clone(), n)))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(in crate::ui::qobject_bridge) fn view_node_for(&self, port_id: u32, real_node: u32) -> Option<u32> {
        let vm = &self.rust().subgraphs.vm;
        if let Some(&v) = vm.port_owner.get(&port_id) {
            return Some(v);
        }
        if !vm.visible_real.contains(&real_node) {
            return None;
        }
        Some(
            self.rust()
                .bridge_split
                .resolve_port_virtual_node(port_id)
                .unwrap_or(real_node),
        )
    }

    pub(in crate::ui::qobject_bridge) fn is_nested_edge(&self, node: &Node) -> bool {
        node.subgraph.as_ref().is_some_and(|t| self.rust().subgraphs.is_nested(&t.id))
    }

    pub fn get_subgraph_view(mut self: Pin<&mut Self>) -> QString {
        let sgs = &self.rust().subgraphs;
        if sgs.view.as_deref().is_some_and(|v| sgs.find(v).is_none()) {
            self.as_mut().rust_mut().subgraphs.view = None;
        }
        QString::from(&self.rust().subgraphs.view.clone().unwrap_or_default())
    }

    pub fn set_subgraph_view(mut self: Pin<&mut Self>, subgraph_id: QString) {
        let id = subgraph_id.to_string();
        let view = (!id.is_empty() && self.rust().subgraphs.find(&id).is_some()).then_some(id);
        if self.rust().subgraphs.view == view {
            return;
        }
        log::info!("Graph view: {}", view.as_deref().unwrap_or("main"));
        self.as_mut().rust_mut().subgraphs.view = view;
        self.as_mut().graph_changed();
    }

    pub fn save_subgraph_view_state(mut self: Pin<&mut Self>, subgraph_id: QString, json: QString) {
        let id = subgraph_id.to_string();
        let value: serde_json::Value = serde_json::from_str(&json.to_string()).unwrap_or_default();
        if let Some(def) = self.as_mut().rust_mut().subgraphs.find_mut(&id) {
            def.view = value;
        }
        self.persist_subgraphs();
    }
}

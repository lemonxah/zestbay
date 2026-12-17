use super::*;

impl qobject::AppController {
    pub(in crate::ui::qobject_bridge) fn view_nodes_json(&self) -> Vec<serde_json::Value> {
        let sgs = &self.rust().subgraphs;
        let members = self.member_nodes();
        let mut ids: Vec<&u32> = sgs.vm.nodes.keys().collect();
        ids.sort();
        ids.into_iter()
            .filter_map(|vid| {
                let vn = &sgs.vm.nodes[vid];
                let def = sgs.find(&vn.subgraph)?;
                let (count, missing, nested) = match vn.kind {
                    ViewNodeKind::Card => {
                        let all = sgs.tree_members(&def.id);
                        let missing = all.iter().filter(|m| !members.contains_key(*m)).count();
                        (all.len(), missing, sgs.subtree(&def.id).len() - 1)
                    }
                    _ => (
                        def.members.len(),
                        def.members.iter().filter(|m| !members.contains_key(*m)).count(),
                        sgs.children(Some(&def.id)).len(),
                    ),
                };
                let (name, type_str, key) = match vn.kind {
                    ViewNodeKind::Card => (def.name.clone(), "Subgraph", format!("Subgraph:{}", def.id)),
                    ViewNodeKind::Input => ("Input".to_string(), "SubgraphInput", format!("SubgraphIn:{}", def.id)),
                    ViewNodeKind::Output => ("Output".to_string(), "SubgraphOutput", format!("SubgraphOut:{}", def.id)),
                };
                Some(serde_json::json!({
                    "id": vid,
                    "name": name,
                    "type": type_str,
                    "mediaType": "Audio",
                    "isVirtual": false,
                    "isJack": false,
                    "layoutKey": key,
                    "ready": true,
                    "subgraphId": def.id,
                    "subgraphName": def.name,
                    "memberCount": count,
                    "missing": missing,
                    "nestedCount": nested,
                    "inputs": def.inputs,
                    "outputs": def.outputs,
                    "asSink": def.as_sink,
                    "asSource": def.as_source,
                    "bypassed": def.bypassed,
                    "subgraphBypassed": sgs.bypassed_above(&def.id),
                    "off": def.off,
                    "subgraphOff": sgs.off_above(&def.id),
                }))
            })
            .collect()
    }

    pub fn get_subgraphs_json(self: Pin<&mut Self>) -> QString {
        let members = self.member_nodes();
        let names: HashMap<String, String> = self
            .rust()
            .plugin_manager
            .as_ref()
            .map(|mgr| {
                mgr.active_instances()
                    .values()
                    .map(|i| (i.stable_id.clone(), i.display_name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let sgs = &self.rust().subgraphs;
        let list: Vec<serde_json::Value> = sgs
            .defs
            .iter()
            .map(|d| {
                serde_json::json!({
                    "id": d.id,
                    "name": d.name,
                    "parent": d.parent.clone().unwrap_or_default(),
                    "inputs": d.inputs,
                    "outputs": d.outputs,
                    "midiIn": d.midi_in,
                    "midiOut": d.midi_out,
                    "asSink": d.as_sink,
                    "asSource": d.as_source,
                    "bypassed": d.bypassed,
                    "off": d.off,
                    "memberCount": d.members.len(),
                    "missing": d.members.iter().filter(|m| !members.contains_key(*m)).count(),
                    "totalPlugins": sgs.tree_members(&d.id).len(),
                    "nestedCount": sgs.subtree(&d.id).len() - 1,
                    "plugins": d.members.iter().filter_map(|m| names.get(m)).collect::<Vec<_>>(),
                    "view": d.view,
                })
            })
            .collect();
        QString::from(&serde_json::json!({
            "current": sgs.view.clone().unwrap_or_default(),
            "subgraphs": list,
        }).to_string())
    }
}

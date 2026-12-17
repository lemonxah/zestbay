use super::*;

impl qobject::AppController {
    pub(in crate::ui::qobject_bridge) fn effective_bypass(&self, instance_id: u64) -> bool {
        self.rust()
            .plugin_manager
            .as_ref()
            .and_then(|mgr| mgr.get_instance(instance_id))
            .is_some_and(|info| info.bypassed || self.rust().subgraphs.bypasses(&info.stable_id))
    }

    pub(in crate::ui::qobject_bridge) fn effective_enabled(&self, instance_id: u64) -> bool {
        self.rust()
            .plugin_manager
            .as_ref()
            .and_then(|mgr| mgr.get_instance(instance_id))
            .is_some_and(|info| info.enabled && !self.rust().subgraphs.stops(&info.stable_id))
    }

    pub(in crate::ui::qobject_bridge) fn sync_subgraph_switches(&self) {
        let (Some(tx), Some(mgr)) = (self.rust().cmd_tx.as_ref(), self.rust().plugin_manager.as_ref()) else {
            return;
        };
        let sgs = &self.rust().subgraphs;
        for (instance_id, info) in mgr.active_instances() {
            let _ = tx.send(PwCommand::SetPluginBypass {
                instance_id: *instance_id,
                bypassed: info.bypassed || sgs.bypasses(&info.stable_id),
            });
            let _ = tx.send(PwCommand::SetPluginEnabled {
                instance_id: *instance_id,
                enabled: info.enabled && !sgs.stops(&info.stable_id),
            });
        }
    }

    pub fn set_subgraph_bypass(mut self: Pin<&mut Self>, subgraph_id: QString, bypassed: bool) {
        let id = subgraph_id.to_string();
        {
            let mut rust = self.as_mut().rust_mut();
            let Some(def) = rust.subgraphs.find_mut(&id) else { return };
            if def.bypassed == bypassed {
                return;
            }
            def.bypassed = bypassed;
            log::info!("Subgraph '{}' {}", def.name, if bypassed { "bypassed" } else { "no longer bypassed" });
        }
        self.persist_subgraphs();
        self.sync_subgraph_switches();
        self.as_mut().subgraphs_changed();
        self.as_mut().graph_changed();
    }

    pub fn set_subgraph_off(mut self: Pin<&mut Self>, subgraph_id: QString, off: bool) {
        let id = subgraph_id.to_string();
        {
            let mut rust = self.as_mut().rust_mut();
            let Some(def) = rust.subgraphs.find_mut(&id) else { return };
            if def.off == off {
                return;
            }
            def.off = off;
            log::info!("Subgraph '{}' switched {}", def.name, if off { "off" } else { "on" });
        }
        self.persist_subgraphs();
        self.sync_subgraph_switches();
        self.as_mut().subgraphs_changed();
        self.as_mut().graph_changed();
    }
}

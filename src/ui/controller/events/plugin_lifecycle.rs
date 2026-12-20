use super::*;

impl AppController {
    pub(super) fn handle_plugin_added(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        pw_node_id: u32,
        display_name: String,
        tick: &mut EventTick,
    ) {
        tick.changed = true;
        log::info!(
            "LV2 plugin added: instance={} pw_node={} name={}",
            instance_id,
            pw_node_id,
            display_name
        );
        let re_added = self.as_mut().note_plugin_return(instance_id);
        self.as_mut().mark_plugin_running(instance_id, pw_node_id);
        self.label_plugin_node(instance_id, pw_node_id);
        self.as_mut()
            .rust_mut()
            .forgotten_link_nodes
            .remove(&display_name);

        if !re_added {
            self.resend_saved_plugin_values(instance_id);
        }

        self.as_mut().finish_restore_of(instance_id);
    }

    fn note_plugin_return(mut self: Pin<&mut Self>, instance_id: u64) -> bool {
        let reconnected = self
            .as_mut()
            .rust_mut()
            .reconnect_instances
            .remove(&instance_id);
        let re_added = reconnected
            || self
                .rust()
                .plugin_manager
                .as_ref()
                .and_then(|mgr| mgr.get_instance(instance_id))
                .is_some_and(|info| info.pw_node_id.is_some());
        if re_added {
            log::info!(
                "Plugin instance {} re-added (reconnect/reload)",
                instance_id
            );
            self.as_mut()
                .suppress_link_persist(LINK_SETTLE_AFTER_RECONNECT);
        }
        re_added
    }

    fn mark_plugin_running(mut self: Pin<&mut Self>, instance_id: u64, pw_node_id: u32) {
        if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager {
            mgr.set_instance_pw_node_id(instance_id, pw_node_id);
            if let Some(info) = mgr.get_instance_mut(instance_id) {
                info.active = true;
                if info.run_state != crate::plugin::PluginRunState::Held {
                    info.run_state = crate::plugin::PluginRunState::Running;
                }
            }
        }
    }

    fn label_plugin_node(&self, instance_id: u64, pw_node_id: u32) {
        if pw_node_id != 0
            && pw_node_id != u32::MAX
            && let Some(ref graph) = self.rust().graph
        {
            graph.set_node_type(pw_node_id, NodeType::Plugin);
            if let Some(name) = self
                .rust()
                .plugin_manager
                .as_ref()
                .and_then(|mgr| mgr.get_instance(instance_id))
                .map(|info| info.display_name.clone())
            {
                graph.set_node_description(pw_node_id, &name);
            }
        }
    }

    fn resend_saved_plugin_values(&self, instance_id: u64) {
        if !self.effective_enabled(instance_id)
            && let Some(ref tx) = self.rust().cmd_tx
        {
            let _ = tx.send(PwCommand::SetPluginEnabled { instance_id, enabled: false });
        }
        let bypassed = self.effective_bypass(instance_id);
        if let Some(ref mgr) = self.rust().plugin_manager
            && let Some(info) = mgr.get_instance(instance_id)
            && (!info.parameters.is_empty() || bypassed)
            && let Some(ref tx) = self.rust().cmd_tx
        {
            for param in &info.parameters {
                let _ = tx.send(PwCommand::SetPluginParameter {
                    instance_id,
                    port_index: param.port_index,
                    value: param.value,
                });
            }
            if bypassed {
                let _ = tx.send(PwCommand::SetPluginBypass {
                    instance_id,
                    bypassed: true,
                });
            }
            log::info!(
                "Restored {} params + bypass={} for instance {}",
                info.parameters.len(),
                bypassed,
                instance_id
            );
        }
    }

    pub(super) fn handle_plugin_removed(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        tick: &mut EventTick,
    ) {
        self.as_mut()
            .rust_mut()
            .reconnect_instances
            .remove(&instance_id);
        let known = self
            .rust()
            .plugin_manager
            .as_ref()
            .is_some_and(|mgr| mgr.get_instance(instance_id).is_some());
        if !known {
            log::debug!("Plugin instance {} was already forgotten", instance_id);
            return;
        }
        tick.changed = true;
        log::info!("LV2 plugin removed: instance={}", instance_id);
        let removed_sid = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|mgr| mgr.get_instance(instance_id))
            .map(|info| info.stable_id.clone());
        if let Some(sid) = removed_sid {
            self.as_mut().drop_subgraph_member(&sid);
            self.as_mut().drop_plugin_key_bindings(&sid);
        }
        let name = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|mgr| mgr.get_instance(instance_id))
            .map(|info| info.display_name.clone());
        if let Some(name) = name {
            self.as_mut().forget_plugin_links(&name);
        }
        if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager {
            mgr.remove_instance(instance_id);
        }
        self.as_mut().drop_plugin_midi_mappings(instance_id);
        persist_active_plugins(self.rust().plugin_manager.as_ref());
        self.as_mut().mark_links_dirty();
    }

    pub(super) fn handle_plugin_skipped(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        tick: &mut EventTick,
    ) {
        tick.changed = true;
        self.as_mut()
            .rust_mut()
            .reconnect_instances
            .remove(&instance_id);
        log::warn!("Plugin instance {} skipped for this session", instance_id);
        if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager
            && let Some(info) = mgr.get_instance_mut(instance_id)
        {
            info.active = false;
            info.pw_node_id = None;
        }
        self.as_mut().finish_restore_of(instance_id);
    }

    pub(super) fn handle_plugin_states_done(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().state_request_sent_at = None;
        persist_active_plugins(self.rust().plugin_manager.as_ref());
        self.plugin_states_answered();
    }

    pub(super) fn handle_plugin_state_saved(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        lv2_state: Vec<crate::lv2::state::StateEntry>,
        blob: Option<Vec<u8>>,
    ) {
        self.as_mut()
            .apply_plugin_state(instance_id, lv2_state, blob);
    }
}

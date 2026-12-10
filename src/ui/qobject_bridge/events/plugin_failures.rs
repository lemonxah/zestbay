use super::*;

impl qobject::AppController {
    pub(super) fn handle_plugin_died(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        reason: String,
        will_restart: bool,
        held: bool,
        tick: &mut EventTick,
    ) {
        tick.changed = true;
        let died = self.as_mut().rust_mut().plugin_manager.as_mut().and_then(|mgr| {
            let info = mgr.get_instance_mut(instance_id)?;
            let was_held = info.run_state == crate::plugin::PluginRunState::Held;
            info.pw_node_id = None;
            info.run_state = match (will_restart, held) {
                (true, true) => crate::plugin::PluginRunState::Held,
                (true, false) => crate::plugin::PluginRunState::Restarting,
                (false, _) => crate::plugin::PluginRunState::Stopped,
            };
            Some((info.stable_id.clone(), info.display_name.clone(), was_held))
        });
        if !will_restart {
            self.as_mut()
                .rust_mut()
                .reconnect_instances
                .remove(&instance_id);
            self.as_mut().finish_restore_of(instance_id);
        }
        if let Some((stable_id, name, was_held)) = died {
            let around = self.rust().prefs.plugin_recovery != "silent"
                && self.rust().patchbay.as_ref().is_some_and(|p| p.enabled);
            self.as_mut().rust_mut().rules_apply_pending = true;
            self.as_mut().sync_tray_plugins();
            self.as_mut().plugin_died(
                QString::from(&stable_id),
                QString::from(&name),
                QString::from(&reason),
                QString::from(died_outcome(will_restart, held, was_held, around)),
            );
        }
    }

    pub(super) fn handle_plugin_error(
        mut self: Pin<&mut Self>,
        instance_id: Option<u64>,
        message: String,
        fatal: bool,
        tick: &mut EventTick,
    ) {
        log::error!(
            "LV2 plugin error: instance={:?} fatal={} msg={}",
            instance_id,
            fatal,
            message
        );

        if let Some(id) = instance_id {
            let plugin_name = self
                .rust()
                .plugin_manager
                .as_ref()
                .and_then(|mgr| mgr.get_instance(id))
                .map(|info| info.display_name.clone());

            if fatal {
                tick.changed = true;
                if let Some(ref name) = plugin_name {
                    self.as_mut().forget_plugin_links(name);
                }
                let sid = self
                    .rust()
                    .plugin_manager
                    .as_ref()
                    .and_then(|mgr| mgr.get_instance(id))
                    .map(|info| info.stable_id.clone());
                if let Some(sid) = sid {
                    self.as_mut().drop_subgraph_member(&sid);
                }
                if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager {
                    mgr.remove_instance(id);
                }
                self.as_mut().drop_plugin_midi_mappings(id);
                persist_active_plugins(self.rust().plugin_manager.as_ref());
                self.as_mut().finish_restore_of(id);
            }

            tick.errors.push(match (plugin_name, fatal) {
                (Some(name), true) => {
                    format!("Plugin \"{}\" failed to load: {}", name, message)
                }
                (Some(name), false) => format!("Plugin \"{}\": {}", name, message),
                (None, true) => format!("Plugin failed to load: {}", message),
                (None, false) => message,
            });
        } else {
            tick.errors.push(message);
        }
    }
}

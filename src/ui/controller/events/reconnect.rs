use super::*;

impl AppController {
    pub(in crate::ui::controller) fn begin_pipewire_reconnect(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().pw_reconnecting = true;
        if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
            patchbay.expect_midi_to_return();
        }
        let lost: Vec<u64> = self
            .rust()
            .plugin_manager
            .iter()
            .flat_map(|mgr| mgr.active_instances().values())
            .filter(|info| info.pw_node_id.is_some())
            .map(|info| info.id)
            .collect();
        if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager {
            for id in &lost {
                if let Some(info) = mgr.get_instance_mut(*id) {
                    info.pw_node_id = None;
                }
            }
        }
        let mut rust = self.as_mut().rust_mut();
        rust.reconnect_instances.extend(lost);
        rust.reconnect_deadline = None;
        for pending in rust.pending_links.iter_mut() {
            pending.connect_sent_at = None;
        }
        let remembered: Vec<SavedPluginLink> = rust
            .last_graph_links
            .iter()
            .filter(|l| !rust.pending_links.iter().any(|p| p.link == **l))
            .cloned()
            .collect();
        rust.pending_links
            .extend(remembered.into_iter().map(PendingLink::new));
    }

    pub(in crate::ui::controller) fn end_pipewire_reconnect(mut self: Pin<&mut Self>) {
        if !self.rust().pw_reconnecting {
            return;
        }
        log::info!(
            "PipeWire is back; waiting for {} plugin(s) to return",
            self.rust().reconnect_instances.len()
        );
        self.as_mut().suppress_link_persist(LINK_SETTLE_AFTER_RECONNECT);
        let waiting = self.rust().reconnect_instances.len();
        let mut rust = self.as_mut().rust_mut();
        rust.pw_reconnecting = false;
        rust.reconnect_deadline =
            (waiting > 0).then(|| Instant::now() + restore_safety_cap(waiting));
        for pending in rust.pending_links.iter_mut() {
            pending.connect_sent_at = None;
        }
        rust.last_state_autosave = Instant::now();
        rust.links_retry_due = true;
        rust.rules_apply_pending = true;
    }

    pub(in crate::ui::controller) fn give_up_on_lost_plugins(
        mut self: Pin<&mut Self>,
    ) -> Vec<String> {
        let lost: Vec<u64> = self
            .as_mut()
            .rust_mut()
            .reconnect_instances
            .drain()
            .collect();
        self.as_mut().rust_mut().reconnect_deadline = None;
        let mut names = Vec::new();
        if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager {
            for id in lost {
                if let Some(info) = mgr.get_instance_mut(id)
                    && info.pw_node_id.is_none()
                {
                    info.run_state = crate::plugin::PluginRunState::Stopped;
                    names.push(info.display_name.clone());
                }
            }
        }
        names.sort();
        self.as_mut().rust_mut().rules_apply_pending = true;
        names
    }

    pub(super) fn handle_pipewire_error(
        mut self: Pin<&mut Self>,
        msg: String,
        tick: &mut EventTick,
    ) {
        log::error!("PipeWire error: {}", msg);
        if msg.contains("reconnecting to PipeWire") {
            self.as_mut().begin_pipewire_reconnect();
        }
        if !tick.errors.contains(&msg) {
            tick.errors.push(msg);
        }
    }

    pub(super) fn give_up_on_overdue_reconnect(mut self: Pin<&mut Self>, tick: &mut EventTick) {
        if !self.rust().pw_reconnecting
            && self
                .rust()
                .reconnect_deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
        {
            let names = self.as_mut().give_up_on_lost_plugins();
            if !names.is_empty() {
                tick.changed = true;
                log::error!(
                    "Plugins that did not return after PipeWire restarted: {}",
                    names.join(", ")
                );
                tick.errors.push(lost_plugins_message(&names));
            }
        }
    }

    pub(super) fn abandon_overdue_restore(mut self: Pin<&mut Self>) {
        if !self.rust().plugins_scanning
            && !self.rust().restore_instance_ids.is_empty()
            && let Some(started) = self.rust().restore_started_at
        {
            let cap = restore_safety_cap(self.rust().restore_batch_size);
            if started.elapsed() > cap {
                let remaining = self.rust().restore_instance_ids.len();
                log::error!(
                    "Plugin restore timed out after {}s with {} plugin(s) still pending. \
                     Clearing restore state.",
                    cap.as_secs(),
                    remaining,
                );
                self.as_mut().rust_mut().restore_instance_ids.clear();
                self.as_mut().rust_mut().restore_started_at = None;
                self.as_mut().rust_mut().links_retry_due = true;
                self.as_mut().finish_plugin_startup();
            }
        }
    }
}

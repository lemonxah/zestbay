use super::*;

impl qobject::AppController {
    pub(super) fn note_graph_counter(mut self: Pin<&mut Self>, tick: &mut EventTick) {
        if let Some(ref graph) = self.rust().graph {
            let current = graph.change_counter();
            let last = self.rust().last_change_counter;
            if current != last {
                tick.changed = true;
                self.as_mut().rust_mut().last_change_counter = current;
            }
        }
    }

    pub(super) fn schedule_work_after_changes(mut self: Pin<&mut Self>, tick: &EventTick) {
        if tick.changed {
            self.as_mut().rust_mut().last_change_time = Some(Instant::now());
            self.as_mut().rust_mut().rules_apply_pending = true;
            self.as_mut().rust_mut().links_retry_due = true;
            self.as_mut().revive_dormant_midi_mappings();
        }

        if tick.link_changed && self.rust().restore_instance_ids.is_empty() {
            self.as_mut().mark_links_dirty();
        }
    }

    pub(super) fn publish_graph_changes(mut self: Pin<&mut Self>, tick: &EventTick) {
        if tick.changed {
            self.as_mut().refresh_cache();
            self.as_mut().sync_tray_plugins();
            self.as_mut().graph_changed();
        }
    }
}

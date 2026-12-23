use super::*;

impl AppController {
    pub(super) fn apply_rules_when_settled(mut self: Pin<&mut Self>, rule_settle_ms: u64) {
        let should_apply = {
            let pending = self.rust().rules_apply_pending;
            let patchbay_enabled = self
                .rust()
                .patchbay
                .as_ref()
                .map(|p| p.enabled)
                .unwrap_or(false);
            let settled = self
                .rust()
                .last_change_time
                .map(|t| t.elapsed() >= Duration::from_millis(rule_settle_ms))
                .unwrap_or(false);
            pending && patchbay_enabled && settled && !self.rust().pw_reconnecting
        };

        if should_apply {
            self.as_mut().rust_mut().rules_apply_pending = false;
            self.as_mut().refresh_meter_redirects();
            self.as_mut().refresh_midi_state();
            let commands = if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
                patchbay.scan()
            } else {
                Vec::new()
            };
            if !commands.is_empty() {
                log::info!("Auto-applying {} patchbay rule commands", commands.len());
                if let Some(ref tx) = self.rust().cmd_tx {
                    for cmd in commands {
                        let _ = tx.send(cmd);
                    }
                }
            }
            if self
                .rust()
                .patchbay
                .as_ref()
                .map(|p| p.rules_dirty)
                .unwrap_or(false)
            {
                if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
                    patchbay.rules_dirty = false;
                }
                save_rules(self.rust().patchbay.as_ref());
            }
        }
    }

    pub(super) fn retry_links_when_due(mut self: Pin<&mut Self>, rule_settle_ms: u64) {
        let should_retry_links = {
            let settled = self
                .rust()
                .last_change_time
                .map(|t| t.elapsed() >= Duration::from_millis(rule_settle_ms))
                .unwrap_or(false);
            let expired = self.rust().pending_links.iter().any(|p| {
                p.connect_sent_at
                    .is_some_and(|t| t.elapsed() >= LINK_CONNECT_GRACE)
            });
            self.rust().restore_instance_ids.is_empty()
                && !self.rust().pw_reconnecting
                && !self.rust().pending_links.is_empty()
                && ((self.rust().links_retry_due && settled) || expired)
        };
        if should_retry_links {
            self.as_mut().rust_mut().links_retry_due = false;
            self.as_mut().retry_pending_links();
        }
    }

    pub(super) fn advance_subgraph_work(mut self: Pin<&mut Self>) {
        if !self.rust().subgraphs.jobs.is_empty() {
            self.as_mut().process_subgraph_jobs();
        }
        if self
            .rust()
            .subgraphs
            .vdev_start_at
            .is_some_and(|t| Instant::now() >= t)
        {
            self.as_mut().start_virtual_devices();
        }
    }

    pub(super) fn persist_links_when_due(mut self: Pin<&mut Self>) {
        let links_persist_ms = self.rust().prefs.links_persist_ms;
        let should_persist_links = {
            self.rust().links_dirty
                && self
                    .rust()
                    .links_dirty_since
                    .map(|t| t.elapsed() >= Duration::from_millis(links_persist_ms))
                    .unwrap_or(false)
        };
        if should_persist_links && !self.links_persist_suppressed() {
            self.as_mut().rust_mut().links_dirty = false;
            self.as_mut().rust_mut().links_dirty_since = None;
            self.as_mut().persist_links_now();
        }
    }
}

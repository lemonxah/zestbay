use super::*;

impl Host {
    pub(super) fn tick(&self) {
        let now = Instant::now();
        if !self.isolated {
            self.poll_hw(now);
            self.guard_quantum(now);
            self.watch_clock(now);
        }
        self.tick_remote(now);

        self.drain_filter_events();
        self.report_param_changes(now);
        self.tick_latency(now);
        self.report_lsp_mixer_labels(now);
        self.release_lv2_zombies();
        self.check_sample_rates(now);

        let quick_ops: Vec<InternalOp> = self.take_quick_ops();
        for op in quick_ops {
            self.handle_op(op);
        }

        self.resolve_relinks(now);

        self.run_next_op(now);

        self.pump_plugin_hosts(now);

        if self.changes_pending.replace(false) {
            let _ = self.event_tx.send(PwEvent::BatchComplete);
        }
    }

    fn report_lsp_mixer_labels(&self, now: Instant) {
        if now.duration_since(self.last_label_report.get()) >= Duration::from_secs(1) {
            self.last_label_report.set(now);
            for (&instance_id, inst) in self.lv2_instances.borrow().iter() {
                if crate::lv2::atom_state::is_lsp_mixer(&inst.plugin_uri)
                    && let Some(lv2_state) = unsafe { inst.save_state() }
                {
                    let _ = self
                        .event_tx
                        .send(PwEvent::Plugin(PluginEvent::PluginStateSaved {
                            instance_id,
                            lv2_state,
                            blob: None,
                        }));
                }
            }
        }
    }
}

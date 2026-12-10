use super::*;

impl Host {
    pub(super) fn reload_parked(&self, instance_id: u64, now: Instant) {
        if self.silenced.borrow().contains(&instance_id) {
            return;
        }
        let allowed = self
            .restart_guards
            .borrow_mut()
            .entry(instance_id)
            .or_default()
            .allow(now);
        if !allowed {
            self.silenced.borrow_mut().insert(instance_id);
            let name = self
                .meta
                .borrow()
                .get(&instance_id)
                .map(|m| m.display_name.clone())
                .unwrap_or_default();
            log::error!(
                "'{}' (instance {}) keeps changing its audio layout after reloads; leaving it silenced",
                name,
                instance_id
            );
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginError {
                    instance_id: Some(instance_id),
                    message: "It keeps changing its audio layout right after being reloaded. \
                          It has been silenced; remove and re-add it to try again."
                        .to_string(),
                    fatal: false,
                }));
            return;
        }
        log::info!(
            "Instance {} needs a reload after a failed restart",
            instance_id
        );
        self.reload_plugin(instance_id, self.current_rate(), now);
    }

    pub(super) fn remember_lv2_state(&self, req: &AddRequest) {
        if !req.lv2_state.is_empty() {
            self.last_lv2_state
                .borrow_mut()
                .insert(req.instance_id, req.lv2_state.clone());
        }
    }

    pub(super) fn snapshot_plugin(&self, instance_id: u64) -> Option<AddRequest> {
        let meta = self.meta.borrow().get(&instance_id).cloned()?;
        let (lv2_state, plugin_state, params, bypassed) =
            if let Some(inst) = self.lv2_instances.borrow().get(&instance_id) {
                let state = self.lv2_state_or_last_good(instance_id, inst);
                let params = inst
                    .get_parameters()
                    .iter()
                    .map(|p| (p.port_index, p.value))
                    .collect();
                (state, None, params, inst.is_bypassed())
            } else if let Some(inst) = self.clap_instances.borrow().get(&instance_id) {
                let params = inst
                    .get_parameters()
                    .iter()
                    .map(|p| (p.port_index, p.value))
                    .collect();
                (Vec::new(), inst.get_state(), params, inst.is_bypassed())
            } else if let Some(inst) = self.vst3_instances.borrow().get(&instance_id) {
                let params = inst
                    .get_parameters()
                    .iter()
                    .map(|p| (p.port_index, p.value))
                    .collect();
                (Vec::new(), inst.get_state(), params, inst.is_bypassed())
            } else if let Some(inst) = self.vst2_instances.borrow().get(&instance_id) {
                let params = inst
                    .get_parameters()
                    .iter()
                    .map(|p| (p.port_index, p.value))
                    .collect();
                (Vec::new(), inst.get_state(), params, inst.is_bypassed())
            } else {
                let ladspa_instances = self.ladspa_instances.borrow();
                let inst = ladspa_instances.get(&instance_id)?;
                let params = inst
                    .get_parameters()
                    .iter()
                    .map(|p| (p.port_index, p.value))
                    .collect();
                (Vec::new(), None, params, inst.is_bypassed())
            };

        let enabled = self.plugin_enabled(instance_id);
        let hold = self.plugin_held(instance_id);
        Some(AddRequest {
            plugin_uri: meta.plugin_uri,
            instance_id,
            display_name: meta.display_name,
            format: meta.format,
            scan_info: meta.scan_info,
            stable_id: meta.stable_id,
            lv2_state,
            plugin_state,
            params,
            bypassed,
            enabled,
            hold,
            sample_rate: None,
        })
    }

    fn lv2_state_or_last_good(
        &self,
        instance_id: u64,
        inst: &crate::lv2::host::Lv2PluginInstance,
    ) -> Vec<StateEntry> {
        if inst.has_state_interface() {
            match unsafe { inst.save_state() } {
                Some(state) => {
                    self.last_lv2_state
                        .borrow_mut()
                        .insert(instance_id, state.clone());
                    state
                }
                None => {
                    log::warn!(
                        "LV2 state save failed for instance {}; keeping last good state",
                        instance_id
                    );
                    self.last_lv2_state
                        .borrow()
                        .get(&instance_id)
                        .cloned()
                        .unwrap_or_default()
                }
            }
        } else {
            Vec::new()
        }
    }

    pub(super) fn check_sample_rates(&self, now: Instant) {
        let mut mismatched: Vec<(u64, u32)> = Vec::new();
        let mut check = |id: u64, graph_rate: u32, instance_rate: f64| {
            if graph_rate == 0 {
                return;
            }
            self.live_rate.set(graph_rate);
            if instance_rate.round() as u32 != graph_rate {
                mismatched.push((id, graph_rate));
            }
        };
        for (id, f) in self.lv2_filters.borrow().iter() {
            if let Some(inst) = self.lv2_instances.borrow().get(id) {
                check(*id, f.graph_rate(), inst.sample_rate);
            }
        }
        for (id, f) in self.clap_filters.borrow().iter() {
            if let Some(inst) = self.clap_instances.borrow().get(id) {
                check(*id, f.graph_rate(), inst.sample_rate);
            }
        }
        for (id, f) in self.vst3_filters.borrow().iter() {
            if let Some(inst) = self.vst3_instances.borrow().get(id) {
                check(*id, f.graph_rate(), inst.sample_rate);
            }
        }
        for (id, f) in self.vst2_filters.borrow().iter() {
            if let Some(inst) = self.vst2_instances.borrow().get(id) {
                check(*id, f.graph_rate(), inst.sample_rate);
            }
        }
        for (id, f) in self.ladspa_filters.borrow().iter() {
            if let Some(inst) = self.ladspa_instances.borrow().get(id) {
                check(*id, f.graph_rate(), inst.sample_rate);
            }
        }

        for (id, rate) in mismatched {
            if let Some(last) = self.last_reload.borrow().get(&id)
                && now.duration_since(*last) < MIN_RELOAD_INTERVAL
            {
                continue;
            }
            self.last_reload.borrow_mut().insert(id, now);
            self.reload_plugin(id, rate, now);
        }
    }

    pub(super) fn reload_plugin(&self, instance_id: u64, rate: u32, now: Instant) {
        let Some(mut req) = self.snapshot_plugin(instance_id) else {
            return;
        };
        log::info!(
            "Reloading '{}' (instance {}) at {} Hz",
            req.display_name,
            instance_id,
            rate
        );
        req.sample_rate = Some(rate);
        let relinks = self.plugin_links(instance_id, true, now + RELINK_TIMEOUT_RELOAD);

        self.remove_plugin(instance_id);
        if self.add_plugin(&req) {
            self.remember_lv2_state(&req);
            self.relinks
                .borrow_mut()
                .extend(relinks.into_iter().map(|(_, r)| r));
        }
    }

    pub(super) fn reload_plugin_with_state(
        &self,
        instance_id: u64,
        lv2_state: Vec<crate::lv2::state::StateEntry>,
        params: Vec<(usize, f32)>,
    ) {
        let Some(mut req) = self.snapshot_plugin(instance_id) else {
            self.patch_queued_add(instance_id, |req| {
                req.lv2_state = lv2_state;
                for (port_index, value) in params {
                    upsert_param(&mut req.params, port_index, value);
                }
            });
            return;
        };
        log::info!(
            "Applying preset state to '{}' (instance {})",
            req.display_name,
            instance_id
        );
        req.lv2_state = lv2_state;
        for (port_index, value) in params {
            upsert_param(&mut req.params, port_index, value);
        }
        let relinks = self.plugin_links(instance_id, true, Instant::now() + RELINK_TIMEOUT_RELOAD);
        self.remove_plugin(instance_id);
        if self.add_plugin(&req) {
            self.remember_lv2_state(&req);
            self.relinks
                .borrow_mut()
                .extend(relinks.into_iter().map(|(_, r)| r));
        }
    }
}

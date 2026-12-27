use super::*;

mod instantiate;
mod outputs;
mod params;
mod settings;
mod ui;

pub(super) use params::*;

impl Host {
    pub(super) fn patch_queued_add(&self, instance_id: u64, f: impl FnOnce(&mut AddRequest)) {
        let mut ops = self.pending_ops.borrow_mut();
        let queued = ops.iter_mut().rev().find_map(|op| match op {
            InternalOp::AddPlugin(req) if req.instance_id == instance_id => Some(req),
            _ => None,
        });
        match queued {
            Some(req) => f(req),
            None => log::debug!("Instance {} is not loaded; command ignored", instance_id),
        }
    }

    pub(super) fn skip_plugin(&self, instance_id: u64, reason: &str) {
        let _ = self
            .event_tx
            .send(PwEvent::Plugin(PluginEvent::PluginSkipped { instance_id }));
        let _ = self
            .event_tx
            .send(PwEvent::Plugin(PluginEvent::PluginError {
                instance_id: Some(instance_id),
                message: format!(
                    "{}. It was skipped for this session; its saved settings are kept.",
                    reason
                ),
                fatal: false,
            }));
    }

    pub(super) fn pump_plugin_hosts(&self, now: Instant) {
        crate::clap::ui::idle();
        crate::vst3::ui::idle();
        crate::vst2::ui::idle();

        let mut parked: Vec<u64> = Vec::new();
        let clap: Vec<(u64, Rc<crate::clap::host::ClapPluginInstance>)> = self
            .clap_instances
            .borrow()
            .iter()
            .map(|(id, inst)| (*id, inst.clone()))
            .collect();
        for (id, i) in clap {
            i.idle();
            if i.needs_restart() {
                i.restart();
            }
            if i.is_parked() {
                parked.push(id);
            }
        }
        let vst3: Vec<(u64, Rc<crate::vst3::host::Vst3PluginInstance>)> = self
            .vst3_instances
            .borrow()
            .iter()
            .map(|(id, inst)| (*id, inst.clone()))
            .collect();
        for (id, i) in vst3 {
            i.idle();
            if i.needs_restart() {
                i.restart();
            }
            if i.is_parked() {
                parked.push(id);
            }
        }
        let vst2: Vec<(u64, Rc<crate::vst2::host::Vst2PluginInstance>)> = self
            .vst2_instances
            .borrow()
            .iter()
            .map(|(id, inst)| (*id, inst.clone()))
            .collect();
        for (id, i) in vst2 {
            i.idle();
            if i.needs_restart() {
                i.restart();
            }
            if i.is_parked() {
                parked.push(id);
            }
        }

        for id in parked {
            self.reload_parked(id, now);
        }
    }

    pub(super) fn release_lv2_zombies(&self) {
        if self.lv2_zombies.borrow().is_empty() {
            return;
        }
        let zombies = std::mem::take(&mut *self.lv2_zombies.borrow_mut());
        let (done, keep): (Vec<Lv2Zombie>, Vec<Lv2Zombie>) =
            zombies.into_iter().partition(|z| z.pending.is_done());
        self.lv2_zombies.borrow_mut().extend(keep);
        if !done.is_empty() {
            log::info!(
                "Freeing {} LV2 instance(s) whose UI has now closed",
                done.len()
            );
        }
        drop(done);
    }

    pub(super) fn drain_filter_events(&self) {
        for filter in self.lv2_filters.borrow().values() {
            filter.drain_events(&self.event_tx);
        }
        for filter in self.clap_filters.borrow().values() {
            filter.drain_events(&self.event_tx);
        }
        for filter in self.vst3_filters.borrow().values() {
            filter.drain_events(&self.event_tx);
        }
        for filter in self.vst2_filters.borrow().values() {
            filter.drain_events(&self.event_tx);
        }
        for filter in self.ladspa_filters.borrow().values() {
            filter.drain_events(&self.event_tx);
        }
    }

    pub(super) fn add_plugin(&self, req: &AddRequest) -> bool {
        let sr = req.sample_rate.unwrap_or_else(|| self.current_rate()) as f64;
        let error = self.try_instantiate(req, sr);
        if let Some(message) = error {
            log::error!(
                "{} plugin '{}' ({}): {}",
                req.format,
                req.display_name,
                req.plugin_uri,
                message
            );
            self.skip_plugin(req.instance_id, &message);
            return false;
        }

        self.meta.borrow_mut().insert(
            req.instance_id,
            PluginMeta {
                plugin_uri: req.plugin_uri.clone(),
                display_name: req.display_name.clone(),
                format: req.format.clone(),
                scan_info: req.scan_info.clone(),
                stable_id: req.stable_id.clone(),
            },
        );
        if let Some(params) = self.instance_parameters(req.instance_id) {
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::ParametersDescribed {
                    instance_id: req.instance_id,
                    params,
                }));
        }
        self.align_afresh(req.instance_id);
        self.rebuild_resolved_mappings();
        log::info!(
            "{} filter created for instance {} at {} Hz, waiting for node ID...",
            req.format,
            req.instance_id,
            sr
        );
        true
    }

    pub(super) fn remove_plugin(&self, instance_id: u64) -> bool {
        let found = if self.lv2_instances.borrow().contains_key(&instance_id) {
            let ui = crate::lv2::ui::close_plugin_ui(instance_id);
            let filter = self.lv2_filters.borrow_mut().remove(&instance_id);
            drop(filter);
            let inst = self.lv2_instances.borrow_mut().remove(&instance_id);
            match (ui, inst) {
                (crate::lv2::ui::UiCloseStatus::Pending(pending), Some(instance)) => {
                    log::warn!(
                        "Keeping LV2 instance {} alive until its UI has closed",
                        instance_id
                    );
                    self.lv2_zombies.borrow_mut().push(Lv2Zombie {
                        _instance: instance,
                        pending,
                    });
                }
                (_, inst) => drop(inst),
            }
            true
        } else if self.clap_instances.borrow().contains_key(&instance_id) {
            crate::clap::ui::close_clap_gui(instance_id, &self.ui_events());
            let filter = self.clap_filters.borrow_mut().remove(&instance_id);
            drop(filter);
            let inst = self.clap_instances.borrow_mut().remove(&instance_id);
            drop(inst);
            true
        } else if self.vst3_instances.borrow().contains_key(&instance_id) {
            crate::vst3::ui::close_vst3_gui(instance_id, &self.ui_events());
            let filter = self.vst3_filters.borrow_mut().remove(&instance_id);
            drop(filter);
            let inst = self.vst3_instances.borrow_mut().remove(&instance_id);
            drop(inst);
            true
        } else if self.vst2_instances.borrow().contains_key(&instance_id) {
            crate::vst2::ui::close_vst2_gui(instance_id, &self.ui_events());
            let filter = self.vst2_filters.borrow_mut().remove(&instance_id);
            drop(filter);
            let inst = self.vst2_instances.borrow_mut().remove(&instance_id);
            drop(inst);
            true
        } else if self.ladspa_instances.borrow().contains_key(&instance_id) {
            crate::ladspa::builtin::unregister(instance_id);
            let filter = self.ladspa_filters.borrow_mut().remove(&instance_id);
            drop(filter);
            let inst = self.ladspa_instances.borrow_mut().remove(&instance_id);
            drop(inst);
            true
        } else {
            false
        };
        self.meta.borrow_mut().remove(&instance_id);
        self.reported_params.borrow_mut().remove(&instance_id);
        self.reported_outputs.borrow_mut().remove(&instance_id);
        self.last_lv2_state.borrow_mut().remove(&instance_id);
        found
    }

    pub(super) fn is_non_lv2_instance(&self, instance_id: u64) -> bool {
        self.clap_instances.borrow().contains_key(&instance_id)
            || self.vst3_instances.borrow().contains_key(&instance_id)
            || self.vst2_instances.borrow().contains_key(&instance_id)
            || self.ladspa_instances.borrow().contains_key(&instance_id)
    }

    pub(super) fn instance_parameters(
        &self,
        instance_id: u64,
    ) -> Option<Vec<crate::plugin::types::ParameterValue>> {
        if let Some(inst) = self.lv2_instances.borrow().get(&instance_id) {
            return Some(inst.get_parameters());
        }
        if let Some(inst) = self.clap_instances.borrow().get(&instance_id) {
            return Some(inst.get_parameters());
        }
        if let Some(inst) = self.vst3_instances.borrow().get(&instance_id) {
            return Some(inst.get_parameters());
        }
        if let Some(inst) = self.vst2_instances.borrow().get(&instance_id) {
            return Some(inst.get_parameters());
        }
        self.ladspa_instances
            .borrow()
            .get(&instance_id)
            .map(|inst| inst.get_parameters())
    }

    pub(super) fn plugin_node_id(&self, instance_id: u64) -> Option<ObjectId> {
        if let Some(r) = self.remote.borrow().get(&instance_id) {
            return r.node_id;
        }
        let id = if let Some(f) = self.lv2_filters.borrow().get(&instance_id) {
            f.node_id()
        } else if let Some(f) = self.clap_filters.borrow().get(&instance_id) {
            f.node_id()
        } else if let Some(f) = self.vst3_filters.borrow().get(&instance_id) {
            f.node_id()
        } else if let Some(f) = self.vst2_filters.borrow().get(&instance_id) {
            f.node_id()
        } else {
            self.ladspa_filters.borrow().get(&instance_id)?.node_id()
        };
        (id != 0 && id != u32::MAX).then_some(id)
    }

    pub(super) fn instance_for_node(&self, node_id: ObjectId) -> Option<u64> {
        if let Some(id) = self
            .remote
            .borrow()
            .iter()
            .find(|(_, r)| r.node_id == Some(node_id))
            .map(|(id, _)| *id)
        {
            return Some(id);
        }
        let ids: Vec<u64> = self.meta.borrow().keys().copied().collect();
        ids.into_iter()
            .find(|&id| self.plugin_node_id(id) == Some(node_id))
    }
}

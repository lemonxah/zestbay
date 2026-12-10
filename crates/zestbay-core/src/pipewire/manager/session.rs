use super::*;

impl Host {
    pub(super) fn restore_carryover(&self, carry: &mut Carryover) {
        {
            let mut ops = self.pending_ops.borrow_mut();
            for req in carry.plugins.drain(..) {
                ops.push_back(InternalOp::AddPlugin(Box::new(req)));
            }
        }
        self.remote.borrow_mut().extend(carry.parked.drain(..));
        *self.carried_history.borrow_mut() = std::mem::take(&mut carry.history);
        for (key, spec) in carry.owned.drain(..) {
            self.set_owned_node(key, Some(spec));
        }
        {
            let deadline = Instant::now() + RELINK_TIMEOUT_RECONNECT;
            let mut relinks = self.relinks.borrow_mut();
            for mut r in carry.relinks.drain(..) {
                r.deadline = deadline;
                relinks.push(r);
            }
        }
    }

    pub(super) fn save_carryover(&self, carry: &mut Carryover) {
        let torn = self.teardown_all();
        carry.plugins = torn.plugins;
        carry.relinks = torn.relinks;
        carry.parked = torn.parked;
        carry.history = torn.history;
        carry.midi_mappings = self.midi_mapping_table.take();
        carry.lv2_zombies = self.lv2_zombies.take();
        carry.owned = self
            .owned
            .take()
            .into_iter()
            .map(|(key, (spec, _node))| (key, spec))
            .collect();
    }

    pub(super) fn teardown_all(&self) -> TornDown {
        let mut ids: Vec<u64> = self.meta.borrow().keys().copied().collect();
        ids.sort_unstable();

        let (removed, queued_adds) = self.take_pending_plugin_ops();

        let far = Instant::now() + RELINK_TIMEOUT_RECONNECT;
        let mut relinks = self.relinks_to_carry(&ids, &removed, far);

        let mut plugins: Vec<AddRequest> = ids
            .iter()
            .filter(|id| !removed.contains(id))
            .filter_map(|&id| self.snapshot_plugin(id))
            .collect();
        let (parked, history) = self.stop_remote_plugins(&removed, far, &mut plugins, &mut relinks);
        self.answer_state_requests();
        plugins.extend(queued_adds);

        for id in ids {
            self.remove_plugin(id);
            if removed.contains(&id) {
                let _ = self
                    .event_tx
                    .send(PwEvent::Plugin(PluginEvent::PluginRemoved {
                        instance_id: id,
                    }));
            }
        }
        TornDown {
            plugins,
            relinks,
            parked,
            history,
        }
    }

    fn take_pending_plugin_ops(&self) -> (HashSet<u64>, Vec<AddRequest>) {
        let mut removed: HashSet<u64> = HashSet::new();
        let mut queued_adds: Vec<AddRequest> = Vec::new();
        for op in self.pending_ops.borrow_mut().drain(..) {
            match op {
                InternalOp::RemovePlugin { instance_id } => {
                    removed.insert(instance_id);
                    queued_adds.retain(|r| r.instance_id != instance_id);
                }
                InternalOp::AddPlugin(req) => {
                    queued_adds.push(*req);
                }
                _ => {}
            }
        }
        (removed, queued_adds)
    }

    fn relinks_to_carry(
        &self,
        ids: &[u64],
        removed: &HashSet<u64>,
        far: Instant,
    ) -> Vec<PendingRelink> {
        let mut seen_links = HashSet::new();
        let mut relinks: Vec<PendingRelink> = Vec::new();
        for &id in ids {
            if removed.contains(&id) {
                continue;
            }
            for (link_id, r) in self.plugin_links(id, false, far) {
                if seen_links.insert(link_id) {
                    relinks.push(r);
                }
            }
        }
        for mut r in self.relinks.borrow_mut().drain(..) {
            r.output.node_id = u32::MAX;
            r.input.node_id = u32::MAX;
            relinks.push(r);
        }
        relinks
    }

    fn stop_remote_plugins(
        &self,
        removed: &HashSet<u64>,
        far: Instant,
        plugins: &mut Vec<AddRequest>,
        relinks: &mut Vec<PendingRelink>,
    ) -> (Vec<(u64, RemotePlugin)>, HashMap<u64, CrashHistory>) {
        let mut parked: Vec<(u64, RemotePlugin)> = Vec::new();
        let mut history: HashMap<u64, CrashHistory> = HashMap::new();
        for (id, mut r) in std::mem::take(&mut *self.remote.borrow_mut()) {
            let gave_up = r.process.is_none() && r.respawn_at.is_none();
            if let Some(process) = r.process.take() {
                process.quit();
            }
            crate::plugin::cpu_stats::global_cpu_tracker().unregister(id);
            if removed.contains(&id) {
                continue;
            }
            r.node_id = None;
            r.up_since = None;
            if gave_up {
                r.links.clear();
                parked.push((id, r));
                continue;
            }
            for mut link in r.links {
                link.output.node_id = u32::MAX;
                link.input.node_id = u32::MAX;
                link.deadline = far;
                relinks.push(link);
            }
            plugins.push(copy_request(&r.req));
            history.insert(
                id,
                CrashHistory {
                    deaths: r.deaths,
                    lost: r.lost,
                },
            );
        }
        (parked, history)
    }

    fn answer_state_requests(&self) {
        let asked = !self.states_waiting.borrow().is_empty();
        self.states_waiting.borrow_mut().clear();
        if self.states_deadline.take().is_some() || asked {
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStatesDone));
        }
    }

    pub(super) fn send_plugin_states(&self) {
        self.send_lv2_states();
        self.send_state_blobs();
        self.request_remote_states();
    }

    fn send_lv2_states(&self) {
        for (&instance_id, inst) in self.lv2_instances.borrow().iter() {
            let lv2_state = if inst.has_state_interface() {
                match unsafe { inst.save_state() } {
                    Some(state) => {
                        self.last_lv2_state
                            .borrow_mut()
                            .insert(instance_id, state.clone());
                        state
                    }
                    None => {
                        log::warn!("LV2 state save failed for instance {}", instance_id);
                        continue;
                    }
                }
            } else {
                Vec::new()
            };
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStateSaved {
                    instance_id,
                    lv2_state,
                    blob: None,
                }));
        }
    }

    fn send_state_blobs(&self) {
        let blobs: Vec<(u64, Option<Vec<u8>>)> = self
            .clap_instances
            .borrow()
            .iter()
            .map(|(&id, inst)| (id, inst.get_state()))
            .chain(
                self.vst3_instances
                    .borrow()
                    .iter()
                    .map(|(&id, inst)| (id, inst.get_state())),
            )
            .chain(
                self.vst2_instances
                    .borrow()
                    .iter()
                    .map(|(&id, inst)| (id, inst.get_state())),
            )
            .collect();
        for (instance_id, blob) in blobs {
            if blob.is_none() {
                continue;
            }
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStateSaved {
                    instance_id,
                    lv2_state: Vec::new(),
                    blob,
                }));
        }
    }

    fn request_remote_states(&self) {
        let now = Instant::now();
        let running: Vec<u64> = self
            .remote
            .borrow()
            .iter()
            .filter(|(_, r)| r.process.is_some() && r.node_id.is_some())
            .filter(|(_, r)| {
                let from_saved = !r.req.lv2_state.is_empty() || r.req.plugin_state.is_some();
                state_is_settled(from_saved, r.up_since, now)
            })
            .map(|(id, _)| *id)
            .collect();
        if running.is_empty() && self.states_waiting.borrow().is_empty() {
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStatesDone));
            return;
        }
        for &id in &running {
            self.send_remote(id, &PwCommand::RequestPluginStates);
        }
        self.states_waiting.borrow_mut().extend(running);
        if self.states_waiting.borrow().is_empty() {
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStatesDone));
        } else {
            self.states_deadline
                .set(Some(Instant::now() + REMOTE_STATES_TIMEOUT));
        }
    }
}

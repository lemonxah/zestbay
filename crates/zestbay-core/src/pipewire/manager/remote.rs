use super::*;

impl Host {
    pub(super) fn runs_remotely(&self, plugin_uri: &str) -> bool {
        !self.isolated && !crate::ladspa::builtin::is_builtin_uri(plugin_uri)
    }

    pub(super) fn send_remote(&self, instance_id: u64, cmd: &PwCommand) {
        if let Some(process) = self
            .remote
            .borrow()
            .get(&instance_id)
            .and_then(|r| r.process.as_ref())
        {
            process.send(cmd);
        }
    }

    pub(super) fn broadcast_remote(&self, cmd: &PwCommand) {
        for r in self.remote.borrow().values() {
            if let Some(process) = &r.process {
                process.send(cmd);
            }
        }
    }

    pub(super) fn set_tempo(&self, tempo: crate::tempo::Tempo) {
        let tempo = tempo.sanitized();
        crate::tempo::publish(tempo);
        self.broadcast_remote(&PwCommand::SetTempo(tempo));
    }

    pub(super) fn route_remote(&self, cmd: PwCommand) -> Option<PwCommand> {
        let target = match &cmd {
            PwCommand::SetPluginParameter { instance_id, .. }
            | PwCommand::SetPluginBypass { instance_id, .. }
            | PwCommand::SetPluginEnabled { instance_id, .. }
            | PwCommand::SetPluginHold { instance_id, .. }
            | PwCommand::SetPluginDelays { instance_id, .. }
            | PwCommand::RenamePlugin { instance_id, .. }
            | PwCommand::ReloadPluginWithState { instance_id, .. }
            | PwCommand::OpenPluginUI { instance_id }
            | PwCommand::ClosePluginUI { instance_id } => Some(*instance_id),
            PwCommand::StartMidiLearn { instance_id, .. } => {
                self.broadcast_remote(&PwCommand::CancelMidiLearn);
                self.send_remote(*instance_id, &cmd);
                return Some(cmd);
            }
            PwCommand::CancelMidiLearn => {
                self.broadcast_remote(&PwCommand::CancelMidiLearn);
                return Some(cmd);
            }
            _ => None,
        };
        let Some(instance_id) = target else {
            return Some(cmd);
        };
        {
            let mut remote = self.remote.borrow_mut();
            let Some(r) = remote.get_mut(&instance_id) else {
                return Some(cmd);
            };
            match &cmd {
                PwCommand::SetPluginParameter {
                    port_index, value, ..
                } => upsert_param(&mut r.req.params, *port_index, *value),
                PwCommand::SetPluginBypass { bypassed, .. } => r.req.bypassed = *bypassed,
                PwCommand::SetPluginEnabled { enabled, .. } => r.req.enabled = *enabled,
                PwCommand::SetPluginHold { hold, .. } => r.req.hold = *hold,
                PwCommand::RenamePlugin { display_name, .. } => {
                    r.req.display_name = display_name.clone()
                }
                PwCommand::ReloadPluginWithState {
                    lv2_state, params, ..
                } => {
                    r.req.lv2_state = lv2_state.clone();
                    for (port_index, value) in params {
                        upsert_param(&mut r.req.params, *port_index, *value);
                    }
                }
                _ => {}
            }
        }
        self.send_remote(instance_id, &cmd);
        None
    }

    pub(super) fn remote_mappings(&self, instance_id: u64) -> Vec<crate::midi::MidiCcMapping> {
        self.midi_mapping_table
            .borrow()
            .all_mappings()
            .into_iter()
            .filter(|m| m.target.instance_id == instance_id)
            .cloned()
            .collect()
    }

    pub(super) fn spawn_remote(
        &self,
        mut req: AddRequest,
        relinks: Vec<PendingRelink>,
        deaths: Vec<Instant>,
        lost: Vec<Instant>,
    ) {
        let instance_id = req.instance_id;
        if req.scan_info.is_none() {
            req.scan_info = match req.format.as_str() {
                "CLAP" => crate::clap::scanner::cached_plugin(&req.plugin_uri),
                "VST3" => crate::vst3::scanner::cached_plugin(&req.plugin_uri),
                "VST2" => crate::vst2::scanner::cached_plugin(&req.plugin_uri),
                "LADSPA" => crate::ladspa::scanner::cached_plugin(&req.plugin_uri),
                _ => None,
            };
        }
        if let Some(old) = self.remote.borrow_mut().remove(&instance_id)
            && let Some(process) = old.process
        {
            process.quit();
        }
        let generation = self.next_generation.get().wrapping_add(1);
        self.next_generation.set(generation);
        let process = self.start_host_process(&req, generation);
        if let Some(process) = &process {
            self.send_startup_commands(process, &req);
        }
        self.relinks.borrow_mut().extend(relinks);
        self.remote.borrow_mut().insert(
            instance_id,
            RemotePlugin {
                process,
                generation,
                req,
                node_id: None,
                links: Vec::new(),
                deaths,
                lost,
                respawn_at: None,
                up_since: None,
                overrun_logged: None,
            },
        );
    }

    fn start_host_process(&self, req: &AddRequest, generation: u32) -> Option<PluginProcess> {
        let instance_id = req.instance_id;
        match PluginProcess::spawn(
            instance_id,
            generation,
            self.tick_ms,
            self.cooldown_ms,
            self.remote_tx.clone(),
        ) {
            Ok(process) => Some(process),
            Err(e) => {
                log::error!(
                    "Could not start a host process for '{}': {}",
                    req.display_name,
                    e
                );
                self.skip_plugin(
                    instance_id,
                    &format!("Its host process could not be started ({e})"),
                );
                None
            }
        }
    }

    fn send_startup_commands(&self, process: &PluginProcess, req: &AddRequest) {
        let instance_id = req.instance_id;
        log::info!(
            "{} plugin '{}' (instance {}) runs in its own process",
            req.format,
            req.display_name,
            instance_id
        );
        process.send(&PwCommand::SetTempo(crate::tempo::current()));
        if req.format == "LV2"
            && let Some(bundle_uri) = crate::lv2::plugin_bundle_uri(&req.plugin_uri)
        {
            process.send(&PwCommand::UseLv2Bundle { bundle_uri });
        }
        process.send(&PwCommand::AddPlugin {
            plugin_uri: req.plugin_uri.clone(),
            instance_id,
            display_name: req.display_name.clone(),
            format: req.format.clone(),
            scan_info: req.scan_info.clone(),
            lv2_state: req.lv2_state.clone(),
            plugin_state: req.plugin_state.clone(),
            stable_id: req.stable_id.clone(),
            enabled: req.enabled,
            hold: req.hold,
        });
        for &(port_index, value) in &req.params {
            process.send(&PwCommand::SetPluginParameter {
                instance_id,
                port_index,
                value,
            });
        }
        if req.bypassed {
            process.send(&PwCommand::SetPluginBypass {
                instance_id,
                bypassed: true,
            });
        }
        process.send(&PwCommand::ReplaceMidiMappings(
            self.remote_mappings(instance_id),
        ));
    }

    pub(super) fn on_remote_msg(&self, msg: RemoteMsg) {
        match msg {
            RemoteMsg::Event {
                instance_id,
                generation,
                event,
            } => self.on_remote_event(instance_id, generation, event),
            RemoteMsg::Exited {
                instance_id,
                generation,
                exit,
            } => self.on_remote_exit(instance_id, generation, exit),
        }
    }

    pub(super) fn on_remote_event(&self, instance_id: u64, generation: u32, event: PluginEvent) {
        let forward = {
            let mut remote = self.remote.borrow_mut();
            let Some(r) = remote.get_mut(&instance_id) else {
                return;
            };
            if r.generation != generation {
                return;
            }
            match event {
                PluginEvent::PluginAdded { pw_node_id, .. } => {
                    r.node_id = Some(pw_node_id);
                    self.align_afresh(instance_id);
                    r.up_since = Some(Instant::now());
                    Some(event)
                }
                PluginEvent::ParameterChanged {
                    port_index, value, ..
                } => {
                    upsert_param(&mut r.req.params, port_index, value);
                    Some(event)
                }
                PluginEvent::PluginStateSaved {
                    ref lv2_state,
                    ref blob,
                    ..
                } => {
                    if !lv2_state.is_empty() {
                        r.req.lv2_state = lv2_state.clone();
                    }
                    if blob.is_some() {
                        r.req.plugin_state = blob.clone();
                    }
                    Some(event)
                }
                PluginEvent::LatencyChanged { samples, .. } => {
                    self.latencies.borrow_mut().insert(instance_id, samples);
                    None
                }
                PluginEvent::SignalChanged { signal, .. } => {
                    crate::plugin::cpu_stats::global_cpu_tracker().set_remote_signal(instance_id, signal);
                    None
                }
                PluginEvent::CpuSnapshot { snapshot, .. } => {
                    record_cpu_snapshot(r, instance_id, snapshot);
                    None
                }
                PluginEvent::PluginSkipped { .. } => {
                    if let Some(process) = r.process.take() {
                        process.quit();
                    }
                    Some(event)
                }
                PluginEvent::PluginStatesDone
                | PluginEvent::PluginRemoved { .. }
                | PluginEvent::MidiLearnStarted { .. }
                | PluginEvent::MidiLearnCancelled
                | PluginEvent::MidiMappingAdded(_)
                | PluginEvent::MidiMappingRemoved(_)
                | PluginEvent::MidiMappingConflict { .. }
                | PluginEvent::PluginDied { .. } => {
                    if matches!(event, PluginEvent::PluginStatesDone) {
                        drop(remote);
                        self.remote_states_done(instance_id);
                    }
                    None
                }
                other => Some(other),
            }
        };
        if let Some(event) = forward {
            let _ = self.event_tx.send(PwEvent::Plugin(event));
        }
    }

    pub(super) fn on_remote_exit(&self, instance_id: u64, generation: u32, exit: ChildExit) {
        let now = Instant::now();
        let (name, restart, hold, held, req, links, deaths, lost) = {
            let mut remote = self.remote.borrow_mut();
            let Some(r) = remote.get_mut(&instance_id) else {
                return;
            };
            if r.generation != generation || r.process.is_none() {
                return;
            }
            self.latencies.borrow_mut().remove(&instance_id);
            r.process = None;
            r.node_id = None;
            r.up_since = None;
            if exit == ChildExit::PipeWireLost && remote_lost_is_transient(&mut r.lost, now) {
                log::warn!(
                    "Plugin '{}' lost its PipeWire connection; starting it again shortly",
                    r.req.display_name
                );
                r.respawn_at = Some(now + REMOTE_RECONNECT_DELAY);
                drop(remote);
                crate::plugin::cpu_stats::global_cpu_tracker().unregister(instance_id);
                self.remote_states_done(instance_id);
                return;
            }
            let restart = remote_death_allows_restart(&mut r.deaths, now);
            let hold = holds_after_giving_up(
                restart,
                r.req.hold,
                crate::plugin::HOLD_AFTER_CRASH.load(std::sync::atomic::Ordering::Relaxed),
            );
            if hold {
                r.req.hold = true;
            }
            let held = (restart || hold) && r.req.hold;
            let deadline = now + RELINK_TIMEOUT_RECONNECT;
            let links: Vec<PendingRelink> = r
                .links
                .iter()
                .cloned()
                .map(|mut l| {
                    l.deadline = deadline;
                    l
                })
                .collect();
            (
                r.req.display_name.clone(),
                restart,
                hold,
                held,
                copy_request(&r.req),
                links,
                r.deaths.clone(),
                r.lost.clone(),
            )
        };
        crate::plugin::cpu_stats::global_cpu_tracker().unregister(instance_id);
        self.remote_states_done(instance_id);
        let reason = exit.describe();
        log_remote_exit(&name, &reason, restart, hold);
        let _ = self
            .event_tx
            .send(PwEvent::Plugin(PluginEvent::PluginDied {
                instance_id,
                reason,
                will_restart: restart || hold,
                held,
            }));
        if restart || hold {
            self.spawn_remote(req, links, deaths, lost);
        }
    }

    pub(super) fn remote_states_done(&self, instance_id: u64) {
        let finished = {
            let mut waiting = self.states_waiting.borrow_mut();
            waiting.remove(&instance_id) && waiting.is_empty()
        };
        if finished && self.states_deadline.take().is_some() {
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStatesDone));
        }
    }

    pub(super) fn tick_remote(&self, now: Instant) {
        self.expire_state_requests(now);
        self.respawn_due_plugins(now);
        self.snapshot_remote_links(now);
    }

    fn expire_state_requests(&self, now: Instant) {
        if let Some(deadline) = self.states_deadline.get()
            && now >= deadline
        {
            self.states_deadline.set(None);
            self.states_waiting.borrow_mut().clear();
            log::warn!("Some plugin processes did not report their state in time");
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStatesDone));
        }
    }

    fn respawn_due_plugins(&self, now: Instant) {
        let due: Vec<u64> = self
            .remote
            .borrow()
            .iter()
            .filter(|(_, r)| r.process.is_none() && r.respawn_at.is_some_and(|t| now >= t))
            .map(|(id, _)| *id)
            .collect();
        for id in due {
            let parts = self.remote.borrow_mut().get_mut(&id).map(|r| {
                r.respawn_at = None;
                let deadline = now + RELINK_TIMEOUT_RECONNECT;
                let links: Vec<PendingRelink> = r
                    .links
                    .iter()
                    .cloned()
                    .map(|mut l| {
                        l.deadline = deadline;
                        l
                    })
                    .collect();
                (copy_request(&r.req), links, r.deaths.clone(), r.lost.clone())
            });
            if let Some((req, links, deaths, lost)) = parts {
                self.spawn_remote(req, links, deaths, lost);
            }
        }
    }

    fn snapshot_remote_links(&self, now: Instant) {
        if self.remote.borrow().is_empty()
            || now.duration_since(self.last_remote_links.get()) < REMOTE_LINK_SNAPSHOT_INTERVAL
        {
            return;
        }
        self.last_remote_links.set(now);
        let live: Vec<u64> = self
            .remote
            .borrow()
            .iter()
            .filter(|(_, r)| r.node_id.is_some())
            .map(|(id, _)| *id)
            .collect();
        for id in live {
            let links: Vec<PendingRelink> = self
                .plugin_links(id, false, now)
                .into_iter()
                .map(|(_, r)| r)
                .collect();
            if let Some(r) = self.remote.borrow_mut().get_mut(&id) {
                r.links = links;
            }
        }
    }
}

fn record_cpu_snapshot(
    r: &mut RemotePlugin,
    instance_id: u64,
    snapshot: crate::plugin::cpu_stats::PluginCpuSnapshot,
) {
    let now = Instant::now();
    if snapshot.over_budget > 0
        && r.overrun_logged
            .is_none_or(|t| now.duration_since(t) >= OVERRUN_LOG_INTERVAL)
    {
        r.overrun_logged = Some(now);
        log::warn!(
            "Plugin '{}' took longer than its audio cycle {} time(s) in the last second (peak {:.0}% of the cycle, {} since it started)",
            r.req.display_name,
            snapshot.over_budget,
            snapshot.peak_percent,
            snapshot.over_budget_total
        );
    }
    crate::plugin::cpu_stats::global_cpu_tracker().set_remote(
        instance_id,
        r.req.display_name.clone(),
        snapshot,
    );
}

fn log_remote_exit(name: &str, reason: &str, restart: bool, hold: bool) {
    if restart {
        log::warn!("Plugin '{}' {}; restarting it", name, reason);
    } else if hold {
        log::warn!(
            "Plugin '{}' {} again within {}s; starting it once more with its processing off",
            name,
            reason,
            REMOTE_DEATH_WINDOW.as_secs()
        );
    } else {
        log::error!(
            "Plugin '{}' {} again within {}s; leaving it stopped",
            name,
            reason,
            REMOTE_DEATH_WINDOW.as_secs()
        );
    }
}

pub(super) fn state_is_settled(from_saved: bool, up_since: Option<Instant>, now: Instant) -> bool {
    match up_since {
        None => false,
        Some(up) => !from_saved || now.duration_since(up) >= STATE_SETTLE,
    }
}

pub(super) fn copy_request(req: &AddRequest) -> AddRequest {
    AddRequest {
        plugin_uri: req.plugin_uri.clone(),
        instance_id: req.instance_id,
        display_name: req.display_name.clone(),
        format: req.format.clone(),
        scan_info: req.scan_info.clone(),
        stable_id: req.stable_id.clone(),
        lv2_state: req.lv2_state.clone(),
        plugin_state: req.plugin_state.clone(),
        params: req.params.clone(),
        bypassed: req.bypassed,
        enabled: req.enabled,
        hold: req.hold,
        sample_rate: None,
    }
}

pub(super) fn holds_after_giving_up(restart: bool, already_held: bool, policy_holds: bool) -> bool {
    !restart && !already_held && policy_holds
}

pub(super) fn remote_death_allows_restart(deaths: &mut Vec<Instant>, now: Instant) -> bool {
    deaths.retain(|t| now.duration_since(*t) < REMOTE_DEATH_WINDOW);
    deaths.push(now);
    deaths.len() < MAX_REMOTE_DEATHS
}

pub(super) fn remote_lost_is_transient(lost: &mut Vec<Instant>, now: Instant) -> bool {
    lost.retain(|t| now.duration_since(*t) < REMOTE_LOST_WINDOW);
    lost.push(now);
    lost.len() <= MAX_REMOTE_LOST
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_started_from_saved_state_is_not_asked_for_it_straight_away() {
        let now = Instant::now();
        let just_up = Some(now - Duration::from_secs(1));
        let long_up = Some(now - STATE_SETTLE);
        assert!(!state_is_settled(true, None, now));
        assert!(!state_is_settled(false, None, now));
        assert!(!state_is_settled(true, just_up, now));
        assert!(state_is_settled(true, long_up, now));
        assert!(state_is_settled(false, just_up, now));
    }

    #[test]
    fn a_plugin_that_gave_up_is_held_once_when_the_policy_says_so() {
        assert!(holds_after_giving_up(false, false, true));
        assert!(!holds_after_giving_up(false, false, false));
        assert!(!holds_after_giving_up(true, false, true));
        assert!(!holds_after_giving_up(false, true, true));
    }

    #[test]
    fn a_restarted_plugin_keeps_its_hold() {
        let held = AddRequest {
            plugin_uri: "urn:test".into(),
            instance_id: 7,
            display_name: "Equalizer".into(),
            format: "LV2".into(),
            scan_info: None,
            stable_id: "eq".into(),
            lv2_state: Vec::new(),
            plugin_state: None,
            params: vec![(0, 0.5)],
            bypassed: false,
            enabled: true,
            hold: true,
            sample_rate: None,
        };
        assert!(copy_request(&held).hold);
    }

    #[test]
    fn remote_plugin_stops_after_second_death_in_window() {
        let t0 = Instant::now();
        let mut deaths = Vec::new();
        assert!(remote_death_allows_restart(&mut deaths, t0));
        assert!(!remote_death_allows_restart(&mut deaths, t0 + Duration::from_secs(10)));
        let mut spaced = Vec::new();
        assert!(remote_death_allows_restart(&mut spaced, t0));
        assert!(remote_death_allows_restart(&mut spaced, t0 + Duration::from_secs(31)));
    }

    #[test]
    fn repeated_pipewire_loss_stops_being_transient() {
        let t0 = Instant::now();
        let mut lost = Vec::new();
        for i in 0..MAX_REMOTE_LOST as u64 {
            assert!(remote_lost_is_transient(&mut lost, t0 + Duration::from_secs(i)));
        }
        assert!(!remote_lost_is_transient(&mut lost, t0 + Duration::from_secs(5)));
    }
}

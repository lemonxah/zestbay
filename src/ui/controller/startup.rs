use super::*;

mod saved_plugin;

fn needs_a_poll(event: &PwEvent) -> bool {
    !matches!(
        event,
        PwEvent::Plugin(
            PluginEvent::OutputChanged { .. }
                | PluginEvent::CpuSnapshot { .. }
                | PluginEvent::SignalChanged { .. }
                | PluginEvent::LatencyChanged { .. }
        )
    )
}

fn announce_events(events: Receiver<PwEvent>) -> Receiver<PwEvent> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("pw-events".into())
        .spawn(move || {
            for event in events {
                let wanted = needs_a_poll(&event);
                if sender.send(event).is_err() {
                    break;
                }
                if wanted {
                    crate::wake::request();
                }
            }
        })
        .expect("the PipeWire event thread could not start");
    receiver
}

impl AppController {
    pub fn init(mut self: Pin<&mut Self>) {
        log::info!("AppController::init — starting PipeWire");

        self.as_mut().startup_apply_preferences();
        self.as_mut().restart_osc();
        self.as_mut().start_control();

        let graph = GraphState::new();

        let plugin_manager = PluginManager::new();
        self.as_mut().startup_begin_plugin_scan();

        let (event_rx, cmd_tx) = crate::pipewire::start(
            graph.clone(),
            self.rust().prefs.pw_tick_interval_ms,
            self.rust().prefs.pw_operation_cooldown_ms,
        );

        let patchbay = self.as_mut().startup_new_patchbay(&graph);

        self.as_mut().rust_mut().graph = Some(graph);
        self.as_mut().rust_mut().event_rx = Some(announce_events(event_rx));
        self.as_mut().rust_mut().cmd_tx = Some(cmd_tx);
        self.as_mut().rust_mut().patchbay = Some(patchbay);
        self.as_mut().rust_mut().plugin_manager = Some(plugin_manager);
        if crate::cli::options().no_rules {
            self.as_mut().toggle_patchbay(false);
        }

        self.as_mut().begin_session_restore();

        self.as_mut().startup_show_tray();

        self.as_mut().finish_plugin_startup();

        log::info!("AppController initialized successfully");
    }

    pub(super) fn startup_apply_preferences(mut self: Pin<&mut Self>) {
        let prefs = self.rust().prefs.clone();
        crate::plugin::ALIGN_LATENCY
            .store(prefs.align_latency, std::sync::atomic::Ordering::Relaxed);
        crate::pipewire::GUARD_QUANTUM
            .store(prefs.guard_quantum, std::sync::atomic::Ordering::Relaxed);
        crate::plugin::PASSIVE_EFFECTS
            .store(prefs.passive_plugins, std::sync::atomic::Ordering::Relaxed);
        crate::plugin::HOLD_AFTER_CRASH.store(
            prefs.plugin_recovery == "bypass",
            std::sync::atomic::Ordering::Relaxed,
        );
        crate::pipewire::HIDE_UNNAMED_NODES.store(
            prefs.hide_unnamed_nodes,
            std::sync::atomic::Ordering::Relaxed,
        );
        crate::pipewire::ENABLE_MEDIA_NAMES
            .store(prefs.media_names, std::sync::atomic::Ordering::Relaxed);
        log::info!(
            "Preferences: rule_settle={}ms, params_persist={}ms, links_persist={}ms, poll={}ms, auto_learn={}, pw_tick={}ms, pw_cooldown={}ms",
            prefs.rule_settle_ms,
            prefs.params_persist_ms,
            prefs.links_persist_ms,
            prefs.poll_interval_ms,
            prefs.auto_learn_rules,
            prefs.pw_tick_interval_ms,
            prefs.pw_operation_cooldown_ms,
        );
        crate::plugin::paths::set_config(prefs.plugin_paths.clone());
        crate::tray::set_reverse_scroll(prefs.tray_scroll_reverse);
        crate::osd::set_enabled(prefs.volume_osd);
        self.as_mut().rust_mut().prefs = prefs;
    }

    fn startup_begin_plugin_scan(mut self: Pin<&mut Self>) {
        self.as_mut().set_plugins_scanning(true);
        match crate::plugin::scan::start() {
            Ok(rx) => self.as_mut().rust_mut().plugin_scan_rx = Some(rx),
            Err(e) => {
                self.as_mut().set_plugin_scan_progress(1.0);
                self.as_mut().set_plugins_scanning(false);
                self.as_mut().error_occurred(String::from(
                    format!("Could not start plugin discovery: {e}").as_str(),
                ));
            }
        }
    }

    pub(super) fn startup_new_patchbay(
        mut self: Pin<&mut Self>,
        graph: &Arc<GraphState>,
    ) -> PatchbayManager {
        let mut patchbay = PatchbayManager::new(graph.clone());
        patchbay.exclusive = self.rust().prefs.patchbay_exclusive;
        let exclusive = patchbay.exclusive;
        self.as_mut().set_patchbay_exclusive(exclusive);
        patchbay.hide_unnamed = self.rust().prefs.hide_unnamed_nodes;
        patchbay
    }

    fn startup_show_tray(mut self: Pin<&mut Self>) {
        if crate::cli::options().no_tray {
            log::info!("--no-tray: not showing a tray icon");
        } else {
            let tray_state = crate::tray::spawn_tray();
            if self.as_mut().start_hidden() {
                tray_state
                    .window_visible
                    .store(false, std::sync::atomic::Ordering::Release);
            }
            self.as_mut().rust_mut().tray_state = Some(tray_state);
            self.as_mut().sync_tray_flags();
        }
    }

    pub(super) fn begin_session_restore(mut self: Pin<&mut Self>) {
        self.as_mut().load_tempo();
        self.as_mut().load_volumes();
        self.as_mut().load_key_bindings();
        self.as_mut().startup_queue_saved_links();

        let saved = match load_saved_plugins() {
            Ok(saved) => saved,
            Err(()) => {
                self.as_mut().rust_mut().plugins_load_failed = true;
                Vec::new()
            }
        };
        let safe_mode = crate::SAFE_MODE.load(std::sync::atomic::Ordering::SeqCst);

        let skip_restore = safe_mode;

        let mut stable_to_instance: HashMap<String, u64> = HashMap::new();
        let mut restore_order: Vec<u64> = Vec::new();

        hold_unloaded_plugins(Vec::new());
        if skip_restore {
            log::warn!(
                "Safe mode active: skipping restoration of {} saved plugins. \
                 Plugins remain in plugins.json but will not be loaded. \
                 Restart without --safe-mode to try again.",
                saved.len()
            );
            hold_unloaded_plugins(saved);
            self.as_mut().rust_mut().plugins_frozen = true;
            crate::PLUGINS_FROZEN.store(true, std::sync::atomic::Ordering::SeqCst);
        } else if !saved.is_empty() {
            log::info!("Restoring {} saved plugins", saved.len());
            self.as_mut().rust_mut().restore_started_at = Some(Instant::now());
            self.as_mut().rust_mut().restore_batch_size = saved.len();
            for sp in saved {
                let kept_off = sp.kept_off;
                let (instance_id, sid) = self.as_mut().spawn_saved_plugin(sp);
                if !kept_off {
                    self.as_mut()
                        .rust_mut()
                        .restore_instance_ids
                        .insert(instance_id);
                }
                restore_order.push(instance_id);
                stable_to_instance.insert(sid, instance_id);
            }
        }

        if !skip_restore {
            self.as_mut()
                .startup_restore_midi_mappings(&stable_to_instance, &restore_order);
            self.as_mut().rest_momentary_params();
        }
        self.as_mut().load_subgraphs();
    }

    fn startup_queue_saved_links(mut self: Pin<&mut Self>) {
        let saved_links = load_saved_links();
        if !saved_links.is_empty() {
            log::info!(
                "Loaded {} saved plugin/MIDI links for restoration",
                saved_links.len()
            );
            self.as_mut().rust_mut().pending_links =
                saved_links.into_iter().map(PendingLink::new).collect();
        }
    }

    fn startup_restore_midi_mappings(
        mut self: Pin<&mut Self>,
        stable_to_instance: &HashMap<String, u64>,
        restore_order: &[u64],
    ) {
        let saved_midi = load_midi_mappings();
        if !saved_midi.is_empty() {
            let resolved =
                resolve_saved_midi_mappings(saved_midi, stable_to_instance, restore_order);
            log::info!("Restoring {} saved MIDI mappings", resolved.len());
            if let Some(ref tx) = self.rust().cmd_tx {
                for mapping in &resolved {
                    let _ = tx.send(PwCommand::AddMidiMapping(mapping.clone()));
                }
            }
            self.as_mut().rust_mut().midi_mappings = resolved;
        }
    }

    pub(super) fn send_or_defer_plugin(mut self: Pin<&mut Self>, command: PwCommand) {
        if matches!(&command, PwCommand::AddPlugin { format, scan_info: None, .. } if format != "LV2")
            && self.rust().plugins_scanning
        {
            self.as_mut().rust_mut().pending_plugin_adds.push(command);
        } else if let Some(tx) = &self.rust().cmd_tx {
            let _ = tx.send(command);
        }
    }

    pub(super) fn poll_plugin_scan(mut self: Pin<&mut Self>) {
        use crate::plugin::scan::ScanEvent;
        use std::sync::mpsc::TryRecvError;
        loop {
            let Some(rx) = &self.rust().plugin_scan_rx else {
                return;
            };
            match rx.try_recv() {
                Ok(ScanEvent::Progress { completed, total }) => {
                    let fraction = (completed as f64 / total.max(1) as f64).min(0.99);
                    if self.rust().plugins_rescanning {
                        let progress = fraction.max(self.rust().plugin_rescan_progress);
                        self.as_mut().set_plugin_rescan_progress(progress);
                    } else {
                        let progress = fraction.max(self.rust().plugin_scan_progress);
                        self.as_mut().set_plugin_scan_progress(progress);
                    }
                }
                Ok(ScanEvent::Complete(plugins)) => {
                    if let Some(mgr) = &mut self.as_mut().rust_mut().plugin_manager {
                        mgr.set_available_plugins(plugins);
                    }
                    self.as_mut().rust_mut().plugin_scan_rx = None;
                    self.as_mut().rust_mut().last_plugin_scan = Some(Instant::now());
                    self.as_mut().set_plugin_rescan_progress(1.0);
                    self.as_mut().set_plugins_rescanning(false);
                    self.as_mut().end_plugin_discovery();
                    if std::mem::take(&mut self.as_mut().rust_mut().rescan_pending) {
                        self.as_mut().rescan_plugins();
                    }
                    return;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.as_mut().rust_mut().plugin_scan_rx = None;
                    if self.rust().plugins_rescanning {
                        self.as_mut().set_plugins_rescanning(false);
                        self.as_mut().error_occurred(String::from(
                            "Plugin rescan stopped unexpectedly. The plugin list is unchanged.",
                        ));
                        return;
                    }
                    self.as_mut().end_plugin_discovery();
                    self.as_mut().error_occurred(String::from("Plugin discovery stopped unexpectedly. Restart to try again; the saved setup has been preserved."));
                    return;
                }
            }
        }
    }

    pub(super) fn end_plugin_discovery(mut self: Pin<&mut Self>) {
        self.as_mut().set_plugin_scan_progress(1.0);
        self.as_mut().set_plugins_scanning(false);
        let pending = std::mem::take(&mut self.as_mut().rust_mut().pending_plugin_adds);
        for mut command in pending {
            if let PwCommand::AddPlugin {
                instance_id,
                scan_info,
                enabled,
                ..
            } = &mut command
            {
                *scan_info = self
                    .rust()
                    .plugin_manager
                    .as_ref()
                    .and_then(|mgr| mgr.get_instance(*instance_id))
                    .and_then(|info| info.scan_info.clone());
                *enabled = *enabled && self.effective_enabled(*instance_id);
            }
            self.as_mut().send_or_defer_plugin(command);
        }
        if !self.rust().restore_instance_ids.is_empty() {
            self.as_mut().rust_mut().restore_started_at = Some(Instant::now());
        }
        self.as_mut().finish_plugin_startup();
        self.as_mut().sync_tray_plugins();
        self.as_mut().graph_changed();
    }

    pub(super) fn finish_plugin_startup(mut self: Pin<&mut Self>) {
        if self.rust().plugins_scanning
            || self.rust().plugin_scan_progress < 1.0
            || !self.rust().restore_instance_ids.is_empty()
            || !self.rust().pending_plugin_adds.is_empty()
        {
            return;
        }
        if let Some(mgr) = &mut self.as_mut().rust_mut().plugin_manager {
            mgr.finish_startup();
        }
        self.as_mut().forget_stale_meter_leftovers();
        persist_active_plugins(self.rust().plugin_manager.as_ref());
        self.as_mut().persist_midi();
    }

    pub(super) fn load_rules_and_default_node(mut self: Pin<&mut Self>) {
        let rules = load_rules();
        if !rules.is_empty() {
            log::info!("Loaded {} patchbay rules", rules.len());
        }
        let key = saved_default_node();
        let default_node = (!key.is_empty()).then(|| match key.find(':') {
            Some(pos) => key[pos + 1..].to_string(),
            None => key.clone(),
        });
        self.as_mut().rust_mut().default_node_key = Some(key);
        if let Some(ref name) = default_node {
            log::info!("Loaded default node: {}", name);
        }
        if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
            patchbay.set_rules(rules);
            patchbay.rules_dirty = false;
            patchbay.set_default_target(default_node);
        }
        self.as_mut().load_default_midi();
        self.as_mut().rust_mut().docked_meters = load_docked_meters();
    }
}

impl AppController {
    pub(super) fn finish_restore_of(mut self: Pin<&mut Self>, instance_id: u64) {
        if !self
            .as_mut()
            .rust_mut()
            .restore_instance_ids
            .remove(&instance_id)
        {
            return;
        }
        if self.rust().restore_instance_ids.is_empty() {
            log::info!("All plugins restored — will attempt link restoration");
            self.as_mut().rust_mut().restore_started_at = None;
            self.as_mut().rust_mut().links_retry_due = true;
            self.as_mut().finish_plugin_startup();
        }
    }
}

impl AppController {
    pub fn get_app_version(self: Pin<&mut Self>) -> String {
        let version = env!("CARGO_PKG_VERSION");
        version.split_once('+').map_or(version, |(_, build)| build).to_string()
    }

    pub fn get_toolkit_version(self: Pin<&mut Self>) -> String {
        String::from("iced 0.14")
    }
}

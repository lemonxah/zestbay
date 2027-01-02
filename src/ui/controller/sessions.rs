use super::*;

impl AppController {
    pub fn restart_pipewire(self: Pin<&mut Self>) {
        std::thread::spawn(|| {
            let mut cmd = std::process::Command::new("systemctl");
            cmd.args([
                "--user",
                "restart",
                "pipewire.service",
                "pipewire-pulse.service",
                "wireplumber.service",
            ]);
            log::warn!("Restarting PipeWire (user request)");
            match cmd.output() {
                Ok(out) if out.status.success() => log::info!("PipeWire restarted"),
                Ok(out) => push_config_error(format!(
                    "Restarting PipeWire failed ({}): {}",
                    out.status,
                    String::from_utf8_lossy(&out.stderr).trim()
                )),
                Err(e) => push_config_error(format!(
                    "Could not run systemctl to restart PipeWire: {}",
                    e
                )),
            }
        });
    }

    pub fn get_sessions_json(self: Pin<&mut Self>) -> String {
        String::from(
            &serde_json::json!({
                "current": crate::session::current_name().unwrap_or_default(),
                "path": crate::session::dir().to_string_lossy(),
                "sessions": crate::session::list(),
            })
            .to_string(),
        )
    }

    pub fn create_session(self: Pin<&mut Self>, name: String) -> String {
        match crate::session::create(name.to_string().trim()) {
            Ok(()) => String::from(""),
            Err(e) => String::from(&e),
        }
    }

    pub fn delete_session(self: Pin<&mut Self>, name: String) -> String {
        match crate::session::delete(&name.to_string()) {
            Ok(()) => String::from(""),
            Err(e) => String::from(&e),
        }
    }

    pub fn switch_session(mut self: Pin<&mut Self>, name: String) -> String {
        match self.as_mut().begin_session_swap(&name.to_string()) {
            Ok(()) => String::from(""),
            Err(e) => String::from(&e),
        }
    }

    pub fn rename_session(mut self: Pin<&mut Self>, name: String, new_name: String) -> String {
        self.as_mut().begin_session_rename(&name, new_name.trim()).err().unwrap_or_default()
    }

    pub fn duplicate_session(mut self: Pin<&mut Self>, name: String, new_name: String) -> String {
        self.as_mut().begin_session_duplicate(&name, new_name.trim()).err().unwrap_or_default()
    }

    pub(super) fn begin_session_rename(mut self: Pin<&mut Self>, name: &str, new_name: &str) -> Result<(), String> {
        crate::session::check_rename(name, new_name)?;
        if crate::session::current_name().as_deref() != Some(name) {
            crate::session::rename(name, new_name)?;
            self.as_mut().session_list_changed();
            return Ok(());
        }
        self.session_can_be_left()?;
        log::info!("Renaming the open session \"{name}\" to \"{new_name}\"");
        self.start_session_swap(new_name, Some(name.to_string()));
        Ok(())
    }

    pub(super) fn begin_session_duplicate(self: Pin<&mut Self>, name: &str, new_name: &str) -> Result<(), String> {
        crate::session::check_duplicate(name, new_name)?;
        if crate::session::current_name().as_deref() == Some(name) {
            self.session_can_be_left()?;
            self.once_plugins_answer(AfterStates::DuplicateSession {
                name: name.to_string(),
                new_name: new_name.to_string(),
            });
            return Ok(());
        }
        self.write_session_duplicate(name, new_name);
        Ok(())
    }

    pub(super) fn duplicate_open_session(mut self: Pin<&mut Self>, name: &str, new_name: &str) {
        self.as_mut().save_session_files();
        self.write_session_duplicate(name, new_name);
    }

    fn write_session_duplicate(mut self: Pin<&mut Self>, name: &str, new_name: &str) {
        if let Err(e) = crate::session::duplicate(name, new_name) {
            self.error_occurred(e);
            return;
        }
        self.as_mut().session_list_changed();
        self.notice(format!("Duplicated \u{201c}{name}\u{201d} as \u{201c}{new_name}\u{201d}"));
    }

    fn session_can_be_left(&self) -> Result<(), String> {
        if self.rust().session_swap.is_some() {
            return Err("A session switch is already in progress.".into());
        }
        if !self.rust().state_waits.is_empty() {
            return Err("ZestBay is still saving. Try again in a moment.".into());
        }
        let ready = !self.rust().plugins_scanning
            && self.rust().plugin_scan_progress >= 1.0
            && self.rust().restore_instance_ids.is_empty()
            && self.rust().pending_plugin_adds.is_empty()
            && self
                .rust()
                .plugin_manager
                .as_ref()
                .is_some_and(|mgr| mgr.startup_complete());
        if !ready {
            return Err("ZestBay is still starting up. Try again in a moment.".into());
        }
        Ok(())
    }

    fn start_session_swap(mut self: Pin<&mut Self>, target: &str, renames: Option<String>) {
        self.as_mut().session_changing();
        self.as_mut().release_held_keys();
        self.as_mut().rust_mut().session_swap = Some(SessionSwap {
            target: target.to_string(),
            renames,
            started: Instant::now(),
            saving: true,
        });
        self.once_plugins_answer(AfterStates::SwitchSession);
    }

    pub(super) fn begin_session_swap(self: Pin<&mut Self>, name: &str) -> Result<(), String> {
        if let Some(manager) = self.session_manager_name() {
            return Err(format!("ZestBay was started by {manager}; switch sessions there."));
        }
        if !crate::session::list().iter().any(|n| n == name) {
            return Err(format!("There is no session called \"{name}\"."));
        }
        if crate::session::current_name().as_deref() == Some(name) {
            return Err(format!("\"{name}\" is already open."));
        }
        self.session_can_be_left()?;
        log::info!("Switching to session \"{name}\"");
        self.start_session_swap(name, None);
        Ok(())
    }

    pub(super) fn leave_session(mut self: Pin<&mut Self>) {
        let Some(SessionSwap { target, renames, .. }) = self.as_mut().rust_mut().session_swap.take() else {
            return;
        };
        if let Some(name) = &renames
            && let Err(e) = crate::session::check_rename(name, &target)
        {
            self.error_occurred(e);
            return;
        }
        if renames.is_none() && !crate::session::list().contains(&target) {
            self.error_occurred(format!("There is no session called \"{target}\"."));
            return;
        }
        self.as_mut().save_session_files();

        crate::session::suspend_writes(true);

        let (owned_keys, running, idle): (Vec<String>, Vec<u64>, Vec<u64>) = {
            let sgs = &self.rust().subgraphs;
            let mut keys: Vec<String> = sgs
                .defs
                .iter()
                .flat_map(|d| d.node_specs().into_iter().map(|(k, _)| k))
                .collect();
            keys.extend(sgs.vdevs.iter().map(|v| v.key()));
            let (mut running, mut idle) = (Vec::new(), Vec::new());
            if let Some(mgr) = self.rust().plugin_manager.as_ref() {
                for (id, info) in mgr.active_instances() {
                    if info.active && info.pw_node_id.is_some() {
                        running.push(*id);
                    } else {
                        idle.push(*id);
                    }
                }
            }
            (keys, running, idle)
        };
        for key in owned_keys {
            self.send_owned(key, None);
        }
        if let Some(ref tx) = self.rust().cmd_tx {
            for instance_id in running.iter().chain(&idle) {
                let _ = tx.send(PwCommand::RemovePlugin {
                    instance_id: *instance_id,
                });
            }
        }
        for instance_id in idle {
            if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager {
                mgr.remove_instance(instance_id);
            }
            self.as_mut().drop_plugin_midi_mappings(instance_id);
        }
        self.as_mut().rust_mut().session_swap = Some(SessionSwap {
            target,
            renames,
            started: Instant::now(),
            saving: false,
        });
    }

    pub(super) fn poll_session_swap(mut self: Pin<&mut Self>) {
        const GIVE_UP_AFTER: Duration = Duration::from_secs(8);
        let Some(swap) = self.rust().session_swap.as_ref().filter(|swap| !swap.saving) else {
            return;
        };
        let drained = self
            .rust()
            .plugin_manager
            .as_ref()
            .is_none_or(|mgr| mgr.active_instances().is_empty());
        if !drained && swap.started.elapsed() < GIVE_UP_AFTER {
            return;
        }
        if !drained {
            log::warn!("Old plugins did not all stop in time; switching session anyway");
        }
        let (target, renames) = (swap.target.clone(), swap.renames.clone());
        self.as_mut().finish_session_swap(target, renames);
    }

    fn finish_session_swap(mut self: Pin<&mut Self>, mut target: String, renames: Option<String>) {
        self.as_mut().rust_mut().session_swap = None;
        if let Some(name) = renames {
            if let Err(e) = crate::session::rename(&name, &target) {
                self.as_mut().error_occurred(e);
                target = name;
            }
        } else if let Err(e) = crate::session::activate(&target) {
            crate::session::suspend_writes(false);
            self.as_mut().error_occurred(String::from(&e));
            return;
        }

        crate::PLUGINS_FROZEN.store(false, std::sync::atomic::Ordering::SeqCst);
        list_clear(&LOAD_FAILED);
        list_clear(&SAVE_BLOCKED);
        {
            let mut rust = self.as_mut().rust_mut();
            rust.plugins_frozen = false;
            rust.plugins_load_failed = false;
            rust.restore_instance_ids.clear();
            rust.reconnect_instances.clear();
            rust.restore_started_at = None;
            rust.restore_batch_size = 0;
            rust.pending_links.clear();
            rust.last_graph_links.clear();
            rust.forgotten_link_nodes.clear();
            rust.links_retry_due = false;
            rust.links_dirty = false;
            rust.links_dirty_since = None;
            rust.links_suppressed_until = None;
            rust.params_dirty = false;
            rust.params_dirty_since = None;
            rust.preset_state_refresh.clear();
            rust.midi_mappings.clear();
            rust.dormant_midi_mappings.clear();
            rust.midi_learn_target = None;
            rust.last_learned_mapping = None;
            rust.pending_conflict_mapping = None;
            rust.state_request_sent_at = None;
            rust.last_state_autosave = Instant::now();
            rust.subgraphs = Subgraphs::default();
            if let Some(ref mut mgr) = rust.plugin_manager {
                mgr.reset_for_new_session();
            }
        }
        if let Some(ref tx) = self.rust().cmd_tx {
            let _ = tx.send(PwCommand::CancelMidiLearn);
        }
        crate::session::suspend_writes(false);

        self.as_mut().load_rules_and_default_node();
        self.as_mut().rust_mut().rules_loaded = true;
        self.as_mut().begin_session_restore();
        self.as_mut().rust_mut().links_retry_due = true;
        self.as_mut().finish_plugin_startup();
        self.as_mut().refresh_cache();
        self.as_mut().sync_tray_plugins();
        self.as_mut().subgraphs_changed();
        self.as_mut().session_changed();
        self.as_mut().graph_changed();
        log::info!("Session \"{target}\" is open");
    }

    pub(super) fn save_session_now(mut self: Pin<&mut Self>) {
        if self.plugins_persistable() {
            self.as_mut()
                .collect_plugin_states_blocking(Duration::from_secs(3));
        }
        self.save_session_files();
    }

    pub(super) fn save_session_files(mut self: Pin<&mut Self>) {
        if !self.links_persist_suppressed() {
            self.as_mut().persist_links_now();
        }
        persist_active_plugins(self.rust().plugin_manager.as_ref());
        self.as_mut().persist_midi();
        self.persist_subgraphs();
        wait_until_saved();
    }

    pub fn request_quit(mut self: Pin<&mut Self>) {
        log::info!("Quit requested");
        self.as_mut().stop_extensions();
        self.as_mut().rust_mut().control = None;
        self.as_mut().release_held_keys();
        self.as_mut().save_session_now();
        self.as_mut().finish_saves_before_quit();
        self.as_mut().flush_hw_memory();
        crate::lv2::ui::shutdown_ui_thread();
        wait_until_saved();
        crate::exit_now(0);
    }
}

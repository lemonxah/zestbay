use super::*;

const GIVE_UP_AFTER: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub(super) enum AfterStates {
    SwitchSession,
    SaveForSessionManager,
    DuplicateSubgraph { id: String, x: f64, y: f64 },
    SaveTemplate { id: String, name: String },
    DuplicateSession { name: String, new_name: String },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Progress {
    Queued,
    Asked,
    Answered,
}

pub(super) struct StateWait {
    then: AfterStates,
    since: Instant,
    progress: Progress,
}

impl AppController {
    pub(super) fn once_plugins_answer(mut self: Pin<&mut Self>, then: AfterStates) {
        if !self.plugins_persistable() {
            self.continue_after_states(then);
            return;
        }
        self.as_mut().rust_mut().state_waits.push(StateWait {
            then,
            since: Instant::now(),
            progress: Progress::Queued,
        });
        self.as_mut().ask_for_queued_states();
        self.finish_state_waits();
    }

    fn ask_for_queued_states(mut self: Pin<&mut Self>) {
        let queued = self.rust().state_waits.iter().any(|w| w.progress == Progress::Queued);
        if !queued || self.rust().state_request_sent_at.is_some() {
            return;
        }
        let sent = self
            .rust()
            .cmd_tx
            .as_ref()
            .is_some_and(|tx| tx.send(PwCommand::RequestPluginStates).is_ok());
        let now = Instant::now();
        let mut rust = self.as_mut().rust_mut();
        if sent {
            rust.state_request_sent_at = Some(now);
            rust.last_state_autosave = now;
        }
        for wait in rust.state_waits.iter_mut().filter(|w| w.progress == Progress::Queued) {
            wait.progress = if sent { Progress::Asked } else { Progress::Answered };
        }
    }

    pub(super) fn plugin_states_answered(mut self: Pin<&mut Self>) {
        for wait in self.as_mut().rust_mut().state_waits.iter_mut() {
            if wait.progress == Progress::Asked {
                wait.progress = Progress::Answered;
            }
        }
        self.ask_for_queued_states();
    }

    pub(super) fn finish_state_waits(mut self: Pin<&mut Self>) {
        if self.rust().state_waits.is_empty() {
            return;
        }
        let waits = std::mem::take(&mut self.as_mut().rust_mut().state_waits);
        let (ready, waiting): (Vec<_>, Vec<_>) = waits
            .into_iter()
            .partition(|w| w.progress == Progress::Answered || w.since.elapsed() >= GIVE_UP_AFTER);
        self.as_mut().rust_mut().state_waits = waiting;
        for wait in ready {
            if wait.progress != Progress::Answered {
                log::warn!("Not every plugin reported its state in time; using the last known states");
            }
            self.as_mut().continue_after_states(wait.then);
        }
    }

    pub(super) fn finish_saves_before_quit(mut self: Pin<&mut Self>) {
        for wait in std::mem::take(&mut self.as_mut().rust_mut().state_waits) {
            if matches!(
                wait.then,
                AfterStates::SaveForSessionManager | AfterStates::SaveTemplate { .. } | AfterStates::DuplicateSession { .. }
            ) {
                self.as_mut().continue_after_states(wait.then);
            }
        }
    }

    fn continue_after_states(self: Pin<&mut Self>, then: AfterStates) {
        match then {
            AfterStates::SwitchSession => self.leave_session(),
            AfterStates::SaveForSessionManager => self.finish_session_manager_save(),
            AfterStates::DuplicateSubgraph { id, x, y } => self.insert_subgraph_copy(&id, x, y),
            AfterStates::SaveTemplate { id, name } => self.write_subgraph_template(&id, name),
            AfterStates::DuplicateSession { name, new_name } => self.duplicate_open_session(&name, &new_name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lv2::state::StateEntry;

    const HOME_ENV: &str = "ZESTBAY_STATE_WAITS_TEST";
    const GATE: u64 = 11;

    struct Bench {
        controller: AppController,
        commands: Receiver<PwCommand>,
        events: Sender<PwEvent>,
    }

    impl Bench {
        fn new(home: &std::path::Path) -> Self {
            let look = demo::Look { dark: true, palette: "zest", wires: "bezier" };
            let mut controller = demo::controller(home, &look);
            let (cmd_tx, commands) = std::sync::mpsc::channel();
            let (events, event_rx) = std::sync::mpsc::channel();
            {
                let mut rust = Pin::new(&mut controller).rust_mut();
                rust.cmd_tx = Some(cmd_tx);
                rust.event_rx = Some(event_rx);
                rust.plugin_scan_progress = 1.0;
                rust.rules_loaded = true;
                rust.plugin_manager.as_mut().unwrap().finish_startup();
            }
            Self { controller, commands, events }
        }

        fn ctl(&mut self) -> Pin<&mut AppController> {
            Pin::new(&mut self.controller)
        }

        fn poll(&mut self) -> Vec<UiSignal> {
            self.ctl().poll_events();
            self.controller.take_signals()
        }

        fn requests(&self) -> usize {
            self.commands.try_iter().filter(|c| matches!(c, PwCommand::RequestPluginStates)).count()
        }

        fn say(&self, event: PluginEvent) {
            self.events.send(PwEvent::Plugin(event)).unwrap();
        }

        fn answer(&self, value: u8) {
            self.say(PluginEvent::PluginStateSaved { instance_id: GATE, lv2_state: state(value), blob: None });
            self.say(PluginEvent::PluginStatesDone);
        }

        fn subgraphs(&self) -> usize {
            self.controller.rust().subgraphs.defs.len()
        }

        fn template(&self, name: &str) -> Option<String> {
            std::fs::read_to_string(config_path("subgraph_templates").join(format!("{name}.json"))).ok()
        }
    }

    fn state(value: u8) -> Vec<StateEntry> {
        vec![StateEntry {
            key_uri: "urn:test:key".into(),
            type_uri: "urn:test:type".into(),
            value: vec![value; 3],
            flags: 0,
            urid_references: Vec::new(),
        }]
    }

    #[test]
    fn work_that_needs_plugin_states_does_not_hold_up_the_window() {
        let home = std::env::temp_dir().join(format!("zestbay-waits-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "ui::controller::state_waits::tests::wait_for_plugin_states", "--nocapture"])
            .env_clear()
            .env("PATH", &home)
            .env("HOME", &home)
            .env("XDG_RUNTIME_DIR", &home)
            .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/no-bus", home.display()))
            .env(HOME_ENV, &home)
            .current_dir(&home)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&home);
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let (out, err) = (text(&result.stdout), text(&result.stderr));
        assert!(result.status.success() && out.contains("every wait finished"), "{out}\n{err}");
    }

    #[test]
    #[ignore = "started by work_that_needs_plugin_states_does_not_hold_up_the_window in a private home"]
    fn wait_for_plugin_states() {
        let Some(home) = std::env::var_os(HOME_ENV).map(PathBuf::from) else {
            return;
        };
        let mut bench = Bench::new(&home);
        bench.poll();
        assert_eq!(bench.requests(), 0);

        let before = bench.subgraphs();
        bench.ctl().duplicate_subgraph("sg-1".into(), 10.0, 20.0);
        assert_eq!(bench.requests(), 1);
        bench.poll();
        assert_eq!(bench.subgraphs(), before);
        bench.answer(1);
        let signals = bench.poll();
        assert_eq!(bench.subgraphs(), before + 1);
        let placed = signals.iter().position(|s| matches!(s, UiSignal::SubgraphDuplicated(_))).unwrap();
        let shown = signals.iter().position(|s| *s == UiSignal::SubgraphsChanged).unwrap();
        assert!(placed < shown);
        let copy = bench.controller.rust().subgraphs.defs.last().unwrap().members[0].clone();
        let plugins = bench.controller.rust().plugin_manager.as_ref().unwrap();
        assert_eq!(plugins.find_by_stable_id(&copy).unwrap().lv2_state, state(1));

        bench.requests();
        bench.ctl().rust_mut().state_request_sent_at = Some(Instant::now());
        bench.ctl().save_subgraph_template("sg-1".into(), "busy".into());
        assert_eq!(bench.requests(), 0);
        bench.answer(2);
        bench.poll();
        assert_eq!(bench.requests(), 1);
        assert!(bench.template("busy").is_none());
        bench.answer(3);
        bench.poll();
        assert!(bench.template("busy").unwrap().contains("urn:test:key"));
        assert!(bench.controller.rust().state_waits.is_empty());

        bench.ctl().save_subgraph_template("sg-1".into(), "silent".into());
        bench.poll();
        assert!(bench.template("silent").is_none());
        bench.ctl().rust_mut().state_waits[0].since -= GIVE_UP_AFTER;
        bench.poll();
        assert!(bench.template("silent").is_some());
        bench.say(PluginEvent::PluginStatesDone);
        bench.poll();

        bench.ctl().save_subgraph_template("sg-1".into(), "first".into());
        assert!(bench.ctl().begin_session_swap("live").unwrap_err().contains("still saving"));
        bench.answer(4);
        bench.poll();
        bench.requests();

        bench.ctl().begin_session_duplicate("studio", "live").unwrap_err();
        bench.ctl().begin_session_duplicate("studio", "backup").unwrap();
        assert_eq!(bench.requests(), 1);
        bench.poll();
        assert!(!crate::session::list().iter().any(|s| s == "backup"));
        bench.answer(6);
        assert!(bench.poll().contains(&UiSignal::SessionListChanged));
        let copy = crate::session::sessions_dir().join("backup/plugins.json");
        let copied: Vec<SavedPlugin> = serde_json::from_slice(&std::fs::read(copy).unwrap()).unwrap();
        assert_eq!(copied.iter().find(|p| p.stable_id == "s11").unwrap().lv2_state, state(6));
        assert_eq!(crate::session::current_name().as_deref(), Some("studio"));
        bench.ctl().begin_session_rename("backup", "studio").unwrap_err();
        bench.ctl().begin_session_rename("backup", "archive").unwrap();
        assert!(bench.controller.rust().session_swap.is_none());
        assert!(crate::session::list().iter().any(|s| s == "archive"));

        bench.ctl().begin_session_swap("live").unwrap();
        assert_eq!(bench.requests(), 1);
        assert!(bench.ctl().begin_session_swap("live").is_err());
        bench.ctl().duplicate_subgraph("sg-1".into(), 0.0, 0.0);
        bench.ctl().rename_plugin(GATE as u32, "Renamed while waiting".into());
        bench.ctl().rust_mut().session_swap.as_mut().unwrap().started -= Duration::from_secs(60);
        bench.poll();
        assert_eq!(bench.controller.rust().state_waits.len(), 1);
        assert!(!crate::session::writes_suspended());
        assert_eq!(crate::session::current_name().as_deref(), Some("studio"));
        let old = config_path("plugins.json");
        bench.answer(5);
        bench.poll();
        assert!(crate::session::writes_suspended());
        let saved: Vec<SavedPlugin> = serde_json::from_slice(&std::fs::read(&old).unwrap()).unwrap();
        let gate = saved.iter().find(|p| p.stable_id == "s11").unwrap();
        assert_eq!((gate.display_name.as_str(), &gate.lv2_state), ("Renamed while waiting", &state(5)));

        let leaving: Vec<u64> = bench
            .commands
            .try_iter()
            .filter_map(|c| match c {
                PwCommand::RemovePlugin { instance_id } => Some(instance_id),
                _ => None,
            })
            .collect();
        assert!(leaving.contains(&GATE));
        for instance_id in leaving {
            bench.say(PluginEvent::PluginRemoved { instance_id });
        }
        bench.poll();
        bench.poll();
        assert_eq!(crate::session::current_name().as_deref(), Some("live"));
        assert!(!crate::session::writes_suspended() && bench.controller.rust().session_swap.is_none());

        bench.ctl().begin_session_swap("gone").unwrap_err();

        bench.ctl().begin_session_rename("live", "stage").unwrap();
        assert!(bench.poll().contains(&UiSignal::SessionChanged));
        assert_eq!(crate::session::current_name().as_deref(), Some("stage"));
        assert_eq!(crate::session::remembered_name(), "stage");
        assert_eq!(config_path("plugins.json"), crate::session::sessions_dir().join("stage/plugins.json"));
        assert!(!crate::session::list().iter().any(|s| s == "live"));
        assert!(!crate::session::writes_suspended() && bench.controller.rust().session_swap.is_none());

        bench.ctl().begin_session_rename("stage", "taken").unwrap();
        std::fs::create_dir_all(crate::session::sessions_dir().join("taken")).unwrap();
        let signals = bench.poll();
        assert!(signals.iter().any(|s| matches!(s, UiSignal::ErrorOccurred(e) if e.contains("already exists"))));
        assert!(signals.contains(&UiSignal::SessionChanged));
        assert_eq!(crate::session::current_name().as_deref(), Some("stage"));
        assert!(!crate::session::writes_suspended() && bench.controller.rust().session_swap.is_none());
        println!("every wait finished");
    }
}

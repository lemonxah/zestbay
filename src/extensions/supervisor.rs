use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::manifest::{Installed, Manifest};

const CRASH_WINDOW: Duration = Duration::from_secs(60);
const MAX_EXITS: usize = 4;
const STOP_GRACE: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunState {
    Off,
    Running,
    Waiting(Instant),
    Failed(String),
}

#[derive(Default)]
struct Slot {
    child: Option<Child>,
    stopping: Option<JoinHandle<()>>,
    exits: Vec<Instant>,
    state: Option<RunState>,
    last_exit: String,
}

impl Slot {
    fn wait_until_stopped(&mut self) {
        if let Some(thread) = self.stopping.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Default)]
pub struct Supervisor {
    slots: HashMap<String, Slot>,
}

pub fn restart_delay(exits: &mut Vec<Instant>, now: Instant) -> Option<Duration> {
    exits.retain(|t| now.duration_since(*t) < CRASH_WINDOW);
    exits.push(now);
    if exits.len() >= MAX_EXITS {
        return None;
    }
    Some(Duration::from_secs(1 << (exits.len() - 1)))
}

fn exit_text(status: std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(0), _) => "it quit".into(),
        (Some(code), _) => format!("it quit with status {code}"),
        (None, Some(sig)) => format!("it was stopped by signal {sig}"),
        _ => "it quit".into(),
    }
}

fn spawn(ext: &Installed, manifest: &Manifest, socket: &Path, data_root: &Path) -> std::io::Result<Child> {
    use std::os::unix::process::CommandExt;
    let program = &manifest.command[0];
    let program = if program.contains('/') { ext.dir.join(program) } else { program.into() };
    let data = data_root.join(&ext.id);
    std::fs::create_dir_all(&data)?;
    let mut cmd = Command::new(program);
    cmd.args(&manifest.command[1..])
        .current_dir(&ext.dir)
        .env(zestbay_ctl::SOCKET_ENV, socket)
        .env(zestbay_ctl::ext::EXTENSION_ENV, &ext.id)
        .env(zestbay_ctl::ext::PROTOCOL_ENV, zestbay_ctl::ext::PROTOCOL.to_string())
        .env(zestbay_ctl::ext::DATA_ENV, &data)
        .stdin(Stdio::null())
        .process_group(0);
    crate::session::apply_to_child(&mut cmd);
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    cmd.spawn()
}

fn signal_group(child: &Child, sig: i32) {
    let pid = child.id() as i32;
    if pid > 0 {
        unsafe {
            libc::kill(-pid, sig);
        }
    }
}

fn stop_children(mut children: Vec<Child>) {
    for c in &children {
        signal_group(c, libc::SIGTERM);
    }
    let deadline = Instant::now() + STOP_GRACE;
    while Instant::now() < deadline {
        children.retain_mut(|c| !matches!(c.try_wait(), Ok(Some(_)) | Err(_)));
        if children.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    for mut c in children {
        signal_group(&c, libc::SIGKILL);
        let _ = c.wait();
    }
}

impl Supervisor {
    pub fn state(&self, id: &str) -> RunState {
        self.slots.get(id).and_then(|s| s.state.clone()).unwrap_or(RunState::Off)
    }

    pub fn last_exit(&self, id: &str) -> &str {
        self.slots.get(id).map(|s| s.last_exit.as_str()).unwrap_or("")
    }

    pub fn stop(&mut self, id: &str) {
        if let Some(slot) = self.slots.get_mut(id) {
            if let Some(child) = slot.child.take() {
                slot.wait_until_stopped();
                signal_group(&child, libc::SIGTERM);
                slot.stopping = std::thread::Builder::new()
                    .name("ext-stop".into())
                    .spawn(move || {
                        stop_children(vec![child]);
                        crate::wake::request();
                    })
                    .inspect_err(|e| log::error!("Extension {id}: could not wait for it to stop: {e}"))
                    .ok();
            }
            slot.state = Some(RunState::Off);
        }
    }

    pub fn stop_and_wait(&mut self, id: &str) {
        self.stop(id);
        if let Some(slot) = self.slots.get_mut(id) {
            slot.wait_until_stopped();
        }
    }

    pub fn stops(&self, id: &str) -> bool {
        self.slots.get(id).is_some_and(|s| s.stopping.is_some())
    }

    pub fn is_stopping(&self) -> bool {
        self.slots.values().any(|s| s.stopping.is_some())
    }

    pub fn restart(&mut self, id: &str) {
        self.stop(id);
        if let Some(slot) = self.slots.get_mut(id) {
            slot.exits.clear();
            slot.last_exit.clear();
        }
    }

    pub fn stop_all(&mut self) {
        let children: Vec<Child> = self.slots.values_mut().filter_map(|s| s.child.take()).collect();
        for slot in self.slots.values_mut() {
            slot.state = Some(RunState::Off);
        }
        stop_children(children);
        for slot in self.slots.values_mut() {
            slot.wait_until_stopped();
        }
    }

    pub fn sync(
        &mut self,
        installed: &[Installed],
        enabled: &BTreeSet<String>,
        socket: &Path,
        data_root: &Path,
        now: Instant,
    ) -> bool {
        let mut changed = false;
        for slot in self.slots.values_mut() {
            if slot.stopping.as_ref().is_some_and(|t| t.is_finished()) {
                slot.wait_until_stopped();
            }
        }
        let wanted: Vec<(&Installed, &Manifest)> = installed
            .iter()
            .filter(|i| enabled.contains(&i.id))
            .filter_map(|i| i.manifest.as_ref().ok().map(|m| (i, m)))
            .collect();
        let stale: Vec<String> = self
            .slots
            .iter()
            .filter(|(id, s)| s.child.is_some() && !wanted.iter().any(|(i, _)| &i.id == *id))
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale {
            log::info!("Extension {id}: stopping");
            self.stop(&id);
            changed = true;
        }
        for (ext, manifest) in wanted {
            let slot = self.slots.entry(ext.id.clone()).or_default();
            if let Some(child) = slot.child.as_mut() {
                let exited = match child.try_wait() {
                    Ok(Some(status)) => Some(exit_text(status)),
                    Ok(None) => None,
                    Err(e) => Some(format!("could not check on it: {e}")),
                };
                let Some(text) = exited else {
                    continue;
                };
                slot.child = None;
                slot.last_exit = text.clone();
                changed = true;
                match restart_delay(&mut slot.exits, now) {
                    Some(delay) => {
                        log::warn!("Extension {}: {text}; starting it again in {}s", ext.id, delay.as_secs());
                        slot.state = Some(RunState::Waiting(now + delay));
                    }
                    None => {
                        log::warn!("Extension {}: {text}; it keeps stopping, so it stays off", ext.id);
                        slot.state = Some(RunState::Failed(format!("{text} and kept stopping")));
                    }
                }
                continue;
            }
            if slot.stopping.is_some() {
                continue;
            }
            let due = match slot.state {
                None | Some(RunState::Off) => true,
                Some(RunState::Waiting(at)) => now >= at,
                Some(RunState::Running) | Some(RunState::Failed(_)) => false,
            };
            if !due {
                continue;
            }
            changed = true;
            match spawn(ext, manifest, socket, data_root) {
                Ok(child) => {
                    log::info!("Extension {}: started (pid {})", ext.id, child.id());
                    slot.child = Some(child);
                    slot.state = Some(RunState::Running);
                }
                Err(e) => {
                    log::warn!("Extension {}: could not start {:?}: {e}", ext.id, manifest.command[0]);
                    slot.state = Some(RunState::Failed(format!("could not start {}: {e}", manifest.command[0])));
                }
            }
        }
        changed
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        self.stop_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restarts_back_off_and_give_up() {
        let start = Instant::now();
        let mut exits = Vec::new();
        assert_eq!(restart_delay(&mut exits, start), Some(Duration::from_secs(1)));
        assert_eq!(restart_delay(&mut exits, start + Duration::from_secs(2)), Some(Duration::from_secs(2)));
        assert_eq!(restart_delay(&mut exits, start + Duration::from_secs(5)), Some(Duration::from_secs(4)));
        assert_eq!(restart_delay(&mut exits, start + Duration::from_secs(10)), None);
        let later = start + Duration::from_secs(200);
        assert_eq!(restart_delay(&mut exits, later), Some(Duration::from_secs(1)));
    }

    fn installed(root: &Path, id: &str, command: &[&str]) -> Installed {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        Installed {
            id: id.into(),
            dir,
            manifest: Ok(Manifest {
                name: id.into(),
                description: String::new(),
                version: String::new(),
                command: command.iter().map(|s| s.to_string()).collect(),
                protocol: 1,
                zestbay: String::new(),
                permissions: Vec::new(),
                requires: Vec::new(),
                author: String::new(),
                license: String::new(),
                homepage: String::new(),
                tags: Vec::new(),
            }),
        }
    }

    #[test]
    fn starts_enabled_extensions_and_stops_disabled_ones() {
        let root = std::env::temp_dir().join(format!("zestbay-sup-{}", uuid::Uuid::new_v4()));
        let list = vec![installed(&root, "sleeper", &["sleep", "30"]), installed(&root, "missing", &["./nope"])];
        let socket = root.join("control.sock");
        let mut sup = Supervisor::default();
        let mut enabled: BTreeSet<String> = ["sleeper".to_string(), "missing".to_string()].into();
        let now = Instant::now();
        assert!(sup.sync(&list, &enabled, &socket, &root.join("data"), now));
        assert_eq!(sup.state("sleeper"), RunState::Running);
        assert!(root.join("data").join("sleeper").is_dir());
        assert!(matches!(sup.state("missing"), RunState::Failed(ref e) if e.contains("could not start")));
        assert!(!sup.sync(&list, &enabled, &socket, &root.join("data"), now));
        enabled.remove("sleeper");
        assert!(sup.sync(&list, &enabled, &socket, &root.join("data"), now));
        assert_eq!(sup.state("sleeper"), RunState::Off);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_stubborn_extension_stops_in_the_background_before_it_starts_again() {
        let root = std::env::temp_dir().join(format!("zestbay-sup-{}", uuid::Uuid::new_v4()));
        let list = vec![installed(&root, "stubborn", &["sh", "-c", "trap '' TERM; touch ready; while :; do sleep 0.05; done"])];
        let (socket, data) = (root.join("control.sock"), root.join("data"));
        let mut sup = Supervisor::default();
        let enabled: BTreeSet<String> = ["stubborn".to_string()].into();
        let now = Instant::now();
        sup.sync(&list, &enabled, &socket, &data, now);
        let ready = root.join("stubborn").join("ready");
        for _ in 0..500 {
            if ready.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(ready.exists());
        let old = sup.slots["stubborn"].child.as_ref().unwrap().id() as i32;
        let alive = || unsafe { libc::kill(old, 0) == 0 };

        let began = Instant::now();
        sup.restart("stubborn");
        assert!(began.elapsed() < STOP_GRACE / 2, "{:?}", began.elapsed());
        assert!(sup.is_stopping() && alive());
        sup.sync(&list, &enabled, &socket, &data, now);
        assert!(sup.slots["stubborn"].child.is_none());

        for _ in 0..500 {
            sup.sync(&list, &enabled, &socket, &data, now);
            if sup.state("stubborn") == RunState::Running {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(sup.state("stubborn"), RunState::Running);
        assert!(!alive() && !sup.is_stopping());

        sup.stop_and_wait("stubborn");
        assert!(!sup.is_stopping());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_extension_that_quits_is_started_again_later() {
        let root = std::env::temp_dir().join(format!("zestbay-sup-{}", uuid::Uuid::new_v4()));
        let list = vec![installed(&root, "quitter", &["true"])];
        let socket = root.join("control.sock");
        let mut sup = Supervisor::default();
        let enabled: BTreeSet<String> = ["quitter".to_string()].into();
        let now = Instant::now();
        sup.sync(&list, &enabled, &socket, &root.join("data"), now);
        let mut waited = false;
        for _ in 0..200 {
            sup.sync(&list, &enabled, &socket, &root.join("data"), now);
            if matches!(sup.state("quitter"), RunState::Waiting(_)) {
                waited = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(waited);
        assert_eq!(sup.last_exit("quitter"), "it quit");
        sup.sync(&list, &enabled, &socket, &root.join("data"), now + Duration::from_secs(2));
        assert_eq!(sup.state("quitter"), RunState::Running);
        sup.restart("quitter");
        assert_eq!(sup.state("quitter"), RunState::Off);
        assert_eq!(sup.last_exit("quitter"), "");
        std::fs::remove_dir_all(root).unwrap();
    }
}

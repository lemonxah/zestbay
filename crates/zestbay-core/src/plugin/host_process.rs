use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::pipewire::{PluginEvent, PwCommand, PwEvent};

pub const EXIT_PIPEWIRE_LOST: i32 = 75;
const BACKLOG_WARNING: usize = 4096;
const QUIT_GRACE: Duration = Duration::from_secs(3);
const CPU_REPORT_INTERVAL: Duration = Duration::from_secs(1);

static CHILD_PIDS: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

pub fn child_pids() -> Vec<u32> {
    CHILD_PIDS
        .lock()
        .map(|pids| pids.iter().flatten().copied().collect())
        .unwrap_or_default()
}

fn track_pid(pid: u32, alive: bool) {
    if let Ok(mut pids) = CHILD_PIDS.lock() {
        let set = pids.get_or_insert_with(HashSet::new);
        if alive {
            set.insert(pid);
        } else {
            set.remove(&pid);
        }
    }
}

#[derive(Debug)]
pub enum RemoteMsg {
    Event {
        instance_id: u64,
        generation: u32,
        event: PluginEvent,
    },
    Exited {
        instance_id: u64,
        generation: u32,
        exit: ChildExit,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChildExit {
    PipeWireLost,
    Code(i32),
    Signal(i32),
    Unknown,
}

impl ChildExit {
    fn from_status(status: std::io::Result<ExitStatus>) -> Self {
        match status {
            Ok(s) => match (s.code(), s.signal()) {
                (Some(EXIT_PIPEWIRE_LOST), _) => ChildExit::PipeWireLost,
                (Some(code), _) => ChildExit::Code(code),
                (None, Some(sig)) => ChildExit::Signal(sig),
                (None, None) => ChildExit::Unknown,
            },
            Err(_) => ChildExit::Unknown,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            ChildExit::PipeWireLost => "lost its PipeWire connection".to_string(),
            ChildExit::Code(code) => format!("closed itself (exit code {code})"),
            ChildExit::Signal(sig) => format!(
                "crashed ({})",
                crate::plugin::sandbox::signal_name(*sig)
            ),
            ChildExit::Unknown => "stopped for an unknown reason".to_string(),
        }
    }
}

const HOST_BINARY: &str = "zestbay-plugin-host";

fn host_command() -> std::io::Result<Command> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().map(std::path::Path::to_path_buf);
    let candidates = [
        dir.as_ref().map(|d| d.join(HOST_BINARY)),
        dir.as_ref().map(|d| d.join("../lib/zestbay").join(HOST_BINARY)),
        Some(std::path::PathBuf::from("/usr/lib/zestbay").join(HOST_BINARY)),
        Some(std::path::PathBuf::from("/usr/local/lib/zestbay").join(HOST_BINARY)),
    ];
    let mut cmd = match candidates.into_iter().flatten().find(|p| p.is_file()) {
        Some(host) => Command::new(host),
        None => {
            log::warn!("{} not found; hosting plugins with the main binary", HOST_BINARY);
            let mut cmd = Command::new(exe);
            cmd.arg("--host-plugin");
            cmd
        }
    };
    cmd.env_remove(crate::RENDERER_ENV);
    crate::session::apply_to_child(&mut cmd);
    crate::plugin::paths::apply_to_child(&mut cmd);
    Ok(cmd)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Slot {
    Parameter(u64, usize),
    Bypass(u64),
}

fn slot_of(cmd: &PwCommand) -> Option<Slot> {
    match cmd {
        PwCommand::SetPluginParameter {
            instance_id,
            port_index,
            ..
        } => Some(Slot::Parameter(*instance_id, *port_index)),
        PwCommand::SetPluginBypass { instance_id, .. } => Some(Slot::Bypass(*instance_id)),
        _ => None,
    }
}

struct Entry {
    slot: Option<Slot>,
    line: String,
}

#[derive(Default)]
struct Backlog {
    queue: VecDeque<Entry>,
    head: u64,
    latest: HashMap<Slot, u64>,
    closed: bool,
    warned: bool,
}

impl Backlog {
    fn push(&mut self, slot: Option<Slot>, line: String) -> bool {
        if self.closed {
            return false;
        }
        match slot {
            Some(slot) => {
                let waiting = self
                    .latest
                    .get(&slot)
                    .and_then(|seq| seq.checked_sub(self.head))
                    .and_then(|index| self.queue.get_mut(index as usize));
                if let Some(entry) = waiting {
                    entry.line = line;
                    return true;
                }
                self.latest.insert(slot, self.head + self.queue.len() as u64);
            }
            None => self.latest.clear(),
        }
        self.queue.push_back(Entry { slot, line });
        true
    }

    fn pop(&mut self) -> Option<String> {
        let entry = self.queue.pop_front()?;
        if let Some(slot) = entry.slot
            && self.latest.get(&slot) == Some(&self.head)
        {
            self.latest.remove(&slot);
        }
        self.head += 1;
        if self.queue.is_empty() {
            self.warned = false;
        }
        Some(entry.line)
    }

    fn fail(&mut self) {
        self.closed = true;
        self.queue.clear();
        self.latest.clear();
    }

    fn newly_behind(&mut self) -> Option<usize> {
        if self.warned || self.queue.len() < BACKLOG_WARNING {
            return None;
        }
        self.warned = true;
        Some(self.queue.len())
    }
}

#[derive(Default)]
struct Outbox {
    backlog: Mutex<Backlog>,
    ready: Condvar,
}

impl Outbox {
    fn push(&self, slot: Option<Slot>, line: String) -> (bool, Option<usize>) {
        let Ok(mut backlog) = self.backlog.lock() else {
            return (false, None);
        };
        let queued = backlog.push(slot, line);
        let behind = backlog.newly_behind();
        drop(backlog);
        if queued {
            self.ready.notify_one();
        }
        (queued, behind)
    }

    fn next(&self) -> Option<String> {
        let mut backlog = self.backlog.lock().ok()?;
        loop {
            if let Some(line) = backlog.pop() {
                return Some(line);
            }
            if backlog.closed {
                return None;
            }
            backlog = self.ready.wait(backlog).ok()?;
        }
    }

    fn close(&self) {
        if let Ok(mut backlog) = self.backlog.lock() {
            backlog.closed = true;
        }
        self.ready.notify_all();
    }

    fn fail(&self) {
        if let Ok(mut backlog) = self.backlog.lock() {
            backlog.fail();
        }
        self.ready.notify_all();
    }
}

pub struct PluginProcess {
    pid: u32,
    outbox: Arc<Outbox>,
}

impl Drop for PluginProcess {
    fn drop(&mut self) {
        self.outbox.close();
    }
}

impl PluginProcess {
    pub fn spawn(
        instance_id: u64,
        generation: u32,
        tick_ms: u64,
        cooldown_ms: u64,
        sink: pipewire::channel::Sender<RemoteMsg>,
    ) -> std::io::Result<Self> {
        let mut child = host_command()?
            .arg(tick_ms.to_string())
            .arg(cooldown_ms.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let pid = child.id();
        track_pid(pid, true);
        let stdin = child.stdin.take().ok_or_else(|| std::io::Error::other("no stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("no stdout"))?;

        let outbox = Arc::new(Outbox::default());
        let pending = outbox.clone();
        std::thread::Builder::new()
            .name(format!("plugin-{instance_id}-in"))
            .spawn(move || {
                let mut stdin = stdin;
                while let Some(line) = pending.next() {
                    if stdin.write_all(line.as_bytes()).is_err() || stdin.flush().is_err() {
                        pending.fail();
                        break;
                    }
                }
            })?;

        std::thread::Builder::new()
            .name(format!("plugin-{instance_id}-out"))
            .spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines() {
                    let Ok(line) = line else { break };
                    if line.trim().is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<PluginEvent>(&line) {
                        Ok(event) => {
                            if sink
                                .send(RemoteMsg::Event {
                                    instance_id,
                                    generation,
                                    event,
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                        Err(e) => log::warn!("Plugin host {}: bad message ({})", instance_id, e),
                    }
                }
                let exit = ChildExit::from_status(child.wait());
                track_pid(pid, false);
                let _ = sink.send(RemoteMsg::Exited {
                    instance_id,
                    generation,
                    exit,
                });
            })?;

        Ok(Self { pid, outbox })
    }

    pub fn send(&self, cmd: &PwCommand) -> bool {
        let Ok(mut line) = serde_json::to_string(cmd) else {
            return false;
        };
        line.push('\n');
        let (queued, behind) = self.outbox.push(slot_of(cmd), line);
        if let Some(waiting) = behind {
            log::warn!(
                "Plugin host {} is not reading its commands; {} are waiting for it",
                self.pid,
                waiting
            );
        }
        queued
    }

    pub fn quit(self) {
        let pid = self.pid;
        self.outbox.close();
        let _ = std::thread::Builder::new()
            .name("plugin-reaper".into())
            .spawn(move || {
                std::thread::sleep(QUIT_GRACE);
                if child_pids().contains(&pid) {
                    unsafe {
                        libc::kill(pid as i32, libc::SIGKILL);
                    }
                }
            });
    }
}

pub fn run_host_main(args: &[String]) -> ! {
    use std::os::fd::FromRawFd;
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        if libc::getppid() == 1 {
            libc::_exit(1);
        }
    }
    crate::session::adopt_from_env();
    let out_fd = unsafe { libc::fcntl(libc::STDOUT_FILENO, libc::F_DUPFD_CLOEXEC, 3) };
    if out_fd < 0 || unsafe { libc::dup2(libc::STDERR_FILENO, libc::STDOUT_FILENO) } < 0 {
        crate::exit_now(1);
    }
    let mut out = unsafe { std::fs::File::from_raw_fd(out_fd) };

    let tick_ms: u64 = args.first().and_then(|a| a.parse().ok()).unwrap_or(10);
    let cooldown_ms: u64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(50);

    let graph = crate::pipewire::GraphState::new();
    let (event_rx, cmd_tx) = crate::pipewire::start_isolated(graph, tick_ms, cooldown_ms);

    std::thread::Builder::new()
        .name("host-stdin".into())
        .spawn(move || {
            let stdin = std::io::stdin();
            for line in stdin.lock().lines() {
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<PwCommand>(&line) {
                    Ok(cmd) => {
                        if cmd_tx.send(cmd).is_err() {
                            break;
                        }
                    }
                    Err(e) => log::warn!("Plugin host: bad command ({})", e),
                }
            }
            crate::exit_now(0);
        })
        .unwrap_or_else(|_| crate::exit_now(1));

    let mut last_cpu = std::time::Instant::now();
    let mut last_signal = std::time::Instant::now();
    let mut reported = std::collections::HashMap::new();
    loop {
        let event = match event_rx.recv_timeout(Duration::from_millis(250)) {
            Ok(event) => Some(event),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                crate::exit_now(EXIT_PIPEWIRE_LOST)
            }
        };
        let mut outgoing: Vec<PluginEvent> = Vec::new();
        if let Some(PwEvent::Plugin(event)) = event {
            outgoing.push(event);
        }
        if last_signal.elapsed() >= crate::plugin::signal::REPORT_INTERVAL {
            last_signal = std::time::Instant::now();
            for (instance_id, signal) in crate::plugin::cpu_stats::global_cpu_tracker().signals(last_signal) {
                if reported.insert(instance_id, signal) != Some(signal) {
                    outgoing.push(PluginEvent::SignalChanged { instance_id, signal });
                }
            }
        }
        if last_cpu.elapsed() >= CPU_REPORT_INTERVAL {
            last_cpu = std::time::Instant::now();
            reported.clear();
            for (instance_id, _name, snapshot) in
                crate::plugin::cpu_stats::global_cpu_tracker().take_all_snapshots()
            {
                outgoing.push(PluginEvent::CpuSnapshot {
                    instance_id,
                    snapshot,
                });
            }
        }
        for event in outgoing {
            let Ok(mut line) = serde_json::to_string(&event) else {
                continue;
            };
            line.push('\n');
            if out.write_all(line.as_bytes()).is_err() || out.flush().is_err() {
                crate::exit_now(0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_reasons_are_classified() {
        let code = |c: i32| ChildExit::from_status(Ok(ExitStatus::from_raw(c << 8)));
        let sig = |s: i32| ChildExit::from_status(Ok(ExitStatus::from_raw(s)));
        assert_eq!(code(EXIT_PIPEWIRE_LOST), ChildExit::PipeWireLost);
        assert_eq!(code(1), ChildExit::Code(1));
        assert_eq!(code(0), ChildExit::Code(0));
        assert_eq!(sig(libc::SIGSEGV), ChildExit::Signal(libc::SIGSEGV));
        assert!(sig(libc::SIGSEGV).describe().contains("SIGSEGV"));
        assert!(code(3).describe().contains("exit code 3"));
    }

    fn parameter(port_index: usize, value: f32) -> (Option<Slot>, String) {
        let cmd = PwCommand::SetPluginParameter {
            instance_id: 7,
            port_index,
            value,
        };
        (slot_of(&cmd), serde_json::to_string(&cmd).unwrap())
    }

    fn other(display_name: &str) -> (Option<Slot>, String) {
        let cmd = PwCommand::RenamePlugin {
            instance_id: 7,
            display_name: display_name.to_string(),
        };
        (slot_of(&cmd), serde_json::to_string(&cmd).unwrap())
    }

    fn push(backlog: &mut Backlog, (slot, line): (Option<Slot>, String)) -> bool {
        backlog.push(slot, line)
    }

    fn drain(backlog: &mut Backlog) -> Vec<PwCommand> {
        std::iter::from_fn(|| backlog.pop())
            .map(|line| serde_json::from_str(&line).unwrap())
            .collect()
    }

    fn values(cmds: &[PwCommand]) -> Vec<(usize, f32)> {
        cmds.iter()
            .filter_map(|c| match c {
                PwCommand::SetPluginParameter {
                    port_index, value, ..
                } => Some((*port_index, *value)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn only_parameters_and_bypass_are_replaceable() {
        assert_eq!(parameter(3, 0.5).0, Some(Slot::Parameter(7, 3)));
        let bypass = PwCommand::SetPluginBypass {
            instance_id: 7,
            bypassed: true,
        };
        assert_eq!(slot_of(&bypass), Some(Slot::Bypass(7)));
        assert_eq!(other("x").0, None);
        assert_eq!(slot_of(&PwCommand::RequestPluginStates), None);
        assert_eq!(slot_of(&PwCommand::RemovePlugin { instance_id: 7 }), None);
    }

    #[test]
    fn a_dragged_slider_keeps_its_last_value() {
        let mut backlog = Backlog::default();
        for step in 0..100_000 {
            assert!(push(&mut backlog, parameter(3, step as f32)));
        }
        assert_eq!(backlog.queue.len(), 1);
        assert_eq!(values(&drain(&mut backlog)), vec![(3, 99_999.0)]);
    }

    #[test]
    fn every_parameter_of_a_big_plugin_is_kept() {
        let mut backlog = Backlog::default();
        for port in 0..5000 {
            assert!(push(&mut backlog, parameter(port, port as f32)));
        }
        let sent = values(&drain(&mut backlog));
        assert_eq!(sent.len(), 5000);
        assert!(sent.iter().enumerate().all(|(i, (port, value))| *port == i && *value == i as f32));
    }

    #[test]
    fn other_commands_are_never_merged_or_reordered() {
        let mut backlog = Backlog::default();
        for i in 0..3000 {
            assert!(push(&mut backlog, other(&format!("name {i}"))));
        }
        let sent = drain(&mut backlog);
        assert_eq!(sent.len(), 3000);
        assert!(sent.iter().enumerate().all(|(i, c)| matches!(
            c,
            PwCommand::RenamePlugin { display_name, .. } if *display_name == format!("name {i}")
        )));
    }

    #[test]
    fn a_value_is_not_moved_ahead_of_an_earlier_command() {
        let mut backlog = Backlog::default();
        push(&mut backlog, parameter(3, 1.0));
        push(&mut backlog, other("reload"));
        push(&mut backlog, parameter(3, 2.0));
        push(&mut backlog, parameter(3, 3.0));
        let sent = drain(&mut backlog);
        assert_eq!(sent.len(), 3);
        assert!(matches!(sent[1], PwCommand::RenamePlugin { .. }));
        assert_eq!(values(&sent), vec![(3, 1.0), (3, 3.0)]);
    }

    #[test]
    fn a_value_already_sent_is_not_overwritten() {
        let mut backlog = Backlog::default();
        push(&mut backlog, parameter(3, 1.0));
        push(&mut backlog, parameter(4, 1.0));
        assert_eq!(values(&[serde_json::from_str(&backlog.pop().unwrap()).unwrap()]), vec![(3, 1.0)]);
        push(&mut backlog, parameter(3, 2.0));
        push(&mut backlog, parameter(4, 2.0));
        assert_eq!(values(&drain(&mut backlog)), vec![(4, 2.0), (3, 2.0)]);
        push(&mut backlog, parameter(3, 5.0));
        assert_eq!(values(&drain(&mut backlog)), vec![(3, 5.0)]);
    }

    #[test]
    fn a_closed_backlog_delivers_what_it_has_and_takes_no_more() {
        let outbox = Outbox::default();
        let (slot, line) = parameter(3, 1.0);
        assert_eq!(outbox.push(slot, line), (true, None));
        outbox.close();
        let (slot, line) = parameter(3, 2.0);
        assert_eq!(outbox.push(slot, line), (false, None));
        assert!(outbox.next().is_some());
        assert!(outbox.next().is_none());
    }

    #[test]
    fn a_dead_host_takes_no_more() {
        let outbox = Outbox::default();
        let (slot, line) = other("x");
        outbox.push(slot, line);
        outbox.fail();
        let (slot, line) = other("y");
        assert_eq!(outbox.push(slot, line), (false, None));
        assert!(outbox.next().is_none());
    }

    #[test]
    fn a_waiting_writer_wakes_for_new_commands() {
        let outbox = Arc::new(Outbox::default());
        let reader = outbox.clone();
        let writer = std::thread::spawn(move || {
            let mut lines = Vec::new();
            while let Some(line) = reader.next() {
                lines.push(line);
            }
            lines
        });
        for i in 0..50 {
            let (slot, line) = other(&format!("n{i}"));
            assert!(outbox.push(slot, line).0);
        }
        outbox.close();
        assert_eq!(writer.join().unwrap().len(), 50);
    }

    #[test]
    fn a_stuck_host_is_reported_once() {
        let mut backlog = Backlog::default();
        let mut reports = 0;
        for i in 0..BACKLOG_WARNING * 2 {
            push(&mut backlog, other(&format!("n{i}")));
            reports += backlog.newly_behind().is_some() as usize;
        }
        assert_eq!(reports, 1);
        drain(&mut backlog);
        for i in 0..BACKLOG_WARNING {
            push(&mut backlog, other(&format!("n{i}")));
            reports += backlog.newly_behind().is_some() as usize;
        }
        assert_eq!(reports, 2);
    }

    #[test]
    fn commands_and_events_round_trip() {
        let cmd = PwCommand::SetPluginParameter {
            instance_id: 7,
            port_index: 3,
            value: 0.25,
        };
        let line = serde_json::to_string(&cmd).unwrap();
        assert!(matches!(
            serde_json::from_str::<PwCommand>(&line).unwrap(),
            PwCommand::SetPluginParameter { instance_id: 7, port_index: 3, .. }
        ));
        let event = PluginEvent::PluginStateSaved {
            instance_id: 7,
            lv2_state: Vec::new(),
            blob: Some(vec![1, 2, 3]),
        };
        let line = serde_json::to_string(&event).unwrap();
        assert!(matches!(
            serde_json::from_str::<PluginEvent>(&line).unwrap(),
            PluginEvent::PluginStateSaved { instance_id: 7, blob: Some(b), .. } if b == vec![1, 2, 3]
        ));
    }
}

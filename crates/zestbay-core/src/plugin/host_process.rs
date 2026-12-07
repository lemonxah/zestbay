use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::time::Duration;

use crate::pipewire::{PluginEvent, PwCommand, PwEvent};

pub const EXIT_PIPEWIRE_LOST: i32 = 75;
const COMMAND_QUEUE: usize = 1024;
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
    crate::session::apply_to_child(&mut cmd);
    crate::plugin::paths::apply_to_child(&mut cmd);
    Ok(cmd)
}

pub struct PluginProcess {
    pid: u32,
    tx: SyncSender<String>,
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

        let (tx, rx) = sync_channel::<String>(COMMAND_QUEUE);
        std::thread::Builder::new()
            .name(format!("plugin-{instance_id}-in"))
            .spawn(move || {
                let mut stdin = stdin;
                while let Ok(line) = rx.recv() {
                    if stdin.write_all(line.as_bytes()).is_err() || stdin.flush().is_err() {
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

        Ok(Self { pid, tx })
    }

    pub fn send(&self, cmd: &PwCommand) -> bool {
        let Ok(mut line) = serde_json::to_string(cmd) else {
            return false;
        };
        line.push('\n');
        match self.tx.try_send(line) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                log::warn!("Plugin host {} is not keeping up; command dropped", self.pid);
                false
            }
            Err(TrySendError::Disconnected(_)) => false,
        }
    }

    pub fn quit(self) {
        let pid = self.pid;
        drop(self.tx);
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
        if last_cpu.elapsed() >= CPU_REPORT_INTERVAL {
            last_cpu = std::time::Instant::now();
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

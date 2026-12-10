use super::*;

impl Sandbox {
    pub(crate) fn start_pipewire(&mut self) {
        assert!(self.pipewire.is_none(), "PipeWire is already running");
        let child = self
            .command("pipewire")
            .stdout(self.log_file("pipewire.log"))
            .stderr(self.log_file("pipewire.log"))
            .spawn()
            .expect("the pipewire daemon must be installed to run the live tests");
        self.pipewire = Some(child);
        let socket = self.root.join("run/pipewire-0");
        self.wait("the private PipeWire to start", STARTUP, |_| socket.exists());
    }

    pub(crate) fn kill_pipewire(&mut self) {
        let mut child = self.pipewire.take().expect("PipeWire is not running");
        let _ = child.kill();
        let _ = child.wait();
        for entry in fs::read_dir(self.root.join("run")).unwrap().flatten() {
            if entry.file_name().to_string_lossy().starts_with("pipewire-") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    pub(crate) fn start_app(&mut self) {
        let child = self
            .command(app_binary())
            .arg("--no-standard-plugin-paths")
            .stdout(self.log_file("zestbay.log"))
            .stderr(self.log_file("zestbay.log"))
            .spawn()
            .unwrap();
        self.app = Some(child);
        self.wait("ZestBay to answer on its control socket", STARTUP, |s| {
            s.try_call(Request::Ping).is_ok()
        });
    }

    pub(crate) fn wait_for_plugin_scan(&self) {
        self.wait("the plugin scan to finish", Duration::from_secs(600), |s| {
            s.try_call(Request::Catalog { query: None, format: None })
                .is_ok_and(|reply| reply["scanning"] == false)
        });
    }

    pub(crate) fn stop_app(&mut self) {
        self.call(Request::Quit);
        self.wait_for_exit();
    }

    pub(crate) fn wait_for_exit(&mut self) {
        let mut app = self.app.take().expect("ZestBay is not running");
        let started = Instant::now();
        let status = loop {
            if let Ok(Some(status)) = app.try_wait() {
                break status;
            }
            if started.elapsed() > SETTLE {
                let _ = app.kill();
                let _ = app.wait();
                self.fail("ZestBay did not quit");
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        if !status.success() {
            self.fail(&format!("ZestBay quit with {status}"));
        }
    }

    fn running_host(&self, name: &str) -> u32 {
        let started = Instant::now();
        let pid = loop {
            if let Some(pid) = self.host_pid(name) {
                break pid;
            }
            if started.elapsed() > SETTLE {
                self.fail(&format!("{name} has no host process"));
            }
            std::thread::sleep(Duration::from_millis(150));
        };
        assert!(
            is_plugin_host(pid) && Some(pid) != self.app.as_ref().map(Child::id),
            "pid {pid} is not a plugin host of this sandbox"
        );
        pid
    }

    pub(crate) fn crash(&self, name: &str) {
        let pid = self.running_host(name);
        assert!(signal(pid, "KILL"), "could not kill host {pid} of {name}");
        self.wait(&format!("the host of {name} to be gone"), SETTLE, |s| {
            s.host_pid(name) != Some(pid)
        });
    }

    pub(crate) fn stall(&self, name: &str) -> u32 {
        let pid = self.running_host(name);
        assert!(signal(pid, "STOP"), "could not stop host {pid} of {name}");
        self.stalled.borrow_mut().push(pid);
        self.wait(&format!("the host of {name} to be stopped"), SETTLE, |_| {
            process_state(pid) == Some('T')
        });
        pid
    }

    pub(crate) fn resume(&self, pid: u32) {
        assert!(is_plugin_host(pid), "pid {pid} is no longer a plugin host");
        assert!(signal(pid, "CONT"), "could not continue host {pid}");
        self.stalled.borrow_mut().retain(|stalled| *stalled != pid);
    }
}

pub(crate) fn hosts_of(root: &Path) -> Vec<u32> {
    let marker = format!("XDG_RUNTIME_DIR={}", root.join("run").display());
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<u32>().ok())
        .filter(|pid| is_plugin_host(*pid))
        .filter(|pid| {
            fs::read(format!("/proc/{pid}/environ")).is_ok_and(|environ| {
                environ
                    .split(|byte| *byte == 0)
                    .any(|entry| entry == marker.as_bytes())
            })
        })
        .collect()
}

pub(crate) fn is_plugin_host(pid: u32) -> bool {
    fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| {
        exe.file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("zestbay-plugin-host"))
    })
}

pub(crate) fn process_state(pid: u32) -> Option<char> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(") ")?.1.chars().next()
}

pub(super) fn signal(pid: u32, name: &str) -> bool {
    Command::new("kill")
        .args([format!("-{name}"), pid.to_string()])
        .status()
        .is_ok_and(|status| status.success())
}

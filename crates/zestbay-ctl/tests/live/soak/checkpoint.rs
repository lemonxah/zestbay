use super::*;

const FILE_SLACK: u64 = 12;
const THREAD_SLACK: u64 = 6;
const MEMORY_LIMIT_KB: u64 = 300 * 1024;

#[derive(Clone, Copy, Debug)]
pub(super) struct Checkpoint {
    pub(super) files: u64,
    pub(super) threads: u64,
    pub(super) memory_kb: u64,
    pub(super) pipewire_files: u64,
    pub(super) pipewire_memory_kb: u64,
}

impl Soak {
    pub(super) fn checkpoint(&mut self, round: u32) {
        for name in self.others() {
            self.sandbox.call(Request::PluginRemove { plugin: name });
        }
        let root = self.sandbox.root.clone();
        self.sandbox
            .wait("only the monitored plugins to be left", Duration::from_secs(60), |s| {
                hosts_of(&root).len() == 2
                    && s.node_names()
                        .iter()
                        .all(|name| !name.starts_with("Zestins") && !name.contains("Band EQ"))
            });
        self.sandbox
            .wait("the removed plugins to be cleaned up after", Duration::from_secs(60), |s| {
                thread_names(s.app_pid()).iter().all(|name| name != "plugin-reaper")
            });
        std::thread::sleep(Duration::from_secs(2));
        let app = usage(self.sandbox.app_pid()).unwrap_or_default();
        let pipewire = usage(self.sandbox.pipewire_pid()).unwrap_or_default();
        let now = Checkpoint {
            files: app.files,
            threads: lasting_threads(self.sandbox.app_pid()),
            memory_kb: app.memory_kb,
            pipewire_files: pipewire.files,
            pipewire_memory_kb: pipewire.memory_kb,
        };
        eprintln!(
            "soak: round {round}: app {} MB, {} files, {} threads; PipeWire {} MB, {} files; {} of {} monitored cycles late",
            now.memory_kb / 1024,
            now.files,
            now.threads,
            now.pipewire_memory_kb / 1024,
            now.pipewire_files,
            self.late,
            self.cycles
        );
        if let Some(first) = self.first {
            if now.files > first.files + FILE_SLACK {
                self.sandbox
                    .fail(&format!("ZestBay keeps files open: {} at first, {} now", first.files, now.files));
            }
            if now.threads > first.threads + THREAD_SLACK {
                self.sandbox
                    .fail(&format!("ZestBay keeps threads: {} at first, {} now", first.threads, now.threads));
            }
            if now.memory_kb > first.memory_kb + MEMORY_LIMIT_KB {
                self.sandbox.fail(&format!(
                    "ZestBay grew from {} MB to {} MB",
                    first.memory_kb / 1024,
                    now.memory_kb / 1024
                ));
            }
        } else {
            self.first = Some(now);
        }
        self.last = Some(now);
    }
}

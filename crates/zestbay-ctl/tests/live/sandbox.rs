use std::cell::RefCell;
use std::os::unix::fs::PermissionsExt;

use super::*;

mod control;
mod pipewire_tools;
mod processes;
mod test_plugins;
mod waiting;

pub(crate) use pipewire_tools::Tool;
pub(crate) use processes::{hosts_of, is_plugin_host, process_state};
use processes::signal;
use test_plugins::{app_binary, lv2_path, repo};

pub(crate) type Wire = (String, String, String, String);

pub(crate) struct Sandbox {
    pub(crate) root: PathBuf,
    pub(crate) pipewire: Option<Child>,
    pub(crate) app: Option<Child>,
    stalled: RefCell<Vec<u32>>,
    system_plugins: bool,
}

const SYSTEM_PLUGIN_ROOTS: [&str; 3] = ["/usr/lib", "/usr/lib64", "/usr/local/lib"];

impl Sandbox {
    pub(crate) fn start(name: &str, recovery: &str) -> Self {
        Self::open(name, recovery, false)
    }

    pub(crate) fn open(name: &str, recovery: &str, system_plugins: bool) -> Self {
        let bundle = repo().join("zestins/build/zestins.lv2");
        assert!(
            bundle.is_dir(),
            "{} is missing: run `just zestins` first",
            bundle.display()
        );
        assert!(
            app_binary().is_file(),
            "{} is missing: run `cargo build --workspace` first",
            app_binary().display()
        );
        let root = std::env::temp_dir().join(format!("zestbay-live-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["home", "run", "config/zestbay", "data", "cache", "state", "probe"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        fs::set_permissions(root.join("run"), fs::Permissions::from_mode(0o700)).unwrap();
        for (_, _, dir, source) in FORMATS {
            let dir = root.join("plugins").join(dir);
            fs::create_dir_all(&dir).unwrap();
            let source = Path::new(source);
            if source.exists() {
                std::os::unix::fs::symlink(source, dir.join(source.file_name().unwrap())).unwrap();
            }
        }
        fs::write(
            root.join("config/zestbay/preferences.json"),
            serde_json::json!({ "plugin_recovery": recovery }).to_string(),
        )
        .unwrap();
        let mut sandbox = Self {
            root,
            pipewire: None,
            app: None,
            stalled: RefCell::new(Vec::new()),
            system_plugins,
        };
        sandbox.start_pipewire();
        sandbox.start_app();
        sandbox.wait_for_plugin_scan();
        sandbox
    }

    pub(crate) fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("LANG", "C.UTF-8")
            .env("HOME", self.root.join("home"))
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("XDG_CACHE_HOME", self.root.join("cache"))
            .env("XDG_STATE_HOME", self.root.join("state"))
            .env("QT_QPA_PLATFORM", "offscreen")
            .env("LV2_PATH", lv2_path())
            .env("ZESTBAY_PROBE_DIR", self.root.join("probe"))
            .stdin(Stdio::null());
        for (_, variable, dir, _) in FORMATS {
            command.env(variable, self.root.join("plugins").join(dir));
        }
        if self.system_plugins {
            let system = |dir: &str| {
                std::env::join_paths(SYSTEM_PLUGIN_ROOTS.iter().map(|root| Path::new(root).join(dir))).unwrap()
            };
            let mut lv2 = std::env::split_paths(&lv2_path()).collect::<Vec<_>>();
            lv2.extend(std::env::split_paths(&system("lv2")));
            command.env("LV2_PATH", std::env::join_paths(lv2).unwrap());
            for (_, variable, dir, _) in FORMATS {
                command.env(variable, system(dir));
            }
        }
        command
    }

    fn log_file(&self, name: &str) -> fs::File {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.join(name))
            .unwrap()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        if let Some(mut app) = self.app.take() {
            let _ = self.try_call(Request::Quit);
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(5) {
                if matches!(app.try_wait(), Ok(Some(_))) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = app.kill();
            let _ = app.wait();
        }
        if let Some(mut pipewire) = self.pipewire.take() {
            let _ = pipewire.kill();
            let _ = pipewire.wait();
        }
        for pid in self.stalled.borrow_mut().drain(..) {
            if is_plugin_host(pid) {
                signal(pid, "KILL");
            }
        }
        if std::thread::panicking() || std::env::var_os("ZESTBAY_KEEP_LOGS").is_some() {
            eprintln!("Logs kept in {}", self.root.display());
        } else {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

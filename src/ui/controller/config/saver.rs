use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const RETRY_AFTER: Duration = Duration::from_secs(5);
const FLUSH_TIMEOUT: Duration = Duration::from_secs(10);

type Write = fn(&Path, &[u8]) -> std::io::Result<()>;

pub(super) enum Data {
    Ready(Vec<u8>),
    Later(Box<dyn FnOnce() -> serde_json::Result<Vec<u8>> + Send>),
}

impl Data {
    fn build(self, path: &Path) -> Option<Vec<u8>> {
        match self {
            Data::Ready(bytes) => Some(bytes),
            Data::Later(build) => build().inspect_err(|e| log::error!("Failed to prepare {path:?}: {e}")).ok(),
        }
    }
}

struct Job {
    path: PathBuf,
    data: Data,
    not_before: Option<Instant>,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    writing: Option<PathBuf>,
}

impl Queue {
    fn has_fresh(&self, path: Option<&Path>) -> bool {
        let wanted = |p: &Path| path.is_none_or(|w| w == p);
        self.writing.as_deref().is_some_and(wanted)
            || self.jobs.iter().any(|j| j.not_before.is_none() && wanted(&j.path))
    }
}

struct Shared {
    queue: Mutex<Queue>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub(super) struct Saver {
    shared: Arc<Shared>,
    write: Write,
    threaded: bool,
}

impl Saver {
    pub(super) fn new(write: Write) -> Self {
        let shared = Arc::new(Shared { queue: Mutex::new(Queue::default()), changed: Condvar::new() });
        let worker = shared.clone();
        let threaded = std::thread::Builder::new()
            .name("config-saver".into())
            .spawn(move || run(&worker, write))
            .inspect_err(|e| log::error!("Settings are saved on the main thread: {e}"))
            .is_ok();
        Self { shared, write, threaded }
    }

    pub(super) fn save(&self, path: PathBuf, data: Data) -> bool {
        if !self.threaded {
            return data.build(&path).is_some_and(|bytes| store(self.write, &path, &bytes));
        }
        let mut queue = self.shared.lock();
        match queue.jobs.iter_mut().find(|j| j.path == path) {
            Some(job) => {
                job.data = data;
                job.not_before = None;
            }
            None => queue.jobs.push_back(Job { path, data, not_before: None }),
        }
        drop(queue);
        self.shared.changed.notify_all();
        true
    }

    pub(super) fn forget(&self, path: &Path) {
        self.wait(Some(path));
        self.shared.lock().jobs.retain(|j| j.path != path);
    }

    pub(super) fn wait(&self, path: Option<&Path>) {
        let (_queue, result) = self
            .shared
            .changed
            .wait_timeout_while(self.shared.lock(), FLUSH_TIMEOUT, |q| q.has_fresh(path))
            .unwrap_or_else(|e| e.into_inner());
        if result.timed_out() {
            log::error!("The disk is too slow: settings are still being saved");
        }
    }
}

fn store(write: Write, path: &Path, bytes: &[u8]) -> bool {
    std::fs::read(path).is_ok_and(|old| old == bytes) || write(path, bytes).is_ok()
}

fn run(shared: &Shared, write: Write) {
    let mut queue = shared.lock();
    loop {
        let now = Instant::now();
        let ready = queue.jobs.iter().position(|j| j.not_before.is_none_or(|t| t <= now));
        let Some(job) = ready.and_then(|i| queue.jobs.remove(i)) else {
            let next = queue.jobs.iter().filter_map(|j| j.not_before).min();
            queue = match next {
                Some(t) => {
                    let pause = t.saturating_duration_since(now);
                    shared.changed.wait_timeout(queue, pause).unwrap_or_else(|e| e.into_inner()).0
                }
                None => shared.changed.wait(queue).unwrap_or_else(|e| e.into_inner()),
            };
            continue;
        };
        queue.writing = Some(job.path.clone());
        drop(queue);
        let Job { path, data, .. } = job;
        let unsaved = data.build(&path).filter(|bytes| !store(write, &path, bytes));
        queue = shared.lock();
        queue.writing = None;
        if let Some(bytes) = unsaved
            && !queue.jobs.iter().any(|j| j.path == path)
        {
            queue.jobs.push_back(Job { path, data: Data::Ready(bytes), not_before: Some(Instant::now() + RETRY_AFTER) });
        }
        shared.changed.notify_all();
    }
}

pub(super) fn saver() -> &'static Saver {
    static SAVER: OnceLock<Saver> = OnceLock::new();
    SAVER.get_or_init(|| Saver::new(super::write_now))
}

#[cfg(test)]
mod tests {
    use super::*;

    static WRITES: Mutex<Vec<(PathBuf, Vec<u8>)>> = Mutex::new(Vec::new());

    fn slow(path: &Path, data: &[u8]) -> std::io::Result<()> {
        std::thread::sleep(Duration::from_millis(120));
        WRITES.lock().unwrap().push((path.to_path_buf(), data.to_vec()));
        Ok(())
    }

    fn broken(_: &Path, _: &[u8]) -> std::io::Result<()> {
        Err(std::io::Error::other("no space"))
    }

    #[test]
    fn saving_never_waits_for_a_slow_disk() {
        let saver = Saver::new(slow);
        let started = Instant::now();
        for n in 0..50u8 {
            assert!(saver.save("viewport.json".into(), Data::Ready(vec![n])));
        }
        assert!(saver.save("layout.json".into(), Data::Ready(b"cards".to_vec())));
        assert!(started.elapsed() < Duration::from_millis(60));
        saver.wait(None);
        let writes = WRITES.lock().unwrap();
        let views: Vec<_> = writes.iter().filter(|(p, _)| p.ends_with("viewport.json")).collect();
        assert_eq!(views.last().unwrap().1, [49]);
        assert!(views.len() <= 2);
        assert!(writes.iter().any(|(p, d)| p.ends_with("layout.json") && d == b"cards"));
    }

    #[test]
    fn a_failed_save_is_kept_for_later_without_blocking_anyone() {
        let saver = Saver::new(broken);
        saver.save("a.json".into(), Data::Ready(b"1".to_vec()));
        let started = Instant::now();
        saver.wait(None);
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(saver.shared.lock().jobs.len(), 1);
        saver.forget(Path::new("a.json"));
        assert!(saver.shared.lock().jobs.is_empty());
    }

    #[test]
    fn heavy_settings_are_built_off_the_calling_thread() {
        let saver = Saver::new(|_, data| if data == b"built" { Ok(()) } else { Err(std::io::Error::other("wrong data")) });
        let caller = std::thread::current().id();
        let (tell, told) = std::sync::mpsc::channel();
        let build = move || {
            std::thread::sleep(Duration::from_millis(150));
            let _ = tell.send(std::thread::current().id());
            Ok(b"built".to_vec())
        };
        let started = Instant::now();
        assert!(saver.save("no-such-folder/plugins.json".into(), Data::Later(Box::new(build))));
        assert!(started.elapsed() < Duration::from_millis(100));
        saver.wait(None);
        assert_ne!(told.try_recv().expect("waiting covers the building too"), caller);
        assert!(saver.shared.lock().jobs.is_empty());
    }

    #[test]
    fn settings_that_did_not_change_are_not_written_again() {
        static TIMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        fn counted(path: &Path, data: &[u8]) -> std::io::Result<()> {
            TIMES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::fs::write(path, data)
        }
        let path = std::env::temp_dir().join(format!("zestbay-saver-{}.json", std::process::id()));
        let saver = Saver::new(counted);
        for data in [b"one", b"one", b"two", b"two", b"one"] {
            saver.save(path.clone(), Data::Ready(data.to_vec()));
            saver.wait(None);
        }
        let kept = std::fs::read(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(TIMES.load(std::sync::atomic::Ordering::SeqCst), 3);
        assert_eq!(kept.unwrap(), b"one");
    }
}

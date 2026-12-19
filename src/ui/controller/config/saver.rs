use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const RETRY_AFTER: Duration = Duration::from_secs(5);
const FLUSH_TIMEOUT: Duration = Duration::from_secs(10);

type Write = fn(&Path, &[u8]) -> std::io::Result<()>;

struct Job {
    path: PathBuf,
    data: Vec<u8>,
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

    pub(super) fn save(&self, path: PathBuf, data: &[u8]) -> bool {
        if !self.threaded {
            return (self.write)(&path, data).is_ok();
        }
        let mut queue = self.shared.lock();
        match queue.jobs.iter_mut().find(|j| j.path == path) {
            Some(job) => {
                job.data = data.to_vec();
                job.not_before = None;
            }
            None => queue.jobs.push_back(Job { path, data: data.to_vec(), not_before: None }),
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
        let saved = write(&job.path, &job.data).is_ok();
        queue = shared.lock();
        queue.writing = None;
        if !saved && !queue.jobs.iter().any(|j| j.path == job.path) {
            queue.jobs.push_back(Job { not_before: Some(Instant::now() + RETRY_AFTER), ..job });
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
            assert!(saver.save("viewport.json".into(), &[n]));
        }
        assert!(saver.save("layout.json".into(), b"cards"));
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
        saver.save("a.json".into(), b"1");
        let started = Instant::now();
        saver.wait(None);
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(saver.shared.lock().jobs.len(), 1);
        saver.forget(Path::new("a.json"));
        assert!(saver.shared.lock().jobs.is_empty());
    }
}

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use super::signal::{PluginSignal, SignalSlot};
use super::types::PluginInstanceId;

pub struct PluginTimingSlot {
    pub total_ns: AtomicU64,
    pub call_count: AtomicU64,
    pub last_ns: AtomicU64,
    pub last_quantum: AtomicU64,
    pub last_rate: AtomicU64,
    pub worker_total_ns: AtomicU64,
    pub peak_ns: AtomicU64,
    pub over_budget: AtomicU64,
    pub over_budget_total: AtomicU64,
    pub signal: SignalSlot,
}

pub fn cycle_budget_ns(quantum: u32, rate: u32) -> u64 {
    if rate == 0 {
        return 0;
    }
    quantum as u64 * 1_000_000_000 / rate as u64
}

impl PluginTimingSlot {
    pub fn new() -> Self {
        Self {
            total_ns: AtomicU64::new(0),
            call_count: AtomicU64::new(0),
            last_ns: AtomicU64::new(0),
            last_quantum: AtomicU64::new(0),
            last_rate: AtomicU64::new(0),
            worker_total_ns: AtomicU64::new(0),
            peak_ns: AtomicU64::new(0),
            over_budget: AtomicU64::new(0),
            over_budget_total: AtomicU64::new(0),
            signal: SignalSlot::default(),
        }
    }

    #[inline]
    pub fn record(&self, elapsed_ns: u64, worker_ns: u64, quantum: u32, rate: u32) {
        self.total_ns.fetch_add(elapsed_ns, Ordering::Relaxed);
        self.call_count.fetch_add(1, Ordering::Relaxed);
        self.last_ns.store(elapsed_ns, Ordering::Relaxed);
        self.last_quantum.store(quantum as u64, Ordering::Relaxed);
        self.last_rate.store(rate as u64, Ordering::Relaxed);
        if worker_ns > 0 {
            self.worker_total_ns.fetch_add(worker_ns, Ordering::Relaxed);
        }
        self.peak_ns.fetch_max(elapsed_ns, Ordering::Relaxed);
        let budget_ns = cycle_budget_ns(quantum, rate);
        if budget_ns > 0 && elapsed_ns > budget_ns {
            self.over_budget.fetch_add(1, Ordering::Relaxed);
            self.over_budget_total.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn take_snapshot(&self) -> PluginCpuSnapshot {
        let total = self.total_ns.swap(0, Ordering::Relaxed);
        let calls = self.call_count.swap(0, Ordering::Relaxed);
        let last = self.last_ns.load(Ordering::Relaxed);
        let quantum = self.last_quantum.load(Ordering::Relaxed) as u32;
        let rate = self.last_rate.load(Ordering::Relaxed) as u32;
        let worker_total = self.worker_total_ns.swap(0, Ordering::Relaxed);
        let peak_ns = self.peak_ns.swap(0, Ordering::Relaxed);
        let over_budget = self.over_budget.swap(0, Ordering::Relaxed);
        let over_budget_total = self.over_budget_total.load(Ordering::Relaxed);

        let avg_ns = total.checked_div(calls).unwrap_or(0);
        let worker_avg_ns = worker_total.checked_div(calls).unwrap_or(0);

        let budget_ns = if rate > 0 && quantum > 0 {
            (quantum as f64 / rate as f64) * 1_000_000_000.0
        } else {
            0.0
        };

        let dsp_pct = if budget_ns > 0.0 {
            (avg_ns as f64 / budget_ns) * 100.0
        } else {
            0.0
        };

        let worker_pct = if budget_ns > 0.0 {
            (worker_avg_ns as f64 / budget_ns) * 100.0
        } else {
            0.0
        };

        let peak_percent = if budget_ns > 0.0 {
            (peak_ns as f64 / budget_ns) * 100.0
        } else {
            0.0
        };

        PluginCpuSnapshot {
            avg_ns,
            last_ns: last,
            calls,
            dsp_percent: dsp_pct,
            worker_avg_ns,
            worker_percent: worker_pct,
            peak_ns,
            peak_percent,
            over_budget,
            over_budget_total,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PluginCpuSnapshot {
    pub avg_ns: u64,
    pub last_ns: u64,
    pub calls: u64,
    pub dsp_percent: f64,
    pub worker_avg_ns: u64,
    pub worker_percent: f64,
    #[serde(default)]
    pub peak_ns: u64,
    #[serde(default)]
    pub peak_percent: f64,
    #[serde(default)]
    pub over_budget: u64,
    #[serde(default)]
    pub over_budget_total: u64,
}

pub struct PluginCpuTracker {
    slots: Mutex<HashMap<PluginInstanceId, (String, Arc<PluginTimingSlot>)>>,
    remote: Mutex<HashMap<PluginInstanceId, (String, PluginCpuSnapshot)>>,
    remote_signals: Mutex<HashMap<PluginInstanceId, PluginSignal>>,
}

impl PluginCpuTracker {
    pub fn new() -> Self {
        Self {
            slots: Mutex::new(HashMap::new()),
            remote: Mutex::new(HashMap::new()),
            remote_signals: Mutex::new(HashMap::new()),
        }
    }

    pub fn register(&self, id: PluginInstanceId, name: String) -> Arc<PluginTimingSlot> {
        let slot = Arc::new(PluginTimingSlot::new());
        self.slots.lock().unwrap().insert(id, (name, slot.clone()));
        slot
    }

    pub fn rename(&self, id: PluginInstanceId, name: &str) {
        if let Some(entry) = self.slots.lock().unwrap().get_mut(&id) {
            entry.0 = name.to_string();
        }
    }

    pub fn unregister(&self, id: PluginInstanceId) {
        self.slots.lock().unwrap().remove(&id);
        self.remote.lock().unwrap().remove(&id);
        self.remote_signals.lock().unwrap().remove(&id);
    }

    pub fn set_remote_signal(&self, id: PluginInstanceId, signal: PluginSignal) {
        if self.remote_signals.lock().unwrap().insert(id, signal) != Some(signal) {
            crate::wake::request();
        }
    }

    pub fn signals(&self, now: std::time::Instant) -> Vec<(PluginInstanceId, PluginSignal)> {
        let slots = self.slots.lock().unwrap();
        let mut signals: Vec<_> = slots.iter().map(|(id, (_, slot))| (*id, slot.signal.read(now))).collect();
        let remote = self.remote_signals.lock().unwrap();
        signals.extend(remote.iter().filter(|(id, _)| !slots.contains_key(id)).map(|(id, s)| (*id, *s)));
        signals
    }

    pub fn set_remote(&self, id: PluginInstanceId, name: String, snapshot: PluginCpuSnapshot) {
        self.remote.lock().unwrap().insert(id, (name, snapshot));
    }

    pub fn overruns(&self, id: PluginInstanceId) -> u64 {
        if let Some((_, slot)) = self.slots.lock().unwrap().get(&id) {
            return slot.over_budget_total.load(Ordering::Relaxed);
        }
        self.remote
            .lock()
            .unwrap()
            .get(&id)
            .map_or(0, |(_, snapshot)| snapshot.over_budget_total)
    }

    pub fn take_all_snapshots(&self) -> Vec<(PluginInstanceId, String, PluginCpuSnapshot)> {
        let slots = self.slots.lock().unwrap();
        let mut results: Vec<_> = slots
            .iter()
            .map(|(id, (name, slot))| (*id, name.clone(), slot.take_snapshot()))
            .collect();
        results.extend(
            self.remote
                .lock()
                .unwrap()
                .iter()
                .filter(|(id, _)| !slots.contains_key(id))
                .map(|(id, (name, snapshot))| (*id, name.clone(), snapshot.clone())),
        );
        results.sort_by(|a, b| {
            b.2.dsp_percent
                .partial_cmp(&a.2.dsp_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        results
    }
}

static GLOBAL_TRACKER: OnceLock<PluginCpuTracker> = OnceLock::new();

pub fn global_cpu_tracker() -> &'static PluginCpuTracker {
    GLOBAL_TRACKER.get_or_init(PluginCpuTracker::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_budget_is_the_length_of_one_cycle() {
        assert_eq!(cycle_budget_ns(1024, 48000), 21_333_333);
        assert_eq!(cycle_budget_ns(64, 48000), 1_333_333);
        assert_eq!(cycle_budget_ns(1024, 0), 0);
    }

    #[test]
    fn cycles_longer_than_the_budget_are_counted() {
        let slot = PluginTimingSlot::new();
        slot.record(1_000_000, 0, 1024, 48000);
        slot.record(30_000_000, 0, 1024, 48000);
        slot.record(21_333_333, 0, 1024, 48000);
        slot.record(25_000_000, 0, 1024, 48000);
        let first = slot.take_snapshot();
        assert_eq!(first.over_budget, 2);
        assert_eq!(first.over_budget_total, 2);
        assert_eq!(first.peak_ns, 30_000_000);
        assert!((first.peak_percent - 140.6).abs() < 0.1);
        slot.record(2_000_000, 0, 1024, 48000);
        let second = slot.take_snapshot();
        assert_eq!(second.over_budget, 0);
        assert_eq!(second.over_budget_total, 2);
        assert_eq!(second.peak_ns, 2_000_000);
    }

    #[test]
    fn nothing_is_over_budget_while_the_rate_is_unknown() {
        let slot = PluginTimingSlot::new();
        slot.record(90_000_000, 0, 0, 0);
        let snapshot = slot.take_snapshot();
        assert_eq!(snapshot.over_budget, 0);
        assert_eq!(snapshot.peak_percent, 0.0);
    }

    #[test]
    fn overruns_are_read_from_local_and_remote_plugins() {
        let tracker = PluginCpuTracker::new();
        let slot = tracker.register(1, "Local".to_string());
        slot.record(30_000_000, 0, 1024, 48000);
        assert_eq!(tracker.overruns(1), 1);
        let mut remote = PluginTimingSlot::new().take_snapshot();
        remote.over_budget_total = 7;
        tracker.set_remote(2, "Remote".to_string(), remote);
        assert_eq!(tracker.overruns(2), 7);
        assert_eq!(tracker.overruns(3), 0);
    }
}

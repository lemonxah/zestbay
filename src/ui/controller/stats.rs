use super::*;

pub const CPU_SAMPLE: Duration = Duration::from_secs(1);

impl AppController {
    pub fn get_cpu_history(self: Pin<&mut Self>) -> String {
        let json = serde_json::to_string(&self.rust().cpu_history).unwrap_or_default();
        String::from(&json)
    }

    pub fn get_plugin_cpu_json(self: Pin<&mut Self>) -> String {
        use crate::plugin::cpu_stats::global_cpu_tracker;

        let snapshots = global_cpu_tracker().take_all_snapshots();
        let alignment = self.rust().graph.as_ref().map(|g| g.alignment()).unwrap_or_default();
        let instance = |id: u64| {
            let manager = self.rust().plugin_manager.as_ref()?;
            manager.get_instance(id)
        };
        let is_meter = |id: u64| {
            instance(id).is_some_and(|info| crate::ladspa::builtin::is_builtin_uri(&info.plugin_uri))
        };
        let samples = |id: u64, of: &std::collections::HashMap<u32, u32>| {
            let node = instance(id).and_then(|info| info.pw_node_id);
            node.and_then(|node| of.get(&node).copied()).unwrap_or(0)
        };
        let items: Vec<serde_json::Value> = snapshots
            .into_iter()
            .map(|(id, name, snap)| {
                serde_json::json!({
                    "id": id,
                    "name": name,
                    "isMeter": is_meter(id),
                    "dspPercent": (snap.dsp_percent * 100.0).round() / 100.0,
                    "avgUs": snap.avg_ns / 1000,
                    "lastUs": snap.last_ns / 1000,
                    "calls": snap.calls,
                    "workerPercent": (snap.worker_percent * 100.0).round() / 100.0,
                    "workerAvgUs": snap.worker_avg_ns / 1000,
                    "peakPercent": (snap.peak_percent * 100.0).round() / 100.0,
                    "overruns": snap.over_budget_total,
                    "latency": samples(id, &alignment.latency),
                    "delay": samples(id, &alignment.delay),
                    "rate": alignment.rate,
                })
            })
            .collect();
        let json = serde_json::to_string(&items).unwrap_or_default();
        String::from(&json)
    }
}

pub(super) fn read_process_cpu_ticks() -> u64 {
    read_cpu_ticks("/proc/self/stat").unwrap_or(0)
}

fn read_cpu_ticks(path: &str) -> Option<u64> {
    let stat = std::fs::read_to_string(path).ok()?;
    let after_name = &stat[stat.rfind(')')? + 1..];
    let fields: Vec<&str> = after_name.split_whitespace().collect();
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    Some(utime + stime)
}

fn plugin_process_ticks_delta() -> u64 {
    static PREVIOUS: std::sync::Mutex<Option<std::collections::HashMap<u32, u64>>> =
        std::sync::Mutex::new(None);
    let Ok(mut guard) = PREVIOUS.lock() else {
        return 0;
    };
    let previous = guard.get_or_insert_with(std::collections::HashMap::new);
    let mut current = std::collections::HashMap::new();
    let mut delta = 0;
    for pid in crate::plugin::host_process::child_pids() {
        let Some(ticks) = read_cpu_ticks(&format!("/proc/{pid}/stat")) else {
            continue;
        };
        if let Some(prev) = previous.get(&pid) {
            delta += ticks.saturating_sub(*prev);
        }
        current.insert(pid, ticks);
    }
    *previous = current;
    delta
}

pub(super) fn clock_ticks_per_sec() -> f64 {
    static TICKS: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *TICKS.get_or_init(|| {
        unsafe extern "C" {
            fn sysconf(name: i32) -> i64;
        }
        const _SC_CLK_TCK: i32 = 2;
        let val = unsafe { sysconf(_SC_CLK_TCK) };
        if val > 0 { val as f64 } else { 100.0 }
    })
}

pub(super) fn num_cpus() -> f64 {
    static CPUS: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *CPUS.get_or_init(|| {
        unsafe extern "C" {
            fn sysconf(name: i32) -> i64;
        }
        const _SC_NPROCESSORS_ONLN: i32 = 84;
        let val = unsafe { sysconf(_SC_NPROCESSORS_ONLN) };
        if val > 0 { val as f64 } else { 1.0 }
    })
}

pub(super) fn measure_cpu_usage(
    prev_ticks: &mut u64,
    prev_time: &mut Option<Instant>,
    avg: &mut f64,
) -> String {
    const SMOOTHING: f64 = 0.6;

    let current_ticks = read_process_cpu_ticks();
    let now = Instant::now();

    if let Some(prev) = *prev_time {
        let elapsed = now.duration_since(prev).as_secs_f64();
        if elapsed > 0.0 {
            let delta_ticks = (current_ticks.saturating_sub(*prev_ticks)
                + plugin_process_ticks_delta()) as f64;
            let cpu_secs = delta_ticks / clock_ticks_per_sec();
            let sample = (cpu_secs / elapsed / num_cpus()) * 100.0;
            let kept = (-elapsed / SMOOTHING).exp();
            *avg = *avg * kept + sample * (1.0 - kept);
        }
    }

    *prev_ticks = current_ticks;
    *prev_time = Some(now);
    format!("{:.1}%", *avg)
}

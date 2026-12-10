use super::*;
use measure::*;
use probe::*;
use serde_json::json;

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Series,
    Parallel,
}

impl Shape {
    fn name(self) -> &'static str {
        match self {
            Shape::Series => "series",
            Shape::Parallel => "parallel",
        }
    }
}

fn numbers(variable: &str, default: &str) -> Vec<u64> {
    std::env::var(variable)
        .unwrap_or_else(|_| default.to_string())
        .split(',')
        .filter_map(|value| value.trim().parse().ok())
        .collect()
}

fn results_dir() -> PathBuf {
    let dir = Path::new(env!("CARGO_BIN_EXE_zbctl")).with_file_name("live-bench");
    fs::create_dir_all(&dir).unwrap();
    dir
}

struct Snapshot {
    check: Report,
    errors: u64,
    ticks: u64,
    at: Instant,
}

impl Sandbox {
    fn processes(&self) -> Vec<u32> {
        let mut pids = hosts_of(&self.root);
        pids.push(self.app_pid());
        pids.push(self.pipewire_pid());
        pids
    }

    fn snapshot(&self, check: u32, rows: &[TopRow]) -> Snapshot {
        Snapshot {
            check: self.report_of(check).unwrap_or_default(),
            errors: rows.iter().map(|row| row.errors).sum(),
            ticks: self.processes().iter().filter_map(|pid| usage(*pid)).map(|u| u.ticks).sum(),
            at: Instant::now(),
        }
    }

    fn measure(&self, check: u32, seconds: u64) -> Value {
        let before = self.snapshot(check, &self.top());
        std::thread::sleep(Duration::from_secs(seconds));
        let rows = self.top();
        let after = self.snapshot(check, &rows);
        let elapsed = after.at.duration_since(before.at).as_secs_f64();
        let plugins: Vec<&TopRow> = rows.iter().filter(|row| row.follower).collect();
        let finite = |value: f64| if value.is_finite() { value } else { 1e9 };
        let busy: Vec<f64> = plugins.iter().map(|row| finite(row.busy_us)).collect();
        let wait: Vec<f64> = plugins.iter().map(|row| finite(row.wait_us)).collect();
        let memory: u64 = self.processes().iter().filter_map(|pid| usage(*pid)).map(|u| u.memory_kb).sum();
        let cycles = after.check.cycles.saturating_sub(before.check.cycles);
        json!({
            "gaps": after.check.events.saturating_sub(before.check.events),
            "silent": after.check.silent.saturating_sub(before.check.silent),
            "late": after.check.late.saturating_sub(before.check.late),
            "cycles": cycles,
            "xruns": after.errors.saturating_sub(before.errors),
            "locked": after.check.locked() && after.check.pid == before.check.pid,
            "cpu": ((after.ticks.saturating_sub(before.ticks)) as f64 / elapsed * 10.0).round() / 10.0,
            "memory_mb": memory / 1024,
            "busy_max_us": busy.iter().cloned().fold(0.0, f64::max),
            "busy_sum_us": (busy.iter().sum::<f64>() * 10.0).round() / 10.0,
            "wait_sum_us": (wait.iter().sum::<f64>() * 10.0).round() / 10.0,
        })
    }
}

fn clean(cell: &Value) -> bool {
    cell["locked"] == true && cell["gaps"] == 0 && cell["xruns"] == 0 && cell["late"] == 0 && cell["silent"] == 0
}

fn key(cell: &Value) -> String {
    format!("{} {} {} {}", cell["rate"], cell["period"], cell["shape"], cell["plugins"])
}

struct Ramp {
    sandbox: Sandbox,
    rate: u64,
    shape: Shape,
    kinds: Vec<(String, Option<String>)>,
    source: String,
    check: String,
    placed: Vec<String>,
}

impl Ramp {
    fn start(rate: u64, shape: Shape) -> Self {
        let sandbox = Sandbox::start("bench", "silent");
        sandbox.set_clock(rate, 1024);
        let mut kinds: Vec<(String, Option<String>)> = vec![(UTILITY.to_string(), None)];
        kinds.extend(sandbox.installed_formats().into_iter().map(|(uri, format)| (uri, Some(format))));
        let source = sandbox.add(SOURCE, None);
        let check = sandbox.add(CHECK, None);
        sandbox.wait("the probes to run", STARTUP, |s| s.up(&source) && s.up(&check));
        sandbox.connect(&source, &check);
        sandbox.wait(&format!("the probes to run at {rate} Hz"), Duration::from_secs(60), |s| {
            s.up(&source) && s.report(&check).is_some_and(|report| report.rate == rate && report.locked())
        });
        sandbox.call(Request::Disconnect {
            from: sandbox.node_id(&source).unwrap().to_string(),
            to: Some(sandbox.node_id(&check).unwrap().to_string()),
        });
        Self {
            sandbox,
            rate,
            shape,
            kinds,
            source,
            check,
            placed: Vec::new(),
        }
    }

    fn grow(&mut self, count: u64, timings: &mut Vec<Value>) {
        let started = Instant::now();
        let mut fresh = Vec::new();
        while ((self.placed.len() + fresh.len()) as u64) < count {
            let (uri, format) = &self.kinds[(self.placed.len() + fresh.len()) % self.kinds.len()];
            fresh.push(self.sandbox.add(uri, format.as_deref()));
        }
        self.sandbox.wait(&format!("{count} plugins to run"), Duration::from_secs(120), |s| {
            let running: BTreeSet<String> = s
                .plugins()
                .iter()
                .filter(|p| p["state"] == "running" && !p["nodeId"].is_null())
                .filter_map(|p| p["name"].as_str().map(String::from))
                .collect();
            fresh.iter().all(|name| running.contains(name))
        });
        if !fresh.is_empty() {
            timings.push(json!({
                "what": "start one plugin",
                "rate": self.rate,
                "plugins": count,
                "ms": (started.elapsed().as_millis() as u64) / fresh.len() as u64,
            }));
        }
        self.wire(&fresh);
        self.placed.extend(fresh);
    }

    fn wire(&self, fresh: &[String]) {
        let sandbox = &self.sandbox;
        match self.shape {
            Shape::Series => {
                if let Some(tail) = self.placed.last() {
                    sandbox.call(Request::Disconnect {
                        from: sandbox.node_id(tail).unwrap().to_string(),
                        to: Some(sandbox.node_id(&self.check).unwrap().to_string()),
                    });
                }
                let mut previous = self.placed.last().unwrap_or(&self.source).clone();
                for name in fresh {
                    sandbox.connect(&previous, name);
                    previous = name.clone();
                }
                sandbox.connect(&previous, &self.check);
            }
            Shape::Parallel => {
                for name in fresh {
                    sandbox.connect(&self.source, name);
                    sandbox.connect(name, &self.check);
                }
            }
        }
    }

    fn settled_at(&self, period: u64) -> Option<u32> {
        self.sandbox.set_clock(self.rate, period);
        let started = Instant::now();
        let mut pid = None;
        while started.elapsed() < Duration::from_secs(15) {
            if let Some(report) = self.sandbox.report(&self.check)
                && report.locked()
                && report.last_block == period
                && report.rate == self.rate
            {
                pid = Some(report.pid);
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        pid
    }

    fn cell(&self, period: u64, count: u64, seconds: u64) -> Value {
        let pid = self.settled_at(period);
        std::thread::sleep(Duration::from_secs(1));
        let mut cell = match pid.or_else(|| self.sandbox.host_pid(&self.check)) {
            Some(pid) => self.sandbox.measure(pid, seconds),
            None => json!({ "locked": false }),
        };
        if pid.is_none() {
            cell["locked"] = json!(false);
        }
        cell["rate"] = json!(self.rate);
        cell["period"] = json!(period);
        cell["shape"] = json!(self.shape.name());
        cell["plugins"] = json!(count);
        cell["period_us"] = json!(period * 1_000_000 / self.rate);
        eprintln!(
            "{:>6} Hz {:>5} frames {:<8} {:>3} plugins  {}  gaps {:<3} late {:<4} xruns {:<5} cpu {:>6}%  mem {:>5} MB  dsp {:>7} us of {} us",
            self.rate,
            period,
            self.shape.name(),
            count,
            if clean(&cell) { "clean" } else { "DIRTY" },
            cell["gaps"],
            cell["late"],
            cell["xruns"],
            cell["cpu"],
            cell["memory_mb"],
            cell["busy_sum_us"],
            cell["period_us"],
        );
        cell
    }

    fn time_recovery(&mut self, timings: &mut Vec<Value>) {
        self.sandbox.set_clock(self.rate, 256);
        self.sandbox.locked(&self.check);
        let victim = self.placed[self.placed.len() / 2].clone();
        let started = Instant::now();
        self.sandbox.crash(&victim);
        self.sandbox.wait("the crashed plugin to carry audio again", Duration::from_secs(60), |s| {
            s.up(&victim) && s.report(&self.check).is_some_and(|report| report.locked())
        });
        timings.push(json!({ "what": "recover from a crash", "plugins": self.placed.len(), "ms": started.elapsed().as_millis() as u64 }));
        let started = Instant::now();
        self.sandbox.stop_app();
        timings.push(json!({ "what": "quit", "plugins": self.placed.len(), "ms": started.elapsed().as_millis() as u64 }));
        let started = Instant::now();
        self.sandbox.start_app();
        self.sandbox.wait("the session to carry audio again", Duration::from_secs(180), |s| {
            s.report(&self.check).is_some_and(|report| report.locked())
                && self.placed.iter().all(|name| s.up(name))
        });
        timings.push(json!({ "what": "restore the session", "plugins": self.placed.len(), "ms": started.elapsed().as_millis() as u64 }));
    }
}

fn ramp(rate: u64, shape: Shape, periods: &[u64], counts: &[u64], seconds: u64, cells: &mut Vec<Value>, timings: &mut Vec<Value>) {
    let mut ramp = Ramp::start(rate, shape);
    for &count in counts {
        ramp.grow(count, timings);
        for &period in periods {
            cells.push(ramp.cell(period, count, seconds));
        }
    }
    if shape == Shape::Series && rate == 48000 {
        ramp.time_recovery(timings);
    }
}

fn print_largest_clean(rates: &[u64], periods: &[u64], cells: &[Value]) {
    eprintln!("\nLargest clean plugin count:");
    for &rate in rates {
        for shape in [Shape::Series, Shape::Parallel] {
            for &period in periods {
                let best = cells
                    .iter()
                    .filter(|c| c["rate"] == rate && c["period"] == period && c["shape"] == shape.name())
                    .take_while(|c| clean(c))
                    .filter_map(|c| c["plugins"].as_u64())
                    .max()
                    .unwrap_or(0);
                eprintln!("  {rate:>6} Hz {period:>5} frames {:<8} {best}", shape.name());
            }
        }
    }
}

fn print_times(timings: &[Value]) {
    eprintln!("\nTimes:");
    for timing in timings {
        eprintln!("  {:<24} {:>6} ms  ({} plugins)", timing["what"].as_str().unwrap_or_default(), timing["ms"], timing["plugins"]);
    }
}

fn save(cells: &[Value], timings: &[Value]) -> PathBuf {
    let dir = results_dir();
    let results = json!({ "cells": cells, "timings": timings });
    fs::write(dir.join("latest.json"), serde_json::to_string_pretty(&results).unwrap()).unwrap();
    eprintln!("\nResults written to {}", dir.join("latest.json").display());
    dir
}

fn compare_with_baseline(dir: &Path, cells: &[Value]) {
    let Some(baseline) = fs::read_to_string(dir.join("baseline.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    else {
        eprintln!("No baseline to compare with: `just bench-baseline` keeps this run as one.");
        return;
    };
    let mut worse = Vec::new();
    for old in baseline["cells"].as_array().into_iter().flatten() {
        let Some(new) = cells.iter().find(|c| key(c) == key(old)) else {
            continue;
        };
        if clean(old) && !clean(new) {
            worse.push(format!("{}: was clean, now gaps {} late {} xruns {}", key(old), new["gaps"], new["late"], new["xruns"]));
        }
        let (before, now) = (old["cpu"].as_f64().unwrap_or(0.0), new["cpu"].as_f64().unwrap_or(0.0));
        if now > before * 1.3 + 3.0 {
            worse.push(format!("{}: CPU {before}% -> {now}%", key(old)));
        }
    }
    eprintln!("\nAgainst the baseline: {} cells compared, {} worse", cells.len(), worse.len());
    for line in &worse {
        eprintln!("  {line}");
    }
    assert!(worse.is_empty(), "this run is worse than the baseline");
}

#[test]
#[ignore = "measures a matrix of rates, periods and plugin counts: use `just bench`"]
fn bench() {
    let rates = numbers("ZESTBAY_BENCH_RATES", "48000,96000");
    let periods = numbers("ZESTBAY_BENCH_PERIODS", "256,128,64");
    let counts = numbers("ZESTBAY_BENCH_PLUGINS", "5,10,20,30");
    let seconds = numbers("ZESTBAY_BENCH_SECONDS", "5")[0];
    let mut cells = Vec::new();
    let mut timings = Vec::new();
    for &rate in &rates {
        for shape in [Shape::Series, Shape::Parallel] {
            ramp(rate, shape, &periods, &counts, seconds, &mut cells, &mut timings);
        }
    }
    print_largest_clean(&rates, &periods, &cells);
    print_times(&timings);
    let dir = save(&cells, &timings);
    compare_with_baseline(&dir, &cells);
}

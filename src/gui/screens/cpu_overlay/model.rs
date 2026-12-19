use std::collections::{HashMap, VecDeque};

use serde_json::Value;

pub const WINDOW_MS: f64 = 60000.0;
pub const GAP_MS: f64 = 2500.0;
pub const REFRESH_MS: f64 = 250.0;
pub const MAX_SLOTS: i32 = 8;
pub const GRID_VALUES: [f64; 5] = [100.0, 10.0, 1.0, 0.1, 0.01];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub t: f64,
    pub v: f64,
}

#[derive(Debug, Clone)]
pub struct Series {
    pub key: String,
    pub name: String,
    pub slot: i32,
    pub points: VecDeque<Sample>,
    pub latest: f64,
    pub live: bool,
}

impl Series {
    fn push(&mut self, t: f64, v: f64) {
        self.points.push_back(Sample { t, v });
        self.latest = v;
        self.live = true;
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CpuRow {
    pub id: String,
    pub name: String,
    pub is_meter: bool,
    pub is_group: bool,
    pub child: bool,
    pub slot: Option<i32>,
    pub dsp_percent: f64,
    pub avg_us: f64,
    pub last_us: f64,
    pub calls: f64,
    pub worker_percent: f64,
    pub worker_avg_us: f64,
    pub peak_percent: f64,
    pub overruns: f64,
    pub latency: f64,
    pub delay: f64,
    pub rate: f64,
}

fn num(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn truthy(value: &Value, key: &str) -> bool {
    match value.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
        _ => false,
    }
}

impl CpuRow {
    pub fn from_json(value: &Value) -> Self {
        let id = match value.get("id") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            _ => String::from("undefined"),
        };
        Self {
            id,
            name: value
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            is_meter: truthy(value, "isMeter"),
            is_group: truthy(value, "isGroup"),
            child: false,
            slot: None,
            dsp_percent: num(value, "dspPercent"),
            avg_us: num(value, "avgUs"),
            last_us: num(value, "lastUs"),
            calls: num(value, "calls"),
            worker_percent: num(value, "workerPercent"),
            worker_avg_us: num(value, "workerAvgUs"),
            peak_percent: num(value, "peakPercent"),
            overruns: num(value, "overruns"),
            latency: num(value, "latency"),
            delay: num(value, "delay"),
            rate: num(value, "rate"),
        }
    }

    pub fn meters_group(meters: &[CpuRow]) -> Self {
        let mut group = CpuRow {
            id: String::from("meters"),
            name: format!("Meters ({})", meters.len()),
            is_group: true,
            ..CpuRow::default()
        };
        for m in meters {
            group.dsp_percent += m.dsp_percent;
            group.avg_us += m.avg_us;
            group.last_us += m.last_us;
            group.calls += m.calls;
        }
        group.dsp_percent = js_round(group.dsp_percent * 100.0) / 100.0;
        group
    }
}

pub fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

pub fn js_num(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e21 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

pub fn to_fixed(v: f64, digits: usize) -> String {
    let scale = 10f64.powi(digits as i32);
    let rounded = if v >= 0.0 {
        (v * scale).round() / scale
    } else {
        -((-v * scale).round() / scale)
    };
    let out = format!("{rounded:.digits$}");
    if out.starts_with('-') && out[1..].chars().all(|ch| ch == '0' || ch == '.') {
        out[1..].to_string()
    } else {
        out
    }
}

pub fn format_value(key: &str, v: f64) -> String {
    if key == "cpu" {
        format!("{}%", to_fixed(v, 1))
    } else {
        format!("{}%", to_fixed(v, 2))
    }
}

pub fn format_pct(v: f64) -> String {
    format!("{}%", to_fixed(v, 2))
}

pub fn format_us(us: f64) -> String {
    if us >= 1000.0 {
        format!("{} ms", to_fixed(us / 1000.0, 1))
    } else {
        format!("{} \u{b5}s", js_num(us))
    }
}

pub fn format_timing(row: &CpuRow) -> String {
    let amount = |samples: f64| {
        if row.rate > 0.0 {
            format!("{} ms", to_fixed(samples * 1000.0 / row.rate, 1))
        } else {
            format!("{} smp", js_num(samples))
        }
    };
    let mut parts = Vec::new();
    if row.latency > 0.0 {
        parts.push(format!("latency {}", amount(row.latency)));
    }
    if row.delay > 0.0 {
        parts.push(format!("held back {}", amount(row.delay)));
    }
    parts.join(" \u{b7} ")
}

pub fn worker_line(row: &CpuRow) -> String {
    format!(
        "worker {} \u{b7} avg {}",
        format_pct(row.worker_percent),
        format_us(row.worker_avg_us)
    )
}

pub fn overrun_line(row: &CpuRow) -> String {
    format!(
        "over budget {}\u{d7} \u{b7} peak {}",
        js_num(row.overruns),
        format_pct(row.peak_percent)
    )
}

pub fn share_text(share: f64) -> String {
    format!("{}%", js_num(js_round(share * 100.0)))
}

fn sort_by_dsp(rows: &mut [CpuRow]) {
    rows.sort_by(|a, b| {
        b.dsp_percent
            .partial_cmp(&a.dsp_percent)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

pub fn build_rows(last_rows: &[CpuRow], last_meters: &[CpuRow], expanded: bool) -> Vec<CpuRow> {
    let mut rows = Vec::new();
    for row in last_rows {
        rows.push(row.clone());
        if row.is_group && expanded {
            let mut ms = last_meters.to_vec();
            sort_by_dsp(&mut ms);
            for mut m in ms {
                m.child = true;
                m.slot = row.slot;
                rows.push(m);
            }
        }
    }
    rows
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Plot {
    pub width: f32,
    pub height: f32,
}

impl Plot {
    pub fn left(&self) -> f32 {
        44.0
    }
    pub fn right(&self) -> f32 {
        self.width - 8.0
    }
    pub fn top(&self) -> f32 {
        8.0
    }
    pub fn bottom(&self) -> f32 {
        self.height - 24.0
    }

    pub fn x_for(&self, now_t: f64, t: f64) -> f32 {
        let f = 1.0 - (now_t - t) / WINDOW_MS;
        let l = self.left() as f64;
        (l + f * (self.right() as f64 - l)) as f32
    }

    pub fn y_for(&self, v: f64) -> f32 {
        let lv = v.max(0.01).log10().min(2.0);
        let b = self.bottom() as f64;
        (b - (lv + 2.0) / 4.0 * (b - self.top() as f64)) as f32
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HoverRow {
    pub name: String,
    pub slot: i32,
    pub value: f64,
    pub text: String,
    pub y: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hover {
    pub active: bool,
    pub x: f32,
    pub label: String,
    pub rows: Vec<HoverRow>,
}

pub struct Refreshed {
    pub rows: Vec<CpuRow>,
    pub meters: Vec<CpuRow>,
    pub total: f64,
}

#[derive(Debug, Clone)]
pub struct History {
    by_key: HashMap<String, Series>,
    order: Vec<String>,
    next_slot: i32,
    pub last_poll_t: f64,
    pub revision: u64,
}

impl Default for History {
    fn default() -> Self {
        Self {
            by_key: HashMap::new(),
            order: Vec::new(),
            next_slot: 1,
            last_poll_t: 0.0,
            revision: 0,
        }
    }
}

fn nearest_point(points: &VecDeque<Sample>, t: f64, tol: f64) -> Option<Sample> {
    let mut best = None;
    let mut best_d = tol;
    for p in points {
        let d = (p.t - t).abs();
        if d <= best_d {
            best_d = d;
            best = Some(*p);
        }
    }
    best
}

impl History {
    fn ensure(&mut self, key: &str, name: &str, slot: i32) -> &mut Series {
        if !self.by_key.contains_key(key) {
            self.by_key.insert(
                key.to_string(),
                Series {
                    key: key.to_string(),
                    name: name.to_string(),
                    slot,
                    points: VecDeque::new(),
                    latest: 0.0,
                    live: false,
                },
            );
            self.order.push(key.to_string());
        }
        self.by_key.get_mut(key).expect("series inserted")
    }

    pub fn now_t(&self, view_t: f64) -> f64 {
        if view_t > 0.0 { view_t } else { self.last_poll_t }
    }

    pub fn refresh(&mut self, now: f64, hist: &[f64], all: Vec<CpuRow>, poll_ms: i32) -> Refreshed {
        let mut plugins = Vec::new();
        let mut meters = Vec::new();
        for row in all {
            if row.is_meter {
                meters.push(row);
            } else {
                plugins.push(row);
            }
        }
        if !meters.is_empty() {
            plugins.push(CpuRow::meters_group(&meters));
        }

        for s in self.by_key.values_mut() {
            s.live = false;
        }

        let proc = self.ensure("cpu", "Process CPU", 0);
        let last_t = proc.points.back().map(|p| p.t).unwrap_or(0.0);
        if now - last_t > GAP_MS && hist.len() > 1 {
            let step = poll_ms.max(16) as f64;
            for i in 0..hist.len() - 1 {
                let ht = now - (hist.len() - 1 - i) as f64 * step;
                if ht > last_t && ht > now - WINDOW_MS {
                    proc.points.push_back(Sample { t: ht, v: hist[i] });
                }
            }
        }
        proc.push(now, hist.last().copied().unwrap_or(0.0));

        let mut total = 0.0;
        let mut other_sum = 0.0;
        let mut any_other = false;
        for pd in plugins.iter_mut() {
            let dsp = pd.dsp_percent;
            total += dsp;
            let key = format!("p{}", pd.id);
            if !self.by_key.contains_key(&key) {
                let slot = if self.next_slot < MAX_SLOTS {
                    self.next_slot += 1;
                    self.next_slot - 1
                } else {
                    -1
                };
                self.ensure(&key, &pd.name, slot);
            }
            let s = self.by_key.get_mut(&key).expect("series exists");
            if !pd.name.is_empty() {
                s.name = pd.name.clone();
            }
            pd.slot = Some(s.slot);
            if s.slot >= 0 {
                s.push(now, dsp);
            } else {
                s.live = true;
                other_sum += dsp;
                any_other = true;
            }
        }
        if any_other {
            self.ensure("other", "Other", -1).push(now, other_sum);
        }

        let cutoff = now - WINDOW_MS;
        for s in self.by_key.values_mut() {
            let pts = &mut s.points;
            while pts.len() > 1 && pts[1].t <= cutoff {
                pts.pop_front();
            }
            if pts.len() == 1 && pts[0].t < cutoff {
                pts.pop_front();
            }
        }

        sort_by_dsp(&mut plugins);
        self.last_poll_t = now;
        self.revision += 1;
        Refreshed {
            rows: plugins,
            meters,
            total,
        }
    }

    pub fn chart_series(&self) -> Vec<&Series> {
        let mut list = Vec::new();
        let mut other = None;
        for key in &self.order {
            let Some(s) = self.by_key.get(key) else {
                continue;
            };
            if s.key == "other" {
                other = Some(s);
                continue;
            }
            if s.slot < 0 || s.points.is_empty() {
                continue;
            }
            list.push(s);
        }
        if let Some(o) = other.filter(|o| !o.points.is_empty()) {
            list.push(o);
        }
        list
    }

    pub fn hover_at(&self, mx: f32, plot: Plot, view_t: f64) -> Hover {
        let now_t = self.now_t(view_t);
        let l = plot.left() as f64;
        let r = plot.right() as f64;
        let mut t = now_t - (1.0 - (mx as f64 - l) / (r - l)) * WINDOW_MS;
        if let Some(snap) = self
            .by_key
            .get("cpu")
            .and_then(|p| nearest_point(&p.points, t, GAP_MS))
        {
            t = snap.t;
        }
        let mut rows = Vec::new();
        for s in self.chart_series() {
            let Some(pt) = nearest_point(&s.points, t, REFRESH_MS * 1.5) else {
                continue;
            };
            rows.push(HoverRow {
                name: s.name.clone(),
                slot: s.slot,
                value: pt.v,
                text: format_value(&s.key, pt.v),
                y: plot.y_for(pt.v),
            });
        }
        rows.sort_by(|a, b| b.value.partial_cmp(&a.value).unwrap_or(std::cmp::Ordering::Equal));
        let secs = js_round((now_t - t) / 1000.0);
        let label = if secs <= 0.0 {
            String::from("now")
        } else {
            format!("-{} s", js_num(secs))
        };
        Hover {
            active: !rows.is_empty(),
            x: plot.x_for(now_t, t),
            label,
            rows,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(id: u64, name: &str, dsp: f64) -> CpuRow {
        CpuRow::from_json(&serde_json::json!({ "id": id, "name": name, "dspPercent": dsp }))
    }

    #[test]
    fn formats_match_js() {
        assert_eq!(format_value("cpu", 3.25), "3.3%");
        assert_eq!(format_value("p1", 0.5), "0.50%");
        assert_eq!(format_pct(12.0), "12.00%");
        assert_eq!(format_us(999.0), "999 \u{b5}s");
        assert_eq!(format_us(1500.0), "1.5 ms");
        assert_eq!(share_text(0.125), "13%");
        assert_eq!(js_num(0.01), "0.01");
        assert_eq!(js_num(100.0), "100");
        assert_eq!(to_fixed(0.0, 2), "0.00");
    }

    #[test]
    fn timing_lines() {
        let mut row = CpuRow {
            latency: 480.0,
            delay: 96.0,
            rate: 48000.0,
            ..CpuRow::default()
        };
        assert_eq!(format_timing(&row), "latency 10.0 ms \u{b7} held back 2.0 ms");
        row.rate = 0.0;
        row.delay = 0.0;
        assert_eq!(format_timing(&row), "latency 480 smp");
        assert_eq!(format_timing(&CpuRow::default()), "");
        row.overruns = 3.0;
        row.peak_percent = 120.5;
        assert_eq!(overrun_line(&row), "over budget 3\u{d7} \u{b7} peak 120.50%");
        row.worker_percent = 1.0;
        row.worker_avg_us = 2500.0;
        assert_eq!(worker_line(&row), "worker 1.00% \u{b7} avg 2.5 ms");
    }

    #[test]
    fn groups_meters_and_sorts() {
        let mut history = History::default();
        let mut meter_a = plugin(10, "Meter A", 0.1);
        meter_a.is_meter = true;
        let mut meter_b = plugin(11, "Meter B", 0.3);
        meter_b.is_meter = true;
        let out = history.refresh(
            100_000.0,
            &[1.0, 2.0],
            vec![plugin(1, "EQ", 1.0), meter_a, plugin(2, "Comp", 5.0), meter_b],
            100,
        );
        let names: Vec<_> = out.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Comp", "EQ", "Meters (2)"]);
        assert!((out.total - 6.4).abs() < 1e-9);
        assert_eq!(out.rows[2].dsp_percent, 0.4);
        assert_eq!(out.rows[0].slot, Some(2));
        assert_eq!(out.rows[1].slot, Some(1));
        let built = build_rows(&out.rows, &out.meters, true);
        let names: Vec<_> = built.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Comp", "EQ", "Meters (2)", "Meter B", "Meter A"]);
        assert!(built[3].child);
        assert_eq!(built[3].slot, Some(3));
        assert_eq!(build_rows(&out.rows, &out.meters, false).len(), 3);
    }

    #[test]
    fn backfills_history_and_trims() {
        let mut history = History::default();
        history.refresh(100_000.0, &[1.0, 2.0, 3.0], Vec::new(), 100);
        let cpu = history.chart_series()[0];
        assert_eq!(cpu.points.len(), 3);
        assert_eq!(cpu.points[0], Sample { t: 99_800.0, v: 1.0 });
        assert_eq!(cpu.latest, 3.0);
        history.refresh(200_000.0, &[4.0], Vec::new(), 100);
        let cpu = history.chart_series()[0];
        assert_eq!(cpu.points.len(), 2);
        assert_eq!(cpu.points[0].t, 100_000.0);
        assert_eq!(cpu.points[1], Sample { t: 200_000.0, v: 4.0 });
    }

    #[test]
    fn overflow_goes_to_other() {
        let mut history = History::default();
        let all: Vec<_> = (0..9).map(|i| plugin(i, &format!("P{i}"), 1.0)).collect();
        let out = history.refresh(100_000.0, &[], all, 100);
        assert_eq!(out.rows.iter().filter(|r| r.slot == Some(-1)).count(), 2);
        let list = history.chart_series();
        assert_eq!(list.len(), 9);
        let last = list.last().expect("other series");
        assert_eq!(last.key, "other");
        assert_eq!(last.latest, 2.0);
    }

    #[test]
    fn plot_maths_and_hover() {
        let plot = Plot { width: 600.0, height: 222.0 };
        assert_eq!(plot.y_for(100.0), plot.top());
        assert_eq!(plot.y_for(0.0), plot.bottom());
        assert_eq!(plot.x_for(1000.0, 1000.0), plot.right());
        let mut history = History::default();
        history.refresh(100_000.0, &[5.0], vec![plugin(1, "EQ", 0.5)], 100);
        let hover = history.hover_at(plot.right(), plot, 0.0);
        assert!(hover.active);
        assert_eq!(hover.label, "now");
        assert_eq!(hover.rows[0].text, "5.0%");
        assert_eq!(hover.rows[1].text, "0.50%");
        let far = history.hover_at(plot.left(), plot, 0.0);
        assert!(!far.active);
        assert_eq!(far.label, "-60 s");
    }
}

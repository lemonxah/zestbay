use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use iced::Rectangle;

use super::types::{NodeData, PortPos};
use super::GraphView;
use crate::gui::backend::board::is_audio_row;
use crate::gui::screen::Cx;

pub const METER_FLOOR_DB: f32 = -60.0;
pub const DOCK_BAR_W: f32 = 64.0;
const LEVEL_STEPS: f32 = 400.0;
pub const DOCK_BAR_H: f32 = 3.0;
pub const METER_SPEEDS: [&str; 3] = ["slow", "medium", "smooth"];
const STEADY_LOOKS: u32 = 3;
const SAMPLE_READY: Duration = Duration::from_millis(2);

pub fn meter_every(speed: &str) -> Duration {
    Duration::from_millis(match speed {
        "smooth" => 33,
        "medium" => 66,
        _ => 200,
    })
}

pub type Levels = HashMap<u32, Vec<f32>>;

#[derive(Debug, Default)]
struct Sample {
    levels: Arc<Levels>,
    mark: u64,
    next: Option<Instant>,
    followed: bool,
}

#[derive(Debug, Default)]
pub struct LiveLevels(Mutex<Sample>);

impl LiveLevels {
    fn sample(&self) -> MutexGuard<'_, Sample> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn now(&self) -> Arc<Levels> {
        self.sample().levels.clone()
    }

    pub fn put(&self, levels: Levels, next: Option<Instant>) -> bool {
        let mark = level_mark(&levels);
        let mut sample = self.sample();
        sample.next = next;
        if sample.mark == mark {
            return false;
        }
        sample.mark = mark;
        sample.levels = Arc::new(levels);
        !sample.followed
    }
}

#[derive(Debug, Default)]
pub struct MeterClock {
    due: Option<Instant>,
    mark: u64,
    steady: u32,
}

impl MeterClock {
    pub fn look(&mut self, live: &LiveLevels, at: Instant, every: Duration, shortest: Duration) -> bool {
        if self.due.is_some_and(|due| due > at) {
            return false;
        }
        let mut sample = live.sample();
        let changed = self.mark != sample.mark;
        self.mark = sample.mark;
        self.steady = if changed { 0 } else { self.steady.saturating_add(1) };
        sample.followed = self.steady < STEADY_LOOKS;
        let next = sample.next.filter(|next| *next > at).map_or(at + every, |next| next + SAMPLE_READY);
        self.due = sample.followed.then(|| next.max(at + shortest));
        changed
    }

    pub fn stop(&mut self, live: &LiveLevels) {
        if self.due.take().is_some() {
            live.sample().followed = false;
        }
    }

    pub fn due(&self) -> Option<Instant> {
        self.due
    }
}

pub fn meter_hot_frac() -> f32 {
    (-12.0 - METER_FLOOR_DB) / -METER_FLOOR_DB
}

pub fn meter_clip_frac() -> f32 {
    (-3.0 - METER_FLOOR_DB) / -METER_FLOOR_DB
}

pub fn level_fraction(level: f32) -> f32 {
    if level.is_nan() || level <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * level.log10();
    ((db - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0)
}

pub fn level_mark(levels: &HashMap<u32, Vec<f32>>) -> u64 {
    levels
        .iter()
        .flat_map(|(id, values)| values.iter().enumerate().map(move |(channel, level)| (id, channel, level)))
        .map(|(id, channel, level)| {
            let mut hasher = DefaultHasher::new();
            (id, channel, (level_fraction(*level) * LEVEL_STEPS).round() as u32).hash(&mut hasher);
            hasher.finish()
        })
        .fold(0, u64::wrapping_add)
}

#[derive(Debug, Clone, PartialEq)]
pub struct DockFrame {
    pub meter_id: u32,
    pub meter_key: String,
    pub channel: usize,
    pub node_id: u32,
    pub output: bool,
    pub cx: f32,
    pub cy: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeterFrame {
    pub sx: f32,
    pub sy: f32,
    pub w: f32,
    pub h: f32,
    pub zoom: f32,
    pub alpha: f32,
    pub channels: u32,
    pub rows: Vec<usize>,
}

impl GraphView {
    pub fn meters_in_view(&self) -> bool {
        let window = Rectangle::with_size(self.bounds.size());
        let cards = self
            .meter_node_ids
            .iter()
            .filter_map(|id| self.meter_frames.get(id))
            .map(|f| Rectangle { x: f.sx, y: f.sy, width: f.w * f.zoom, height: f.h * f.zoom });
        let docked = self.dock_bar_ids.iter().filter_map(|key| self.dock_bar_frames.get(key)).map(|f| {
            let bar = self.dock_bar_rect(f.cx, f.cy, f.output);
            Rectangle::new(self.to_screen(bar.x, bar.y), bar.size() * self.zoom)
        });
        cards.chain(docked).any(|area| area.intersects(&window))
    }

    pub fn meter_rows(&self, node: &NodeData) -> Vec<usize> {
        self.node_layout(node)
            .inputs
            .iter()
            .enumerate()
            .filter(|(_, p)| is_audio_row(p))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn meter_bar_rect(&self, nw: f32, row: usize) -> Rectangle {
        let m = &self.metrics;
        let row_h = m.node_port_row;
        let h = (row_h * 0.32).round().max(4.0);
        let x0 = m.node_pad_x + 14.0;
        let x1 = nw - m.node_pad_x;
        Rectangle {
            x: x0,
            y: m.node_header + m.node_ports_top + row as f32 * row_h + (row_h - h) / 2.0,
            width: x1 - x0,
            height: h,
        }
    }

    pub fn is_snap_internal(&self, from: &PortPos, to: &PortPos) -> bool {
        (from.alias || to.alias) && from.cx == to.cx && from.cy == to.cy
    }

    pub fn dock_bar_rect(&self, cx: f32, cy: f32, output: bool) -> Rectangle {
        let m = &self.metrics;
        Rectangle {
            x: if output { cx - m.node_pad_x - DOCK_BAR_W } else { cx + m.node_pad_x },
            y: cy + m.node_port_row / 2.0 - DOCK_BAR_H - 2.0,
            width: DOCK_BAR_W,
            height: DOCK_BAR_H,
        }
    }

    pub fn remove_meters_on(&mut self, node_id: u32, cx: &mut Cx) {
        let keys = self.meters_snapped_on(node_id);
        cx.ctl().desk(move |desk, ctl| desk.remove_meters(&keys, ctl));
    }

    pub fn meters_snapped_on(&self, node_id: u32) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for f in self.dock_bar_frames.values() {
            if f.node_id == node_id && !keys.contains(&f.meter_key) {
                keys.push(f.meter_key.clone());
            }
        }
        keys
    }

    pub fn unsnap_meters_on(&mut self, node_id: u32, cx: &mut Cx) {
        let keys = self.meters_snapped_on(node_id);
        cx.ctl().desk(move |desk, ctl| desk.unsnap_meters(&keys, ctl));
    }

    pub fn add_meter(&mut self, channels: i32, cx: &mut Cx) {
        let at = self.context_canvas_pos.unwrap_or_else(|| self.asked_place());
        cx.ctl().desk(move |desk, ctl| desk.add_meter(channels, at, ctl));
    }
}

#[cfg(test)]
mod tests {
    use iced::Size;

    use super::*;
    use crate::gui::theme::Colors;

    #[test]
    fn only_a_visible_change_of_level_counts() {
        let mark = |a: f32, b: f32| level_mark(&HashMap::from([(1, vec![a, b]), (2, vec![0.0])]));
        assert_eq!(mark(0.5, 0.1), mark(0.500_01, 0.1));
        assert_ne!(mark(0.5, 0.1), mark(0.6, 0.1));
        assert_ne!(mark(0.5, 0.1), mark(0.1, 0.5));
        assert_eq!(level_mark(&HashMap::from([(1, vec![0.5]), (2, vec![0.1])])), level_mark(&HashMap::from([(2, vec![0.1]), (1, vec![0.5])])));
    }

    const EVERY: Duration = Duration::from_millis(33);

    fn put(live: &LiveLevels, level: f32, at: Instant) -> bool {
        live.put(HashMap::from([(1, vec![level])]), Some(at + EVERY))
    }

    #[test]
    fn a_window_is_only_woken_when_it_does_not_follow_the_meters_itself() {
        let (live, mut clock, start) = (LiveLevels::default(), MeterClock::default(), Instant::now());
        assert!(put(&live, 0.1, start));
        assert!(clock.look(&live, start, EVERY, Duration::ZERO));
        for step in 1..20u32 {
            let at = start + EVERY * step;
            assert!(!put(&live, 0.1 + step as f32 / 40.0, at));
            let due = clock.due().unwrap();
            assert!(due > at && due < at + EVERY);
            assert!(!clock.look(&live, at, EVERY, Duration::ZERO));
            assert!(clock.look(&live, due, EVERY, Duration::ZERO));
        }
    }

    #[test]
    fn steady_meters_rest_until_the_next_change() {
        let (live, mut clock, mut at) = (LiveLevels::default(), MeterClock::default(), Instant::now());
        put(&live, 0.1, at);
        clock.look(&live, at, EVERY, Duration::ZERO);
        let mut looks = 0;
        while let Some(due) = clock.due() {
            at = due;
            assert!(!put(&live, 0.1, at));
            clock.look(&live, at, EVERY, Duration::ZERO);
            looks += 1;
            assert!(looks < 10);
        }
        assert_eq!(looks, STEADY_LOOKS);
        assert!(put(&live, 0.5, at));
        assert!(clock.look(&live, at, EVERY, Duration::ZERO) && clock.due().is_some());
        clock.stop(&live);
        assert!(clock.due().is_none() && put(&live, 0.6, at));
    }

    #[test]
    fn a_window_in_the_background_looks_less_often() {
        let (live, mut clock, at) = (LiveLevels::default(), MeterClock::default(), Instant::now());
        put(&live, 0.1, at);
        clock.look(&live, at, EVERY, EVERY * 2);
        assert_eq!(clock.due(), Some(at + EVERY * 2));
    }

    #[test]
    fn a_silent_meter_is_watched_while_it_is_on_screen() {
        let mut g = GraphView::new(Colors::resolve("zest", true));
        g.bounds = Rectangle::with_size(Size::new(800.0, 600.0));
        assert!(!g.meters_in_view());
        let frame = MeterFrame { sx: 40.0, sy: 40.0, w: 200.0, h: 70.0, zoom: 1.0, alpha: 1.0, channels: 1, rows: vec![0] };
        g.board.meter_node_ids = vec![5];
        g.meter_frames.insert(5, frame.clone());
        assert!(g.meter_bars().is_empty() && g.meters_in_view());
        g.meter_frames.insert(5, MeterFrame { sx: -900.0, ..frame });
        assert!(!g.meters_in_view());
    }

    #[test]
    fn each_speed_is_faster_than_the_one_before() {
        assert!(METER_SPEEDS.map(meter_every).windows(2).all(|w| w[0] > w[1]));
        assert_eq!(meter_every("nonsense"), meter_every("slow"));
    }

    #[test]
    fn level_fraction_maps_the_db_range() {
        assert_eq!(level_fraction(0.0), 0.0);
        assert!((level_fraction(1.0) - 1.0).abs() < 1e-6);
        assert!((level_fraction(0.001) - 0.0).abs() < 1e-6);
    }
}

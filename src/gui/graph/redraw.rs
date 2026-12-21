use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use iced::{Point, Rectangle, Size};

use super::GraphView;

const SPAN: Duration = Duration::from_secs(3);
const HOT: f32 = 30.0;
pub const OFTEN: f32 = 8.0;
const FLOW_STEP: usize = 6;
const FLOW_MARK: f32 = 10.0;
const METER_MARK: f32 = 4.0;
const EDGE: f32 = 3.0;
const HEAT_STEPS: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cause {
    Flow,
    Pulse,
    Meters,
    Timer,
    Check,
    Mouse,
    Keyboard,
    Window,
    Control,
    OtherWindow,
}

impl Cause {
    pub fn label(self) -> &'static str {
        match self {
            Cause::Flow => "Moving sound",
            Cause::Pulse => "New node or message fading",
            Cause::Meters => "Level meters",
            Cause::Timer => "Delayed work",
            Cause::Check => "News about the graph or the status",
            Cause::Mouse => "Mouse over the graph",
            Cause::Keyboard => "Keyboard",
            Cause::Window => "Window moved, resized or focused",
            Cause::Control => "Buttons and menus",
            Cause::OtherWindow => "Other ZestBay windows",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Node(u32),
    Wires,
    Flow,
    Meters,
}

#[derive(Default)]
struct Log {
    since: Option<Instant>,
    frames: VecDeque<Instant>,
    causes: BTreeMap<Cause, VecDeque<Instant>>,
    parts: BTreeMap<Part, VecDeque<Instant>>,
}

#[derive(Default)]
pub struct Redraws {
    on: Cell<bool>,
    software: Cell<bool>,
    log: RefCell<Log>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub software: bool,
    pub frames: f32,
    pub causes: Vec<(Cause, f32)>,
    pub parts: Vec<(&'static str, f32)>,
}

impl Report {
    pub fn issues(&self) -> Vec<String> {
        let mut issues = Vec::new();
        for (cause, rate) in self.causes.iter().filter(|(_, rate)| *rate >= OFTEN) {
            let times = format!("{rate:.0} times a second");
            issues.extend(match cause {
                Cause::Flow => Some(format!("Moving sound redraws the window {times}. Turn it off in the top bar to stop this.")),
                Cause::Meters => Some(format!("Level meters redraw the window {times}. They rest when the level is steady. Preferences has slower ones.")),
                Cause::Pulse => Some(format!("A new node or a message is fading, {times}. This should stop within ten seconds.")),
                Cause::Check => Some(format!("The graph or the status changes {times}. This should stop when nothing changes any more.")),
                Cause::Timer => Some(format!("Delayed work redraws the window {times}. This should not last.")),
                Cause::OtherWindow => Some(format!("Another ZestBay window redraws this one {times}. Close it to stop this.")),
                Cause::Window => Some(format!("The desktop reports window changes {times}.")),
                Cause::Mouse | Cause::Keyboard | Cause::Control => None,
            });
        }
        let asked: f32 = self.causes.iter().map(|(_, rate)| rate).sum();
        if self.frames > asked + OFTEN {
            issues.push(format!(
                "{:.0} redraws a second were not asked for by ZestBay. The desktop or the graphics driver causes them.",
                self.frames - asked
            ));
        }
        issues
    }
}

fn busiest_first<T>(rows: &mut Vec<(T, f32)>) {
    rows.retain(|(_, rate)| *rate > 0.0);
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
}

fn trim(times: &mut VecDeque<Instant>, now: Instant) {
    while times.front().is_some_and(|t| now.saturating_duration_since(*t) > SPAN) {
        times.pop_front();
    }
}

impl Log {
    fn rate(&self, times: &VecDeque<Instant>, now: Instant) -> f32 {
        let watched = self.since.map_or(SPAN, |t| now.saturating_duration_since(t)).clamp(Duration::from_secs(1), SPAN);
        let recent = times.iter().filter(|t| now.saturating_duration_since(**t) <= watched).count();
        recent as f32 / watched.as_secs_f32()
    }
}

impl Redraws {
    pub fn on(&self) -> bool {
        self.on.get()
    }

    pub fn turn(&self, on: bool, now: Instant) {
        self.on.set(on);
        *self.log.borrow_mut() = Log { since: on.then_some(now), ..Log::default() };
    }

    pub fn asked(&self, cause: Cause, now: Instant) {
        if self.on() {
            let mut log = self.log.borrow_mut();
            let times = log.causes.entry(cause).or_default();
            times.push_back(now);
            trim(times, now);
        }
    }

    pub fn frame(&self, software: bool, now: Instant) {
        if self.on() {
            self.software.set(software);
            let mut log = self.log.borrow_mut();
            log.frames.push_back(now);
            trim(&mut log.frames, now);
        }
    }

    pub fn changed(&self, part: Part, now: Instant) {
        if self.on() {
            let mut log = self.log.borrow_mut();
            let times = log.parts.entry(part).or_default();
            times.push_back(now);
            trim(times, now);
        }
    }

    pub fn report(&self, now: Instant) -> Report {
        let log = self.log.borrow();
        let mut causes: Vec<_> = log.causes.iter().map(|(c, t)| (*c, log.rate(t, now))).collect();
        let mut cards = 0.0;
        let mut parts = Vec::new();
        for (part, times) in &log.parts {
            let rate = log.rate(times, now);
            match part {
                Part::Node(_) => cards = f32::max(cards, rate),
                Part::Wires => parts.push(("Wires and grid", rate)),
                Part::Flow => parts.push(("Moving sound", rate)),
                Part::Meters => parts.push(("Level meters", rate)),
            }
        }
        parts.push(("Busiest card", cards));
        busiest_first(&mut causes);
        busiest_first(&mut parts);
        Report { software: self.software.get(), frames: log.rate(&log.frames, now), causes, parts }
    }

    pub fn hot_parts(&self, now: Instant) -> Vec<(Part, f32)> {
        let log = self.log.borrow();
        log.parts
            .iter()
            .map(|(part, times)| (*part, ((log.rate(times, now) / HOT).min(1.0) * HEAT_STEPS).ceil() / HEAT_STEPS))
            .filter(|(_, heat)| *heat > 0.0)
            .collect()
    }
}

fn edges(size: Size) -> [Rectangle; 4] {
    let across = Size::new(size.width, EDGE);
    let down = Size::new(EDGE, (size.height - 2.0 * EDGE).max(0.0));
    [
        Rectangle::new(Point::ORIGIN, across),
        Rectangle::new(Point::new(0.0, size.height - EDGE), across),
        Rectangle::new(Point::new(0.0, EDGE), down),
        Rectangle::new(Point::new(size.width - EDGE, EDGE), down),
    ]
}

impl GraphView {
    pub fn hotspots(&self, size: Size, now: Instant) -> Vec<(Part, Rectangle, f32)> {
        let mut spots = Vec::new();
        for (part, heat) in self.redraws.hot_parts(now) {
            match part {
                Part::Node(id) => spots.extend(self.node_area(id).map(|r| (part, r, heat))),
                Part::Wires => spots.extend(edges(size).map(|r| (part, r, heat))),
                Part::Flow => spots.extend(
                    self.flow_paths
                        .iter()
                        .flat_map(|path| path.pts.iter().step_by(FLOW_STEP))
                        .filter_map(|p| self.on_screen(*p, size))
                        .map(|at| (part, Rectangle::new(at, Size::ZERO).expand(FLOW_MARK / 2.0), heat)),
                ),
                Part::Meters => spots.extend(self.meter_bars().iter().map(|bar| (part, bar.bounds.expand(METER_MARK), heat))),
            }
        }
        spots
    }

    fn node_area(&self, id: u32) -> Option<Rectangle> {
        let node = self.find_node_data(id).filter(|n| self.node_is_drawn(n))?;
        let p = self.node_positions.get(&id)?;
        let at: Point = self.to_screen(p.x, p.y);
        let size = Size::new(self.get_node_width(id), self.calculate_node_height(node)) * self.zoom;
        Some(Rectangle::new(at, size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::backend::desk::tests::Bench;
    use crate::gui::graph::types::NodeData;
    use crate::gui::theme::Colors;

    #[test]
    fn only_cards_in_sight_are_marked_and_the_canvas_only_at_its_edges() {
        let size = Size::new(800.0, 600.0);
        let mut g = GraphView::new(Colors::resolve("zest", true));
        g.bounds = Rectangle::with_size(size);
        let node = |id, key: &str| NodeData { id, layout_key: Some(key.into()), ready: true, ..NodeData::default() };
        g.board = Bench::with(vec![node(1, "shown"), node(2, "docked")]).desk.board;
        g.board.node_positions.extend([(1, Point::new(50.0, 50.0)), (2, Point::new(400.0, 50.0))]);
        g.board.hidden_nodes.insert("docked".into());
        let now = Instant::now();
        g.redraws.turn(true, now);
        for part in [Part::Node(1), Part::Node(2), Part::Wires, Part::Meters] {
            g.redraws.changed(part, now);
        }
        let spots = g.hotspots(size, now);
        let marked = |wanted: Part| spots.iter().filter(|(part, ..)| *part == wanted).count();
        assert_eq!([Part::Node(1), Part::Node(2), Part::Wires, Part::Meters].map(marked), [1, 0, 4, 0]);
        let covered: f32 = spots.iter().filter(|s| s.0 == Part::Wires).map(|(_, r, _)| r.width * r.height).sum();
        assert!(covered < 0.03 * size.width * size.height, "{covered}");
    }

    #[test]
    fn issues_name_what_redraws_too_often() {
        let report = |frames, causes| Report { frames, causes, ..Report::default() };
        assert!(report(1.0, vec![(Cause::Check, 1.0)]).issues().is_empty());
        assert!(report(40.0, vec![(Cause::Mouse, 40.0)]).issues().is_empty());
        let meters = report(21.0, vec![(Cause::Meters, 20.0), (Cause::Check, 1.0)]).issues();
        assert!(meters.len() == 1 && meters[0].starts_with("Level meters redraw the window 20 times"), "{meters:?}");
        let outside = report(60.0, vec![(Cause::Check, 1.0)]).issues();
        assert!(outside.len() == 1 && outside[0].starts_with("59 redraws a second were not asked for"), "{outside:?}");
    }

    #[test]
    fn rates_follow_the_last_seconds_and_fall_back_to_nothing() {
        let redraws = Redraws::default();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        redraws.frame(false, start);
        assert_eq!(redraws.report(start), Report::default());
        redraws.turn(true, start);
        for i in 0..120 {
            redraws.frame(true, at(i * 50));
            redraws.asked(Cause::Flow, at(i * 50));
            redraws.changed(Part::Node(1 + i as u32 % 2), at(i * 50));
        }
        redraws.asked(Cause::Check, at(5950));
        let report = redraws.report(at(5950));
        assert!(report.software);
        assert!((report.frames - 20.0).abs() < 1.0, "{report:?}");
        assert_eq!(report.causes.iter().map(|c| c.0).collect::<Vec<_>>(), [Cause::Flow, Cause::Check]);
        assert_eq!(report.parts[0].0, "Busiest card");
        assert!((report.parts[0].1 - 10.0).abs() < 1.0, "{report:?}");
        let later = redraws.report(at(20_000));
        assert_eq!((later.frames, later.causes.len(), later.parts.len()), (0.0, 0, 0));
        redraws.turn(false, at(20_000));
        redraws.asked(Cause::Mouse, at(20_001));
        assert!(redraws.report(at(20_002)).causes.is_empty());
    }
}

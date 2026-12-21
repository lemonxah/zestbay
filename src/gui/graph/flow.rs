use std::collections::HashSet;
use std::f64::consts::TAU;
use std::time::Instant;

use iced::advanced::graphics::color::pack;
use iced::advanced::graphics::mesh::{Indexed, Mesh, SolidVertex2D};
use crate::gui::Frame;
use iced::{Color, Point, Rectangle, Size, Transformation};

use super::paint::circle;
use super::types::WireId;
use crate::gui::backend::routing::Pt;
use super::GraphView;
use crate::gui::theme::tint;

const DOT_SPEED: f64 = 70.0;
const DOT_SPACING: f64 = 110.0;
const COMET_SPEED: f64 = 130.0;
const COMET_SPACING: f64 = 170.0;
const COMET_TAIL: f64 = 85.0;
const COMET_FRONT: f64 = 10.0;
const PULSE_SPEED: f64 = 90.0;
const PULSE_LENGTH: f64 = 190.0;
const SAMPLE: f32 = 6.0;
const MIN_SCREEN_STEP: f32 = 4.0;
const OFFSCREEN: f32 = 24.0;
const END_TAPER: f32 = 18.0;
const FADE_IN: f32 = 0.35;
const FADE_OUT: f32 = 0.9;
const LONGEST_STEP: f32 = 0.1;
const ROW_BUDGET: usize = 4000;
const DOT_BUDGET: f32 = 400.0;
const STRAIGHT: f32 = 0.97;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowStyle {
    Plasma,
    Comets,
    Pulse,
    Dots,
}

impl FlowStyle {
    pub const ALL: [Self; 4] = [Self::Plasma, Self::Comets, Self::Pulse, Self::Dots];

    pub fn key(self) -> &'static str {
        match self {
            Self::Plasma => "plasma",
            Self::Comets => "comets",
            Self::Pulse => "pulse",
            Self::Dots => "dots",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Plasma => "Plasma",
            Self::Comets => "Comets",
            Self::Pulse => "Pulse",
            Self::Dots => "Dots",
        }
    }

    pub fn from_key(key: &str) -> Self {
        Self::ALL.into_iter().find(|s| s.key() == key).unwrap_or(Self::Plasma)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlowPath {
    pub id: u32,
    pub pts: Vec<Pt>,
    pub cum: Vec<f32>,
    pub tones: [Tone; 2],
}

impl FlowPath {
    fn bends_at(&self, i: usize) -> bool {
        if i == 0 || i + 1 >= self.pts.len() {
            return false;
        }
        let (p, q, r) = (self.pts[i - 1], self.pts[i], self.pts[i + 1]);
        let (a, b) = ([q[0] - p[0], q[1] - p[1]], [r[0] - q[0], r[1] - q[1]]);
        a[0] * b[0] + a[1] * b[1] < STRAIGHT * a[0].hypot(a[1]) * b[0].hypot(b[1])
    }

    fn tone_at(&self, p: Pt) -> Tone {
        let [from, to] = self.tones;
        let (Some(a), Some(b)) = (self.pts.first(), self.pts.last()) else {
            return from;
        };
        if from == to {
            return from;
        }
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let along = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-4);
        let along = along.clamp(0.0, 1.0);
        Tone { glow: mix(from.glow, to.glow, along), core: mix(from.core, to.core, along) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    pub glow: Color,
    pub core: Color,
}

impl Tone {
    pub fn new(glow: Color, dark: bool) -> Self {
        let core = if dark { mix(glow, Color::WHITE, 0.55) } else { mix(glow, Color::BLACK, 0.35) };
        Self { glow, core }
    }

    fn at(self, heat: f32, alpha: f32) -> Color {
        Color { a: alpha.clamp(0.0, 1.0), ..mix(self.glow, self.core, heat) }
    }
}

#[derive(Clone, Copy)]
struct Strand {
    offset: f32,
    half: f32,
    color: Color,
}

fn wave(phase: f64) -> f32 {
    phase.rem_euclid(TAU).sin() as f32
}

pub(super) fn mix(from: Color, to: Color, by: f32) -> Color {
    let part = |a: f32, b: f32| a + (b - a) * by;
    Color { r: part(from.r, to.r), g: part(from.g, to.g), b: part(from.b, to.b), a: 1.0 }
}

fn glow_and_core(tone: Tone, energy: f32, glow: f32, core: f32) -> [Strand; 3] {
    [
        Strand { offset: 0.0, half: glow, color: tone.at(0.1, 0.55 * energy) },
        Strand { offset: 0.0, half: core, color: tone.at(0.65, energy) },
        Strand { offset: 0.0, half: 0.0, color: Color::TRANSPARENT },
    ]
}

fn strands(style: FlowStyle, tone: Tone, d: f32, total: f32, secs: f64, seed: f64) -> [Strand; 3] {
    let at = f64::from(d);
    match style {
        FlowStyle::Comets => {
            let behind = (secs * COMET_SPEED + seed * 41.0 - at).rem_euclid(COMET_SPACING);
            let energy = if behind < COMET_TAIL {
                (1.0 - behind / COMET_TAIL).powi(2)
            } else {
                ((behind - COMET_SPACING + COMET_FRONT) / COMET_FRONT).max(0.0)
            } as f32;
            glow_and_core(tone, energy, 3.0 + 5.0 * energy, 1.0 + 1.6 * energy)
        }
        FlowStyle::Pulse => {
            let swell = 0.5 + 0.5 * wave((at - secs * PULSE_SPEED) * TAU / PULSE_LENGTH + seed);
            let energy = swell * swell;
            glow_and_core(tone, 0.85 * energy, 4.0 + 5.0 * energy, 1.2 + 0.8 * energy)
        }
        FlowStyle::Plasma | FlowStyle::Dots => {
            let stream = at - secs * 95.0;
            let energy = (0.55
                + 0.26 * wave(stream * 0.047 + seed)
                + 0.20 * wave(stream * 0.111 - secs * 1.7 + seed * 2.3)
                + 0.12 * wave(at * 0.19 + secs * 5.3 + seed))
                .clamp(0.08, 1.0);
            let free = (d.min(total - d) / END_TAPER).clamp(0.0, 1.0);
            let sway = |k: f64| {
                free * (1.9 * wave(at * 0.083 * k - secs * 6.1 + seed) + 1.0 * wave(at * 0.21 - secs * 9.7 * k + seed * 1.9))
            };
            [
                Strand { offset: 0.0, half: 5.0 + 5.0 * energy, color: tone.at(0.05, 0.16 + 0.42 * energy) },
                Strand { offset: sway(1.0), half: 1.1 + 1.3 * energy, color: tone.at(0.25 + 0.6 * energy, 0.35 + 0.65 * energy) },
                Strand { offset: -sway(1.31), half: 0.9 + 0.5 * energy, color: tone.at(0.35, 0.65 * energy) },
            ]
        }
    }
}

impl GraphView {
    pub fn set_flowing(&mut self, flowing: HashSet<u32>) {
        if flowing != self.flowing {
            self.flowing = flowing;
            self.flow_paths = self.compute_flow_paths();
        }
    }

    fn flows(&self, link: u32) -> bool {
        self.flow && self.flowing.contains(&link)
    }

    fn flow_strength(&self, link: u32) -> f32 {
        let level = self.flow_levels.get(&link).copied().unwrap_or(0.0);
        level * level * (3.0 - 2.0 * level)
    }

    pub fn flow_fading(&self) -> bool {
        self.flow_paths.iter().any(|path| !self.flows(path.id) || self.flow_levels.get(&path.id).is_none_or(|level| *level < 1.0))
    }

    pub fn flow_runs_alone(&self, now: Instant) -> bool {
        self.flow_in_view() && !self.flow_fading() && !self.animating(now)
    }

    pub fn step_flow(&mut self, now: Instant) {
        let before = self.flow_stepped.replace(now).unwrap_or(now);
        let passed = now.duration_since(before).as_secs_f32().min(LONGEST_STEP);
        let mut gone = false;
        let ids: HashSet<u32> = self.flow_paths.iter().map(|p| p.id).collect();
        self.flow_levels.retain(|id, _| ids.contains(id));
        for id in ids {
            let on = self.flows(id);
            let level = self.flow_levels.entry(id).or_insert(0.0);
            *level = if on { *level + passed / FADE_IN } else { *level - passed / FADE_OUT }.clamp(0.0, 1.0);
            gone |= !on && *level == 0.0;
        }
        if gone {
            self.flow_levels.retain(|_, level| *level > 0.0);
            self.flow_paths = self.compute_flow_paths();
        }
        if !self.flow_fading() {
            self.flow_stepped = None;
        }
    }

    pub(super) fn compute_flow_paths(&self) -> Vec<FlowPath> {
        let mut out = Vec::new();
        for link in self.links.iter().filter(|l| self.flows(l.id) || self.flow_levels.get(&l.id).is_some_and(|v| *v > 0.0)) {
            if self.insert_preview.as_ref().is_some_and(|p| p.remove.contains(&link.id)) {
                continue;
            }
            let (Some(a), Some(b)) = (self.port_positions.get(&link.output_port_id), self.port_positions.get(&link.input_port_id)) else {
                continue;
            };
            if self.is_snap_internal(a, b) || self.link_wires(link).is_some() {
                continue;
            }
            let wid = WireId::Link(link.id);
            let pts = self.wire_samples(a.cx, a.cy, b.cx, b.cy, Some(&wid), SAMPLE);
            let mut cum = Vec::with_capacity(pts.len());
            let mut total = 0.0;
            for (i, p) in pts.iter().enumerate() {
                if i > 0 {
                    let q = pts[i - 1];
                    total += (p[0] - q[0]).hypot(p[1] - q[1]);
                }
                cum.push(total);
            }
            let mt = self.media_of_link(link.output_port_id, link.input_port_id);
            let tones = match self.wire_gradient(link.id, a, b, &mt) {
                Some(ends) => <[Color; 2]>::from(ends).map(|c| Tone::new(c, self.colors.dark)),
                None => [self.flow_tone(&mt); 2],
            };
            out.push(FlowPath { id: link.id, pts, cum, tones });
        }
        out
    }

    fn flow_tone(&self, media: &str) -> Tone {
        let glow = match media {
            "Midi" | "Video" => self.signal_color(media),
            _ => self.colors.accent,
        };
        Tone::new(glow, self.colors.dark)
    }

    pub(super) fn on_screen(&self, p: Pt, size: Size) -> Option<Point> {
        let at = self.to_screen(p[0], p[1]);
        let seen = at.x > -OFFSCREEN && at.y > -OFFSCREEN && at.x < size.width + OFFSCREEN && at.y < size.height + OFFSCREEN;
        seen.then_some(at)
    }

    fn visible_samples(&self, size: Size) -> usize {
        self.flow_paths.iter().flat_map(|path| &path.pts).filter(|p| self.on_screen(**p, size).is_some()).count()
    }

    fn dot_spacing(&self, size: Size) -> f64 {
        let dots = self.visible_samples(size) as f32 * SAMPLE / DOT_SPACING as f32;
        DOT_SPACING * f64::from((dots / DOT_BUDGET).ceil().max(1.0))
    }

    pub fn draw_flow_dots(&self, frame: &mut Frame, now: Instant) {
        let secs = now.duration_since(self.flow_started).as_secs_f64();
        let size = frame.size();
        let spacing = self.dot_spacing(size);
        frame.with_save(|f| {
            self.apply_view(f);
            for path in &self.flow_paths {
                let total = path.cum.last().copied().unwrap_or(0.0);
                let mut d = (secs * DOT_SPEED + f64::from(path.id) * 37.0).rem_euclid(spacing) as f32;
                let mut seg = 1;
                let level = self.flow_strength(path.id);
                while d < total {
                    while seg < path.cum.len() - 1 && path.cum[seg] < d {
                        seg += 1;
                    }
                    let (a, b) = (path.pts[seg - 1], path.pts[seg]);
                    let span = (path.cum[seg] - path.cum[seg - 1]).max(1e-4);
                    let t = ((d - path.cum[seg - 1]) / span).clamp(0.0, 1.0);
                    let p = Point::new(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
                    d += spacing as f32;
                    if self.on_screen([p.x, p.y], size).is_none() {
                        continue;
                    }
                    let tone = path.tone_at([p.x, p.y]);
                    f.fill(&circle(p, 6.5), tint(tone.glow, 0.10 * level));
                    f.fill(&circle(p, 4.5), tint(tone.glow, 0.22 * level));
                    f.fill(&circle(p, 2.2), tone.at(0.55, level));
                }
            }
        });
    }

    pub fn flow_mesh(&self, size: Size, now: Instant) -> Option<Mesh> {
        let secs = now.duration_since(self.flow_started).as_secs_f64();
        let finest = (MIN_SCREEN_STEP / (SAMPLE * self.zoom)).ceil().max(1.0) as usize;
        let stride = finest.max(self.visible_samples(size).div_ceil(ROW_BUDGET));
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for path in &self.flow_paths {
            self.add_ribbon(path, stride, size, secs, &mut vertices, &mut indices);
        }
        (!indices.is_empty()).then(|| Mesh::Solid {
            buffers: Indexed { vertices, indices },
            transformation: Transformation::IDENTITY,
            clip_bounds: Rectangle::with_size(size),
        })
    }

    fn add_ribbon(
        &self,
        path: &FlowPath,
        stride: usize,
        size: Size,
        secs: f64,
        vertices: &mut Vec<SolidVertex2D>,
        indices: &mut Vec<u32>,
    ) {
        const ROW: u32 = 9;
        let last = path.pts.len().saturating_sub(1);
        let total = path.cum.last().copied().unwrap_or(0.0);
        let level = self.flow_strength(path.id);
        if last == 0 || total <= 0.0 || level <= 0.0 {
            return;
        }
        let seed = f64::from(path.id) * 1.618;
        let mut joined = false;
        for i in (0..=last).filter(|i| i % stride == 0 || *i == last || path.bends_at(*i)) {
            let p = path.pts[i];
            let Some(at) = self.on_screen(p, size) else {
                joined = false;
                continue;
            };
            let (q, r) = (path.pts[i.saturating_sub(1)], path.pts[(i + 1).min(last)]);
            let (dx, dy) = (r[0] - q[0], r[1] - q[1]);
            let len = dx.hypot(dy).max(1e-4);
            let (nx, ny) = (-dy / len * self.zoom, dx / len * self.zoom);
            let base = vertices.len() as u32;
            for s in strands(self.flow_style, path.tone_at(p), path.cum[i], total, secs, seed) {
                let edge = Color { a: 0.0, ..s.color };
                let middle = Color { a: s.color.a * level, ..s.color };
                for (side, color) in [(-1.0, edge), (0.0, middle), (1.0, edge)] {
                    let off = s.offset + side * s.half;
                    vertices.push(SolidVertex2D { position: [at.x + nx * off, at.y + ny * off], color: pack(color) });
                }
            }
            if joined {
                let before = base - ROW;
                for k in [0, 1, 3, 4, 6, 7] {
                    indices.extend([before + k, before + k + 1, base + k, before + k + 1, base + k + 1, base + k]);
                }
            }
            joined = true;
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::gui::graph::types::PortPos;
    use crate::gui::theme::Colors;

    pub fn graph(style: FlowStyle) -> GraphView {
        let mut g = GraphView::new(Colors::resolve("zest", true));
        g.flow = true;
        g.flow_style = style;
        let pts: Vec<Pt> = (0..=50).map(|i| [i as f32 * 6.0, 100.0]).collect();
        let cum = pts.iter().map(|p| p[0]).collect();
        g.flow_levels.insert(7, 1.0);
        g.flow_paths = vec![FlowPath { id: 7, pts, cum, tones: [g.flow_tone("Audio"); 2] }];
        g
    }

    #[test]
    fn style_names_survive_saving() {
        for style in FlowStyle::ALL {
            assert_eq!(FlowStyle::from_key(style.key()), style);
        }
        assert_eq!(FlowStyle::from_key("nonsense"), FlowStyle::Plasma);
    }

    #[test]
    fn ribbons_are_complete_triangles_that_stay_close_to_the_wire() {
        for style in [FlowStyle::Plasma, FlowStyle::Comets, FlowStyle::Pulse] {
            let g = graph(style);
            let wire_y = g.to_screen(0.0, 100.0).y;
            for step in 0..40 {
                let now = g.flow_started + std::time::Duration::from_millis(step * 73);
                let Some(Mesh::Solid { buffers, .. }) = g.flow_mesh(Size::new(800.0, 600.0), now) else {
                    panic!("nothing drawn for {style:?}");
                };
                assert_eq!(buffers.indices.len() % 3, 0);
                assert!(buffers.indices.iter().all(|i| (*i as usize) < buffers.vertices.len()));
                assert!(buffers.vertices.iter().all(|v| (v.position[1] - wire_y).abs() < 14.0 * g.zoom));
            }
        }
    }

    #[test]
    fn wires_outside_the_window_cost_nothing() {
        let mut g = graph(FlowStyle::Plasma);
        g.pan_y = -5000.0;
        assert!(g.flow_mesh(Size::new(800.0, 600.0), g.flow_started).is_none());
    }

    fn crowd(style: FlowStyle, flows: u32) -> GraphView {
        let mut g = graph(style);
        let pts: Vec<Pt> = (0..=100).map(|i| [i as f32 * 6.0, 100.0]).collect();
        let cum: Vec<f32> = pts.iter().map(|p| p[0]).collect();
        let path = FlowPath { id: 0, pts, cum, tones: [g.flow_tone("Audio"); 2] };
        g.flow_paths = (0..flows).map(|id| FlowPath { id, ..path.clone() }).collect();
        g.flow_levels = (0..flows).map(|id| (id, 1.0)).collect();
        g
    }

    #[test]
    fn many_flows_share_a_fixed_amount_of_work() {
        let size = Size::new(800.0, 600.0);
        let rows = |flows| {
            let g = crowd(FlowStyle::Plasma, flows);
            let Some(Mesh::Solid { buffers, .. }) = g.flow_mesh(size, g.flow_started) else {
                panic!("nothing drawn for {flows} flows");
            };
            buffers.vertices.len() / 9
        };
        assert_eq!(rows(1), 101);
        for flows in [50, 200, 800] {
            assert!(rows(flows) <= ROW_BUDGET + 2 * flows as usize, "{flows} flows: {} rows", rows(flows));
        }
        let dots = |flows| f64::from(flows) * 600.0 / crowd(FlowStyle::Dots, flows).dot_spacing(size);
        assert!(dots(50) > 250.0 && dots(800) <= 1.1 * f64::from(DOT_BUDGET), "{} {}", dots(50), dots(800));
    }

    #[test]
    fn a_crowded_screen_still_draws_every_corner() {
        let mut g = crowd(FlowStyle::Comets, 400);
        let corner = [306.0, 100.0];
        let pts: Vec<Pt> = (0..=51).map(|i| [i as f32 * 6.0, 100.0]).chain((1..=49).map(|i| [306.0, 100.0 + i as f32 * 6.0])).collect();
        for path in &mut g.flow_paths {
            path.pts = pts.clone();
        }
        let at = g.to_screen(corner[0], corner[1]);
        let Some(Mesh::Solid { buffers, .. }) = g.flow_mesh(Size::new(800.0, 600.0), g.flow_started) else {
            panic!("nothing drawn");
        };
        let drawn = buffers.vertices.iter().filter(|v| v.position == [at.x, at.y]).count();
        assert!(drawn >= 400, "{drawn}");
    }

    #[test]
    fn wires_fade_in_and_out() {
        let mut g = graph(FlowStyle::Plasma);
        g.flow_levels.clear();
        g.flowing.insert(7);
        let start = g.flow_started;
        let run = |g: &mut GraphView, from: u64| -> Vec<f32> {
            (0..70u64)
                .map(|i| {
                    g.step_flow(start + std::time::Duration::from_millis(from + i * 16));
                    g.flow_strength(7)
                })
                .collect()
        };
        let rise = run(&mut g, 0);
        assert!(rise[0] == 0.0 && rise[10] > 0.2 && rise[10] < 0.8 && rise[69] == 1.0, "{rise:?}");
        g.flow = false;
        let fall = run(&mut g, 2000);
        assert!(fall[25] > 0.2 && fall[25] < 0.8 && fall[69] == 0.0, "{fall:?}");
        assert!(fall.windows(2).all(|w| w[1] <= w[0]));
        assert!(g.flow_paths.is_empty() && g.flow_levels.is_empty());
    }

    #[test]
    fn sound_takes_the_accent_of_the_theme() {
        let mut g = graph(FlowStyle::Plasma);
        for (palette, dark) in [("gruvbox", true), ("catppuccin", true), ("nord", false)] {
            let colors = Colors::resolve(palette, dark);
            g.set_colors(colors);
            let tone = g.flow_tone("Audio");
            assert_eq!(tone.glow, colors.accent);
            assert_eq!(tone.core.relative_luminance() > tone.glow.relative_luminance(), dark);
            assert_eq!(g.flow_tone("Midi").glow, colors.sig_midi);
        }
    }

    #[test]
    fn sound_on_a_gradient_wire_goes_from_one_node_colour_to_the_other() {
        let mut g = graph(FlowStyle::Plasma);
        let ends = [Color::from_rgb(1.0, 0.0, 0.0), Color::from_rgb(0.0, 0.0, 1.0)];
        let path = FlowPath { tones: ends.map(|c| Tone::new(c, true)), ..g.flow_paths[0].clone() };
        assert_eq!(path.tone_at([0.0, 100.0]).glow, ends[0]);
        assert_eq!(path.tone_at([300.0, 100.0]).glow, ends[1]);
        assert_eq!(path.tone_at([150.0, 160.0]).glow, Color::from_rgb(0.5, 0.0, 0.5));
        assert_eq!(path.tone_at([-40.0, 100.0]).glow, ends[0]);

        let port = |node_id| PortPos { cx: 0.0, cy: 0.0, node_id, z: 0, label_x0: None, label_x1: 0.0, alias: false };
        g.board.nodes = serde_json::from_value(serde_json::json!([
            { "id": 1, "type": "StreamOutput" }, { "id": 2, "type": "Plugin" }
        ]))
        .expect("plain nodes");
        g.board.node_index = [(1, 0), (2, 1)].into();
        assert!(g.wire_gradient(7, &port(1), &port(2), "Audio").is_none());
        g.gradient_wires = true;
        let (from, to) = g.wire_gradient(7, &port(1), &port(2), "Audio").expect("a gradient");
        assert_eq!((from, to), (g.node_color(&g.nodes[0]), g.node_color(&g.nodes[1])));
        assert!(g.wire_gradient(7, &port(1), &port(2), "Midi").is_none());
        g.selected_nodes.insert(2, String::new());
        assert!(g.wire_gradient(7, &port(1), &port(2), "Audio").is_none());
    }

    #[test]
    fn every_style_moves() {
        let tone = Tone::new(Color::from_rgb(0.2, 0.5, 1.0), true);
        for style in [FlowStyle::Plasma, FlowStyle::Comets, FlowStyle::Pulse] {
            let energy = |secs| strands(style, tone, 100.0, 300.0, secs, 1.0)[1].color.a;
            let seen: Vec<f32> = (0..60).map(|i| energy(f64::from(i) * 0.05)).collect();
            let (low, high) = seen.iter().fold((1.0f32, 0.0f32), |(l, h), e| (l.min(*e), h.max(*e)));
            assert!(high - low > 0.3, "{style:?} {low} {high}");
        }
    }
}

use iced::widget::canvas::path::Builder;
use iced::widget::canvas::{Path, Stroke, gradient, stroke};
use crate::gui::Frame;
use iced::{Color, Point};

use super::flow::mix;
use super::types::WireId;
use super::GraphView;
use crate::gui::backend::routing::{Job, Pt, Routes, Wire, ortho_points, samples};

pub const WIRE_CORNER: f32 = 8.0;
const SHADES: f32 = 16.0;
const SHADE_STEP: f32 = 8.0;
const CORNER_STEPS: usize = 5;
const SHADE_SAMPLE: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WireBounds {
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
}

#[derive(Debug, Clone, Copy)]
pub enum WirePaint {
    Solid(Color),
    Gradient(Color, Color),
}

impl From<Color> for WirePaint {
    fn from(c: Color) -> Self {
        WirePaint::Solid(c)
    }
}

fn rounded(pts: &[Pt], radius: f32) -> Vec<Pt> {
    let mut out = vec![pts[0]];
    for w in pts.windows(3) {
        let (p, q, n) = (w[0], w[1], w[2]);
        let (before, after) = ((q[0] - p[0]).hypot(q[1] - p[1]), (n[0] - q[0]).hypot(n[1] - q[1]));
        let r = radius.min(before / 2.0).min(after / 2.0);
        if r <= 0.5 {
            out.push(q);
            continue;
        }
        let (ix, iy) = ((q[0] - p[0]) / before, (q[1] - p[1]) / before);
        let (ox, oy) = ((n[0] - q[0]) / after, (n[1] - q[1]) / after);
        for k in 0..=CORNER_STEPS {
            let (sin, cos) = (k as f32 / CORNER_STEPS as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
            let (back, on) = (r * (1.0 - sin), r * (1.0 - cos));
            out.push([q[0] - ix * back + ox * on, q[1] - iy * back + oy * on]);
        }
    }
    out.push(pts[pts.len() - 1]);
    out
}

fn shade_count([a, b]: [Color; 2]) -> f32 {
    let gap = [a.r - b.r, a.g - b.g, a.b - b.b, a.a - b.a].into_iter().fold(0.0, |most: f32, v| most.max(v.abs()));
    (gap * 255.0 / SHADE_STEP).ceil().clamp(1.0, SHADES)
}

fn shades(pts: &[Pt], count: f32) -> Vec<(f32, Vec<Pt>)> {
    let (Some(a), Some(b)) = (pts.first(), pts.last()) else {
        return Vec::new();
    };
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let span = (dx * dx + dy * dy).max(1.0);
    let mut out: Vec<(f32, Vec<Pt>)> = Vec::new();
    for w in pts.windows(2) {
        let (mx, my) = ((w[0][0] + w[1][0]) / 2.0 - a[0], (w[0][1] + w[1][1]) / 2.0 - a[1]);
        let along = ((mx * dx + my * dy) / span).clamp(0.0, 1.0);
        let shade = ((along * count).floor() + 0.5).min(count - 0.5) / count;
        match out.last_mut().filter(|(last, _)| *last == shade) {
            Some((_, piece)) => {
                if let [.., p, q] = piece[..]
                    && ((q[0] - p[0]) * (w[1][1] - q[1]) - (q[1] - p[1]) * (w[1][0] - q[0])).abs() < 0.001
                {
                    piece.pop();
                }
                piece.push(w[1]);
            }
            None => out.push((shade, w.to_vec())),
        }
    }
    out
}

fn draw_shades(frame: &mut Frame, pts: &[Pt], ends: [Color; 2], width: f32) {
    for (by, piece) in shades(pts, shade_count(ends)) {
        let path = Path::new(|p| {
            p.move_to(Point::from(piece[0]));
            piece[1..].iter().for_each(|q| p.line_to(Point::from(*q)));
        });
        let alpha = ends[0].a + (ends[1].a - ends[0].a) * by;
        let style = Color { a: alpha, ..mix(ends[0], ends[1], by) }.into();
        frame.stroke(&path, Stroke { style, width, line_join: stroke::LineJoin::Round, ..Stroke::default() });
    }
}

pub fn bezier_ctrl(x1: f32, x2: f32) -> f32 {
    ((x2 - x1).abs() / 2.0).clamp(32.0, 200.0)
}
impl GraphView {
    pub fn is_ortho_wire(&self) -> bool {
        self.wire_style == "stepped" || self.wire_style == "circuit"
    }

    pub fn wire_lane(&self, wid: Option<&WireId>) -> f32 {
        if self.wire_style != "circuit" {
            return 0.0;
        }
        match wid {
            Some(WireId::Link(id)) => self.routes.lanes.get(id).copied().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    pub fn wire_path_points(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>) -> Vec<Pt> {
        let ends = [x1, y1, x2, y2];
        match wid.and_then(|w| self.routes.paths.get(w)) {
            Some(route) if route.joins(ends) => Some(route.pts.clone()),
            Some(route) => route.stretched(ends),
            None => None,
        }
        .unwrap_or_else(|| ortho_points(x1, y1, x2, y2, self.wire_lane(wid)))
    }

    pub(super) fn plan_routes(&mut self) {
        self.route_job = self.is_ortho_wire().then(|| {
            let links = self.links.iter().filter_map(|link| {
                let (a, b) = (self.port_positions.get(&link.output_port_id)?, self.port_positions.get(&link.input_port_id)?);
                let shown = !self.is_snap_internal(a, b);
                shown.then_some(Wire { id: WireId::Link(link.id), source: link.output_port_id, ends: [a.cx, a.cy, b.cx, b.cy] })
            });
            let blocks = self.block_geom.iter().map(|b| Wire { id: WireId::Block(b.pair.key()), source: 0, ends: [b.x1, b.y1, b.x2, b.y2] });
            let drags = self.drag_wires.iter().map(|d| Wire { id: d.wid.clone(), source: 0, ends: [d.from.x, d.from.y, d.to.x, d.to.y] });
            Job { lanes: self.wire_style == "circuit", wires: links.chain(blocks).chain(drags).collect(), obstacles: self.wire_obstacles() }
        });
    }

    pub fn show_routes(&mut self, routes: Routes) {
        let moved = !routes.same_for_lasting_wires(&self.routes);
        self.routes = routes;
        if moved && self.is_ortho_wire() {
            self.cards_moved();
        }
    }

    pub fn wire_polyline(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>) -> Vec<Pt> {
        if self.wire_style == "straight" {
            return vec![[x1, y1], [x2, y2]];
        }
        if self.is_ortho_wire() {
            return self.wire_path_points(x1, y1, x2, y2, wid);
        }
        let c = bezier_ctrl(x1, x2);
        let cx1 = x1 + c;
        let cx2 = x2 - c;
        let mut pts = vec![[x1, y1]];
        let steps = 30;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            pts.push([
                u * u * u * x1 + 3.0 * u * u * t * cx1 + 3.0 * u * t * t * cx2 + t * t * t * x2,
                u * u * u * y1 + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * y2,
            ]);
        }
        pts
    }

    pub fn wire_samples(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>, step: f32) -> Vec<Pt> {
        samples(&self.wire_polyline(x1, y1, x2, y2, wid), step)
    }

    pub fn wire_bounds(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>) -> WireBounds {
        if !self.is_ortho_wire() && self.wire_style != "straight" {
            let c = bezier_ctrl(x1, x2);
            return WireBounds { x0: x1.min(x2 - c), x1: (x1 + c).max(x2), y0: y1.min(y2), y1: y1.max(y2) };
        }
        let mut b = WireBounds { x0: f32::INFINITY, x1: f32::NEG_INFINITY, y0: f32::INFINITY, y1: f32::NEG_INFINITY };
        for p in self.wire_polyline(x1, y1, x2, y2, wid) {
            b.x0 = b.x0.min(p[0]);
            b.x1 = b.x1.max(p[0]);
            b.y0 = b.y0.min(p[1]);
            b.y1 = b.y1.max(p[1]);
        }
        b
    }

    pub fn wire_midpoint(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>) -> Point {
        let centre = Point::new((x1 + x2) / 2.0, (y1 + y2) / 2.0);
        if !self.is_ortho_wire() {
            return centre;
        }
        let pts = self.wire_path_points(x1, y1, x2, y2, wid);
        let seg_len = |k: usize| (pts[k][0] - pts[k - 1][0]).abs() + (pts[k][1] - pts[k - 1][1]).abs();
        let total: f32 = (1..pts.len()).map(seg_len).sum();
        let mut left = total / 2.0;
        for k in 1..pts.len() {
            let len = seg_len(k);
            if len >= left && len > 0.0 {
                let f = left / len;
                return Point::new(
                    pts[k - 1][0] + (pts[k][0] - pts[k - 1][0]) * f,
                    pts[k - 1][1] + (pts[k][1] - pts[k - 1][1]) * f,
                );
            }
            left -= len;
        }
        centre
    }

    pub fn trace_wire(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>) -> Path {
        let mut b = Builder::new();
        b.move_to(Point::new(x1, y1));
        if self.wire_style == "straight" {
            b.line_to(Point::new(x2, y2));
            return b.build();
        }
        if self.is_ortho_wire() {
            let pts = self.wire_path_points(x1, y1, x2, y2, wid);
            let radius = if self.wire_style == "circuit" { WIRE_CORNER } else { 0.0 };
            for i in 1..pts.len().saturating_sub(1) {
                let (p, q, n) = (pts[i - 1], pts[i], pts[i + 1]);
                let r = radius
                    .min((q[0] - p[0]).hypot(q[1] - p[1]) / 2.0)
                    .min((n[0] - q[0]).hypot(n[1] - q[1]) / 2.0);
                if r > 0.5 {
                    b.arc_to(Point::new(q[0], q[1]), Point::new(n[0], n[1]), r);
                } else {
                    b.line_to(Point::new(q[0], q[1]));
                }
            }
            b.line_to(Point::new(x2, y2));
            return b.build();
        }
        let c = bezier_ctrl(x1, x2);
        b.bezier_curve_to(Point::new(x1 + c, y1), Point::new(x2 - c, y2), Point::new(x2, y2));
        b.build()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_wire(
        &self,
        frame: &mut Frame,
        from: Point,
        to: Point,
        paint: WirePaint,
        line_width: f32,
        wid: Option<&WireId>,
        dash: &[f32],
    ) {
        if let (WirePaint::Gradient(a, b), true, true) = (&paint, dash.is_empty(), self.drawn_on_cpu()) {
            let line = self.wire_polyline(from.x, from.y, to.x, to.y, wid);
            let line = if self.wire_style == "circuit" { rounded(&line, WIRE_CORNER) } else { line };
            let line = if shade_count([*a, *b]) > 1.0 { samples(&line, SHADE_SAMPLE) } else { line };
            return draw_shades(frame, &line, [*a, *b], line_width);
        }
        let path = self.trace_wire(from.x, from.y, to.x, to.y, wid);
        let style: stroke::Style = match paint {
            WirePaint::Solid(c) => c.into(),
            WirePaint::Gradient(a, b) => {
                stroke::Style::Gradient(gradient::Linear::new(from, to).add_stop(0.0, a).add_stop(1.0, b).into())
            }
        };
        frame.stroke(
            &path,
            Stroke {
                style,
                width: line_width,
                line_cap: stroke::LineCap::Round,
                line_join: stroke::LineJoin::Round,
                line_dash: stroke::LineDash { segments: dash, offset: 0 },
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wire_between_like_colours_is_one_piece() {
        let line = samples(&[[0.0, 0.0], [300.0, 0.0]], SHADE_SAMPLE);
        let blue = Color::from_rgb(0.2, 0.4, 0.9);
        assert_eq!(shades(&line, shade_count([blue, blue])).len(), 1);
        assert_eq!(shades(&line, shade_count([Color::BLACK, Color::WHITE])).len(), 16);
    }

}

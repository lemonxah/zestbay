use iced::{Point, Rectangle};
use iced_tiny_skia::Primitive;
use tiny_skia::{LineCap, LineJoin, Path, PathSegment, Shader};

use super::blend;
use super::canvas::{Canvas, Round};
use super::picture::Area;

const BENDS: f32 = 2.0;
const MOST_BENDS: f32 = 96.0;
const LEVEL: f32 = 0.001;
const SMOOTH: f32 = 0.75;
const ON_EDGE: f32 = 0.06;

#[derive(Debug, Clone)]
pub struct Line {
    strands: Vec<Vec<Point>>,
    width: f32,
    round: bool,
    color: u32,
}

#[derive(Debug, Default)]
pub struct Scratch {
    shares: Vec<u8>,
    spans: Vec<(i32, i32, i32)>,
}

#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub start: Point,
    pub zoom: f32,
    pub clip: Area,
}

#[derive(Clone, Copy)]
struct Segment {
    a: Point,
    b: Point,
    half: f32,
    open_start: bool,
    open_end: bool,
}

fn strands(path: &Path) -> Vec<Vec<Point>> {
    let point = |p: tiny_skia::Point| Point::new(p.x, p.y);
    let mut all: Vec<Vec<Point>> = Vec::new();
    for segment in path.segments() {
        if let PathSegment::MoveTo(p) = segment {
            all.push(vec![point(p)]);
            continue;
        }
        let Some(strand) = all.last_mut() else {
            continue;
        };
        let from = strand[strand.len() - 1];
        let mut bend = |points: &[Point], on: &dyn Fn(f32) -> Point| {
            let mut reach = 0.0;
            let mut last = from;
            for p in points {
                reach += last.distance(*p);
                last = *p;
            }
            let count = (reach.sqrt() * BENDS).ceil().clamp(2.0, MOST_BENDS);
            strand.extend((1..=count as u32).map(|i| on(i as f32 / count)));
        };
        match segment {
            PathSegment::MoveTo(_) => {}
            PathSegment::LineTo(p) => strand.push(point(p)),
            PathSegment::Close => strand.push(strand[0]),
            PathSegment::QuadTo(c, p) => {
                let (c, p) = (point(c), point(p));
                bend(&[c, p], &|t| {
                    let (u, v, w) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
                    Point::new(u * from.x + v * c.x + w * p.x, u * from.y + v * c.y + w * p.y)
                });
            }
            PathSegment::CubicTo(c, d, p) => {
                let (c, d, p) = (point(c), point(d), point(p));
                bend(&[c, d, p], &|t| {
                    let s = 1.0 - t;
                    let (u, v, w, z) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
                    Point::new(u * from.x + v * c.x + w * d.x + z * p.x, u * from.y + v * c.y + w * d.y + z * p.y)
                });
            }
        }
    }
    all.retain(|strand| strand.len() > 1);
    all
}

fn solid(shader: &Shader) -> Option<u32> {
    let Shader::SolidColor(color) = shader else {
        return None;
    };
    Some(blend::packed(iced::Color::from_rgba(color.blue(), color.green(), color.red(), color.alpha())))
}

fn smooth(strand: &[Point]) -> bool {
    let mut steps: Vec<_> = strand.windows(2).map(|w| w[1] - w[0]).filter(|d| d.x.hypot(d.y) > LEVEL).collect();
    if strand[0] == strand[strand.len() - 1] {
        steps.extend(steps.first().copied());
    }
    steps.windows(2).all(|w| (w[0].x * w[1].x + w[0].y * w[1].y) >= SMOOTH * w[0].x.hypot(w[0].y) * w[1].x.hypot(w[1].y))
}

#[derive(Debug, Clone, Copy)]
pub struct Blob {
    pub shape: Round,
    pub color: u32,
}

impl Blob {
    pub fn new(part: &Primitive) -> Option<Self> {
        let Primitive::Fill { path, paint, .. } = part else {
            return None;
        };
        let color = solid(&paint.shader)?;
        let mut all = strands(path);
        let mut strand = all.pop().filter(|_| all.is_empty())?;
        strand.push(strand[0]);
        let bounds = part.visible_bounds();
        let top = strand.iter().filter(|p| p.y - bounds.y < LEVEL).map(|p| p.x - bounds.x);
        let radius = top.fold(f32::INFINITY, f32::min).min(bounds.width / 2.0).min(bounds.height / 2.0);
        let shape = Round { bounds, radii: [radius; 4] };
        let on_edge = |p: Point| shape.distance(p.x, p.y).abs() < ON_EDGE;
        let traced = strand.windows(2).all(|w| on_edge(w[0]) && on_edge(Point::new((w[0].x + w[1].x) / 2.0, (w[0].y + w[1].y) / 2.0)));
        let length: f32 = strand.windows(2).map(|w| w[0].distance(w[1])).sum();
        let around = 2.0 * (bounds.width + bounds.height) - (8.0 - std::f32::consts::TAU) * radius;
        (traced && (length - around).abs() < 0.03 * around).then_some(Self { shape, color })
    }
}

impl Line {
    pub fn new(part: &Primitive) -> Option<Self> {
        let Primitive::Stroke { path, paint, stroke } = part else {
            return None;
        };
        let color = solid(&paint.shader)?;
        if stroke.line_cap == LineCap::Square {
            return None;
        }
        let dashed = match &stroke.dash {
            Some(dash) => Some(path.dash(dash, 1.0)?),
            None => None,
        };
        let strands = strands(dashed.as_ref().unwrap_or(path));
        if stroke.line_join != LineJoin::Round && !strands.iter().all(|strand| smooth(strand)) {
            return None;
        }
        Some(Self { strands, width: stroke.width, round: stroke.line_cap == LineCap::Round, color })
    }

    pub fn paint(&self, canvas: &mut Canvas<'_>, scratch: &mut Scratch, place: Place) {
        let Some(seen) = canvas.seen(place.clip) else {
            return;
        };
        let half = self.width * place.zoom / 2.0;
        let put = |p: Point| Point::new(place.start.x + p.x * place.zoom, place.start.y + p.y * place.zoom);
        let room = half + 1.0;
        let sight = Rectangle {
            x: seen.x as f32 - room,
            y: seen.y as f32 - room,
            width: seen.width as f32 + 2.0 * room,
            height: seen.height as f32 + 2.0 * room,
        };
        scratch.ready(canvas.area);
        for strand in &self.strands {
            let looped = strand[0] == strand[strand.len() - 1];
            let mut a = put(strand[0]);
            for (i, next) in strand.iter().enumerate().skip(1) {
                let b = put(*next);
                let out = a.x.max(b.x) < sight.x
                    || a.x.min(b.x) > sight.x + sight.width
                    || a.y.max(b.y) < sight.y
                    || a.y.min(b.y) > sight.y + sight.height;
                if !out && a != b {
                    let flat = !self.round && !looped;
                    let (open_start, open_end) = (flat && i == 1, flat && i == strand.len() - 1);
                    let segment = Segment { a, b, half, open_start, open_end };
                    scratch.segment(canvas, segment, seen, self.color);
                }
                a = b;
            }
        }
        scratch.settle(canvas, self.color);
    }
}

fn overlap(distance: f32, half: f32) -> f32 {
    ((distance + 0.5).min(half) - (distance - 0.5).max(-half)).clamp(0.0, 1.0)
}

fn floor(v: f32) -> i32 {
    let cut = v as i32;
    cut - i32::from((cut as f32) > v)
}

fn ceil(v: f32) -> i32 {
    -floor(-v)
}

impl Segment {
    fn closed_share(&self, x: f32, y: f32, along: (f32, f32), length: f32) -> f32 {
        let (px, py) = (x - self.a.x, y - self.a.y);
        let way = px * along.0 + py * along.1;
        let aside = px * along.1 - py * along.0;
        let low = if way > 0.0 { way } else { 0.0 };
        let beyond = way - if low < length { low } else { length };
        let distance = (aside * aside + beyond * beyond).sqrt();
        let high = if distance + 0.5 < self.half { distance + 0.5 } else { self.half };
        let under = if distance - 0.5 > -self.half { distance - 0.5 } else { -self.half };
        let share = high - under;
        let share = if share > 0.0 { share } else { 0.0 };
        if share < 1.0 { share } else { 1.0 }
    }

    fn share(&self, x: f32, y: f32, along: (f32, f32), length: f32) -> f32 {
        let (px, py) = (x - self.a.x, y - self.a.y);
        let way = px * along.0 + py * along.1;
        let aside = (px * along.1 - py * along.0).abs();
        let beyond = if way < 0.0 { -way } else { (way - length).max(0.0) };
        let cut = |open: bool, inside: f32| if open { (inside + 0.5).clamp(0.0, 1.0) } else { 1.0 };
        let ends = cut(self.open_start, way) * cut(self.open_end, length - way);
        let open = (self.open_start && way < 0.0) || (self.open_end && way > length);
        overlap(if open || beyond == 0.0 { aside } else { (aside * aside + beyond * beyond).sqrt() }, self.half) * ends
    }
}

impl Scratch {
    fn ready(&mut self, area: Area) {
        let count = area.pixels() as usize;
        if self.shares.len() < count {
            self.shares.resize(count, 0);
        }
    }

    fn segment(&mut self, canvas: &mut Canvas<'_>, line: Segment, seen: Area, color: u32) {
        let (a, b, room) = (line.a, line.b, line.half + 1.0);
        let (low, high) = ((a.x.min(b.x), a.y.min(b.y)), (a.x.max(b.x), a.y.max(b.y)));
        let all = Area::between(
            floor(low.0 - room),
            floor(low.1 - room),
            ceil(high.0 + room),
            ceil(high.1 + room),
        );
        let level = high.1 - low.1 < LEVEL;
        let upright = high.0 - low.0 < LEVEL;
        let middle = if level {
            Area::between(ceil(low.0 + room), all.y, floor(high.0 - room), all.bottom())
        } else {
            Area::between(all.x, ceil(low.1 + room), all.right(), floor(high.1 - room))
        };
        if !(level || upright) || middle.is_empty() {
            self.mark(canvas.area, line, all.common(&seen));
            return;
        }
        if level {
            self.mark(canvas.area, line, Area::between(all.x, all.y, middle.x, all.bottom()).common(&seen));
            self.mark(canvas.area, line, Area::between(middle.right(), all.y, all.right(), all.bottom()).common(&seen));
        } else {
            self.mark(canvas.area, line, Area::between(all.x, all.y, all.right(), middle.y).common(&seen));
            self.mark(canvas.area, line, Area::between(all.x, middle.bottom(), all.right(), all.bottom()).common(&seen));
        }
        let run = middle.common(&seen);
        if run.is_empty() {
            return;
        }
        if level {
            for y in run.y..run.bottom() {
                let share = blend::cover(overlap(y as f32 + 0.5 - a.y, line.half));
                blend::fill(canvas.line(y, run.x, run.right()), color, share);
            }
        } else {
            for x in run.x..run.right() {
                let share = blend::cover(overlap(x as f32 + 0.5 - a.x, line.half));
                if share > 0 {
                    let ink = blend::faded(color, share);
                    canvas.column(x, run.y, run.bottom()).for_each(|pixel| *pixel = blend::over(*pixel, ink));
                }
            }
        }
    }

    fn mark(&mut self, area: Area, line: Segment, on: Area) {
        if on.is_empty() {
            return;
        }
        let (dx, dy) = (line.b.x - line.a.x, line.b.y - line.a.y);
        let length = dx.hypot(dy);
        let along = (dx / length, dy / length);
        let room = line.half + 1.0;
        for y in on.y..on.bottom() {
            let cy = y as f32 + 0.5;
            let (from, to) = if dy.abs() < LEVEL {
                (on.x, on.right())
            } else {
                let lean = dx / dy;
                let reach = room * (1.0 + lean.abs());
                let at = line.a.x + (cy - line.a.y) * lean;
                let (low, high) = (line.a.x.min(line.b.x) - room, line.a.x.max(line.b.x) + room);
                let from = floor((at - reach).clamp(low, high));
                let to = ceil((at + reach).clamp(low, high));
                (from.clamp(on.x, on.right()), to.clamp(on.x, on.right()))
            };
            if from >= to {
                continue;
            }
            let start = (y - area.y) as usize * area.width as usize + (from - area.x) as usize;
            let row = &mut self.shares[start..start + (to - from) as usize];
            if line.open_start || line.open_end {
                for (x, share) in (from..to).zip(row) {
                    *share = (*share).max(blend::cover(line.share(x as f32 + 0.5, cy, along, length)) as u8);
                }
            } else {
                for (x, share) in (from..to).zip(row) {
                    let new = (line.closed_share(x as f32 + 0.5, cy, along, length) * 255.0 + 0.5) as i32 as u8;
                    *share = (*share).max(new);
                }
            }
            self.spans.push((y, from, to));
        }
    }

    fn settle(&mut self, canvas: &mut Canvas<'_>, color: u32) {
        let area = canvas.area;
        for (y, from, to) in self.spans.drain(..) {
            let start = (y - area.y) as usize * area.width as usize + (from - area.x) as usize;
            for (pixel, share) in canvas.line(y, from, to).iter_mut().zip(&mut self.shares[start..]) {
                blend::dab(pixel, color, u32::from(std::mem::take(share)));
            }
        }
    }
}

impl Blob {
    pub fn paint(&self, canvas: &mut Canvas<'_>, place: Place) {
        let b = self.shape.bounds;
        let bounds = Rectangle {
            x: place.start.x + b.x * place.zoom,
            y: place.start.y + b.y * place.zoom,
            width: b.width * place.zoom,
            height: b.height * place.zoom,
        };
        let shape = Round { bounds, radii: self.shape.radii.map(|r| r * place.zoom) };
        canvas.body(shape, 0.0, (self.color, None), 0, place.clip);
    }
}

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use iced::advanced::graphics::text::{Paragraph, Raw, editor};
use iced::advanced::graphics::{Image, Text};
use iced::advanced::renderer::Quad;
use iced::advanced::text::{self, Alignment, Paragraph as _};
use iced::alignment::Vertical;
use iced::{Background, Color, Point, Rectangle, Size, Transformation, Vector};
use iced_tiny_skia::Primitive;
use super::lines::{Blob, Line};
use tiny_skia::{LineJoin, PathSegment};


const OVERHANG: f32 = 4.0;
const STEPS: f32 = 8.0;
const ICON_SNAP: f32 = 0.37;
const LONG: f32 = 96.0;
const CURVE_PIECES: u8 = 8;
const NEAR: f32 = 0.005;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dots {
    pub area: Rectangle,
    pub start: Point,
    pub step: f32,
    pub size: f32,
    pub color: Color,
}

impl Dots {
    fn stay(&self, new: &Self, moved: &Move) -> bool {
        let off = new.start - (self.start + moved.by);
        let steps = |off: f32| near(off, (off / self.step).round() * self.step);
        Self { start: new.start, ..*self } == *new && steps(off.x) && steps(off.y)
    }
}

#[derive(Debug, Clone)]
pub struct Outline {
    pub reach: Rectangle,
    pub look: Look,
}

#[derive(Debug, Clone)]
pub enum Look {
    Line(Line),
    Blob(Blob),
    Path,
}

impl Outline {
    pub fn new(part: &Primitive) -> Self {
        let look = match part {
            Primitive::Stroke { .. } => Line::new(part).map(Look::Line),
            Primitive::Fill { .. } => Blob::new(part).map(Look::Blob),
        };
        Self { reach: part_bounds(part), look: look.unwrap_or(Look::Path) }
    }
}

#[derive(Debug, Clone)]
pub enum Shape {
    Quad { quad: Quad, background: Background },
    Dots(Dots),
    Drawing { parts: Arc<[Primitive]>, outlines: Arc<[Outline]>, whole: Rectangle, clip: Rectangle, at: Transformation },
    Picture { image: Image, at: Transformation },
    Writing { texts: Arc<[Text]>, clip: Rectangle, at: Transformation },
    Label { paragraph: Paragraph, position: Point, color: Color, clip: Rectangle, at: Transformation },
    Text { text: text::Text, position: Point, color: Color, clip: Rectangle, at: Transformation },
    Editor { editor: editor::Weak, position: Point, color: Color, clip: Rectangle, at: Transformation },
    Raw { raw: Raw, at: Transformation },
}

#[derive(Debug, Clone)]
pub struct Item {
    pub shape: Shape,
    pub area: Rectangle,
    pub clip: Rectangle,
    pub key: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct Move {
    pub by: Vector,
    pub within: Rectangle,
    pub scale: f32,
}

pub fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < NEAR || a == b
}

fn close(a: Rectangle, b: Rectangle) -> bool {
    near(a.x, b.x) && near(a.y, b.y) && near(a.width, b.width) && near(a.height, b.height)
}

pub fn covers(outer: Rectangle, inner: Rectangle) -> bool {
    outer.x <= inner.x + NEAR
        && outer.y <= inner.y + NEAR
        && outer.x + outer.width >= inner.x + inner.width - NEAR
        && outer.y + outer.height >= inner.y + inner.height - NEAR
}

impl Move {
    fn carries(&self, old: Point, new: Point) -> bool {
        near(old.x + self.by.x, new.x) && near(old.y + self.by.y, new.y)
    }

    fn keeps_clip(&self, old: Rectangle, new: Rectangle) -> bool {
        close(old + self.by, new) || (covers(old, self.within) && covers(new, self.within))
    }
}

fn origin(at: Transformation) -> Point {
    Point::ORIGIN + at.translation()
}

fn shrink(r: Rectangle, by: f32) -> Rectangle {
    Rectangle { x: r.x + by, y: r.y + by, width: r.width - 2.0 * by, height: r.height - 2.0 * by }
}

fn solid_inside(quad: &Quad) -> Rectangle {
    let r = quad.border.radius;
    let edge = [r.top_left, r.top_right, r.bottom_left, r.bottom_right, quad.border.width].into_iter().fold(0.0, f32::max);
    shrink(quad.bounds, if edge > 0.0 { edge + 1.0 } else { 0.0 })
}

fn see_through(background: &Background) -> bool {
    matches!(background, Background::Color(c) if c.a == 0.0)
}

fn quad_area(quad: &Quad, background: &Background) -> Option<Rectangle> {
    let edged = quad.border.width > 0.0 && quad.border.color.a > 0.0;
    let shadow = quad.shadow.color.a > 0.0;
    if see_through(background) && !edged && !shadow {
        return None;
    }
    let body = quad.bounds.expand(1.0);
    Some(if shadow { body.union(&(quad.bounds + quad.shadow.offset).expand(quad.shadow.blur_radius + 1.0)) } else { body })
}

fn text_box(size: Size, anchor: Point, x: Alignment, y: Vertical) -> Rectangle {
    let left = match x {
        Alignment::Center => size.width / 2.0,
        Alignment::Right => size.width,
        _ => 0.0,
    };
    let top = match y {
        Vertical::Top => 0.0,
        Vertical::Center => size.height / 2.0,
        Vertical::Bottom => size.height,
    };
    Rectangle::new(Point::new(anchor.x - left, anchor.y - top), size).expand(OVERHANG)
}

fn part_bounds(part: &Primitive) -> Rectangle {
    let reach = match part {
        Primitive::Fill { .. } => 1.0,
        Primitive::Stroke { stroke, .. } => {
            let pointed = matches!(stroke.line_join, LineJoin::Miter | LineJoin::MiterClip);
            1.0 + stroke.width / 2.0 * if pointed { stroke.miter_limit.max(1.5) } else { 1.5 }
        }
    };
    part.visible_bounds().expand(reach)
}

fn around(a: Point, b: Point) -> Rectangle {
    Rectangle::new(Point::new(a.x.min(b.x), a.y.min(b.y)), Size::new((a.x - b.x).abs(), (a.y - b.y).abs()))
}

pub fn part_areas(part: &Primitive, mut tell: impl FnMut(Rectangle)) {
    let whole = part_bounds(part);
    let Primitive::Stroke { path, .. } = part else {
        tell(whole);
        return;
    };
    if whole.width < LONG || whole.height < LONG {
        tell(whole);
        return;
    }
    let reach = whole.width - part.visible_bounds().width;
    let point = |p: tiny_skia::Point| Point::new(p.x, p.y);
    let (mut start, mut last) = (Point::ORIGIN, Point::ORIGIN);
    let mut line = |a: Point, b: Point| tell(around(a, b).expand(reach / 2.0));
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                start = point(p);
                last = start;
            }
            PathSegment::LineTo(p) => {
                line(last, point(p));
                last = point(p);
            }
            PathSegment::QuadTo(c, p) => {
                let (a, c, b) = (last, point(c), point(p));
                let span = around(a, c).union(&around(c, b));
                line(span.position(), Point::new(span.x + span.width, span.y + span.height));
                last = b;
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let points = [last, point(c1), point(c2), point(p)];
                let mut from = last;
                let mut bend = 0.0f32;
                for w in points.windows(2) {
                    bend += w[0].distance(w[1]);
                }
                let sag = 1.5 * bend / f32::from(CURVE_PIECES).powi(2);
                for i in 1..=CURVE_PIECES {
                    let to = on_curve(points, f32::from(i) / f32::from(CURVE_PIECES));
                    let r = around(from, to).expand(sag);
                    line(r.position(), Point::new(r.x + r.width, r.y + r.height));
                    from = to;
                }
                last = points[3];
            }
            PathSegment::Close => {
                line(last, start);
                last = start;
            }
        }
    }
}

fn on_curve(p: [Point; 4], t: f32) -> Point {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point::new(
        a * p[0].x + b * p[1].x + c * p[2].x + d * p[3].x,
        a * p[0].y + b * p[1].y + c * p[2].y + d * p[3].y,
    )
}

impl Shape {
    pub fn stage(&self) -> usize {
        match self {
            Shape::Quad { .. } => 0,
            Shape::Dots(_) | Shape::Drawing { .. } => 1,
            Shape::Picture { .. } => 2,
            _ => 3,
        }
    }

    fn extent(&self) -> Option<(Rectangle, Rectangle)> {
        let (full, clip, at) = match self {
            Shape::Quad { quad, background } => return quad_area(quad, background).map(|area| (area, Rectangle::INFINITE)),
            Shape::Dots(dots) => return Some((dots.area, Rectangle::INFINITE)),
            Shape::Drawing { whole, clip, at, .. } => (*whole, *clip, at),
            Shape::Picture { image, at } => match image {
                Image::Raster { clip_bounds, .. } | Image::Vector { clip_bounds, .. } => {
                    (image.bounds().expand(1.0), *clip_bounds, at)
                }
            },
            Shape::Writing { texts, clip, at } => {
                let full = texts.iter().map(|t| writing_bounds(t, *clip)).reduce(|a, b| a.union(&b))?;
                (full, *clip, at)
            }
            Shape::Label { paragraph, position, clip, at, .. } => {
                (Rectangle::new(*position, paragraph.min_bounds()).expand(OVERHANG), *clip, at)
            }
            Shape::Text { clip, at, .. } | Shape::Editor { clip, at, .. } => (*clip, *clip, at),
            Shape::Raw { raw, at } => (raw.clip_bounds, raw.clip_bounds, at),
        };
        Some((full * *at, full.intersection(&clip)? * *at))
    }

    fn key(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.stage().hash(&mut h);
        match self {
            Shape::Quad { quad, .. } => (quad.bounds.width.to_bits(), quad.bounds.height.to_bits()).hash(&mut h),
            Shape::Dots(_) => 3.hash(&mut h),
            Shape::Drawing { parts, .. } => parts.as_ptr().hash(&mut h),
            Shape::Picture { image: Image::Raster { image, .. }, .. } => image.handle.id().hash(&mut h),
            Shape::Picture { image: Image::Vector { svg, .. }, .. } => svg.handle.id().hash(&mut h),
            Shape::Writing { texts, .. } => texts.as_ptr().hash(&mut h),
            Shape::Label { paragraph, .. } => {
                let size = paragraph.min_bounds();
                (size.width.to_bits(), size.height.to_bits()).hash(&mut h);
            }
            Shape::Text { text, .. } => text.content.hash(&mut h),
            Shape::Editor { .. } => 1.hash(&mut h),
            Shape::Raw { .. } => 2.hash(&mut h),
        }
        h.finish()
    }
}

pub fn writing_bounds(text: &Text, otherwise: Rectangle) -> Rectangle {
    match text {
        Text::Cached { content, bounds, size, line_height, align_x, align_y, .. } => {
            let lines = content.lines().count().max(1) as f32;
            let letters = content.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
            let size = Size::new(letters * size.0 * 1.5, lines * line_height.0);
            text_box(size, bounds.position(), *align_x, *align_y)
        }
        _ => otherwise,
    }
}

impl Item {
    pub fn new(shape: Shape, clip: Rectangle) -> Option<Self> {
        let (full, seen) = shape.extent()?;
        let area = full.intersection(&seen)?.intersection(&clip)?;
        let key = shape.key();
        Some(Self { shape, area, clip, key })
    }

    pub fn stays(&self, new: &Item, moved: &Move) -> bool {
        self.key == new.key && moved.keeps_clip(self.clip, new.clip) && self.shape_stays(new, moved)
    }

    fn shape_stays(&self, new: &Item, moved: &Move) -> bool {
        let placed = |a: &Transformation, b: &Transformation| {
            a.scale_factor() == b.scale_factor() && moved.carries(origin(*a), origin(*b))
        };
        match (&self.shape, &new.shape) {
            (Shape::Quad { quad: a, background: pa }, Shape::Quad { quad: b, background: pb }) => {
                let same_look = pa == pb && Quad { bounds: b.bounds, ..*a } == *b;
                let plain = matches!(pa, Background::Color(_)) && a.shadow.color.a == 0.0;
                same_look
                    && (moved.carries(a.bounds.position(), b.bounds.position())
                        || (plain && a.bounds == b.bounds && covers(solid_inside(a), moved.within)))
            }
            (Shape::Dots(a), Shape::Dots(b)) => a.stay(b, moved),
            (Shape::Drawing { parts: a, clip: ca, at: ta, .. }, Shape::Drawing { parts: b, clip: cb, at: tb, .. }) => {
                Arc::ptr_eq(a, b) && ca == cb && placed(ta, tb)
            }
            (Shape::Writing { texts: a, clip: ca, at: ta }, Shape::Writing { texts: b, clip: cb, at: tb }) => {
                Arc::ptr_eq(a, b) && ca == cb && placed(ta, tb)
            }
            (Shape::Picture { image: a, at: ta }, Shape::Picture { image: b, at: tb }) => {
                a == b && placed(ta, tb) && moved.carries(snapped(a.bounds(), *ta, moved.scale), snapped(b.bounds(), *tb, moved.scale))
            }
            (
                Shape::Label { paragraph: a, position: pa, color: ka, clip: ca, at: ta },
                Shape::Label { paragraph: b, position: pb, color: kb, clip: cb, at: tb },
            ) => {
                same_letters(a, b)
                    && ka == kb
                    && ta.scale_factor() == tb.scale_factor()
                    && moved.carries(settled(*pa, *ta, moved.scale) * *ta, settled(*pb, *tb, moved.scale) * *tb)
                    && moved.keeps_clip(*ca * *ta, *cb * *tb)
            }
            (
                Shape::Text { text: a, position: pa, color: ka, clip: ca, at: ta },
                Shape::Text { text: b, position: pb, color: kb, clip: cb, at: tb },
            ) => {
                same_text(a, b)
                    && ka == kb
                    && ta.scale_factor() == tb.scale_factor()
                    && moved.carries(settled(*pa, *ta, moved.scale) * *ta, settled(*pb, *tb, moved.scale) * *tb)
                    && moved.keeps_clip(*ca * *ta, *cb * *tb)
            }
            _ => false,
        }
    }

    pub fn redrawn_like(&self, new: &Item, moved: &Move) -> bool {
        let placed = |a: &Transformation, b: &Transformation| {
            a.scale_factor() == b.scale_factor() && moved.carries(origin(*a), origin(*b))
        };
        moved.keeps_clip(self.clip, new.clip)
            && match (&self.shape, &new.shape) {
                (Shape::Drawing { clip: ca, at: ta, .. }, Shape::Drawing { clip: cb, at: tb, .. })
                | (Shape::Writing { clip: ca, at: ta, .. }, Shape::Writing { clip: cb, at: tb, .. }) => {
                    ca == cb && placed(ta, tb)
                }
                _ => false,
            }
    }

    pub fn hides(&self, seen: Rectangle) -> bool {
        match &self.shape {
            Shape::Quad { quad, background: Background::Color(color) } => {
                color.a == 1.0 && covers(self.clip, seen) && covers(solid_inside(quad), seen)
            }
            _ => false,
        }
    }

    pub fn areas(&self, mut tell: impl FnMut(Rectangle)) {
        if let Shape::Quad { quad, background } = &self.shape
            && see_through(background)
            && quad.shadow.color.a == 0.0
        {
            let (o, i) = (self.area, solid_inside(quad));
            if i.width > LONG && i.height > LONG {
                tell(Rectangle { height: i.y - o.y, ..o });
                tell(Rectangle { y: i.y + i.height, height: o.y + o.height - i.y - i.height, ..o });
                tell(Rectangle { width: i.x - o.x, ..o });
                tell(Rectangle { x: i.x + i.width, width: o.x + o.width - i.x - i.width, ..o });
                return;
            }
        }
        tell(self.area);
    }
}

pub fn snapped(bounds: Rectangle, at: Transformation, scale: f32) -> Point {
    let corner = bounds.position() * at;
    let snap = |v: f32| (v * scale + ICON_SNAP).floor() / scale;
    Point::new(snap(corner.x), snap(corner.y))
}

pub fn settled(position: Point, at: Transformation, scale: f32) -> Point {
    let zoom = scale * at.scale_factor();
    let start = at.translation() * scale;
    let settle = |v: f32, start: f32| (((v * zoom + start) * STEPS).floor() / STEPS + 0.5 / STEPS - start) / zoom;
    Point::new(settle(position.x, start.x), settle(position.y, start.y))
}

fn same_letters(a: &Paragraph, b: &Paragraph) -> bool {
    std::ptr::eq(a.buffer(), b.buffer())
        || (a.min_bounds() == b.min_bounds()
            && a.buffer().size() == b.buffer().size()
            && a.buffer().metrics() == b.buffer().metrics()
            && a.font() == b.font()
            && a.align_x() == b.align_x()
            && matches!((&a.buffer().lines[..], &b.buffer().lines[..]), ([a], [b]) if a.text() == b.text() && a.attrs_list() == b.attrs_list()))
}

fn same_text(a: &text::Text, b: &text::Text) -> bool {
    a.content == b.content
        && a.bounds == b.bounds
        && a.size == b.size
        && a.line_height == b.line_height
        && a.font == b.font
        && a.align_x == b.align_x
        && a.align_y == b.align_y
        && a.shaping == b.shaping
        && a.wrapping == b.wrapping
}


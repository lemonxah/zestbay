use iced::advanced::renderer::Quad;
use iced::{Background, Color, Gradient, Rectangle};
use iced_tiny_skia::Primitive;
use tiny_skia::{Mask, PixmapMut, Transform};

use super::blend;
use super::picture::Area;

const SHADES: usize = 256;

#[derive(Debug)]
pub enum Sheet {
    Shares { width: usize, shares: Vec<u8> },
    Pixels { width: usize, pixels: Vec<u32> },
}

impl Sheet {
    fn size(&self) -> (i32, i32) {
        let (width, count) = match self {
            Sheet::Shares { width, shares } => (*width, shares.len()),
            Sheet::Pixels { width, pixels } => (*width, pixels.len()),
        };
        (width as i32, count.checked_div(width).unwrap_or(0) as i32)
    }
}

pub struct Canvas<'a> {
    pub area: Area,
    pub pixels: &'a mut [u32],
}

pub struct Shade {
    from: f32,
    along: (f32, f32),
    shades: Vec<u32>,
}

impl Shade {
    fn new(gradient: &Gradient, bounds: Rectangle) -> Option<Self> {
        let Gradient::Linear(linear) = gradient;
        let (start, end) = linear.angle.to_distance(&bounds);
        let (dx, dy) = (end.x - start.x, end.y - start.y);
        let length = dx * dx + dy * dy;
        let stops: Vec<_> = linear.stops.iter().flatten().collect();
        let (first, last) = (stops.first()?, stops.last()?);
        let shade = |i: usize| {
            let place = i as f32 / (SHADES - 1) as f32;
            let after = stops.iter().position(|stop| stop.offset >= place);
            let color = match after {
                Some(0) => first.color,
                None => last.color,
                Some(i) => {
                    let (a, b) = (stops[i - 1], stops[i]);
                    let t = (place - a.offset) / (b.offset - a.offset).max(f32::EPSILON);
                    let mix = |a: f32, b: f32| a + (b - a) * t;
                    Color::from_rgba(mix(a.color.r, b.color.r), mix(a.color.g, b.color.g), mix(a.color.b, b.color.b), mix(a.color.a, b.color.a))
                }
            };
            blend::packed(color)
        };
        let along = if length > 0.0 { (dx / length, dy / length) } else { (0.0, 0.0) };
        Some(Self { from: start.x * along.0 + start.y * along.1, along, shades: (0..SHADES).map(shade).collect() })
    }

    fn at(&self, x: f32, y: f32) -> u32 {
        let place = x * self.along.0 + y * self.along.1 - self.from;
        self.shades[(place.clamp(0.0, 1.0) * (SHADES - 1) as f32 + 0.5) as usize]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Round {
    pub bounds: Rectangle,
    pub radii: [f32; 4],
}

impl Round {
    fn inset(&self, by: f32) -> Self {
        let b = self.bounds;
        let bounds = Rectangle { x: b.x + by, y: b.y + by, width: b.width - 2.0 * by, height: b.height - 2.0 * by };
        Self { bounds, radii: self.radii.map(|r| (r - by).max(0.0)) }
    }

    pub fn distance(&self, x: f32, y: f32) -> f32 {
        let b = self.bounds;
        let (left, top) = (x - b.x, y - b.y);
        let (right, bottom) = (b.width - left, b.height - top);
        let radius = self.radii[usize::from(left > right) + 2 * usize::from(top > bottom)];
        let (in_x, in_y) = (radius - left.min(right), radius - top.min(bottom));
        if in_x > 0.0 && in_y > 0.0 { radius - (in_x * in_x + in_y * in_y).sqrt() } else { left.min(right).min(top).min(bottom) }
    }

    fn share(&self, x: f32, y: f32) -> f32 {
        let b = self.bounds;
        let (left, top) = (x - b.x, y - b.y);
        let (right, bottom) = (b.width - left, b.height - top);
        let flat = |near: f32, far: f32| ((near + 0.5).clamp(0.0, 1.0) + (far + 0.5).clamp(0.0, 1.0) - 1.0).max(0.0);
        let radius = self.radii[usize::from(left > right) + 2 * usize::from(top > bottom)];
        let (in_x, in_y) = (radius - left.min(right), radius - top.min(bottom));
        if radius > 0.0 && in_x > 0.0 && in_y > 0.0 {
            (radius - (in_x * in_x + in_y * in_y).sqrt() + 0.5).clamp(0.0, 1.0)
        } else {
            flat(left, right) * flat(top, bottom)
        }
    }
}

fn pixels_under(b: Rectangle) -> Area {
    let (low, high) = (|v: f32| v.clamp(-1e6, 1e6).floor() as i32, |v: f32| v.clamp(-1e6, 1e6).ceil() as i32);
    Area::between(low(b.x), low(b.y), high(b.x + b.width), high(b.y + b.height))
}

impl Canvas<'_> {
    pub fn seen(&self, clip: Area) -> Option<Area> {
        let seen = self.area.common(&clip);
        (!seen.is_empty()).then_some(seen)
    }

    pub fn line(&mut self, y: i32, from: i32, to: i32) -> &mut [u32] {
        let start = (y - self.area.y) as usize * self.area.width as usize;
        let (from, to) = ((from - self.area.x) as usize, (to.max(from) - self.area.x) as usize);
        &mut self.pixels[start + from..start + to]
    }

    pub fn column(&mut self, x: i32, from: i32, to: i32) -> impl Iterator<Item = &mut u32> {
        let stride = self.area.width as usize;
        let start = (from - self.area.y) as usize * stride + (x - self.area.x) as usize;
        self.pixels[start..].iter_mut().step_by(stride).take((to - from).max(0) as usize)
    }

    pub fn fill(&mut self, area: Area, color: u32) {
        if let Some(seen) = self.seen(area) {
            for y in seen.y..seen.bottom() {
                blend::fill(self.line(y, seen.x, seen.right()), color, 255);
            }
        }
    }

    pub fn bar(&mut self, bounds: Rectangle, color: u32, clip: Area) {
        let shape = Round { bounds, radii: [0.0; 4] };
        let Some(seen) = self.seen(clip.common(&pixels_under(bounds))) else {
            return;
        };
        for y in seen.y..seen.bottom() {
            for (x, pixel) in (seen.x..).zip(self.line(y, seen.x, seen.right())) {
                blend::dab(pixel, color, blend::cover(shape.share(x as f32 + 0.5, y as f32 + 0.5)));
            }
        }
    }

    pub fn quad(&mut self, quad: &Quad, background: &Background, scale: f32, clip: Area) {
        let bounds = quad.bounds * scale;
        let half = bounds.width.min(bounds.height) / 2.0;
        let r = quad.border.radius;
        let shape = Round { bounds, radii: [r.top_left, r.top_right, r.bottom_left, r.bottom_right].map(|r| (r * scale).min(half)) };
        let edge = (quad.border.width * scale).min(half);
        let border = if edge > 0.0 { blend::packed(quad.border.color) } else { 0 };
        let body = match background {
            Background::Color(color) => (blend::packed(*color), None),
            Background::Gradient(gradient) => (0, Shade::new(gradient, bounds)),
        };
        self.body(shape, edge, body, border, clip);
    }

    pub fn body(&mut self, outside: Round, edge: f32, (body, shade): (u32, Option<Shade>), border: u32, clip: Area) {
        let bounds = outside.bounds;
        let Some(seen) = self.seen(clip.common(&pixels_under(bounds))) else {
            return;
        };
        let inside = outside.inset(edge);
        let corner = outside.radii.into_iter().fold(edge, f32::max) + 1.0;
        let left = ((bounds.x + corner).ceil() as i32).clamp(seen.x, seen.right());
        let right = ((bounds.x + bounds.width - corner).floor() as i32).clamp(left, seen.right());
        let middle = bounds.x + bounds.width / 2.0;
        for y in seen.y..seen.bottom() {
            let cy = y as f32 + 0.5;
            let shares = |x: f32| {
                let all = outside.share(x, cy);
                (blend::cover(all), if border == 0 { 0 } else { blend::cover(all - inside.share(x, cy)) })
            };
            let line = self.line(y, seen.x, seen.right());
            for x in (seen.x..left).chain(right..seen.right()) {
                let cx = x as f32 + 0.5;
                let (all, rim) = shares(cx);
                let pixel = &mut line[(x - seen.x) as usize];
                blend::dab(pixel, shade.as_ref().map_or(body, |s| s.at(cx, cy)), all);
                blend::dab(pixel, border, rim);
            }
            let (all, rim) = shares(middle);
            let line = &mut line[(left - seen.x) as usize..(right - seen.x) as usize];
            match &shade {
                Some(shade) => {
                    for (x, pixel) in (left..).zip(line.iter_mut()) {
                        blend::dab(pixel, shade.at(x as f32 + 0.5, cy), all);
                    }
                }
                None => blend::fill(line, body, all),
            }
            blend::fill(line, border, rim);
        }
    }

    pub fn stamp(&mut self, sheet: &Sheet, (x, y): (i32, i32), color: Color, clip: Area) {
        let (width, height) = sheet.size();
        let Some(seen) = self.seen(clip.common(&Area { x, y, width, height })) else {
            return;
        };
        let ink = blend::packed(color);
        let fade = blend::cover(color.a);
        for row in seen.y..seen.bottom() {
            let start = ((row - y) * width + seen.x - x) as usize;
            let line = self.line(row, seen.x, seen.right());
            match sheet {
                Sheet::Shares { shares, .. } => {
                    for (pixel, share) in line.iter_mut().zip(&shares[start..]) {
                        blend::dab(pixel, ink, u32::from(*share));
                    }
                }
                Sheet::Pixels { pixels, .. } => {
                    for (pixel, color) in line.iter_mut().zip(&pixels[start..]) {
                        blend::dab(pixel, *color, fade);
                    }
                }
            }
        }
    }

    pub fn draw(&mut self, part: &Primitive, place: Transform, mask: Option<&Mask>) {
        let place = place.post_translate(-self.area.x as f32, -self.area.y as f32);
        let (width, height) = (self.area.width as u32, self.area.height as u32);
        let Some(mut pixels) = PixmapMut::from_bytes(bytemuck::cast_slice_mut(self.pixels), width, height) else {
            return;
        };
        match part {
            Primitive::Fill { path, paint, rule } => pixels.fill_path(path, paint, *rule, place, mask),
            Primitive::Stroke { path, paint, stroke } => pixels.stroke_path(path, paint, stroke, place, mask),
        }
    }
}

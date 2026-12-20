use iced::advanced::graphics::text::{Paragraph, cache};
use iced::advanced::graphics::{Image, Text};
use iced::{Color, Font, Pixels, Point, Rectangle, Size, Transformation};
use iced_tiny_skia::Primitive;
use tiny_skia::{Mask, Transform};

use super::{Engine, blend};
use super::canvas::Canvas;
use super::icons::Icons;
use super::item::{Dots, Item, Look, Outline, Shape, settled, snapped};
use super::lines::{self, Scratch};
use super::letters::{Letters, Spot, Words, pixels_of};
use super::picture::{Area, outer};

#[derive(Debug)]
pub struct Brush {
    pub engine: Engine,
    icons: Icons,
    letters: Letters,
    scratch: Scratch,
    mask: Option<(Area, Area, Mask)>,
}

struct Stroke<'a, 'b> {
    canvas: &'a mut Canvas<'b>,
    scale: f32,
    clip: Rectangle,
}

impl Brush {
    pub fn new(font: Font, text_size: Pixels) -> Self {
        Self { engine: Engine::new(font, text_size), icons: Icons::default(), letters: Letters::new(), scratch: Scratch::default(), mask: None }
    }

    pub fn tidy(&mut self) {
        self.letters.tidy();
    }

    pub fn paint(&mut self, item: &Item, canvas: &mut Canvas<'_>, scale: f32) {
        let mut on = Stroke { canvas, scale, clip: item.clip };
        match &item.shape {
            Shape::Quad { quad, background } => on.canvas.quad(quad, background, scale, pixels_of(item.clip, scale)),
            Shape::Dots(dots) => on.dots(dots),
            Shape::Drawing { parts, outlines, clip, at, .. } => self.draw(&mut on, (parts, outlines), *clip, *at),
            Shape::Picture { image, at } => self.picture(&mut on, image, *at),
            Shape::Writing { texts, clip, at } => {
                for text in texts.iter() {
                    self.text(&mut on, text, *clip, *at);
                }
            }
            Shape::Label { paragraph, position, color, clip, at } => {
                self.label(&mut on, paragraph, *position, *color, *clip, *at);
            }
            Shape::Text { text, position, color, clip, at } => {
                let words = Words {
                    key: cache::Key {
                        content: &text.content,
                        size: text.size.0,
                        line_height: text.line_height.to_absolute(text.size).0,
                        font: text.font,
                        bounds: text.bounds,
                        shaping: text.shaping,
                        align_x: text.align_x,
                    },
                    anchor: settled(*position, *at, scale),
                    align_y: text.align_y,
                };
                if let Some(spot) = on.spot(*color, *clip, *at) {
                    self.letters.write_words(on.canvas, words, spot);
                }
            }
            Shape::Editor { editor, position, color, clip, at } => {
                if let (Some(editor), Some(spot)) = (editor.upgrade(), on.spot(*color, *clip, *at)) {
                    self.letters.write(on.canvas, editor.buffer(), spot(*position));
                }
            }
            Shape::Raw { raw, at } => {
                if let (Some(buffer), Some(spot)) = (raw.buffer.upgrade(), on.spot(raw.color, raw.clip_bounds, *at)) {
                    self.letters.write(on.canvas, &buffer, spot(raw.position));
                }
            }
        }
    }

    fn label(&mut self, on: &mut Stroke<'_, '_>, paragraph: &Paragraph, position: Point, color: Color, clip: Rectangle, at: Transformation) {
        if let Some(spot) = on.spot(color, clip, at) {
            let anchor = settled(position, at, on.scale);
            self.letters.write(on.canvas, paragraph.buffer(), spot(anchor));
        }
    }

    fn text(&mut self, on: &mut Stroke<'_, '_>, text: &Text, clip: Rectangle, at: Transformation) {
        match text {
            Text::Cached { content, bounds, color, size, line_height, font, align_x, align_y, shaping, clip_bounds } => {
                let key = cache::Key {
                    content,
                    size: size.0,
                    line_height: line_height.0,
                    font: *font,
                    bounds: bounds.size(),
                    shaping: *shaping,
                    align_x: *align_x,
                };
                let words = Words { key, anchor: bounds.position(), align_y: *align_y };
                let Some(clip) = clip.intersection(clip_bounds) else {
                    return;
                };
                if let Some(spot) = on.spot(*color, clip, at) {
                    self.letters.write_words(on.canvas, words, spot);
                }
            }
            Text::Paragraph { paragraph, position, color, clip_bounds, transformation } => {
                if let (Some(paragraph), Some(spot)) = (paragraph.upgrade(), on.spot(*color, *clip_bounds, at * *transformation)) {
                    self.letters.write(on.canvas, paragraph.buffer(), spot(*position));
                }
            }
            Text::Editor { editor, position, color, clip_bounds, transformation } => {
                if let (Some(editor), Some(spot)) = (editor.upgrade(), on.spot(*color, *clip_bounds, at * *transformation)) {
                    self.letters.write(on.canvas, editor.buffer(), spot(*position));
                }
            }
            Text::Raw { raw, transformation } => {
                if let (Some(buffer), Some(spot)) = (raw.buffer.upgrade(), on.spot(raw.color, raw.clip_bounds, at * *transformation)) {
                    self.letters.write(on.canvas, &buffer, spot(raw.position));
                }
            }
        }
    }

    fn picture(&mut self, on: &mut Stroke<'_, '_>, image: &Image, at: Transformation) {
        let (bounds, clip, opacity) = match image {
            Image::Raster { image, bounds, clip_bounds } => (*bounds, *clip_bounds, image.opacity),
            Image::Vector { svg, bounds, clip_bounds } => (*bounds, *clip_bounds, svg.opacity),
        };
        let placed = bounds * at * on.scale;
        let size = Size::new(placed.width as u32, placed.height as u32);
        let Some(clip) = on.clip.intersection(&(clip * at)) else {
            return;
        };
        if size.width == 0 || size.height == 0 {
            return;
        }
        if let Some(sheet) = self.icons.get(&mut self.engine, image, size) {
            let corner = snapped(bounds, at, on.scale);
            let corner = ((corner.x * on.scale).round() as i32, (corner.y * on.scale).round() as i32);
            on.canvas.stamp(sheet, corner, Color::from_rgba(0.0, 0.0, 0.0, opacity), pixels_of(clip, on.scale));
        }
    }

    fn draw(&mut self, on: &mut Stroke<'_, '_>, (parts, outlines): (&[Primitive], &[Outline]), clip: Rectangle, at: Transformation) {
        let Some(clip) = on.clip.intersection(&(clip * at)) else {
            return;
        };
        let clip = pixels_of(clip, on.scale);
        let Some(shown) = on.canvas.seen(clip) else {
            return;
        };
        let zoom = at.scale_factor() * on.scale;
        let start = at.translation() * on.scale;
        let place = Transform::from_row(zoom, 0.0, 0.0, zoom, start.x, start.y);
        let sight = shown.logical(1.0);
        let local = Rectangle {
            x: (sight.x - start.x) / zoom,
            y: (sight.y - start.y) / zoom,
            width: sight.width / zoom,
            height: sight.height / zoom,
        };
        let open = shown == on.canvas.area;
        let lined = lines::Place { start: Point::new(start.x, start.y), zoom, clip };
        for (part, outline) in parts.iter().zip(outlines).filter(|(_, outline)| outline.reach.intersects(&local)) {
            match &outline.look {
                Look::Line(line) => line.paint(on.canvas, &mut self.scratch, lined),
                Look::Blob(blob) => blob.paint(on.canvas, lined),
                Look::Path => {
                    let hidden = || on.canvas.seen(outer(outline.reach * at, on.scale)).is_some_and(|seen| !shown.holds(&seen));
                    let mask = if !open && hidden() { self.mask(on.canvas.area, shown) } else { None };
                    on.canvas.draw(part, place, mask);
                }
            }
        }
    }

    fn mask(&mut self, area: Area, shown: Area) -> Option<&Mask> {
        if !self.mask.as_ref().is_some_and(|(a, s, _)| (*a, *s) == (area, shown)) {
            let mut mask = Mask::new(area.width as u32, area.height as u32)?;
            let (left, right) = ((shown.x - area.x) as usize, (shown.right() - area.x) as usize);
            let lines = mask.data_mut().chunks_mut(area.width as usize);
            for line in lines.skip((shown.y - area.y) as usize).take(shown.height as usize) {
                line[left..right].fill(255);
            }
            self.mask = Some((area, shown, mask));
        }
        self.mask.as_ref().map(|(_, _, mask)| mask)
    }
}

impl Stroke<'_, '_> {
    fn spot(&self, color: Color, clip: Rectangle, at: Transformation) -> Option<impl Fn(Point) -> Spot + use<>> {
        let clip = pixels_of(self.clip.intersection(&(clip * at))?, self.scale);
        let (scale, zoom) = (self.scale, self.scale * at.scale_factor());
        Some(move |position: Point| {
            let placed = position * at;
            Spot { at: Point::new(placed.x * scale, placed.y * scale), zoom, color, clip }
        })
    }

    fn dots(&mut self, dots: &Dots) {
        let clip = pixels_of(self.clip, self.scale).common(&pixels_of(dots.area, self.scale));
        let Some(seen) = self.canvas.seen(clip) else {
            return;
        };
        let (step, size) = (dots.step * self.scale, dots.size * self.scale);
        let color = blend::packed(dots.color);
        let places = |from: i32, to: i32, start: f32| {
            let first = ((from as f32 - size - start) / step).floor() as i32;
            let last = ((to as f32 - start) / step).ceil() as i32;
            (first..=last).map(move |i| start + i as f32 * step)
        };
        for y in places(seen.y, seen.bottom(), dots.start.y * self.scale) {
            for x in places(seen.x, seen.right(), dots.start.x * self.scale) {
                self.canvas.bar(Rectangle { x, y, width: size, height: size }, color, seen);
            }
        }
    }
}

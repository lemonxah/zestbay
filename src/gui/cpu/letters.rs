use std::collections::HashMap;

use iced::advanced::graphics::text::cosmic_text::{Buffer, CacheKey, SwashCache, SwashContent};
use iced::advanced::graphics::text::{Cache, cache, font_system};
use iced::advanced::text::Alignment;
use iced::alignment::Vertical;
use iced::{Color, Point, Rectangle};

use super::blend;
use super::canvas::{Canvas, Sheet};
use super::picture::Area;

const MOST: usize = 24 * 1024;
const RAISE: f32 = 4096.0;

#[derive(Debug)]
struct Letter {
    left: i32,
    top: i32,
    sheet: Sheet,
}

pub struct Letters {
    ready: HashMap<CacheKey, Option<Letter>>,
    shaped: Cache,
    swash: SwashCache,
}

#[derive(Debug, Clone, Copy)]
pub struct Spot {
    pub at: Point,
    pub zoom: f32,
    pub color: Color,
    pub clip: Area,
}

pub struct Words<'a> {
    pub key: cache::Key<'a>,
    pub anchor: Point,
    pub align_y: Vertical,
}

fn letter(swash: &mut SwashCache, key: CacheKey) -> Option<Letter> {
    let mut fonts = font_system().write().ok()?;
    let image = swash.get_image_uncached(fonts.raw(), key)?;
    let (width, height) = (image.placement.width as usize, image.placement.height as usize);
    let sheet = match image.content {
        SwashContent::Mask => Sheet::Shares { width, shares: image.data },
        SwashContent::Color => {
            let pixel = |p: &[u8; 4]| blend::packed(Color::from_rgba8(p[0], p[1], p[2], f32::from(p[3]) / 255.0));
            Sheet::Pixels { width, pixels: image.data.as_chunks::<4>().0.iter().map(pixel).collect() }
        }
        SwashContent::SubpixelMask => return None,
    };
    (width * height > 0).then_some(Letter { left: image.placement.left, top: image.placement.top, sheet })
}

impl std::fmt::Debug for Letters {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Letters").field("ready", &self.ready.len()).finish_non_exhaustive()
    }
}

impl Letters {
    pub fn new() -> Self {
        Self { ready: HashMap::new(), shaped: Cache::new(), swash: SwashCache::new() }
    }

    pub fn tidy(&mut self) {
        self.shaped.trim();
        if self.ready.len() > MOST {
            self.ready.clear();
        }
    }

    pub fn write(&mut self, canvas: &mut Canvas<'_>, buffer: &Buffer, spot: Spot) {
        let Some(seen) = canvas.seen(spot.clip) else {
            return;
        };
        let start = (spot.at.x + RAISE, spot.at.y + RAISE);
        let lift = RAISE as i32;
        for run in buffer.layout_runs() {
            let line = (run.line_y * spot.zoom).round() as i32 - lift;
            let (high, low) = (spot.at.y + (run.line_top - run.line_height) * spot.zoom, spot.at.y + (run.line_top + 2.0 * run.line_height) * spot.zoom);
            if (low as i32) < seen.y || high as i32 > seen.bottom() {
                continue;
            }
            for glyph in run.glyphs {
                let placed = glyph.physical(start, spot.zoom);
                let swash = &mut self.swash;
                let Some(letter) = self.ready.entry(placed.cache_key).or_insert_with(|| letter(swash, placed.cache_key)) else {
                    continue;
                };
                let own = glyph.color_opt.map(|c| Color::from_rgba8(c.r(), c.g(), c.b(), spot.color.a * f32::from(c.a()) / 255.0));
                let corner = (placed.x - lift + letter.left, placed.y + line - letter.top);
                canvas.stamp(&letter.sheet, corner, own.unwrap_or(spot.color), seen);
            }
        }
    }

    pub fn write_words(&mut self, canvas: &mut Canvas<'_>, words: Words<'_>, spot: impl FnOnce(Point) -> Spot) {
        let align_x = words.key.align_x;
        let Ok(mut fonts) = font_system().write() else {
            return;
        };
        let (key, entry) = self.shaped.allocate(fonts.raw(), words.key);
        drop(fonts);
        let size = entry.min_bounds;
        let x = match align_x {
            Alignment::Center => words.anchor.x - size.width / 2.0,
            Alignment::Right => words.anchor.x - size.width,
            _ => words.anchor.x,
        };
        let y = match words.align_y {
            Vertical::Top => words.anchor.y,
            Vertical::Center => words.anchor.y - size.height / 2.0,
            Vertical::Bottom => words.anchor.y - size.height,
        };
        let shaped = std::mem::take(&mut self.shaped);
        if let Some(entry) = shaped.get(&key) {
            self.write(canvas, &entry.buffer, spot(Point::new(x, y)));
        }
        self.shaped = shaped;
    }
}

pub fn pixels_of(clip: Rectangle, scale: f32) -> Area {
    let edge = |v: f32| (v * scale).clamp(-1e6, 1e6).round() as i32;
    Area::between(edge(clip.x), edge(clip.y), edge(clip.x + clip.width), edge(clip.y + clip.height))
}

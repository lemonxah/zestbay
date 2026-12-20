use iced::{Color, Rectangle, Size, Vector};

use super::brush::Brush;
use super::canvas::Canvas;
use super::item::{Item, Move};
use super::{Scene, Slide, blend, changes};

const TILE: i32 = 8;
const JOIN: i32 = 2;
const SPARE: i64 = 64 * 64;
const WHOLE: f32 = 0.005;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    fn of(size: Size<u32>) -> Self {
        Self { x: 0, y: 0, width: size.width as i32, height: size.height as i32 }
    }

    pub fn between(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { x: left, y: top, width: (right - left).max(0), height: (bottom - top).max(0) }
    }

    pub fn right(&self) -> i32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    pub fn logical(&self, scale: f32) -> Rectangle {
        Rectangle {
            x: self.x as f32 / scale,
            y: self.y as f32 / scale,
            width: self.width as f32 / scale,
            height: self.height as f32 / scale,
        }
    }

    fn around(&self, other: &Self) -> Self {
        Self::between(
            self.x.min(other.x),
            self.y.min(other.y),
            self.right().max(other.right()),
            self.bottom().max(other.bottom()),
        )
    }

    pub fn pixels(&self) -> i64 {
        i64::from(self.width) * i64::from(self.height)
    }

    pub fn common(&self, other: &Self) -> Self {
        Self::between(
            self.x.max(other.x),
            self.y.max(other.y),
            self.right().min(other.right()),
            self.bottom().min(other.bottom()),
        )
    }

    pub fn holds(&self, other: &Self) -> bool {
        self.common(other) == *other
    }
}

pub fn outer(r: Rectangle, scale: f32) -> Area {
    let edge = |v: f32| v.clamp(-1e6, 1e6) as i32;
    Area::between(
        edge((r.x * scale).floor()),
        edge((r.y * scale).floor()),
        edge(((r.x + r.width) * scale).ceil()),
        edge(((r.y + r.height) * scale).ceil()),
    )
}

fn inner(r: Rectangle, scale: f32) -> Area {
    Area::between(
        (r.x * scale - WHOLE).ceil() as i32,
        (r.y * scale - WHOLE).ceil() as i32,
        ((r.x + r.width) * scale + WHOLE).floor() as i32,
        ((r.y + r.height) * scale + WHOLE).floor() as i32,
    )
}

struct Tiles {
    size: Area,
    columns: i32,
    marked: Vec<bool>,
}

impl Tiles {
    fn new(size: Area) -> Self {
        let columns = (size.width + TILE - 1) / TILE;
        let rows = (size.height + TILE - 1) / TILE;
        Self { size, columns, marked: vec![false; (columns * rows) as usize] }
    }

    fn mark(&mut self, area: Area) {
        let area = area.common(&self.size);
        if area.is_empty() {
            return;
        }
        for row in area.y / TILE..=(area.bottom() - 1) / TILE {
            let at = |column: i32| (row * self.columns + column) as usize;
            self.marked[at(area.x / TILE)..=at((area.right() - 1) / TILE)].fill(true);
        }
    }

    fn runs(&self, row: usize, marks: &[bool]) -> Vec<Patch> {
        let mut runs: Vec<Patch> = Vec::new();
        for (column, _) in marks.iter().enumerate().filter(|(_, marked)| **marked) {
            let tile = Area { x: column as i32 * TILE, y: row as i32 * TILE, width: TILE, height: TILE };
            match runs.last_mut() {
                Some(run) if tile.x - run.area.right() <= JOIN * TILE => run.take(&Patch::new(tile)),
                _ => runs.push(Patch::new(tile)),
            }
        }
        runs
    }

    fn areas(&self) -> Vec<Area> {
        let mut done: Vec<Patch> = Vec::new();
        let mut open: Vec<Patch> = Vec::new();
        for (row, marks) in self.marked.chunks(self.columns.max(1) as usize).enumerate() {
            for run in self.runs(row, marks) {
                let spare = |patch: &Patch| patch.area.around(&run.area).pixels() - patch.marked - run.marked;
                match open.iter_mut().filter(|patch| spare(patch) <= SPARE).min_by_key(|patch| spare(patch)) {
                    Some(patch) => patch.take(&run),
                    None => open.push(run),
                }
            }
            let bottom = row as i32 * TILE + TILE;
            done.extend(open.extract_if(.., |patch| patch.area.bottom() < bottom));
        }
        done.append(&mut open);
        done.into_iter().map(|patch| patch.area.common(&self.size)).collect()
    }
}

#[derive(Debug, Clone, Copy)]
struct Patch {
    area: Area,
    marked: i64,
}

impl Patch {
    fn new(area: Area) -> Self {
        Self { area, marked: area.pixels() }
    }

    fn take(&mut self, other: &Self) {
        self.area = self.area.around(&other.area);
        self.marked += other.marked;
    }
}

#[derive(Debug)]
pub struct Picture {
    size: Size<u32>,
    pixels: Vec<u32>,
    shown: Option<(Scene, f32, Color)>,
    #[cfg(test)]
    painted: i64,
    block: Vec<u32>,
}

impl Picture {
    pub fn new(size: Size<u32>) -> Self {
        let pixels = vec![0; size.width as usize * size.height as usize];
        Self { size, pixels, shown: None, #[cfg(test)] painted: 0, block: Vec::new() }
    }

    pub fn size(&self) -> Size<u32> {
        self.size
    }

    #[cfg(test)]
    pub fn painted(&self) -> i64 {
        self.painted
    }

    pub fn update(&mut self, scene: &Scene, brush: &mut Brush, scale: f32, background: Color) -> Vec<Area> {
        let whole = Area::of(self.size);
        let mut tiles = Tiles::new(whole);
        let mut changed = Vec::new();
        match self.shown.take().filter(|(_, s, b)| *s == scale && *b == background) {
            None => tiles.mark(whole),
            Some((old, ..)) if zoomed(old.slide, scene.slide) => {
                let area = scene.slide.map_or(whole, |slide| outer(slide.area, scale)).common(&whole);
                tiles.mark(area);
                changes::around(&old.items, &scene.items, area.logical(scale), scale, |r| tiles.mark(outer(r, scale)));
            }
            Some((old, ..)) => match sliding(old.slide, scene.slide, scale, whole) {
                Some((moved, pixels, by)) => {
                    self.slide(pixels, by);
                    changed.push(pixels);
                    for strip in uncovered(pixels, by) {
                        tiles.mark(strip);
                    }
                    changes::slid(&old.items, &scene.items, &moved, |r| tiles.mark(outer(r, scale)));
                }
                None => changes::still(&old.items, &scene.items, scale, |r| tiles.mark(outer(r, scale))),
            },
        }
        let painted = tiles.areas();
        #[cfg(test)]
        {
            self.painted = painted.iter().map(Area::pixels).sum();
        }
        for area in &painted {
            self.paint(*area, &scene.items, brush, scale, background);
        }
        brush.tidy();
        self.shown = Some((scene.clone(), scale, background));
        changed.extend(painted.into_iter().filter(|area| changed.first().is_none_or(|all| !all.holds(area))).collect::<Vec<_>>());
        changed
    }

    fn slide(&mut self, area: Area, (dx, dy): (i32, i32)) {
        let kept = Area { x: area.x - dx, y: area.y - dy, ..area }.common(&area);
        if kept.is_empty() {
            return;
        }
        let stride = self.size.width as usize;
        let mut carry = |y: i32| {
            let from = y as usize * stride + kept.x as usize;
            let to = (y + dy) as usize * stride + (kept.x + dx) as usize;
            self.pixels.copy_within(from..from + kept.width as usize, to);
        };
        if dy > 0 {
            (kept.y..kept.bottom()).rev().for_each(&mut carry);
        } else {
            (kept.y..kept.bottom()).for_each(&mut carry);
        }
    }

    fn paint(&mut self, area: Area, items: &[Item], brush: &mut Brush, scale: f32, background: Color) {
        let seen = area.logical(scale);
        let stride = self.size.width as usize;
        let wide = area.width as usize == stride;
        let pixels = if wide {
            &mut self.pixels[area.y as usize * stride..area.bottom() as usize * stride]
        } else {
            let count = area.pixels() as usize;
            self.block.resize(count.max(self.block.len()), 0);
            &mut self.block[..count]
        };
        let mut canvas = Canvas { area, pixels };
        let first = items.iter().rposition(|item| item.hides(seen));
        if first.is_none() {
            canvas.fill(area, blend::packed(background));
        }
        for item in items[first.unwrap_or(0)..].iter().filter(|item| item.area.intersects(&seen)) {
            brush.paint(item, &mut canvas, scale);
        }
        if !wide {
            for (y, line) in (area.y..area.bottom()).zip(self.block.chunks(area.width as usize)) {
                let at = y as usize * stride + area.x as usize;
                self.pixels[at..at + line.len()].copy_from_slice(line);
            }
        }
    }

    pub fn copy_to(&self, target: &mut [u32], area: Area) {
        let area = area.common(&Area::of(self.size));
        let stride = self.size.width as usize;
        for y in area.y..area.bottom() {
            let at = y as usize * stride + area.x as usize;
            let line = at..at + area.width.max(0) as usize;
            target[line.clone()].copy_from_slice(&self.pixels[line]);
        }
    }

    pub fn whole(&self) -> Area {
        Area::of(self.size)
    }

    pub fn rgba(&self) -> Vec<u8> {
        self.pixels
            .iter()
            .flat_map(|pixel| {
                let [a, r, g, b] = pixel.to_be_bytes();
                [r, g, b, a]
            })
            .collect()
    }
}

fn zoomed(old: Option<Slide>, new: Option<Slide>) -> bool {
    matches!((old, new), (Some(old), Some(new)) if old.zoom != new.zoom && old.area == new.area)
}

fn sliding(old: Option<Slide>, new: Option<Slide>, scale: f32, whole: Area) -> Option<(Move, Area, (i32, i32))> {
    let (old, new) = (old?, new?);
    if old.area != new.area || old.at == new.at {
        return None;
    }
    let pixels = inner(new.area, scale).common(&whole);
    let by = (new.at - old.at) * scale;
    let (dx, dy) = (by.x.round(), by.y.round());
    let exact = (by.x - dx).abs() < WHOLE && (by.y - dy).abs() < WHOLE;
    if !exact || dx.abs() >= pixels.width as f32 || dy.abs() >= pixels.height as f32 {
        return None;
    }
    let within = pixels.logical(scale);
    let moved = Move { by: Vector::new(dx / scale, dy / scale), within, scale };
    Some((moved, pixels, (dx as i32, dy as i32)))
}

fn uncovered(area: Area, (dx, dy): (i32, i32)) -> [Area; 2] {
    let side = if dx > 0 { area.x } else { area.right() + dx };
    let end = if dy > 0 { area.y } else { area.bottom() + dy };
    [Area { x: side, width: dx.abs(), ..area }, Area { y: end, height: dy.abs(), ..area }]
}

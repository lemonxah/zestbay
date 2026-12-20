use std::ops::Range;

use iced::advanced::graphics::Text;
use iced::{Rectangle, Transformation, Vector};
use iced_tiny_skia::Primitive;

use super::item::{Item, Move, Shape, covers, part_areas, writing_bounds};

fn aligned<T>(old: &[T], new: &[T], key: impl Fn(&T) -> u64, same: impl Fn(&T, &T) -> bool) -> Vec<(usize, usize)> {
    let head = old.iter().zip(new).take_while(|(a, b)| same(a, b)).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| same(a, b)).count();
    let mut pairs: Vec<_> = (0..head).map(|i| (i, i)).collect();
    let (old_end, new_end) = (old.len() - tail, new.len() - tail);
    if head < old_end && head < new_end {
        let mut places: Vec<(u64, usize)> = (head..old_end).map(|i| (key(&old[i]), i)).collect();
        places.sort_unstable();
        let mut next = head;
        for (j, item) in new.iter().enumerate().take(new_end).skip(head) {
            let wanted = key(item);
            let from = places.partition_point(|place| *place < (wanted, next));
            let alike = places[from..].iter().take_while(|(key, _)| *key == wanted).map(|(_, i)| *i);
            if let Some(i) = alike.into_iter().find(|&i| same(&old[i], item)) {
                pairs.push((i, j));
                next = i + 1;
            }
        }
    }
    pairs.extend((0..tail).map(|k| (old_end + k, new_end + k)));
    pairs
}

fn gaps(pairs: &[(usize, usize)], old: usize, new: usize) -> impl Iterator<Item = (Range<usize>, Range<usize>)> {
    let starts = std::iter::once((0, 0)).chain(pairs.iter().map(|(i, j)| (i + 1, j + 1)));
    let ends = pairs.iter().copied().chain(std::iter::once((old, new)));
    starts.zip(ends).map(|((i, j), (ie, je))| (i..ie, j..je)).filter(|(a, b)| !a.is_empty() || !b.is_empty())
}

fn part_key(part: &Primitive) -> u64 {
    let b = part.visible_bounds();
    let mix = |h: u64, v: f32| (h ^ u64::from(v.to_bits())).wrapping_mul(0x100_0000_01b3);
    [b.x, b.y, b.width, b.height].into_iter().fold(0xcbf2_9ce4_8422_2325, mix)
}

struct Place {
    at: Transformation,
    clip: Rectangle,
    by: Vector,
}

impl Place {
    fn tell(&self, area: Rectangle, tell: &mut impl FnMut(Rectangle)) {
        if let Some(area) = (area * self.at).intersection(&self.clip) {
            tell(area + self.by);
        }
    }
}

fn inner_changes(old: &Item, new: &Item, moved: &Move, tell: &mut impl FnMut(Rectangle)) {
    let nowhere = Vector::new(0.0, 0.0);
    match (&old.shape, &new.shape) {
        (Shape::Drawing { parts: a, at: ta, .. }, Shape::Drawing { parts: b, at: tb, .. }) => {
            let pairs = aligned(a, b, part_key, |a, b| a == b);
            let was = Place { at: *ta, clip: old.area, by: moved.by };
            let is = Place { at: *tb, clip: new.area, by: nowhere };
            for (i, j) in gaps(&pairs, a.len(), b.len()) {
                a[i].iter().for_each(|part| part_areas(part, |r| was.tell(r, tell)));
                b[j].iter().for_each(|part| part_areas(part, |r| is.tell(r, tell)));
            }
        }
        (Shape::Writing { texts: a, clip: ca, at: ta }, Shape::Writing { texts: b, clip: cb, at: tb }) => {
            let pairs = aligned(a, b, |_: &Text| 0, |a, b| a == b);
            let was = Place { at: *ta, clip: old.area, by: moved.by };
            let is = Place { at: *tb, clip: new.area, by: nowhere };
            for (i, j) in gaps(&pairs, a.len(), b.len()) {
                a[i].iter().for_each(|text| was.tell(writing_bounds(text, *ca), tell));
                b[j].iter().for_each(|text| is.tell(writing_bounds(text, *cb), tell));
            }
        }
        _ => {}
    }
}

fn differences(old: &[&Item], new: &[&Item], moved: &Move, tell: &mut impl FnMut(Rectangle)) {
    let pairs = aligned(old, new, |item| item.key, |a, b| a.stays(b, moved));
    for (i, j) in gaps(&pairs, old.len(), new.len()) {
        let mut waiting = old[i].iter().peekable();
        for item in &new[j] {
            let same_kind = waiting.clone().position(|o| o.redrawn_like(item, moved));
            let Some(skipped) = same_kind else {
                item.areas(&mut *tell);
                continue;
            };
            for gone in waiting.by_ref().take(skipped) {
                gone.areas(|r| tell(r + moved.by));
            }
            if let Some(before) = waiting.next() {
                inner_changes(before, item, moved, tell);
            }
        }
        for gone in waiting {
            gone.areas(|r| tell(r + moved.by));
        }
    }
}

fn outside(r: Rectangle, hole: Rectangle, tell: &mut impl FnMut(Rectangle)) {
    let Some(i) = r.intersection(&hole) else {
        tell(r);
        return;
    };
    let (right, bottom) = (r.x + r.width, r.y + r.height);
    tell(Rectangle { height: i.y - r.y, ..r });
    tell(Rectangle { y: i.y + i.height, height: bottom - i.y - i.height, ..r });
    tell(Rectangle { x: r.x, y: i.y, width: i.x - r.x, height: i.height });
    tell(Rectangle { x: i.x + i.width, y: i.y, width: right - i.x - i.width, height: i.height });
}

pub fn still(old: &[Item], new: &[Item], scale: f32, mut tell: impl FnMut(Rectangle)) {
    let moved = Move { by: Vector::new(0.0, 0.0), within: Rectangle::INFINITE, scale };
    let (old, new): (Vec<_>, Vec<_>) = (old.iter().collect(), new.iter().collect());
    differences(&old, &new, &moved, &mut tell);
}

pub fn slid(old: &[Item], new: &[Item], moved: &Move, mut tell: impl FnMut(Rectangle)) {
    let area = moved.within;
    let was: Vec<_> = old.iter().filter(|i| (i.area + moved.by).intersects(&area)).collect();
    let is: Vec<_> = new.iter().filter(|i| i.area.intersects(&area)).collect();
    differences(&was, &is, moved, &mut |r| {
        if let Some(r) = r.intersection(&area) {
            tell(r);
        }
    });
    around(old, new, area, moved.scale, tell);
}

pub fn around(old: &[Item], new: &[Item], area: Rectangle, scale: f32, mut tell: impl FnMut(Rectangle)) {
    let resting = Move { by: Vector::new(0.0, 0.0), within: Rectangle::INFINITE, scale };
    let was: Vec<_> = old.iter().filter(|i| !covers(area, i.area)).collect();
    let is: Vec<_> = new.iter().filter(|i| !covers(area, i.area)).collect();
    differences(&was, &is, &resting, &mut |r| outside(r, area, &mut tell));
}

use std::collections::HashMap;

use super::routing::{BEND_COST, CLEARANCE, Obstacle, Pt, STUB, Wire, ortho_points, path_blocked, route_ortho, simplify_ortho};
use crate::gui::graph::types::WireId;

pub const TRACK_GAP: f32 = 10.0;
const THIN_GAP: f32 = 5.0;
const WIDEST: f32 = 96.0;
const WIDE_BONUS: f32 = 40.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Strand {
    pub id: WireId,
    pub ends: [f32; 4],
    side: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bundle {
    pub strands: Vec<Strand>,
    pub ends: [f32; 4],
    pub cards: [u32; 2],
    pub sources: Vec<f32>,
    pub spans: [f32; 2],
    pub reach: f32,
    gap: f32,
    pub tidy: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Centre {
    pub pts: Vec<Pt>,
    pub gap: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub bundle: Bundle,
    pub centre: Centre,
    pub routed: bool,
}

fn heights(wires: &[&Wire], end: usize) -> Vec<f32> {
    let mut all: Vec<f32> = wires.iter().map(|w| w.ends[end]).collect();
    all.sort_by(f32::total_cmp);
    all.dedup();
    all
}

fn middle_and_span(heights: &[f32]) -> (f32, f32) {
    let (first, last) = (heights[0], heights[heights.len() - 1]);
    ((first + last) / 2.0, (last - first) / 2.0)
}

fn channel(pts: &[Pt], axis: usize, k: usize, aim: f32, obs: &[Obstacle]) -> Option<f32> {
    let (before, at, after) = (pts[k - 1][axis], pts[k][axis], pts[k + 2][axis]);
    if (before < at) != (at < after) {
        return None;
    }
    let (a, b) = (pts[k][1 - axis], pts[k + 1][1 - axis]);
    let (mut low, mut high) = (before.min(after), before.max(after));
    for o in obs {
        let (near, far, from, to) = if axis == 0 { (o.l, o.r, o.t, o.b) } else { (o.t, o.b, o.l, o.r) };
        if to <= a.min(b) + 0.5 || from >= a.max(b) - 0.5 {
            continue;
        }
        if far <= aim + 0.5 {
            low = low.max(far - CLEARANCE);
        } else if near >= aim - 0.5 {
            high = high.min(near + CLEARANCE);
        } else {
            return None;
        }
    }
    (low < high).then_some((low + high) / 2.0)
}

fn pitch(sources: &[f32], targets: &[f32]) -> Option<f32> {
    let step = sources.get(1)? - sources[0];
    let even = |heights: &[f32]| heights.windows(2).all(|y| (y[1] - y[0] - step).abs() < 0.5);
    let wide = step > TRACK_GAP && step * (sources.len() - 1) as f32 <= WIDEST;
    (wide && sources.len() == targets.len() && even(sources) && even(targets)).then_some(step)
}

pub fn bundles(wires: &[Wire], together: bool) -> Vec<Bundle> {
    let mut index = HashMap::new();
    let mut groups: Vec<Vec<&Wire>> = Vec::new();
    for wire in wires {
        let slot = if together && matches!(wire.id, WireId::Link(_)) {
            *index.entry((wire.cards, wire.ends[0].to_bits(), wire.ends[2].to_bits())).or_insert(groups.len())
        } else {
            groups.len()
        };
        if slot == groups.len() {
            groups.push(Vec::new());
        }
        groups[slot].push(wire);
    }
    groups.iter().map(|group| Bundle::of(group, together)).collect()
}

impl Bundle {
    fn of(wires: &[&Wire], together: bool) -> Self {
        let (sources, targets) = (heights(wires, 1), heights(wires, 3));
        let (tracks, end) = if targets.len() < sources.len() { (&targets, 3) } else { (&sources, 1) };
        let reach = (tracks.len() - 1) as f32 / 2.0;
        let strand = |wire: &&Wire| {
            let track = tracks.iter().position(|y| *y == wire.ends[end]).unwrap_or(0);
            Strand { id: wire.id.clone(), ends: wire.ends, side: track as f32 - reach }
        };
        let narrow = TRACK_GAP.min(WIDEST / (2.0 * reach).max(1.0));
        let tidy = together && matches!(wires[0].id, WireId::Link(_));
        let ((y1, span1), (y2, span2)) = (middle_and_span(&sources), middle_and_span(&targets));
        Self {
            strands: wires.iter().map(strand).collect(),
            ends: [wires[0].ends[0], y1, wires[0].ends[2], y2],
            cards: wires[0].cards,
            spans: [span1, span2],
            reach,
            gap: pitch(&sources, &targets).unwrap_or(narrow),
            sources,
            tidy,
        }
    }

    pub fn is_wide(&self) -> bool {
        self.gap > TRACK_GAP
    }

    pub fn level(&self) -> u8 {
        [THIN_GAP, TRACK_GAP].into_iter().filter(|gap| self.gap > *gap).count() as u8
    }

    pub fn narrower(&self) -> Option<Self> {
        let gap = [TRACK_GAP, THIN_GAP].into_iter().find(|gap| self.gap > *gap)?;
        (self.reach > 0.0).then(|| Self { gap, ..self.clone() })
    }

    pub fn split(&self) -> Vec<Self> {
        let alone = |s: &Strand| Self::of(&[&Wire { id: s.id.clone(), cards: self.cards, ends: s.ends }], self.tidy);
        self.strands.iter().map(alone).collect()
    }

    fn simple(&self) -> Centre {
        let [x1, y1, x2, y2] = self.ends;
        let level = |s: &Strand| (s.ends[3] - s.ends[1]).abs() < 0.5;
        let mut gap = self.gap;
        let mut pts = ortho_points(x1, y1, x2, y2, 0.0);
        if pts.len() == 2 && !self.strands.iter().all(level) {
            let mid = (x1 + x2) / 2.0;
            pts = vec![[x1, y1], [mid, y1], [mid, y2], [x2, y2]];
        }
        if pts.len() == 4 {
            gap = gap.min((x2 - x1 - 2.0 * STUB) / (2.0 * self.reach).max(1.0));
        }
        if pts.len() == 6 {
            let half = self.reach * gap;
            pts[1][0] += half;
            pts[2][0] += half;
            pts[3][0] -= half;
            pts[4][0] -= half;
        }
        Centre { pts, gap }
    }

    pub fn blocked(&self, centre: &Centre, obs: &[Obstacle], shrink: f32) -> bool {
        self.strands.iter().any(|s| path_blocked(&centre.track(s), s.ends[0], s.ends[2], obs, shrink))
    }

    fn around(&self, obs: &[Obstacle]) -> Option<Centre> {
        let wide = self.reach * self.gap;
        let tall = wide.max(self.spans[0]).max(self.spans[1]);
        let route = |high: f32| {
            let grown = |o: &Obstacle| Obstacle { l: o.l - wide, t: o.t - high, r: o.r + wide, b: o.b + high };
            let grown: Vec<Obstacle> = obs.iter().map(grown).collect();
            let pts = route_ortho(self.ends, STUB + wide, &grown)?;
            let mut centre = Centre { pts, gap: self.gap };
            let whole = centre.pts.len() >= 4 && centre.pts.len().is_multiple_of(2);
            if self.strands.len() > 1 && (!whole || self.blocked(&centre, obs, 0.0)) {
                return None;
            }
            if whole && self.tidy {
                self.mid_channel(&mut centre, obs);
            }
            Some(centre)
        };
        route(wide).or_else(|| if tall > wide { route(tall) } else { None })
    }

    fn mid_channel(&self, centre: &mut Centre, obs: &[Obstacle]) {
        let last = centre.pts.len() - 2;
        for (axis, k) in [0, 1].into_iter().flat_map(|axis| (1 + axis..last).step_by(2).map(move |k| (axis, k))) {
            let at = centre.pts[k][axis];
            let target = (axis == 0 && k + 1 == last).then(|| self.ends[2] - STUB);
            for aim in target.into_iter().chain([at]) {
                let Some(middle) = channel(&centre.pts, axis, k, aim, obs) else {
                    continue;
                };
                let mut moved = centre.clone();
                moved.pts[k][axis] = middle;
                moved.pts[k + 1][axis] = middle;
                if !self.blocked(&moved, obs, 0.0) {
                    *centre = moved;
                    break;
                }
            }
        }
    }

    pub fn plan(self, obs: &[Obstacle], prev: Option<&Plan>, fresh: &[Obstacle]) -> Result<Plan, Self> {
        let prev = prev.filter(|p| p.bundle == self);
        let simple = self.simple();
        let known = prev.is_some_and(|p| !p.routed);
        if !self.blocked(&simple, if known { fresh } else { obs }, 0.0) {
            return Ok(Plan { bundle: self, centre: simple, routed: false });
        }
        if let Some(plan) = prev.filter(|p| p.routed && !self.blocked(&p.centre, fresh, 0.0)) {
            return Ok(plan.clone());
        }
        match self.around(obs) {
            Some(centre) => Ok(Plan { bundle: self, centre, routed: true }),
            None => Err(self),
        }
    }
}

impl Plan {
    pub fn is_squeezed(&self) -> bool {
        self.centre.gap < self.bundle.gap
    }

    pub fn is_detour_beside(&self, narrow: &Self) -> bool {
        self.centre.cost() > narrow.centre.cost() + WIDE_BONUS
    }
}

impl Centre {
    fn cost(&self) -> f32 {
        let length: f32 = self.pts.windows(2).map(|w| (w[1][0] - w[0][0]).abs() + (w[1][1] - w[0][1]).abs()).sum();
        length + BEND_COST * self.pts.len() as f32
    }

    pub fn track(&self, strand: &Strand) -> Vec<Pt> {
        let [x1, y1, x2, y2] = strand.ends;
        let pts = &self.pts;
        if pts.len() < 4 {
            return vec![[x1, y1], [x2, y2]];
        }
        let last = pts.len() - 2;
        let line = |k: usize| {
            let (a, b, by) = (pts[k], pts[k + 1], strand.side * self.gap);
            match k {
                0 => y1,
                _ if k == last => y2,
                _ if k % 2 == 1 => a[0] + if b[1] < a[1] { by } else { -by },
                _ => a[1] + if b[0] < a[0] { -by } else { by },
            }
        };
        let corner = |k: usize| if k % 2 == 1 { [line(k), line(k - 1)] } else { [line(k - 1), line(k)] };
        let track: Vec<Pt> = [[x1, y1]].into_iter().chain((1..=last).map(corner)).chain([[x2, y2]]).collect();
        simplify_ortho(&track)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::backend::routing::{Job, Router, Routes};

    const PITCH: f32 = 22.0;

    fn pair(first: u32, cards: [u32; 2], [x1, y1, x2, y2]: [f32; 4]) -> [Wire; 2] {
        [0, 1].map(|n| {
            let by = n as f32 * PITCH;
            Wire { id: WireId::Link(first + n), cards, ends: [x1, y1 + by, x2, y2 + by] }
        })
    }

    fn card(l: f32, t: f32) -> Obstacle {
        Obstacle { l: l - CLEARANCE, t: t - CLEARANCE, r: l + 184.0 + CLEARANCE, b: t + 119.0 + CLEARANCE }
    }

    fn routes(wires: Vec<Wire>, obstacles: Vec<Obstacle>) -> Routes {
        Router::default().answer(Job { lanes: true, wires, obstacles }).expect("a first answer")
    }

    fn pts(routes: &Routes, link: u32) -> &[Pt] {
        &routes.paths[&WireId::Link(link)].pts
    }

    fn length(pts: &[Pt]) -> f32 {
        pts.windows(2).map(|w| (w[1][0] - w[0][0]).abs() + (w[1][1] - w[0][1]).abs()).sum()
    }

    fn gaps(left: &[Pt], right: &[Pt]) -> Vec<f32> {
        assert_eq!(left.len(), right.len(), "{left:?} {right:?}");
        let across = |k: usize| usize::from(left[k][1] == left[k + 1][1]);
        (0..left.len() - 1).map(|k| (left[k][across(k)] - right[k][across(k)]).abs()).collect()
    }

    fn assert_uniform(left: &[Pt], right: &[Pt], gap: f32) {
        let gaps = gaps(left, right);
        assert!(gaps[1..gaps.len() - 1].iter().all(|g| (g - gap).abs() < 0.1), "{gaps:?} {left:?} {right:?}");
    }

    #[test]
    fn a_pair_goes_around_a_card_together() {
        let between = card(432.0, 0.0);
        for y in (-100..=100).step_by(10).map(|y| y as f32) {
            let wires = pair(1, [1, 2], [184.0, 45.0, 960.0, 45.0 + y]).to_vec();
            let routes = routes(wires, vec![card(0.0, 0.0), between, card(960.0, y)]);
            let (left, right) = (pts(&routes, 1), pts(&routes, 2));
            assert_uniform(left, right, PITCH);
            assert!((length(left) - length(right)).abs() < 0.1, "{y}: {left:?} {right:?}");
        }
    }

    #[test]
    fn pairs_into_one_card_keep_their_own_lanes() {
        let mut obstacles = vec![card(480.0, -20.0), card(960.0, 48.0)];
        let mut wires = Vec::new();
        for n in 0..4 {
            let y = n as f32 * 144.0;
            obstacles.push(card(0.0, y));
            wires.extend(pair(n * 2, [n, 9], [184.0, y + 45.0, 960.0, 93.0]));
        }
        let routes = routes(wires, obstacles);
        let mut lanes: Vec<f32> = (0..8).map(|link| pts(&routes, link)).map(|p| p[p.len() - 2][0]).collect();
        lanes.sort_by(f32::total_cmp);
        assert!(lanes.windows(2).all(|x| x[1] - x[0] > TRACK_GAP - 0.1), "{lanes:?}");
        for link in [0, 2, 4, 6] {
            assert_uniform(pts(&routes, link), pts(&routes, link + 1), PITCH);
            assert!((length(pts(&routes, link)) - length(pts(&routes, link + 1))).abs() < 0.1);
        }
    }

    #[test]
    fn a_pair_without_room_keeps_one_narrow_gap() {
        let mut obstacles = vec![card(336.0, 0.0)];
        let mut wires = Vec::new();
        for n in 0..5 {
            obstacles.push(card(0.0, n as f32 * 144.0));
            wires.extend(pair(n * 2, [n, 9], [184.0, n as f32 * 144.0 + 45.0, 336.0, 45.0]));
        }
        let routes = routes(wires, obstacles);
        for link in [2, 4, 6, 8] {
            assert_uniform(pts(&routes, link), pts(&routes, link + 1), TRACK_GAP);
        }
    }

    #[test]
    fn a_port_beside_a_card_edge_leaves_no_jog() {
        let wires = vec![Wire { id: WireId::Link(1), cards: [1, 2], ends: [0.0, 0.0, 400.0, 0.0] }];
        let wall = Obstacle { l: 100.0, t: -300.0, r: 200.0, b: 80.0 };
        let edge = Obstacle { l: 40.0, t: 0.3, r: 60.0, b: 60.0 };
        for wire in routes(wires, vec![wall, edge]).paths.values() {
            assert!(wire.pts.windows(2).all(|w| length(w) > 1.0), "{:?}", wire.pts);
            assert!(wire.pts.windows(2).all(|w| w[0][0] == w[1][0] || w[0][1] == w[1][1]), "{:?}", wire.pts);
        }
    }

    #[test]
    fn one_port_into_two_shares_its_trunk() {
        let [one, mut two] = pair(1, [1, 2], [0.0, 0.0, 400.0, 100.0]);
        two.ends[1] = 0.0;
        let routes = routes(vec![one, two], Vec::new());
        assert_eq!(pts(&routes, 1), [[0.0, 0.0], [200.0, 0.0], [200.0, 100.0], [400.0, 100.0]]);
        assert_eq!(pts(&routes, 2)[1], [200.0, 0.0]);
    }

    #[test]
    fn stepped_wires_are_not_bundled() {
        let wires = pair(1, [1, 2], [0.0, 0.0, 400.0, 100.0]);
        assert_eq!(bundles(&wires, false).len(), 2);
        assert_eq!(bundles(&wires, true).len(), 1);
    }
}

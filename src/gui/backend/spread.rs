use std::collections::BTreeMap;

use super::bundles::{Plan, TRACK_GAP};
use super::routing::{Obstacle, STUB};

const BETWEEN: f32 = 1.4;
const SQUEEZE: f32 = 3.0;
const TRIES: [(f32, bool); 8] =
    [(1.0, true), (1.0, false), (0.75, true), (0.5, true), (0.75, false), (0.5, false), (0.25, false), (0.1, false)];
const SLACK: f32 = 0.01;

struct Run {
    owners: Vec<(usize, usize)>,
    at: f32,
    lo: f32,
    hi: f32,
    outer: [f32; 2],
    half: f32,
    firm: [f32; 2],
    loose: [f32; 2],
    heads: Vec<(f32, bool)>,
    space: f32,
    fit: f32,
}

impl Run {
    fn fixed(&self) -> bool {
        self.owners.is_empty()
    }

    fn beside(&self, other: &Self) -> bool {
        self.outer[0] < other.outer[1] && other.outer[0] < self.outer[1]
    }

    fn room(&self, other: &Self, fit: f32) -> f32 {
        self.half + other.half + self.space.max(other.space) * fit
    }

    fn crossings_before(&self, other: &Self) -> usize {
        let inside = |place: f32, run: &Self| place > run.lo + 0.5 && place < run.hi - 0.5;
        self.heads.iter().filter(|(place, up)| *up && inside(*place, other)).count()
            + other.heads.iter().filter(|(place, up)| !*up && inside(*place, self)).count()
    }

    fn join(&mut self, other: Self) {
        self.owners.extend(other.owners);
        self.heads.extend(other.heads);
        self.lo = self.lo.min(other.lo);
        self.hi = self.hi.max(other.hi);
        self.outer = [self.outer[0].min(other.outer[0]), self.outer[1].max(other.outer[1])];
        let at = self.at;
        let both = |p: [f32; 2], q: [f32; 2]| [p[0].max(q[0]).min(at), p[1].min(q[1]).max(at)];
        self.firm = both(self.firm, other.firm);
        self.loose = both(self.loose, other.loose);
    }

    fn limits(&self, fit: f32) -> [f32; 2] {
        if fit < 0.75 { self.loose } else { self.firm }
    }
}

pub fn spread(plans: &mut [Plan], obs: &[Obstacle]) -> BTreeMap<usize, f32> {
    let mut tight = BTreeMap::new();
    let before: Vec<_> = plans.iter().map(|p| p.centre.clone()).collect();
    for axis in [0, 1] {
        let mut runs = gather(plans, axis, obs);
        settle(&mut runs);
        for run in &runs {
            for &(plan, k) in &run.owners {
                tight.entry(plan).and_modify(|fit: &mut f32| *fit = fit.min(run.fit)).or_insert(run.fit);
                let centre = &mut plans[plan].centre;
                centre.pts[k][axis] = run.at;
                centre.pts[k + 1][axis] = run.at;
            }
        }
    }
    for (index, (plan, old)) in plans.iter_mut().zip(before).enumerate() {
        if plan.centre != old && plan.bundle.blocked(&plan.centre, obs, SQUEEZE) {
            plan.centre = old;
            tight.insert(index, 0.0);
        }
    }
    tight
}

fn gather(plans: &[Plan], axis: usize, obs: &[Obstacle]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (index, plan) in plans.iter().enumerate().filter(|(_, plan)| plan.bundle.tidy) {
        let last = plan.centre.pts.len() - 2;
        if axis == 1 {
            runs.push(lead(plan, 0));
            if last > 0 {
                runs.push(lead(plan, last));
            }
        }
        for k in (1 + axis..last).step_by(2) {
            let run = movable(plan, index, k, axis, obs);
            let trunk = runs.iter_mut().find(|r| k == 1 && shares_trunk(r, &run, plans));
            match trunk {
                Some(trunk) => trunk.join(run),
                None => runs.push(run),
            }
        }
    }
    runs
}

fn shares_trunk(a: &Run, b: &Run, plans: &[Plan]) -> bool {
    let (Some(&(p, 1)), Some(&(q, 1))) = (a.owners.first(), b.owners.first()) else {
        return false;
    };
    let (p, q) = (&plans[p].bundle, &plans[q].bundle);
    let same_ports = p.cards[0] == q.cards[0] && p.ends[0] == q.ends[0] && p.sources == q.sources;
    same_ports && p.reach == q.reach && a.half == b.half && (a.at - b.at).abs() < 0.5
}

fn lead(plan: &Plan, k: usize) -> Run {
    let (a, b) = (plan.centre.pts[k], plan.centre.pts[k + 1]);
    let (lo, hi) = (a[0].min(b[0]), a[0].max(b[0]));
    let half = plan.bundle.spans[usize::from(k > 0)];
    Run { owners: Vec::new(), at: a[1], lo, hi, outer: [lo, hi], half, firm: [a[1]; 2], loose: [a[1]; 2], heads: Vec::new(), space: BETWEEN * TRACK_GAP, fit: 1.0 }
}

fn movable(plan: &Plan, index: usize, k: usize, axis: usize, obs: &[Obstacle]) -> Run {
    let pts = &plan.centre.pts;
    let last = pts.len() - 2;
    let along = 1 - axis;
    let (a, b) = (pts[k], pts[k + 1]);
    let at = a[axis];
    let (lo, hi) = (a[along].min(b[along]), a[along].max(b[along]));
    let half = plan.bundle.reach * plan.centre.gap;
    let (mut low, mut high) = (f32::NEG_INFINITY, f32::INFINITY);
    if axis == 0 && k == 1 {
        low = pts[0][0] + STUB / 2.0 + half;
    }
    if axis == 0 && k + 1 == last {
        high = pts[last + 1][0] - STUB / 2.0 - half;
    }
    let turns = [k.checked_sub(2), Some(k + 2).filter(|k| *k <= last)];
    for other in turns.into_iter().flatten().map(|k| pts[k][axis]) {
        if other > at {
            high = high.min((at + other) / 2.0 - half);
        } else {
            low = low.max((at + other) / 2.0 + half);
        }
    }
    let (mut wall, mut far_wall) = (f32::NEG_INFINITY, f32::INFINITY);
    for o in obs {
        let (near, far, from, to) = if axis == 0 { (o.l, o.r, o.t, o.b) } else { (o.t, o.b, o.l, o.r) };
        if to <= lo + 0.5 || from >= hi - 0.5 {
            continue;
        }
        if far <= at + 0.5 {
            wall = wall.max(far + half);
        } else if near >= at - 0.5 {
            far_wall = far_wall.min(near - half);
        }
    }
    let limits = |ease: f32| [low.max(wall - ease).min(at), high.min(far_wall + ease).max(at)];
    let edge = |k: usize| match k {
        1 if axis == 0 => plan.bundle.spans[0].max(half),
        _ if axis == 0 && k == last => plan.bundle.spans[1].max(half),
        _ => half,
    };
    let (first, second) = (edge(k), edge(k + 1));
    let (under, over) = if a[along] <= b[along] { (first, second) } else { (second, first) };
    Run {
        owners: vec![(index, k)],
        at,
        lo,
        hi,
        outer: [lo - under, hi + over],
        half,
        firm: limits(0.0),
        loose: limits(SQUEEZE),
        heads: vec![(a[along], pts[k - 1][axis] > at), (b[along], pts[k + 2][axis] > at)],
        space: BETWEEN * if half > 0.0 { plan.centre.gap.max(TRACK_GAP) } else { TRACK_GAP },
        fit: 1.0,
    }
}

fn untangled(group: &[usize], runs: &[Run]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::with_capacity(group.len());
    for &run in group {
        let mut cost: usize = out.iter().map(|q| runs[*q].crossings_before(&runs[run])).sum();
        let (mut best, mut place) = (cost, out.len());
        for spot in (0..out.len()).rev() {
            let other = &runs[out[spot]];
            cost = cost + runs[run].crossings_before(other) - other.crossings_before(&runs[run]);
            if cost < best {
                (best, place) = (cost, spot);
            }
        }
        out.insert(place, run);
    }
    out
}

fn in_order(runs: &mut Vec<Run>) {
    runs.sort_by(|p, q| p.at.total_cmp(&q.at).then(p.lo.total_cmp(&q.lo)).then(p.hi.total_cmp(&q.hi)));
    let loose: Vec<usize> = (0..runs.len()).filter(|i| !runs[*i].fixed()).collect();
    let mut rank: Vec<usize> = (0..runs.len()).collect();
    let close = |p: &usize, q: &usize| runs[*q].at - runs[*p].at <= runs[*p].room(&runs[*q], 1.0);
    let groups: Vec<&[usize]> = loose.chunk_by(close).collect();
    for group in groups {
        let order = untangled(group, runs);
        if order != group {
            let mean = group.iter().map(|i| runs[*i].at).sum::<f32>() / group.len() as f32;
            for (place, run) in order.into_iter().enumerate() {
                rank[run] = group[place];
                runs[run].at = mean.clamp(runs[run].firm[0], runs[run].firm[1]);
            }
        }
    }
    let mut keyed: Vec<(usize, Run)> = rank.into_iter().zip(runs.drain(..)).collect();
    keyed.sort_by_key(|(rank, _)| *rank);
    runs.extend(keyed.into_iter().map(|(_, run)| run));
}

struct Pair {
    below: usize,
    above: usize,
    lead: bool,
}

fn placed(block: &[usize], pairs: &[&Pair], runs: &[Run], (fit, leads): (f32, bool), x: &mut [f32]) -> bool {
    let limits = |i: usize| runs[i].limits(fit);
    let gap = |p: &Pair| runs[p.below].room(&runs[p.above], fit);
    let rising: Vec<(usize, usize, f32)> =
        pairs.iter().filter(|p| leads || !p.lead).map(|p| (p.below, p.above, gap(p))).collect();
    let mut falling = rising.clone();
    falling.sort_unstable_by_key(|(below, ..)| std::cmp::Reverse(*below));
    let up = |x: &mut [f32]| {
        block.iter().for_each(|i| x[*i] = x[*i].max(limits(*i)[0]));
        rising.iter().for_each(|&(below, above, gap)| x[above] = x[above].max(x[below] + gap));
    };
    let down = |x: &mut [f32]| {
        block.iter().for_each(|i| x[*i] = x[*i].min(limits(*i)[1]));
        falling.iter().for_each(|&(below, above, gap)| x[below] = x[below].min(x[above] - gap));
    };
    block.iter().for_each(|i| x[*i] = runs[*i].at);
    up(x);
    let right: Vec<f32> = block.iter().map(|i| x[*i]).collect();
    block.iter().for_each(|i| x[*i] = runs[*i].at);
    down(x);
    block.iter().zip(right).for_each(|(i, right)| x[*i] = (x[*i] + right) / 2.0);
    up(x);
    down(x);
    let inside = block.iter().all(|i| x[*i] >= limits(*i)[0] - SLACK);
    let fits = inside && rising.iter().all(|&(below, above, gap)| x[above] - x[below] >= gap - SLACK);
    block.iter().for_each(|i| x[*i] = x[*i].max(limits(*i)[0]));
    fits
}

fn settle(runs: &mut Vec<Run>) {
    in_order(runs);
    let count = runs.len();
    let near: Vec<Pair> = (0..count)
        .flat_map(|above| (0..above).map(move |below| (below, above)))
        .filter(|(p, q)| runs[*p].beside(&runs[*q]) && !(runs[*p].fixed() && runs[*q].fixed()))
        .map(|(below, above)| Pair { below, above, lead: runs[below].fixed() || runs[above].fixed() })
        .collect();
    let mut home: Vec<usize> = (0..count).collect();
    let mut at: Vec<f32> = runs.iter().map(|r| r.at).collect();
    let mut tried = vec![0usize; count];
    let mut fits = vec![1.0f32; count];
    loop {
        let mut grown = vec![false; count];
        for &Pair { below, above, .. } in &near {
            let gap = runs[below].room(&runs[above], fits[below].min(fits[above]));
            let (into, from) = (home[below].min(home[above]), home[below].max(home[above]));
            if into != from && at[above] - at[below] < gap - SLACK {
                home.iter_mut().filter(|h| **h == from).for_each(|h| *h = into);
                grown[into] = true;
            }
        }
        if !grown.contains(&true) {
            break;
        }
        let mut blocks: Vec<Vec<usize>> = vec![Vec::new(); count];
        let mut pairs: Vec<Vec<&Pair>> = vec![Vec::new(); count];
        (0..count).filter(|i| grown[home[*i]]).for_each(|i| blocks[home[i]].push(i));
        near.iter().filter(|p| grown[home[p.below]] && home[p.below] == home[p.above]).for_each(|p| pairs[home[p.below]].push(p));
        for (block, pairs) in blocks.iter().zip(&pairs).filter(|(block, _)| !block.is_empty()) {
            let start = block.iter().map(|i| tried[*i]).max().unwrap_or(0);
            let fitting = (start..TRIES.len()).find(|k| placed(block, pairs, runs, TRIES[*k], &mut at));
            for i in block {
                tried[*i] = fitting.unwrap_or(TRIES.len() - 1);
                fits[*i] = fitting.map_or(0.0, |k| TRIES[k].0);
            }
        }
    }
    for (i, run) in runs.iter_mut().enumerate() {
        (run.at, run.fit) = (at[i], fits[i]);
    }
}

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use super::board::Board;
use crate::gui::graph::types::WireId;

const CLEARANCE: f32 = 6.0;
const BEND_COST: f32 = 30.0;
const STUB: f32 = 16.0;
const LANE_GAP: f32 = 10.0;

pub type Pt = [f32; 2];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obstacle {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub base: Vec<Pt>,
    pub pts: Vec<Pt>,
    pub routed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Wire {
    pub id: WireId,
    pub source: u32,
    pub ends: [f32; 4],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Job {
    pub lanes: bool,
    pub wires: Vec<Wire>,
    pub obstacles: Vec<Obstacle>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Routes {
    pub paths: BTreeMap<WireId, Route>,
    pub lanes: HashMap<u32, f32>,
}

#[derive(Default)]
pub struct Router {
    known: Routes,
    obstacles: Vec<Obstacle>,
}

impl Route {
    pub fn joins(&self, [x1, y1, x2, y2]: [f32; 4]) -> bool {
        self.x1 == x1 && self.y1 == y1 && self.x2 == x2 && self.y2 == y2
    }

    pub fn stretched(&self, [x1, y1, x2, y2]: [f32; 4]) -> Option<Vec<Pt>> {
        let n = self.pts.len();
        if !self.routed || n < 4 {
            return None;
        }
        let mut pts = self.pts.clone();
        pts[0] = [x1, y1];
        pts[1][1] = y1;
        pts[n - 2][1] = y2;
        pts[n - 1] = [x2, y2];
        Some(pts)
    }
}

impl Routes {
    fn lasting(&self) -> impl Iterator<Item = (&WireId, &Route)> {
        self.paths.iter().filter(|(id, _)| !matches!(id, WireId::Drag(_)))
    }

    pub fn same_for_lasting_wires(&self, other: &Self) -> bool {
        self.lanes == other.lanes && self.lasting().eq(other.lasting())
    }
}

impl Router {
    pub fn answer(&mut self, job: Job) -> Option<Routes> {
        let Job { lanes, wires, obstacles } = job;
        let fresh: Vec<Obstacle> = obstacles.iter().filter(|o| !self.obstacles.contains(o)).copied().collect();
        let mut routes = Routes { lanes: if lanes { wire_lanes(&wires) } else { HashMap::new() }, ..Routes::default() };
        let mut links = Vec::new();
        for Wire { id, ends: [x1, y1, x2, y2], .. } in wires {
            let lane = match &id {
                WireId::Link(link) => routes.lanes.get(link).copied().unwrap_or(0.0),
                _ => 0.0,
            };
            let Some(route) = plan_ortho(x1, y1, x2, y2, lane, &obstacles, self.known.paths.get(&id), &fresh) else {
                continue;
            };
            if lanes && route.routed && matches!(id, WireId::Link(_)) {
                links.push((id, route));
            } else {
                routes.paths.insert(id, route);
            }
        }
        let (ids, mut around): (Vec<WireId>, Vec<Route>) = links.into_iter().unzip();
        nudge_routes(&mut around, &obstacles);
        routes.paths.extend(ids.into_iter().zip(around));
        self.obstacles = obstacles;
        if routes == self.known {
            return None;
        }
        self.known = routes.clone();
        Some(routes)
    }
}

impl Board {
    pub fn wire_obstacles(&self) -> Vec<Obstacle> {
        let shown = self.nodes.iter().filter(|n| !self.is_hidden_key(n.layout_key.as_deref()));
        shown
            .filter_map(|n| {
                let p = self.node_positions.get(&n.id)?;
                let extra = if n.kind == "Subgraph" { 4.0 } else { 0.0 };
                Some(Obstacle {
                    l: p.x - CLEARANCE,
                    t: p.y - CLEARANCE,
                    r: p.x + self.get_node_width(n.id) + extra + CLEARANCE,
                    b: p.y + self.calculate_node_height(n) + extra + CLEARANCE,
                })
            })
            .collect()
    }
}

fn wire_lanes(wires: &[Wire]) -> HashMap<u32, f32> {
    let mut lanes = HashMap::new();
    let mut index: HashMap<(u32, i64), usize> = HashMap::new();
    let mut list: Vec<LaneEntity> = Vec::new();
    for Wire { id, source, ends: [x1, y1, x2, y2] } in wires {
        let WireId::Link(link) = id else {
            continue;
        };
        if x2 - x1 < 2.0 * STUB || (y2 - y1).abs() < 0.5 {
            continue;
        }
        let mid = (x1 + x2) / 2.0;
        let slot = *index.entry((*source, js_round(mid) as i64)).or_insert_with(|| {
            list.push(LaneEntity { mid, y1: *y1, lo: *y1, hi: *y1, sum_dy: 0.0, room: f32::INFINITY, links: Vec::new() });
            list.len() - 1
        });
        let e = &mut list[slot];
        e.lo = e.lo.min(*y2);
        e.hi = e.hi.max(*y2);
        e.sum_dy += y2 - y1;
        e.room = e.room.min(x2 - x1 - 2.0 * STUB);
        e.links.push(*link);
    }
    list.sort_by(|p, q| p.mid.total_cmp(&q.mid).then(p.lo.total_cmp(&q.lo)));
    let mut i = 0;
    while i < list.len() {
        let mut j = i + 1;
        while j < list.len() && list[j].mid - list[j - 1].mid <= LANE_GAP * 1.5 {
            j += 1;
        }
        let mut group: Vec<&LaneEntity> = list[i..j].iter().collect();
        assign_lane_group(&mut group, &mut lanes);
        i = j;
    }
    lanes
}

pub fn samples(pts: &[Pt], step: f32) -> Vec<Pt> {
    let mut out = vec![pts[0]];
    for w in pts.windows(2) {
        let [ax, ay] = w[0];
        let (dx, dy) = (w[1][0] - ax, w[1][1] - ay);
        let n = (dx.hypot(dy) / step).ceil().max(1.0) as usize;
        out.extend((1..=n).map(|k| k as f32 / n as f32).map(|f| [ax + dx * f, ay + dy * f]));
    }
    out
}

pub fn ortho_points(x1: f32, y1: f32, x2: f32, y2: f32, lane: f32) -> Vec<Pt> {
    let stub = STUB;
    if x2 - x1 >= 2.0 * stub {
        if (y2 - y1).abs() < 0.5 {
            return vec![[x1, y1], [x2, y2]];
        }
        let mid = (x1 + stub).max((x2 - stub).min((x1 + x2) / 2.0 + lane));
        return vec![[x1, y1], [mid, y1], [mid, y2], [x2, y2]];
    }
    let ym = if (y2 - y1).abs() < 4.0 * stub {
        y1.max(y2) + 3.0 * stub + lane
    } else {
        (y1 + y2) / 2.0 + lane
    };
    let a = x1 + stub;
    let b = x2 - stub;
    vec![[x1, y1], [a, y1], [a, ym], [b, ym], [b, y2], [x2, y2]]
}

fn segment_blocked(ax: f32, ay: f32, bx: f32, by: f32, obs: &[Obstacle], shrink: f32) -> bool {
    let (l, r, t, b) = (ax.min(bx), ax.max(bx), ay.min(by), ay.max(by));
    let e = 0.5 + shrink;
    obs.iter()
        .any(|o| r > o.l + e && l < o.r - e && b > o.t + e && t < o.b - e)
}

fn path_blocked(pts: &[Pt], x1: f32, x2: f32, obs: &[Obstacle]) -> bool {
    let n = pts.len();
    for i in 1..n {
        let ax = if i == 1 { pts[0][0].max(x1 + STUB) } else { pts[i - 1][0] };
        let bx = if i == n - 1 { pts[n - 1][0].min(x2 - STUB) } else { pts[i][0] };
        if segment_blocked(ax, pts[i - 1][1], bx, pts[i][1], obs, 0.0) {
            return true;
        }
    }
    false
}

fn unique_sorted(mut vals: Vec<f32>) -> Vec<f32> {
    vals.sort_by(|p, q| p.total_cmp(q));
    let mut out: Vec<f32> = Vec::new();
    for v in vals {
        if out.last().is_none_or(|last| v - last > 0.5) {
            out.push(v);
        }
    }
    let mut with_mids = Vec::with_capacity(out.len() * 2);
    for k in 0..out.len() {
        if k > 0 && out[k] - out[k - 1] > 2.0 * LANE_GAP {
            with_mids.push((out[k] + out[k - 1]) / 2.0);
        }
        with_mids.push(out[k]);
    }
    with_mids
}

fn nearest_index(arr: &[f32], v: f32) -> usize {
    let mut best = 0;
    for i in 1..arr.len() {
        if (arr[i] - v).abs() < (arr[best] - v).abs() {
            best = i;
        }
    }
    best
}

fn inside_obstacle(obs: &[Obstacle], x: f32, y: f32) -> bool {
    let e = 0.5;
    obs.iter()
        .any(|r| x > r.l + e && x < r.r - e && y > r.t + e && y < r.b - e)
}

fn middles(places: &[f32]) -> Vec<f32> {
    places.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect()
}

fn within(places: &[f32], low: f32, high: f32) -> Range<usize> {
    let e = 0.5;
    let start = places.partition_point(|v| *v <= low + e);
    start..places.partition_point(|v| *v < high - e).max(start)
}

fn mark(cells: &mut [bool], width: usize, columns: &Range<usize>, rows: &Range<usize>, value: bool) {
    for row in rows.clone() {
        cells[row * width..][columns.clone()].fill(value);
    }
}

fn grid_route(sx: f32, sy: f32, ex: f32, ey: f32, obs: &[Obstacle]) -> Option<Vec<Pt>> {
    let mut xs = vec![sx, ex];
    let mut ys = vec![sy, ey];
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (sx.min(ex), sx.max(ex), sy.min(ey), sy.max(ey));
    for o in obs {
        xs.push(o.l);
        xs.push(o.r);
        ys.push(o.t);
        ys.push(o.b);
        min_x = min_x.min(o.l);
        max_x = max_x.max(o.r);
        min_y = min_y.min(o.t);
        max_y = max_y.max(o.b);
    }
    xs.push(min_x - 3.0 * LANE_GAP);
    xs.push(max_x + 3.0 * LANE_GAP);
    ys.push(min_y - 3.0 * LANE_GAP);
    ys.push(max_y + 3.0 * LANE_GAP);
    let xs = unique_sorted(xs);
    let ys = unique_sorted(ys);
    let (nx, ny) = (xs.len(), ys.len());
    let (si, sj) = (nearest_index(&xs, sx), nearest_index(&ys, sy));
    let (gi, gj) = (nearest_index(&xs, ex), nearest_index(&ys, ey));
    if inside_obstacle(obs, xs[si], ys[sj]) || inside_obstacle(obs, xs[gi], ys[gj]) {
        return None;
    }
    if si == gi && sj == gj {
        return Some(vec![[sx, sy], [ex, ey]]);
    }
    let cells = nx * ny;
    let mut blocked = vec![false; cells];
    let mut h_ok = vec![false; cells];
    let mut v_ok = vec![false; cells];
    for line in h_ok.chunks_mut(nx) {
        line[..nx - 1].fill(true);
    }
    v_ok[..cells - nx].fill(true);
    let (mid_xs, mid_ys) = (middles(&xs), middles(&ys));
    for o in obs {
        let (columns, rows) = (within(&xs, o.l, o.r), within(&ys, o.t, o.b));
        mark(&mut blocked, nx, &columns, &rows, true);
        mark(&mut h_ok, nx, &within(&mid_xs, o.l, o.r), &rows, false);
        mark(&mut v_ok, nx, &columns, &within(&mid_ys, o.t, o.b), false);
    }
    let mut prev = vec![-1i64; cells * 4];
    let grid = Grid { xs: &xs, ys: &ys, blocked: &blocked, h_ok: &h_ok, v_ok: &v_ok };
    let found = search_grid(&grid, (si, sj), (gi, gj), ex, ey, &mut prev)?;
    let mut path = Vec::new();
    let mut cur = found as i64;
    while cur >= 0 {
        let cc = (cur >> 2) as usize;
        let pj = cc / nx;
        path.push([xs[cc - pj * nx], ys[pj]]);
        cur = prev[cur as usize];
    }
    path.reverse();
    path[0] = [sx, sy];
    let last = path.len() - 1;
    path[last] = [ex, ey];
    Some(path)
}

struct Grid<'a> {
    xs: &'a [f32],
    ys: &'a [f32],
    blocked: &'a [bool],
    h_ok: &'a [bool],
    v_ok: &'a [bool],
}

#[derive(Clone, Copy)]
struct HeapItem {
    f: f32,
    g: f32,
    state: usize,
    goal: bool,
}

fn heap_push(heap: &mut Vec<HeapItem>, item: HeapItem) {
    heap.push(item);
    let mut c = heap.len() - 1;
    while c > 0 {
        let p = (c - 1) >> 1;
        if heap[p].f <= item.f {
            break;
        }
        heap[c] = heap[p];
        c = p;
    }
    heap[c] = item;
}

fn heap_pop(heap: &mut Vec<HeapItem>) -> Option<HeapItem> {
    let top = *heap.first()?;
    let last = heap.pop()?;
    if !heap.is_empty() {
        let mut c = 0;
        loop {
            let l = 2 * c + 1;
            let r = l + 1;
            let mut m = c;
            let fm = |m: usize, heap: &Vec<HeapItem>| if m == c { last.f } else { heap[m].f };
            if l < heap.len() && heap[l].f < fm(m, heap) {
                m = l;
            }
            if r < heap.len() && heap[r].f < fm(m, heap) {
                m = r;
            }
            if m == c {
                break;
            }
            heap[c] = heap[m];
            c = m;
        }
        heap[c] = last;
    }
    Some(top)
}

fn search_grid(
    grid: &Grid,
    start: (usize, usize),
    goal: (usize, usize),
    ex: f32,
    ey: f32,
    prev: &mut [i64],
) -> Option<usize> {
    let (xs, ys) = (grid.xs, grid.ys);
    let nx = xs.len();
    let ny = ys.len();
    let cells = nx * ny;
    let dist_to = |i: usize, j: usize| (xs[i] - ex).abs() + (ys[j] - ey).abs();
    let mut dist = vec![f32::INFINITY; cells * 4];
    let mut heap: Vec<HeapItem> = Vec::new();
    let s = (start.1 * nx + start.0) * 4;
    dist[s] = 0.0;
    heap_push(&mut heap, HeapItem { f: dist_to(start.0, start.1), g: 0.0, state: s, goal: false });
    while let Some(it) = heap_pop(&mut heap) {
        if it.goal {
            return Some(it.state);
        }
        let st = it.state;
        if it.g > dist[st] {
            continue;
        }
        let cell = st >> 2;
        let d = st & 3;
        let cj = cell / nx;
        let ci = cell - cj * nx;
        for nd in 0..4usize {
            if nd == ((d + 2) & 3) {
                continue;
            }
            let (mut ni, mut nj) = (ci, cj);
            let len = if nd == 0 && ci + 1 < nx && grid.h_ok[cell] {
                ni = ci + 1;
                xs[ni] - xs[ci]
            } else if nd == 2 && ci > 0 && grid.h_ok[cell - 1] {
                ni = ci - 1;
                xs[ci] - xs[ni]
            } else if nd == 1 && cj + 1 < ny && grid.v_ok[cell] {
                nj = cj + 1;
                ys[nj] - ys[cj]
            } else if nd == 3 && cj > 0 && grid.v_ok[cell - nx] {
                nj = cj - 1;
                ys[cj] - ys[nj]
            } else {
                continue;
            };
            let ncell = nj * nx + ni;
            if grid.blocked[ncell] {
                continue;
            }
            let ng = it.g + len + if nd != d { BEND_COST } else { 0.0 };
            let nst = ncell * 4 + nd;
            if ng < dist[nst] {
                dist[nst] = ng;
                prev[nst] = st as i64;
                if ni == goal.0 && nj == goal.1 {
                    let f = ng + if nd != 0 { BEND_COST } else { 0.0 };
                    heap_push(&mut heap, HeapItem { f, g: ng, state: nst, goal: true });
                } else {
                    heap_push(&mut heap, HeapItem { f: ng + dist_to(ni, nj), g: ng, state: nst, goal: false });
                }
            }
        }
    }
    None
}

fn simplify_ortho(pts: &[Pt]) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(pts.len());
    for &p in pts {
        if let Some(last) = out.last()
            && (last[0] - p[0]).abs() < 0.01
            && (last[1] - p[1]).abs() < 0.01
        {
            continue;
        }
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            if ((a[0] - b[0]).abs() < 0.01 && (b[0] - p[0]).abs() < 0.01)
                || ((a[1] - b[1]).abs() < 0.01 && (b[1] - p[1]).abs() < 0.01)
            {
                let n = out.len() - 1;
                out[n] = p;
                continue;
            }
        }
        out.push(p);
    }
    out
}

fn with_ends(x1: f32, y1: f32, mid: Vec<Pt>, x2: f32, y2: f32) -> Vec<Pt> {
    let mut all = Vec::with_capacity(mid.len() + 2);
    all.push([x1, y1]);
    all.extend(mid);
    all.push([x2, y2]);
    simplify_ortho(&all)
}

fn route_ortho(x1: f32, y1: f32, x2: f32, y2: f32, obs: &[Obstacle]) -> Option<Vec<Pt>> {
    let sx = x1 + STUB;
    let ex = x2 - STUB;
    let pad = 160.0;
    let (bx0, bx1) = (sx.min(ex) - pad, sx.max(ex) + pad);
    let (by0, by1) = (y1.min(y2) - pad, y1.max(y2) + pad);
    let local: Vec<Obstacle> = obs
        .iter()
        .filter(|o| o.r > bx0 && o.l < bx1 && o.b > by0 && o.t < by1)
        .copied()
        .collect();
    let mut full = grid_route(sx, y1, ex, y2, &local).map(|mid| with_ends(x1, y1, mid, x2, y2));
    let bad = full.as_ref().is_none_or(|f| path_blocked(f, x1, x2, obs));
    if bad && local.len() < obs.len() {
        full = grid_route(sx, y1, ex, y2, obs).map(|mid| with_ends(x1, y1, mid, x2, y2));
    }
    full
}

#[allow(clippy::too_many_arguments)]
fn plan_ortho(
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    lane: f32,
    obs: &[Obstacle],
    prev: Option<&Route>,
    fresh: &[Obstacle],
) -> Option<Route> {
    let simple = ortho_points(x1, y1, x2, y2, lane);
    let known = prev.is_some_and(|p| !p.routed && p.pts == simple && p.x1 == x1 && p.x2 == x2);
    if !path_blocked(&simple, x1, x2, if known { fresh } else { obs }) {
        return Some(Route { x1, y1, x2, y2, base: Vec::new(), pts: simple, routed: false });
    }
    let base = match prev {
        Some(p)
            if p.routed
                && p.x1 == x1
                && p.y1 == y1
                && p.x2 == x2
                && p.y2 == y2
                && !path_blocked(&p.base, x1, x2, fresh) =>
        {
            p.base.clone()
        }
        _ => route_ortho(x1, y1, x2, y2, obs)?,
    };
    Some(Route { x1, y1, x2, y2, pts: base.clone(), base, routed: true })
}

struct Seg {
    route: usize,
    k: usize,
    vertical: bool,
    lo: f32,
    hi: f32,
}

fn nudge_routes(routes: &mut [Route], obs: &[Obstacle]) {
    let mut order: Vec<(bool, i64)> = Vec::new();
    let mut groups: HashMap<(bool, i64), Vec<Seg>> = HashMap::new();
    for (ri, route) in routes.iter().enumerate() {
        let pts = &route.pts;
        let mut k = 1;
        while pts.len() >= 3 && k < pts.len() - 2 {
            let a = pts[k];
            let b = pts[k + 1];
            let vertical = (a[0] - b[0]).abs() < 0.01;
            let key = (vertical, js_round(if vertical { a[0] } else { a[1] }) as i64);
            let (lo, hi) = if vertical {
                (a[1].min(b[1]), a[1].max(b[1]))
            } else {
                (a[0].min(b[0]), a[0].max(b[0]))
            };
            let group = groups.entry(key).or_default();
            if group.is_empty() {
                order.push(key);
            }
            group.push(Seg { route: ri, k, vertical, lo, hi });
            k += 1;
        }
    }
    for key in order {
        let Some(mut segs) = groups.remove(&key) else {
            continue;
        };
        if segs.len() < 2 {
            continue;
        }
        segs.sort_by(|p, q| p.lo.total_cmp(&q.lo));
        let mut i = 0;
        while i < segs.len() {
            let mut reach = segs[i].hi;
            let mut j = i + 1;
            while j < segs.len() && segs[j].lo <= reach + 1.0 {
                reach = reach.max(segs[j].hi);
                j += 1;
            }
            let count = j - i;
            if count > 1 {
                for c in 0..count {
                    let offset = (c as f32 - (count as f32 - 1.0) / 2.0) * LANE_GAP;
                    let seg = &segs[i + c];
                    shift_segment(&mut routes[seg.route].pts, seg.k, seg.vertical, offset, obs);
                }
            }
            i = j;
        }
    }
}

pub fn js_round(v: f32) -> f32 {
    (v + 0.5).floor()
}

fn shift_segment(pts: &mut [Pt], k: usize, vertical: bool, offset: f32, obs: &[Obstacle]) {
    if offset == 0.0 {
        return;
    }
    let axis = if vertical { 0 } else { 1 };
    let n = pts.len();
    let saved = [pts[k][axis], pts[k + 1][axis]];
    pts[k][axis] += offset;
    pts[k + 1][axis] += offset;
    let mut bad = pts[1][0] < pts[0][0] + STUB / 2.0 || pts[n - 2][0] > pts[n - 1][0] - STUB / 2.0;
    let mut s = k.max(1);
    while !bad && s <= (n - 1).min(k + 2) {
        let ax = if s == 1 { pts[0][0] + STUB } else { pts[s - 1][0] };
        let bx = if s == n - 1 { pts[n - 1][0] - STUB } else { pts[s][0] };
        if segment_blocked(ax, pts[s - 1][1], bx, pts[s][1], obs, CLEARANCE - 2.0) {
            bad = true;
        }
        s += 1;
    }
    if bad {
        pts[k][axis] = saved[0];
        pts[k + 1][axis] = saved[1];
    }
}

struct LaneEntity {
    mid: f32,
    y1: f32,
    lo: f32,
    hi: f32,
    sum_dy: f32,
    room: f32,
    links: Vec<u32>,
}

fn assign_lane_group(group: &mut [&LaneEntity], lanes: &mut HashMap<u32, f32>) {
    group.sort_by(|p, q| p.lo.total_cmp(&q.lo));
    let mut k = 0;
    while k < group.len() {
        let mut reach = group[k].hi;
        let mut m = k + 1;
        while m < group.len() && group[m].lo <= reach + LANE_GAP {
            reach = reach.max(group[m].hi);
            m += 1;
        }
        let mut comp: Vec<&LaneEntity> = group[k..m].to_vec();
        comp.sort_by(|p, q| {
            let pd = p.sum_dy >= 0.0;
            let qd = q.sum_dy >= 0.0;
            if pd != qd {
                return if pd { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
            }
            if pd { q.y1.total_cmp(&p.y1) } else { p.y1.total_cmp(&q.y1) }
        });
        let room = comp.iter().map(|e| e.room).fold(f32::INFINITY, f32::min);
        let gap = if comp.len() > 1 {
            LANE_GAP.min(room / (comp.len() as f32 - 1.0))
        } else {
            0.0
        };
        for (c, e) in comp.iter().enumerate() {
            let offset = (c as f32 - (comp.len() as f32 - 1.0) / 2.0) * gap;
            for &l in &e.links {
                lanes.insert(l, offset);
            }
        }
        k = m;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ortho_points_take_the_short_dogleg_when_there_is_room() {
        assert_eq!(ortho_points(0.0, 0.0, 100.0, 0.0, 0.0), vec![[0.0, 0.0], [100.0, 0.0]]);
        let pts = ortho_points(0.0, 0.0, 100.0, 50.0, 0.0);
        assert_eq!(pts, vec![[0.0, 0.0], [50.0, 0.0], [50.0, 50.0], [100.0, 50.0]]);
        let back = ortho_points(100.0, 0.0, 0.0, 10.0, 0.0);
        assert_eq!(back.len(), 6);
        assert_eq!(back[2][1], 10.0 + 48.0);
    }

    #[test]
    fn grid_route_goes_around_an_obstacle() {
        let obs = [Obstacle { l: 40.0, t: -40.0, r: 60.0, b: 40.0 }];
        let path = grid_route(0.0, 0.0, 100.0, 0.0, &obs).expect("route");
        assert_eq!(path.first(), Some(&[0.0, 0.0]));
        assert_eq!(path.last(), Some(&[100.0, 0.0]));
        for w in path.windows(2) {
            assert!(!segment_blocked(w[0][0], w[0][1], w[1][0], w[1][1], &obs, 0.0));
        }
    }

    #[test]
    fn marked_cells_are_the_ones_inside_an_obstacle() {
        let mut seed = 7u32;
        let mut next = |most: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            ((seed >> 16) % most) as f32 / 2.0
        };
        for _ in 0..200 {
            let obs: Vec<Obstacle> = (0..6)
                .map(|_| (next(400), next(400), next(120), next(120)))
                .map(|(l, t, w, h)| Obstacle { l, t, r: l + w, b: t + h })
                .collect();
            let xs = unique_sorted(obs.iter().flat_map(|o| [o.l, o.r]).chain([next(400)]).collect());
            let ys = unique_sorted(obs.iter().flat_map(|o| [o.t, o.b]).chain([next(400)]).collect());
            let mut cells = vec![false; xs.len() * ys.len()];
            for o in &obs {
                mark(&mut cells, xs.len(), &within(&xs, o.l, o.r), &within(&ys, o.t, o.b), true);
            }
            for (i, marked) in cells.iter().enumerate() {
                assert_eq!(*marked, inside_obstacle(&obs, xs[i % xs.len()], ys[i / xs.len()]));
            }
        }
    }

    #[test]
    fn checking_only_moved_cards_gives_the_same_routes() {
        let mut seed = 3u32;
        let mut next = |most: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            ((seed >> 16) % most) as f32
        };
        let card = |l: f32, t: f32| Obstacle { l, t, r: l + 90.0, b: t + 60.0 };
        let mut obs: Vec<Obstacle> = (0..14).map(|_| card(next(900), next(700))).collect();
        let ends: Vec<[f32; 4]> = (0..30).map(|_| [next(900), next(700), next(900), next(700)]).collect();
        let mut known: Vec<Option<Route>> = vec![None; ends.len()];
        let mut routed = 0;
        for step in 0..80 {
            let old = obs.clone();
            if step > 0 {
                obs[next(14) as usize] = card(next(900), next(700));
            }
            let fresh: Vec<Obstacle> = obs.iter().filter(|o| !old.contains(o)).copied().collect();
            for (prev, [x1, y1, x2, y2]) in known.iter_mut().zip(&ends) {
                let quick = plan_ortho(*x1, *y1, *x2, *y2, 0.0, &obs, prev.as_ref(), &fresh);
                let full = plan_ortho(*x1, *y1, *x2, *y2, 0.0, &obs, prev.as_ref(), &obs);
                assert_eq!(quick, full, "step {step}");
                routed += usize::from(full.as_ref().is_some_and(|r| r.routed));
                *prev = full;
            }
        }
        assert!(routed > 200, "{routed}");
    }

    #[test]
    fn simplify_merges_collinear_points() {
        let pts = [[0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [10.0, 0.0], [10.0, 5.0]];
        assert_eq!(simplify_ortho(&pts), vec![[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]]);
    }

    #[test]
    fn unique_sorted_adds_midpoints_between_far_values() {
        assert_eq!(unique_sorted(vec![30.0, 0.0, 0.2, 5.0]), vec![0.0, 5.0, 17.5, 30.0]);
    }

    fn link(id: u32, ends: [f32; 4]) -> Wire {
        Wire { id: WireId::Link(id), source: id, ends }
    }

    #[test]
    fn an_answer_is_given_only_when_a_wire_changes() {
        let mut router = Router::default();
        let card = Obstacle { l: 80.0, t: -40.0, r: 160.0, b: 60.0 };
        let job = Job { lanes: true, wires: vec![link(1, [0.0, 0.0, 300.0, 10.0])], obstacles: vec![card] };
        let routes = router.answer(job.clone()).expect("a first answer");
        assert!(routes.paths[&WireId::Link(1)].routed);
        assert_eq!(router.answer(job.clone()), None);
        let away = Obstacle { t: 400.0, b: 500.0, ..card };
        let routes = router.answer(Job { obstacles: vec![away], ..job }).expect("the card is out of the way");
        assert!(!routes.paths[&WireId::Link(1)].routed);
    }

    #[test]
    fn a_stretched_route_still_ends_at_both_cards() {
        let mut router = Router::default();
        let card = Obstacle { l: 80.0, t: -40.0, r: 160.0, b: 60.0 };
        let job = Job { lanes: false, wires: vec![link(1, [0.0, 0.0, 300.0, 10.0])], obstacles: vec![card] };
        let route = router.answer(job).unwrap().paths.remove(&WireId::Link(1)).unwrap();
        let pts = route.stretched([5.0, 7.0, 310.0, 22.0]).expect("it goes around the card");
        assert_eq!((pts[0], pts[pts.len() - 1]), ([5.0, 7.0], [310.0, 22.0]));
        assert!(pts.windows(2).all(|p| p[0][0] == p[1][0] || p[0][1] == p[1][1]));
        assert!(!route.joins([5.0, 7.0, 310.0, 22.0]));
    }
}

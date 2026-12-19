use std::collections::{BTreeMap, HashMap};

use iced::widget::canvas::path::Builder;
use iced::widget::canvas::{Frame, Path, Stroke, gradient, stroke};
use iced::{Color, Point};

use super::types::{PortPos, WireId};
use super::GraphView;

pub const WIRE_CLEARANCE: f32 = 6.0;
pub const WIRE_BEND_COST: f32 = 30.0;
pub const WIRE_STUB: f32 = 16.0;
pub const WIRE_CORNER: f32 = 8.0;
pub const WIRE_LANE_GAP: f32 = 10.0;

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WireBounds {
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
}

#[derive(Debug, Clone, Copy)]
pub enum WirePaint {
    Solid(Color),
    Gradient(Color, Color),
}

impl From<Color> for WirePaint {
    fn from(c: Color) -> Self {
        WirePaint::Solid(c)
    }
}

pub fn bezier_ctrl(x1: f32, x2: f32) -> f32 {
    ((x2 - x1).abs() / 2.0).clamp(32.0, 200.0)
}

pub fn ortho_points(x1: f32, y1: f32, x2: f32, y2: f32, lane: f32) -> Vec<Pt> {
    let stub = WIRE_STUB;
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

pub fn segment_blocked(ax: f32, ay: f32, bx: f32, by: f32, obs: &[Obstacle], shrink: f32) -> bool {
    let (l, r, t, b) = (ax.min(bx), ax.max(bx), ay.min(by), ay.max(by));
    let e = 0.5 + shrink;
    obs.iter()
        .any(|o| r > o.l + e && l < o.r - e && b > o.t + e && t < o.b - e)
}

pub fn path_blocked(pts: &[Pt], x1: f32, x2: f32, obs: &[Obstacle]) -> bool {
    let n = pts.len();
    for i in 1..n {
        let ax = if i == 1 { pts[0][0].max(x1 + WIRE_STUB) } else { pts[i - 1][0] };
        let bx = if i == n - 1 { pts[n - 1][0].min(x2 - WIRE_STUB) } else { pts[i][0] };
        if segment_blocked(ax, pts[i - 1][1], bx, pts[i][1], obs, 0.0) {
            return true;
        }
    }
    false
}

pub fn unique_sorted(mut vals: Vec<f32>) -> Vec<f32> {
    vals.sort_by(|p, q| p.total_cmp(q));
    let mut out: Vec<f32> = Vec::new();
    for v in vals {
        if out.last().is_none_or(|last| v - last > 0.5) {
            out.push(v);
        }
    }
    let mut with_mids = Vec::with_capacity(out.len() * 2);
    for k in 0..out.len() {
        if k > 0 && out[k] - out[k - 1] > 2.0 * WIRE_LANE_GAP {
            with_mids.push((out[k] + out[k - 1]) / 2.0);
        }
        with_mids.push(out[k]);
    }
    with_mids
}

pub fn nearest_index(arr: &[f32], v: f32) -> usize {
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

pub fn grid_route(sx: f32, sy: f32, ex: f32, ey: f32, obs: &[Obstacle]) -> Option<Vec<Pt>> {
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
    xs.push(min_x - 3.0 * WIRE_LANE_GAP);
    xs.push(max_x + 3.0 * WIRE_LANE_GAP);
    ys.push(min_y - 3.0 * WIRE_LANE_GAP);
    ys.push(max_y + 3.0 * WIRE_LANE_GAP);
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
    for j in 0..ny {
        for i in 0..nx {
            let id = j * nx + i;
            blocked[id] = inside_obstacle(obs, xs[i], ys[j]);
            if i + 1 < nx {
                h_ok[id] = !inside_obstacle(obs, (xs[i] + xs[i + 1]) / 2.0, ys[j]);
            }
            if j + 1 < ny {
                v_ok[id] = !inside_obstacle(obs, xs[i], (ys[j] + ys[j + 1]) / 2.0);
            }
        }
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
            let ng = it.g + len + if nd != d { WIRE_BEND_COST } else { 0.0 };
            let nst = ncell * 4 + nd;
            if ng < dist[nst] {
                dist[nst] = ng;
                prev[nst] = st as i64;
                if ni == goal.0 && nj == goal.1 {
                    let f = ng + if nd != 0 { WIRE_BEND_COST } else { 0.0 };
                    heap_push(&mut heap, HeapItem { f, g: ng, state: nst, goal: true });
                } else {
                    heap_push(&mut heap, HeapItem { f: ng + dist_to(ni, nj), g: ng, state: nst, goal: false });
                }
            }
        }
    }
    None
}

pub fn simplify_ortho(pts: &[Pt]) -> Vec<Pt> {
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

pub fn route_ortho(x1: f32, y1: f32, x2: f32, y2: f32, obs: &[Obstacle]) -> Option<Vec<Pt>> {
    let sx = x1 + WIRE_STUB;
    let ex = x2 - WIRE_STUB;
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

pub fn plan_ortho(
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    lane: f32,
    obs: &[Obstacle],
    prev: Option<&Route>,
) -> Option<Route> {
    let simple = ortho_points(x1, y1, x2, y2, lane);
    if !path_blocked(&simple, x1, x2, obs) {
        return Some(Route { x1, y1, x2, y2, base: Vec::new(), pts: simple, routed: false });
    }
    let base = match prev {
        Some(p)
            if p.routed
                && p.x1 == x1
                && p.y1 == y1
                && p.x2 == x2
                && p.y2 == y2
                && !path_blocked(&p.base, x1, x2, obs) =>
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

pub fn nudge_routes(routes: &mut [Route], obs: &[Obstacle]) {
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<Seg>> = HashMap::new();
    for (ri, route) in routes.iter().enumerate() {
        let pts = &route.pts;
        let mut k = 1;
        while pts.len() >= 3 && k < pts.len() - 2 {
            let a = pts[k];
            let b = pts[k + 1];
            let vertical = (a[0] - b[0]).abs() < 0.01;
            let key = format!(
                "{}{}",
                if vertical { "v" } else { "h" },
                js_round(if vertical { a[0] } else { a[1] })
            );
            let (lo, hi) = if vertical {
                (a[1].min(b[1]), a[1].max(b[1]))
            } else {
                (a[0].min(b[0]), a[0].max(b[0]))
            };
            if !groups.contains_key(&key) {
                order.push(key.clone());
            }
            groups.entry(key).or_default().push(Seg { route: ri, k, vertical, lo, hi });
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
                    let offset = (c as f32 - (count as f32 - 1.0) / 2.0) * WIRE_LANE_GAP;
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

pub fn shift_segment(pts: &mut [Pt], k: usize, vertical: bool, offset: f32, obs: &[Obstacle]) {
    if offset == 0.0 {
        return;
    }
    let axis = if vertical { 0 } else { 1 };
    let n = pts.len();
    let saved = [pts[k][axis], pts[k + 1][axis]];
    pts[k][axis] += offset;
    pts[k + 1][axis] += offset;
    let mut bad = pts[1][0] < pts[0][0] + WIRE_STUB / 2.0 || pts[n - 2][0] > pts[n - 1][0] - WIRE_STUB / 2.0;
    let mut s = k.max(1);
    while !bad && s <= (n - 1).min(k + 2) {
        let ax = if s == 1 { pts[0][0] + WIRE_STUB } else { pts[s - 1][0] };
        let bx = if s == n - 1 { pts[n - 1][0] - WIRE_STUB } else { pts[s][0] };
        if segment_blocked(ax, pts[s - 1][1], bx, pts[s][1], obs, WIRE_CLEARANCE - 2.0) {
            bad = true;
        }
        s += 1;
    }
    if bad {
        pts[k][axis] = saved[0];
        pts[k + 1][axis] = saved[1];
    }
}

pub struct LaneEntity {
    mid: f32,
    y1: f32,
    lo: f32,
    hi: f32,
    sum_dy: f32,
    room: f32,
    links: Vec<u32>,
}

pub fn assign_lane_group(group: &mut [&LaneEntity], lanes: &mut HashMap<u32, f32>) {
    group.sort_by(|p, q| p.lo.total_cmp(&q.lo));
    let mut k = 0;
    while k < group.len() {
        let mut reach = group[k].hi;
        let mut m = k + 1;
        while m < group.len() && group[m].lo <= reach + WIRE_LANE_GAP {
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
            WIRE_LANE_GAP.min(room / (comp.len() as f32 - 1.0))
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

impl GraphView {
    pub fn is_ortho_wire(&self) -> bool {
        self.wire_style == "stepped" || self.wire_style == "circuit"
    }

    pub fn wire_lane(&self, wid: Option<&WireId>) -> f32 {
        if self.wire_style != "circuit" {
            return 0.0;
        }
        match wid {
            Some(WireId::Link(id)) => self.wire_lanes.get(id).copied().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    pub fn wire_path_points(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>) -> Vec<Pt> {
        if let Some(r) = wid.and_then(|w| self.wire_routes.get(w))
            && r.x1 == x1
            && r.y1 == y1
            && r.x2 == x2
            && r.y2 == y2
        {
            return r.pts.clone();
        }
        ortho_points(x1, y1, x2, y2, self.wire_lane(wid))
    }

    pub fn wire_obstacles(&self) -> Vec<Obstacle> {
        let m = WIRE_CLEARANCE;
        let mut out = Vec::new();
        for n in &self.nodes {
            if self.is_hidden_key(n.layout_key.as_deref()) {
                continue;
            }
            let Some(p) = self.node_positions.get(&n.id) else {
                continue;
            };
            let extra = if n.kind == "Subgraph" { 4.0 } else { 0.0 };
            out.push(Obstacle {
                l: p.x - m,
                t: p.y - m,
                r: p.x + self.get_node_width(n.id) + extra + m,
                b: p.y + self.calculate_node_height(n) + extra + m,
            });
        }
        out
    }

    pub fn update_wire_routes(&mut self, positions: &BTreeMap<u32, PortPos>) {
        if !self.is_ortho_wire() {
            self.wire_routes.clear();
            return;
        }
        let obs = self.wire_obstacles();
        let prev = std::mem::take(&mut self.wire_routes);
        let mut next: HashMap<WireId, Route> = prev
            .iter()
            .filter(|(k, _)| !matches!(k, WireId::Link(_)))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let mut routed_ids: Vec<u32> = Vec::new();
        let mut planned: Vec<(u32, Route)> = Vec::new();
        for link in &self.links {
            let (Some(a), Some(b)) = (positions.get(&link.output_port_id), positions.get(&link.input_port_id)) else {
                continue;
            };
            if self.is_snap_internal(a, b) {
                continue;
            }
            let wid = WireId::Link(link.id);
            let Some(r) = plan_ortho(a.cx, a.cy, b.cx, b.cy, self.wire_lane(Some(&wid)), &obs, prev.get(&wid)) else {
                continue;
            };
            if r.routed {
                routed_ids.push(link.id);
            }
            planned.push((link.id, r));
        }
        if self.wire_style == "circuit" {
            let mut routed: Vec<Route> = Vec::new();
            let mut slots: Vec<usize> = Vec::new();
            for (i, (id, r)) in planned.iter().enumerate() {
                if routed_ids.contains(id) {
                    routed.push(r.clone());
                    slots.push(i);
                }
            }
            nudge_routes(&mut routed, &obs);
            for (slot, r) in slots.into_iter().zip(routed) {
                planned[slot].1 = r;
            }
        }
        for (id, r) in planned {
            next.insert(WireId::Link(id), r);
        }
        self.wire_obstacle_cache = obs;
        self.wire_routes = next;
    }

    pub fn route_extra_wire(&mut self, wid: WireId, x1: f32, y1: f32, x2: f32, y2: f32) {
        if !self.is_ortho_wire() {
            return;
        }
        match plan_ortho(x1, y1, x2, y2, 0.0, &self.wire_obstacle_cache, self.wire_routes.get(&wid)) {
            Some(r) => {
                self.wire_routes.insert(wid, r);
            }
            None => {
                self.wire_routes.remove(&wid);
            }
        }
    }

    pub fn wire_polyline(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>) -> Vec<Pt> {
        if self.wire_style == "straight" {
            return vec![[x1, y1], [x2, y2]];
        }
        if self.is_ortho_wire() {
            return self.wire_path_points(x1, y1, x2, y2, wid);
        }
        let c = bezier_ctrl(x1, x2);
        let cx1 = x1 + c;
        let cx2 = x2 - c;
        let mut pts = vec![[x1, y1]];
        let steps = 30;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            pts.push([
                u * u * u * x1 + 3.0 * u * u * t * cx1 + 3.0 * u * t * t * cx2 + t * t * t * x2,
                u * u * u * y1 + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * y2,
            ]);
        }
        pts
    }

    pub fn wire_samples(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>, step: f32) -> Vec<Pt> {
        let pts = self.wire_polyline(x1, y1, x2, y2, wid);
        let mut out = vec![pts[0]];
        for i in 1..pts.len() {
            let (ax, ay) = (pts[i - 1][0], pts[i - 1][1]);
            let (dx, dy) = (pts[i][0] - ax, pts[i][1] - ay);
            let n = ((dx * dx + dy * dy).sqrt() / step).ceil().max(1.0) as usize;
            for k in 1..=n {
                let f = k as f32 / n as f32;
                out.push([ax + dx * f, ay + dy * f]);
            }
        }
        out
    }

    pub fn wire_bounds(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>) -> WireBounds {
        if !self.is_ortho_wire() && self.wire_style != "straight" {
            let c = bezier_ctrl(x1, x2);
            return WireBounds { x0: x1.min(x2 - c), x1: (x1 + c).max(x2), y0: y1.min(y2), y1: y1.max(y2) };
        }
        let mut b = WireBounds { x0: f32::INFINITY, x1: f32::NEG_INFINITY, y0: f32::INFINITY, y1: f32::NEG_INFINITY };
        for p in self.wire_polyline(x1, y1, x2, y2, wid) {
            b.x0 = b.x0.min(p[0]);
            b.x1 = b.x1.max(p[0]);
            b.y0 = b.y0.min(p[1]);
            b.y1 = b.y1.max(p[1]);
        }
        b
    }

    pub fn wire_midpoint(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>) -> Point {
        let centre = Point::new((x1 + x2) / 2.0, (y1 + y2) / 2.0);
        if !self.is_ortho_wire() {
            return centre;
        }
        let pts = self.wire_path_points(x1, y1, x2, y2, wid);
        let seg_len = |k: usize| (pts[k][0] - pts[k - 1][0]).abs() + (pts[k][1] - pts[k - 1][1]).abs();
        let total: f32 = (1..pts.len()).map(seg_len).sum();
        let mut left = total / 2.0;
        for k in 1..pts.len() {
            let len = seg_len(k);
            if len >= left && len > 0.0 {
                let f = left / len;
                return Point::new(
                    pts[k - 1][0] + (pts[k][0] - pts[k - 1][0]) * f,
                    pts[k - 1][1] + (pts[k][1] - pts[k - 1][1]) * f,
                );
            }
            left -= len;
        }
        centre
    }

    pub fn trace_wire(&self, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>) -> Path {
        let mut b = Builder::new();
        b.move_to(Point::new(x1, y1));
        if self.wire_style == "straight" {
            b.line_to(Point::new(x2, y2));
            return b.build();
        }
        if self.is_ortho_wire() {
            let pts = self.wire_path_points(x1, y1, x2, y2, wid);
            let radius = if self.wire_style == "circuit" { WIRE_CORNER } else { 0.0 };
            for i in 1..pts.len().saturating_sub(1) {
                let (p, q, n) = (pts[i - 1], pts[i], pts[i + 1]);
                let r = radius
                    .min((q[0] - p[0]).hypot(q[1] - p[1]) / 2.0)
                    .min((n[0] - q[0]).hypot(n[1] - q[1]) / 2.0);
                if r > 0.5 {
                    b.arc_to(Point::new(q[0], q[1]), Point::new(n[0], n[1]), r);
                } else {
                    b.line_to(Point::new(q[0], q[1]));
                }
            }
            b.line_to(Point::new(x2, y2));
            return b.build();
        }
        let c = bezier_ctrl(x1, x2);
        b.bezier_curve_to(Point::new(x1 + c, y1), Point::new(x2 - c, y2), Point::new(x2, y2));
        b.build()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_wire(
        &self,
        frame: &mut Frame,
        from: Point,
        to: Point,
        paint: WirePaint,
        line_width: f32,
        wid: Option<&WireId>,
        dash: &[f32],
    ) {
        let path = self.trace_wire(from.x, from.y, to.x, to.y, wid);
        let style: stroke::Style = match paint {
            WirePaint::Solid(c) => c.into(),
            WirePaint::Gradient(a, b) => {
                stroke::Style::Gradient(gradient::Linear::new(from, to).add_stop(0.0, a).add_stop(1.0, b).into())
            }
        };
        frame.stroke(
            &path,
            Stroke {
                style,
                width: line_width,
                line_cap: stroke::LineCap::Round,
                line_join: stroke::LineJoin::Round,
                line_dash: stroke::LineDash { segments: dash, offset: 0 },
            },
        );
    }

    pub fn compute_wire_lanes(&self, positions: &BTreeMap<u32, PortPos>) -> HashMap<u32, f32> {
        let mut lanes = HashMap::new();
        if self.wire_style != "circuit" {
            return lanes;
        }
        let mut index: HashMap<(u32, i64), usize> = HashMap::new();
        let mut list: Vec<LaneEntity> = Vec::new();
        for link in &self.links {
            let (Some(a), Some(b)) = (positions.get(&link.output_port_id), positions.get(&link.input_port_id)) else {
                continue;
            };
            if self.is_snap_internal(a, b) {
                continue;
            }
            if b.cx - a.cx < 2.0 * WIRE_STUB || (b.cy - a.cy).abs() < 0.5 {
                continue;
            }
            let mid = (a.cx + b.cx) / 2.0;
            let key = (link.output_port_id, js_round(mid) as i64);
            let slot = *index.entry(key).or_insert_with(|| {
                list.push(LaneEntity {
                    mid,
                    y1: a.cy,
                    lo: a.cy,
                    hi: a.cy,
                    sum_dy: 0.0,
                    room: f32::INFINITY,
                    links: Vec::new(),
                });
                list.len() - 1
            });
            let e = &mut list[slot];
            e.lo = e.lo.min(b.cy);
            e.hi = e.hi.max(b.cy);
            e.sum_dy += b.cy - a.cy;
            e.room = e.room.min(b.cx - a.cx - 2.0 * WIRE_STUB);
            e.links.push(link.id);
        }
        list.sort_by(|p, q| p.mid.total_cmp(&q.mid).then(p.lo.total_cmp(&q.lo)));
        let mut i = 0;
        while i < list.len() {
            let mut j = i + 1;
            while j < list.len() && list[j].mid - list[j - 1].mid <= WIRE_LANE_GAP * 1.5 {
                j += 1;
            }
            let mut group: Vec<&LaneEntity> = list[i..j].iter().collect();
            assign_lane_group(&mut group, &mut lanes);
            i = j;
        }
        lanes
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
    fn simplify_merges_collinear_points() {
        let pts = [[0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [10.0, 0.0], [10.0, 5.0]];
        assert_eq!(simplify_ortho(&pts), vec![[0.0, 0.0], [10.0, 0.0], [10.0, 5.0]]);
    }

    #[test]
    fn unique_sorted_adds_midpoints_between_far_values() {
        assert_eq!(unique_sorted(vec![30.0, 0.0, 0.2, 5.0]), vec![0.0, 5.0, 17.5, 30.0]);
    }
}

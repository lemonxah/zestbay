use std::collections::{BTreeMap, BTreeSet};

use iced::Point;

use super::GraphView;
use super::history::{counted, HistoryEntry};
use super::types::NodeData;
use super::wires::js_round;
use crate::gui::screen::Cx;

pub const SNAP_THRESHOLD: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub x: f32,
    pub y: f32,
    pub dir: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Axis {
    X,
    Y,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapLine {
    pub axis: Axis,
    pub pos: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snap {
    pub x: f32,
    pub y: f32,
    pub lines: Vec<SnapLine>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obstacle {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl GraphView {
    pub fn place_column_gap(&self) -> f32 {
        js_round(self.node_spacing * 2.5)
    }

    fn floor_grid(&self, v: f32) -> f32 {
        (v / self.grid_size).floor() * self.grid_size
    }

    fn ceil_grid(&self, v: f32) -> f32 {
        (v / self.grid_size).ceil() * self.grid_size
    }

    pub fn grid_down(&self, v: f32) -> f32 {
        if self.snap_to_grid { self.floor_grid(v) } else { v }
    }

    pub fn grid_up(&self, v: f32) -> f32 {
        if self.snap_to_grid { self.ceil_grid(v) } else { v }
    }

    pub fn apply_density(&mut self, cx: &mut Cx) {
        self.density_moved = 0;
        if !self.layout_loaded {
            return;
        }
        self.refresh_data(cx);
        let before: BTreeMap<u32, Point> = self
            .nodes
            .iter()
            .filter_map(|n| self.node_positions.get(&n.id).map(|p| (n.id, *p)))
            .collect();
        self.separate_overlaps();
        if let Some(entry) = self.record_move("re-space", &before) {
            self.density_moved = entry.item_count();
            self.persist_layout(cx);
        }
        self.request_paint();
    }

    pub fn separate_overlaps(&mut self) {
        let gap = self.node_spacing;
        for _ in 0..40 {
            let mut vis: Vec<(NodeData, f32, f32, f32, f32)> = Vec::new();
            for n in &self.nodes {
                if self.is_hidden_key(n.layout_key.as_deref()) {
                    continue;
                }
                let Some(p) = self.node_positions.get(&n.id) else {
                    continue;
                };
                vis.push((n.clone(), p.x, p.y, self.get_node_width(n.id), self.calculate_node_height(n)));
            }
            vis.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.1.total_cmp(&b.1)));
            let mut fixed = false;
            'outer: for ai in 0..vis.len() {
                for bi in ai + 1..vis.len() {
                    let (a, b) = (&vis[ai], &vis[bi]);
                    if !(a.1 < b.1 + b.3 && a.1 + a.3 > b.1 && a.2 < b.2 + b.4 && a.2 + a.4 > b.2) {
                        continue;
                    }
                    if self.node_is_pinned(&b.0) && !self.node_is_pinned(&a.0) {
                        let mut up = b.2 - a.4 - gap;
                        if self.snap_to_grid {
                            up = self.floor_grid(up);
                        }
                        self.node_positions.insert(a.0.id, Point::new(a.1, up));
                    } else {
                        let mut down = a.2 + a.4 + gap;
                        if self.snap_to_grid {
                            down = self.ceil_grid(down);
                        }
                        self.node_positions.insert(b.0.id, Point::new(b.1, down));
                    }
                    fixed = true;
                    break 'outer;
                }
            }
            if !fixed {
                break;
            }
        }
    }

    pub fn node_id_is_hidden(&self, node_id: u32) -> bool {
        self.find_node_data(node_id).is_some_and(|n| self.is_hidden_key(n.layout_key.as_deref()))
    }

    pub fn node_has_backward_link(&self, node_id: u32) -> bool {
        for l in &self.links {
            if l.output_node_id != node_id && l.input_node_id != node_id {
                continue;
            }
            if l.output_node_id == l.input_node_id {
                continue;
            }
            if self.node_id_is_hidden(l.output_node_id) || self.node_id_is_hidden(l.input_node_id) {
                continue;
            }
            let (Some(from), Some(to)) = (self.node_positions.get(&l.output_node_id), self.node_positions.get(&l.input_node_id)) else {
                continue;
            };
            let out_x = from.x + self.get_node_width(l.output_node_id);
            if to.x < out_x - 20.0 {
                return true;
            }
        }
        false
    }

    pub fn node_is_pinned(&self, node: &NodeData) -> bool {
        !node.key().is_empty() && self.pinned_nodes.contains(node.key())
    }

    pub fn is_fresh(&self, node_id: u32) -> bool {
        self.appeared_at
            .get(&node_id)
            .is_some_and(|a| a.0.elapsed().as_millis() as u64 <= self.settle_window_ms)
    }

    pub fn node_has_links(&self, node_id: u32) -> bool {
        self.links.iter().any(|l| {
            (l.output_node_id == node_id && !self.node_id_is_hidden(l.input_node_id))
                || (l.input_node_id == node_id && !self.node_id_is_hidden(l.output_node_id))
        })
    }

    pub fn placement_mobility(node: &NodeData) -> i32 {
        match node.kind.as_str() {
            "StreamOutput" | "StreamInput" => 2,
            "Source" | "Sink" | "Duplex" | "Plugin" | "Subgraph" => 0,
            _ => 1,
        }
    }

    pub fn peer_anchors(&self, node: &NodeData, peer: &NodeData) -> bool {
        if !self.awaiting_link_placement.contains(&peer.id) || !self.is_fresh(peer.id) {
            return true;
        }
        let (mn, mp) = (Self::placement_mobility(node), Self::placement_mobility(peer));
        if mn != mp {
            return mn > mp;
        }
        let sn = self.appeared_at.get(&node.id).map(|a| a.1).unwrap_or(0);
        let sp = self.appeared_at.get(&peer.id).map(|a| a.1).unwrap_or(0);
        if sn != sp {
            return sn > sp;
        }
        node.id > peer.id
    }

    pub fn placement_peer(&self, node: &NodeData) -> Option<(NodeData, bool)> {
        let node_id = node.id;
        for link in &self.links {
            let (peer_id, feeds) = if link.output_node_id == node_id && link.input_node_id != node_id {
                (link.input_node_id, true)
            } else if link.input_node_id == node_id && link.output_node_id != node_id {
                (link.output_node_id, false)
            } else {
                continue;
            };
            if !self.node_positions.contains_key(&peer_id) {
                continue;
            }
            let Some(peer) = self.find_node_data(peer_id) else {
                continue;
            };
            if self.is_hidden_key(peer.layout_key.as_deref()) {
                continue;
            }
            if !self.peer_anchors(node, peer) {
                continue;
            }
            return Some((peer.clone(), feeds));
        }
        None
    }

    pub fn place_near_peer(&mut self, node: &NodeData, cx: &mut Cx) -> bool {
        if self.node_is_pinned(node) {
            return false;
        }
        let Some((peer, feeds)) = self.placement_peer(node) else {
            return false;
        };
        let anchor = self.adjacent_anchor(node, &peer, feeds);
        let spot = self.find_free_spot(node, anchor.x, anchor.y, anchor.dir);
        self.node_positions.insert(node.id, spot.unwrap_or(Point::new(anchor.x, anchor.y)));
        self.awaiting_link_placement.remove(&node.id);
        self.persist_layout(cx);
        true
    }

    pub fn adjacent_anchor(&self, node: &NodeData, peer: &NodeData, node_feeds_peer: bool) -> Anchor {
        let peer_pos = self.node_positions.get(&peer.id).copied().unwrap_or(Point::ORIGIN);
        let w = self.get_node_width(node.id);
        let peer_w = self.get_node_width(peer.id);
        let mut x = if node_feeds_peer {
            peer_pos.x - w - self.place_column_gap()
        } else {
            peer_pos.x + peer_w + self.place_column_gap()
        };
        if self.snap_to_grid {
            x = if node_feeds_peer { self.floor_grid(x) } else { self.ceil_grid(x) };
        }
        Anchor { x, y: peer_pos.y, dir: if node_feeds_peer { -1 } else { 1 } }
    }

    pub fn find_node_by_layout_key(&self, key: &str) -> Option<&NodeData> {
        if key.is_empty() {
            return None;
        }
        self.nodes.iter().find(|n| n.key() == key)
    }

    pub fn flow_rank(kind: &str) -> i32 {
        match kind {
            "Source" => 0,
            "StreamOutput" => 1,
            "StreamInput" => 3,
            "Sink" | "Duplex" => 4,
            _ => 2,
        }
    }

    pub fn provisional_anchor(&self, node: &NodeData) -> Anchor {
        if let Some(def) = self.find_node_by_layout_key(&self.default_node_key)
            && def.id != node.id
            && self.node_positions.contains_key(&def.id)
            && !self.is_hidden_key(def.layout_key.as_deref())
        {
            let feeds = Self::flow_rank(&node.kind) <= Self::flow_rank(&def.kind);
            return self.adjacent_anchor(node, def, feeds);
        }
        self.kind_anchor(node)
    }

    pub fn resolve_node_overlap(&mut self, node_id: u32, skip: &BTreeSet<u32>) {
        let Some(node) = self.find_node_data(node_id).cloned() else {
            return;
        };
        let Some(mut pos) = self.node_positions.get(&node_id).copied() else {
            return;
        };
        if self.node_id_is_hidden(node_id) {
            return;
        }
        let h = self.calculate_node_height(&node);
        let w = self.get_node_width(node_id);
        let spacing = self.snap_gap;
        for _ in 0..50 {
            let mut overlaps = false;
            for other in &self.nodes {
                if other.id == node_id || skip.contains(&other.id) || self.is_hidden_key(other.layout_key.as_deref()) {
                    continue;
                }
                let Some(opos) = self.node_positions.get(&other.id).copied() else {
                    continue;
                };
                let oh = self.calculate_node_height(other);
                let ow = self.get_node_width(other.id);
                if pos.x < opos.x + ow && pos.x + w > opos.x && pos.y < opos.y + oh && pos.y + h > opos.y {
                    let overlap_top = opos.y + oh - pos.y;
                    let min_h = h.min(oh);
                    if overlap_top < min_h * 0.7 {
                        pos = Point::new(pos.x, opos.y - h - spacing);
                        if self.snap_to_grid {
                            pos.y = self.floor_grid(pos.y);
                        }
                    } else {
                        pos = Point::new(pos.x, opos.y + oh + spacing);
                        if self.snap_to_grid {
                            pos.y = self.ceil_grid(pos.y);
                        }
                    }
                    overlaps = true;
                    break;
                }
            }
            if overlaps {
                self.node_positions.insert(node_id, pos);
            } else {
                break;
            }
        }
    }

    pub fn grid_pos(&self, p: Point) -> Point {
        if !self.snap_to_grid {
            return p;
        }
        Point::new(
            js_round(p.x / self.grid_size) * self.grid_size,
            js_round(p.y / self.grid_size) * self.grid_size,
        )
    }

    pub fn align_all_to_grid(&mut self, cx: &mut Cx) {
        let mut moved = false;
        let ids: Vec<u32> = self
            .nodes
            .iter()
            .filter(|n| !self.is_hidden_key(n.layout_key.as_deref()))
            .map(|n| n.id)
            .collect();
        for id in ids {
            let Some(p) = self.node_positions.get(&id).copied() else {
                continue;
            };
            let g = self.grid_pos(p);
            if g != p {
                self.node_positions.insert(id, g);
                moved = true;
            }
        }
        if !moved {
            return;
        }
        let all: Vec<u32> = self.nodes.iter().map(|n| n.id).collect();
        for id in all {
            if self.node_positions.contains_key(&id) {
                self.resolve_node_overlap(id, &BTreeSet::new());
            }
        }
        self.persist_layout(cx);
        self.request_paint();
    }

    pub fn compute_snap(&self, node_id: u32, raw_x: f32, raw_y: f32, skip: &BTreeSet<u32>) -> Snap {
        let w = self.get_node_width(node_id);
        let h = self.find_node_data(node_id).map(|n| self.calculate_node_height(n)).unwrap_or(80.0);
        let gap = self.snap_gap;
        let mut bx: Option<(f32, f32)> = None;
        let mut bdx = SNAP_THRESHOLD + 1.0;
        let mut by: Option<(f32, f32)> = None;
        let mut bdy = SNAP_THRESHOLD + 1.0;
        let mut try_x = |value: f32, guide: f32| {
            let d = (raw_x - value).abs();
            if d < bdx {
                bdx = d;
                bx = Some((value, guide));
            }
        };
        let mut ys: Vec<(f32, f32)> = Vec::new();
        let vis_l = -self.pan_x / self.zoom;
        let vis_t = -self.pan_y / self.zoom;
        let vis_r = (self.width() - self.pan_x) / self.zoom;
        let vis_b = (self.height() - self.pan_y) / self.zoom;
        for other in &self.nodes {
            if other.id == node_id || skip.contains(&other.id) || self.is_hidden_key(other.layout_key.as_deref()) {
                continue;
            }
            let Some(o) = self.node_positions.get(&other.id).copied() else {
                continue;
            };
            let ow = self.get_node_width(other.id);
            let oh = self.calculate_node_height(other);
            if o.x + ow < vis_l || o.x > vis_r || o.y + oh < vis_t || o.y > vis_b {
                continue;
            }
            try_x(o.x, o.x);
            try_x(o.x + ow + gap, o.x + ow);
            try_x(o.x - gap - w, o.x);
            ys.push((o.y, o.y));
            ys.push((o.y + oh - h, o.y + oh));
            ys.push((o.y + oh + gap, o.y + oh));
            ys.push((o.y - gap - h, o.y));
        }
        for (value, guide) in ys {
            let d = (raw_y - value).abs();
            if d < bdy {
                bdy = d;
                by = Some((value, guide));
            }
        }
        let mut snap = Snap { x: raw_x, y: raw_y, lines: Vec::new() };
        if let Some((v, g)) = bx
            && bdx <= SNAP_THRESHOLD
        {
            snap.x = v;
            snap.lines.push(SnapLine { axis: Axis::X, pos: g });
        }
        if let Some((v, g)) = by
            && bdy <= SNAP_THRESHOLD
        {
            snap.y = v;
            snap.lines.push(SnapLine { axis: Axis::Y, pos: g });
        }
        snap
    }

    pub fn persist_layout(&mut self, cx: &mut Cx) {
        for n in &self.nodes {
            let key = self.unique_key_by_id.get(&n.id).cloned().unwrap_or_default();
            if let Some(pos) = self.node_positions.get(&n.id)
                && !key.is_empty()
            {
                self.saved_layout.insert(key, [pos.x, pos.y]);
            }
        }
        let json = serde_json::to_string(&self.saved_layout).unwrap_or_else(|_| "{}".into());
        if self.defer_save_depth > 0 {
            self.pending_layout_json = Some(json);
        } else {
            cx.ctl().save_layout(json);
        }
    }

    pub fn build_unique_layout_keys(&self) -> std::collections::HashMap<u32, String> {
        let mut sorted: Vec<(u32, &str)> = self
            .nodes
            .iter()
            .filter(|n| !n.key().is_empty())
            .map(|n| (n.id, n.key()))
            .collect();
        sorted.sort_by_key(|(id, _)| *id);
        let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        let mut result = std::collections::HashMap::new();
        for (id, base) in sorted {
            let c = counts.entry(base).or_insert(0);
            result.insert(id, if *c == 0 { base.to_string() } else { format!("{base}#{c}") });
            *c += 1;
        }
        result
    }

    pub fn collect_node_sizes(&self) -> BTreeMap<String, [f32; 2]> {
        self.nodes
            .iter()
            .filter(|n| !self.is_hidden_key(n.layout_key.as_deref()))
            .map(|n| (n.id.to_string(), [self.get_node_width(n.id), self.calculate_node_height(n)]))
            .collect()
    }

    pub fn collect_pinned_positions(&self) -> BTreeMap<String, [f32; 2]> {
        self.nodes
            .iter()
            .filter(|n| !self.is_hidden_key(n.layout_key.as_deref()) && self.node_is_pinned(n))
            .filter_map(|n| self.node_positions.get(&n.id).map(|p| (n.id.to_string(), [p.x, p.y])))
            .collect()
    }

    pub fn visible_node_count(&self) -> usize {
        self.nodes.iter().filter(|n| !self.is_hidden_key(n.layout_key.as_deref())).count()
    }

    pub fn pinned_visible_count(&self) -> usize {
        self.nodes
            .iter()
            .filter(|n| !self.is_hidden_key(n.layout_key.as_deref()) && self.node_is_pinned(n))
            .count()
    }

    pub fn request_auto_layout(&mut self, include_pinned: bool, cx: &mut Cx) {
        let total = self.visible_node_count();
        if total == 0 {
            self.show_toast("Auto layout: there are no nodes to arrange");
            return;
        }
        if !include_pinned && self.pinned_visible_count() == total {
            self.auto_layout_all_dialog = true;
            return;
        }
        self.run_auto_layout(include_pinned, cx);
    }

    pub fn auto_layout_all_dialog_text(&self) -> String {
        format!(
            "All {} nodes are pinned, and Auto layout never moves pinned nodes. Lay them out anyway? They keep their pin, at their new place. Ctrl+Z undoes it.",
            self.visible_node_count()
        )
    }

    pub fn run_auto_layout(&mut self, include_pinned: bool, cx: &mut Cx) {
        let kept = if include_pinned { 0 } else { self.pinned_visible_count() };
        let sizes = serde_json::to_string(&self.collect_node_sizes()).unwrap_or_else(|_| "{}".into());
        let pinned = if include_pinned {
            "{}".to_string()
        } else {
            serde_json::to_string(&self.collect_pinned_positions()).unwrap_or_else(|_| "{}".into())
        };
        let grid = if self.snap_to_grid { self.grid_size as f64 } else { 0.0 };
        let result = cx.ctl().auto_layout(sizes, pinned, grid);
        let Ok(positions) = serde_json::from_str::<BTreeMap<String, Vec<f32>>>(&result) else {
            log::warn!("Auto layout failed: {result}");
            self.show_toast("Auto layout failed");
            return;
        };
        let mut before = BTreeMap::new();
        let ids: Vec<u32> = self.nodes.iter().map(|n| n.id).collect();
        for id in ids {
            let Some(pos) = positions.get(&id.to_string()).filter(|p| p.len() >= 2) else {
                continue;
            };
            if let Some(old) = self.node_positions.get(&id) {
                before.insert(id, *old);
            }
            self.node_positions.insert(id, Point::new(pos[0], pos[1]));
            self.mark_hand_placed(id);
        }
        let label = if include_pinned { "auto layout (all)" } else { "auto layout" };
        let moved = match self.record_move("auto layout of", &before) {
            Some(entry) => {
                let n = entry.item_count();
                if let Some(HistoryEntry::Move { label: l, .. }) = self.undo_stack.last_mut() {
                    *l = label.to_string();
                }
                n
            }
            None => 0,
        };
        let mut msg = if moved > 0 {
            format!("Auto layout: moved {}", counted(moved, "node", "nodes"))
        } else {
            "Auto layout: nothing needed to move".to_string()
        };
        if kept > 0 {
            msg.push_str(&format!(
                "; {} stayed (Shift+L lays out pinned nodes too)",
                counted(kept, "pinned node", "pinned nodes")
            ));
        }
        self.show_toast(format!("{msg}."));
        self.request_paint();
        self.persist_layout(cx);
    }

    pub fn placement_obstacles(&self, except: u32) -> Vec<Obstacle> {
        self.nodes
            .iter()
            .filter(|o| o.id != except && !self.is_hidden_key(o.layout_key.as_deref()))
            .filter_map(|o| {
                self.node_positions.get(&o.id).map(|p| Obstacle {
                    x: p.x,
                    y: p.y,
                    w: self.get_node_width(o.id),
                    h: self.calculate_node_height(o),
                })
            })
            .collect()
    }

    pub fn spot_is_free(x: f32, y: f32, w: f32, h: f32, obstacles: &[Obstacle], gap: f32) -> bool {
        let eps = 1e-6;
        !obstacles.iter().any(|o| {
            x < o.x + o.w + gap - eps && x + w + gap - eps > o.x && y < o.y + o.h + gap - eps && y + h + gap - eps > o.y
        })
    }

    pub fn spot_is_taken(&self, node: &NodeData, x: f32, y: f32) -> bool {
        let w = self.get_node_width(node.id);
        let h = self.calculate_node_height(node);
        self.placement_obstacles(node.id).iter().any(|o| {
            let ox = (x + w).min(o.x + o.w) - x.max(o.x);
            let oy = (y + h).min(o.y + o.h) - y.max(o.y);
            ox > w.min(o.w) / 3.0 && oy > h.min(o.h) / 3.0
        })
    }

    pub fn column_slot(&self, x: f32, anchor_y: f32, w: f32, h: f32, obstacles: &[Obstacle], gap: f32) -> f32 {
        if Self::spot_is_free(x, anchor_y, w, h, obstacles, gap) {
            return anchor_y;
        }
        let mut best = None;
        let mut best_d = f32::INFINITY;
        for o in obstacles {
            if !(x < o.x + o.w + gap && x + w + gap > o.x) {
                continue;
            }
            let mut below = o.y + o.h + gap;
            let mut above = o.y - h - gap;
            if self.snap_to_grid {
                below = self.ceil_grid(below);
                above = self.floor_grid(above);
            }
            for cand in [below, above] {
                let d = (cand - anchor_y).abs();
                if d < best_d && Self::spot_is_free(x, cand, w, h, obstacles, gap) {
                    best_d = d;
                    best = Some(cand);
                }
            }
        }
        best.unwrap_or(anchor_y)
    }

    pub fn find_free_spot(&self, node: &NodeData, anchor_x: f32, anchor_y: f32, dir: i32) -> Option<Point> {
        let w = self.get_node_width(node.id);
        let h = self.calculate_node_height(node);
        let gap = self.node_spacing;
        let a = self.grid_pos(Point::new(anchor_x, anchor_y));
        let mut col_step = w + self.place_column_gap();
        if self.snap_to_grid {
            col_step = self.ceil_grid(col_step);
        }
        let obstacles = self.placement_obstacles(node.id);
        let cols: Vec<i32> = if dir != 0 { vec![0, dir, 2 * dir, 3 * dir] } else { vec![0, 1, -1, 2, -2] };
        let mut best = None;
        let mut best_cost = f32::INFINITY;
        for k in cols {
            let x = a.x + k as f32 * col_step;
            let y = self.column_slot(x, a.y, w, h, &obstacles, gap);
            let dy = (y - a.y).abs();
            let cost = dy + k.abs() as f32 * col_step * 1.5;
            if cost < best_cost {
                best_cost = cost;
                best = Some(Point::new(x, y));
            }
        }
        best
    }

    pub fn kind_anchor(&self, node: &NodeData) -> Anchor {
        let w = self.get_node_width(node.id);
        let rank = Self::flow_rank(&node.kind);
        if self.width() <= 0.0 || self.height() <= 0.0 {
            let b = self.content_bounds();
            return Anchor {
                x: b.map_or(48.0, |b| b.left + (b.right - b.left - w) * rank as f32 / 4.0),
                y: b.map_or(72.0, |b| b.top),
                dir: 0,
            };
        }
        let vis_l = -self.pan_x / self.zoom;
        let vis_t = -self.pan_y / self.zoom;
        let vis_r = (self.width() - self.pan_x) / self.zoom;
        let vis_b = (self.height() - self.pan_y) / self.zoom;
        let (cx, cy) = ((vis_l + vis_r) / 2.0, (vis_t + vis_b) / 2.0);
        let mut best: Option<Point> = None;
        let mut best_d = f32::INFINITY;
        for o in &self.nodes {
            if o.id == node.id || Self::flow_rank(&o.kind) != rank || self.is_hidden_key(o.layout_key.as_deref()) {
                continue;
            }
            let Some(p) = self.node_positions.get(&o.id).copied() else {
                continue;
            };
            let ow = self.get_node_width(o.id);
            let oh = self.calculate_node_height(o);
            if p.x + ow < vis_l || p.x > vis_r || p.y + oh < vis_t || p.y > vis_b {
                continue;
            }
            let d = (p.x + ow / 2.0 - cx).abs() + (p.y + oh / 2.0 - cy).abs();
            if d < best_d {
                best_d = d;
                best = Some(p);
            }
        }
        if let Some(p) = best {
            return Anchor { x: p.x, y: p.y, dir: 0 };
        }
        let margin = 48.0 / self.zoom;
        let span = (vis_r - vis_l - w - 2.0 * margin).max(0.0);
        Anchor { x: vis_l + margin + span * rank as f32 / 4.0, y: vis_t + 72.0 / self.zoom, dir: 0 }
    }
}

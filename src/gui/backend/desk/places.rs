use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::Instant;

use iced::Point;

use super::{Added, Ctl, Desk, SETTLE_WINDOW, View, json};
use super::history::HistoryEntry;
use crate::gui::backend::board::Board;
use crate::gui::graph::history::counted;
use crate::gui::backend::landing::Obstacle;
use crate::gui::graph::types::{NodeData, PortData, SortedPorts};
use crate::gui::model::port_order;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub x: f32,
    pub y: f32,
    pub dir: i32,
}

pub fn gap_to(at: Point, x: f32, y: f32, w: f32, h: f32) -> f32 {
    let dx = (x - at.x).max(at.x - x - w).max(0.0);
    let dy = (y - at.y).max(at.y - y - h).max(0.0);
    dx.hypot(dy)
}

impl Desk {
    pub fn mark_connected_ports(&mut self) {
        let mut set = HashSet::new();
        for l in &self.links {
            set.insert(l.output_port_id);
            set.insert(l.input_port_id);
        }
        self.connected_ports = set;
    }

    pub fn rebuild_node_layouts(&mut self) {
        let mut sorted_map = HashMap::new();
        let mut layouts = HashMap::new();
        let mut heights = HashMap::new();
        for n in &self.nodes {
            let ports = self.ports_by_node.get(&n.id).cloned().unwrap_or_default();
            let mut inputs: Vec<PortData> = ports.iter().filter(|p| p.direction == "Input").cloned().collect();
            let mut outputs: Vec<PortData> = ports.iter().filter(|p| p.direction == "Output").cloned().collect();
            inputs.sort_by(port_order);
            outputs.sort_by(port_order);
            let sorted = SortedPorts { inputs, outputs };
            let lay = self.compute_node_layout(n, &sorted);
            heights.insert(n.id, lay.height);
            layouts.insert(n.id, lay);
            sorted_map.insert(n.id, sorted);
        }
        self.sorted_ports_by_node = sorted_map;
        self.node_layouts = layouts;
        self.node_heights = heights;
    }

    pub fn index_port_media_types(&mut self) {
        let mut media = HashMap::new();
        for ports in self.ports_by_node.values() {
            for p in ports {
                media.insert(p.id, p.media().to_string());
            }
        }
        self.port_media_types = media;
    }

    pub fn forget_gone_nodes(&mut self) {
        let live: HashSet<u32> = self.nodes.iter().map(|n| n.id).collect();
        self.node_positions.retain(|id, _| live.contains(id));
        self.awaiting_link_placement.retain(|id| live.contains(id));
        self.auto_placed.retain(|id| live.contains(id));
        self.placed_key_by_id.retain(|id, _| live.contains(id));
        self.placed_base_by_id.retain(|id, _| live.contains(id));
        self.appeared_at.retain(|id, _| live.contains(id));
    }

    pub fn place_appeared_nodes(&mut self) -> Vec<u32> {
        self.refresh_seq += 1;
        let now = Instant::now();
        let mut appeared = Vec::new();
        let nodes = self.nodes.clone();
        for n in &nodes {
            let key = self.unique_key_by_id.get(&n.id).cloned().unwrap_or_default();
            let base = n.key().to_string();
            if self.node_positions.contains_key(&n.id) {
                self.rekey_placed_node(n, &key, &base);
                continue;
            }
            self.placed_key_by_id.insert(n.id, key.clone());
            self.placed_base_by_id.insert(n.id, base);
            self.appeared_at.insert(n.id, (now, self.refresh_seq));
            appeared.push(n.id);
            let restoring = !self.is_awaited(n) && !key.is_empty() && self.saved_layout.contains_key(&key);
            self.place_new_node(n, &key);
            if !restoring && n.kind == "Plugin" && !n.key().is_empty() && !self.pinned_nodes.contains(n.key()) {
                self.pinned_nodes.insert(n.key().to_string());
                self.unsaved.pinned = true;
            }
        }
        appeared
    }

    pub fn rekey_placed_node(&mut self, n: &NodeData, key: &str, base: &str) {
        let Some(placed) = self.placed_key_by_id.get(&n.id).cloned() else {
            return;
        };
        if placed == key {
            return;
        }
        let saved = if key.is_empty() { None } else { self.saved_layout.get(key).copied() };
        match saved {
            Some(s) if !self.is_added(n.id) && self.placed_base_by_id.get(&n.id).map(String::as_str) != Some(base) => {
                self.node_positions.insert(n.id, Point::new(s[0], s[1]));
                self.auto_placed.remove(&n.id);
                self.awaiting_link_placement.remove(&n.id);
            }
            _ => self.remember_places(),
        }
        self.placed_key_by_id.insert(n.id, key.to_string());
        self.placed_base_by_id.insert(n.id, base.to_string());
    }

    pub fn place_new_node(&mut self, n: &NodeData, key: &str) {
        if self.place_awaited(n) {
            return;
        }
        let saved = if key.is_empty() { None } else { self.saved_layout.get(key).copied() };
        if let Some(s) = saved {
            let restored = Point::new(s[0], s[1]);
            self.node_positions.insert(n.id, restored);
            if !self.node_is_pinned(n)
                && !self.is_hidden_key(n.layout_key.as_deref())
                && self.spot_is_taken(n, restored.x, restored.y)
            {
                let spot = self.find_free_spot(n, restored.x, restored.y, 0).unwrap_or(restored);
                self.node_positions.insert(n.id, spot);
                self.remember_places();
            }
        } else {
            self.auto_placed.insert(n.id);
            if !self.place_near_peer(n) {
                let a = self.provisional_anchor(n);
                let spot = self.find_free_spot(n, a.x, a.y, a.dir).unwrap_or(Point::new(a.x, a.y));
                self.node_positions.insert(n.id, spot);
                self.remember_places();
                if !self.node_is_pinned(n) {
                    self.awaiting_link_placement.insert(n.id);
                }
            }
        }
    }

    pub fn retry_awaiting_placement(&mut self) {
        let mut still = BTreeSet::new();
        let ids: Vec<u32> = self.awaiting_link_placement.iter().copied().collect();
        for id in ids {
            let Some(n) = self.find_node_data(id).cloned() else {
                continue;
            };
            if self.node_is_pinned(&n) || !self.is_fresh(n.id) || self.node_id_is_hidden(n.id) {
                continue;
            }
            if self.place_near_peer(&n) {
                continue;
            }
            if !self.node_has_links(n.id) {
                still.insert(id);
            }
        }
        self.awaiting_link_placement = still;
    }

    pub fn settle_auto_placed(&mut self) {
        let ids: Vec<u32> = self.auto_placed.iter().copied().collect();
        for id in ids {
            if self.awaiting_link_placement.contains(&id) {
                continue;
            }
            let Some(n) = self.find_node_data(id).cloned() else {
                continue;
            };
            if self.node_is_pinned(&n) || self.node_id_is_hidden(n.id) {
                continue;
            }
            if !self.is_fresh(n.id) {
                self.auto_placed.remove(&id);
                continue;
            }
            if self.node_has_backward_link(id) {
                self.auto_placed.remove(&id);
                self.place_near_peer(&n);
            }
        }
    }

    pub fn calculate_node_widths(&mut self) {
        let mut widths = HashMap::new();
        for node in &self.nodes {
            let base = if node.kind == "Plugin" || node.kind == "Subgraph" {
                self.metrics.node_width_plugin
            } else {
                self.metrics.node_width
            };
            widths.insert(node.id, self.fitted_node_width(node, base));
        }
        self.node_widths = widths;
    }

    pub fn place_awaited(&mut self, n: &NodeData) -> bool {
        if !self.is_awaited(n) {
            return false;
        }
        let Some(asked) = self.awaited_plugins.remove(&n.name) else {
            return false;
        };
        if self.hidden_nodes.remove(n.key()) {
            self.hidden_changed();
        }
        let spot = self.nearest_free_spot(n, asked);
        self.node_positions.insert(n.id, spot);
        self.added.insert(n.id, Added { name: n.name.clone(), asked });
        let (id, name) = (n.id, n.name.clone());
        self.remark(move |graph, _| graph.plugin_added(id, name));
        self.remember_places();
        true
    }

    pub fn settle_added_nodes(&mut self) {
        let nodes = &self.board.nodes;
        self.added.retain(|id, a| nodes.iter().find(|n| n.id == *id).is_none_or(|n| n.name == a.name));
        let added: Vec<(u32, Point)> = self.added.iter().map(|(id, a)| (*id, a.asked)).collect();
        let mut moved = false;
        for (id, asked) in added {
            if !self.is_fresh(id) || !self.placed_key_by_id.contains_key(&id) {
                continue;
            }
            let (Some(n), Some(p)) = (self.find_node_data(id).cloned(), self.node_positions.get(&id).copied()) else {
                continue;
            };
            let (w, h) = (self.get_node_width(id), self.calculate_node_height(&n));
            if !Board::spot_is_free(p.x, p.y, w, h, &self.placement_obstacles(id), 0.0) {
                let spot = self.nearest_free_spot(&n, asked);
                self.node_positions.insert(id, spot);
                moved = true;
            }
        }
        if moved {
            self.remember_places();
        }
    }

    pub fn nearest_free_spot(&self, node: &NodeData, at: Point) -> Point {
        let w = self.get_node_width(node.id);
        let h = self.calculate_node_height(node);
        let gap = self.node_spacing;
        let obstacles = self.placement_obstacles(node.id);
        let start = self.grid_pos(at);
        let mut xs = vec![start.x, self.grid_down(at.x - w)];
        let mut ys = vec![start.y, self.grid_down(at.y - h)];
        for Obstacle { x, y, w: ow, h: oh } in &obstacles {
            xs.extend([self.grid_up(x + ow + gap), self.grid_down(x - w - gap)]);
            ys.extend([self.grid_up(y + oh + gap), self.grid_down(y - h - gap)]);
        }
        let mut best = start;
        let mut best_cost = (f32::INFINITY, f32::INFINITY);
        for &x in &xs {
            for &y in &ys {
                let cost = (gap_to(at, x, y, w, h), (x - start.x).hypot(y - start.y));
                if cost < best_cost && Board::spot_is_free(x, y, w, h, &obstacles, gap) {
                    best_cost = cost;
                    best = Point::new(x, y);
                }
            }
        }
        best
    }

    pub fn is_awaited(&self, n: &NodeData) -> bool {
        n.kind == "Plugin" && self.awaited_plugins.contains_key(&n.name)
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

    pub fn is_fresh(&self, node_id: u32) -> bool {
        self.appeared_at
            .get(&node_id)
            .is_some_and(|a| a.0.elapsed() <= self.settle_window.unwrap_or(SETTLE_WINDOW))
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

    pub fn place_near_peer(&mut self, node: &NodeData) -> bool {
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
        self.remember_places();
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

    pub fn align_all_to_grid(&mut self) {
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
        self.remember_places();
    }

    pub fn build_unique_layout_keys(&self) -> HashMap<u32, String> {
        let mut sorted: Vec<(u32, &str)> = self
            .nodes
            .iter()
            .filter(|n| !n.key().is_empty())
            .map(|n| (n.id, n.key()))
            .collect();
        sorted.sort_by_key(|(id, _)| *id);
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut result = HashMap::new();
        for (id, base) in sorted {
            let c = counts.entry(base).or_insert(0);
            result.insert(id, if *c == 0 { base.to_string() } else { format!("{base}#{c}") });
            *c += 1;
        }
        result
    }

    pub fn remember_places(&mut self) {
        let board = &self.board;
        for (id, key) in board.unique_key_by_id.iter().filter(|(_, key)| !key.is_empty()) {
            if let Some(pos) = board.node_positions.get(id) {
                self.saved_layout.insert(key.clone(), [pos.x, pos.y]);
            }
        }
        self.unsaved.layout = true;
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

    pub fn auto_layout(&mut self, include_pinned: bool, ctl: &mut Ctl) {
        let total = self.visible_node_count();
        if total == 0 {
            self.say("Auto layout: there are no nodes to arrange");
            return;
        }
        let pinned = self.pinned_visible_count();
        if !include_pinned && pinned == total {
            self.remark(|graph, _| graph.auto_layout_all_dialog = true);
            return;
        }
        let sizes = json(&self.collect_node_sizes());
        let fixed = if include_pinned { "{}".to_string() } else { json(&self.collect_pinned_positions()) };
        let grid = if self.snap_to_grid { self.grid_size as f64 } else { 0.0 };
        let result = ctl.as_mut().auto_layout(sizes, fixed, grid);
        self.apply_auto_layout(&result, include_pinned, if include_pinned { 0 } else { pinned });
    }

    fn apply_auto_layout(&mut self, result: &str, include_pinned: bool, kept: usize) {
        let Ok(positions) = serde_json::from_str::<BTreeMap<String, Vec<f32>>>(result) else {
            log::warn!("Auto layout failed: {result}");
            self.say("Auto layout failed");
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
        self.say(format!("{msg}."));
        self.remember_places();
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
        if Board::spot_is_free(x, anchor_y, w, h, obstacles, gap) {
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
                if d < best_d && Board::spot_is_free(x, cand, w, h, obstacles, gap) {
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
        let Some(View { left: vis_l, top: vis_t, right: vis_r, bottom: vis_b, zoom }) = self.view else {
            let b = self.content_bounds();
            return Anchor {
                x: b.map_or(48.0, |b| b.left + (b.right - b.left - w) * rank as f32 / 4.0),
                y: b.map_or(72.0, |b| b.top),
                dir: 0,
            };
        };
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
        let margin = 48.0 / zoom;
        let span = (vis_r - vis_l - w - 2.0 * margin).max(0.0);
        Anchor { x: vis_l + margin + span * rank as f32 / 4.0, y: vis_t + 72.0 / zoom, dir: 0 }
    }

    pub fn is_added(&self, node_id: u32) -> bool {
        self.added.contains_key(&node_id)
    }

    pub fn mark_hand_placed(&mut self, node_id: u32) {
        self.auto_placed.remove(&node_id);
        self.placed_key_by_id.remove(&node_id);
        self.awaiting_link_placement.remove(&node_id);
        self.added.remove(&node_id);
    }

    pub fn respace(&mut self) -> usize {
        self.measure();
        let before: BTreeMap<u32, Point> = self.node_positions.iter().map(|(id, p)| (*id, *p)).collect();
        self.separate_overlaps();
        let moved = self.record_move("re-space", &before).map_or(0, |entry| entry.item_count());
        if moved > 0 {
            self.remember_places();
        }
        moved
    }
}

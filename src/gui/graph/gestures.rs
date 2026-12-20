use std::collections::{BTreeMap, BTreeSet};

use iced::Point;

use super::history::HistoryEntry;
use super::types::{BlockGeom, Button, ButtonHit, LinkSig};
use super::{ContextRequest, GraphView};
use crate::gui::screen::{Action, Cx};

impl GraphView {
    pub fn open_link_menu(&mut self, link_id: u32) {
        if self.selected_links.contains_key(&link_id) {
            self.context_link_ids = self
                .selected_links
                .iter()
                .filter(|(id, sig)| sig.matches(self.find_link_data(**id)))
                .map(|(id, _)| *id)
                .collect();
        } else {
            let mut one = BTreeMap::new();
            if let Some(l) = self.find_link_data(link_id) {
                one.insert(link_id, LinkSig::of(l));
            }
            self.selected_links = one;
            self.selected_nodes.clear();
            self.selected_blocks.clear();
            self.context_link_ids = vec![link_id];
            self.request_paint();
        }
        self.context_request = Some(ContextRequest::Link { link_ids: self.context_link_ids.clone(), at: self.window_point(self.pointer) });
    }

    pub fn open_block_menu(&mut self, pos: Point) {
        self.context_block = self.find_block_at(pos.x, pos.y);
        self.request_paint();
        self.context_request = Some(ContextRequest::Block { at: self.window_point(pos) });
    }

    pub fn open_node_menu(&mut self, node_id: u32) {
        self.context_node_id = Some(node_id);
        self.context_node = self.find_node_data(node_id).cloned();
        self.context_port_id = None;
        self.context_request = Some(ContextRequest::Node { node_id, at: self.window_point(self.pointer) });
    }

    pub fn open_canvas_menu(&mut self, pos: Point, cx: &mut Cx) {
        let _ = cx;
        self.context_node_id = None;
        self.context_node = None;
        self.context_canvas_pos = Some(self.to_canvas(pos.x, pos.y));
        self.context_request = Some(ContextRequest::Canvas { at: self.window_point(pos) });
    }

    pub fn press_node_button(&mut self, hit: ButtonHit, pos: Point, cx: &mut Cx) {
        let node = self.find_node_data(hit.node_id).cloned();
        match hit.button {
            Button::Profile => {
                if let Some(n) = node {
                    self.open_node_profile_menu(&n, cx);
                }
            }
            Button::Mute(kind) => {
                if let Some(n) = node {
                    self.toggle_mute(&n, kind, cx);
                }
            }
            Button::Volume(kind) => {
                self.volume_drag_node_id = Some(hit.node_id);
                self.volume_drag_kind = kind;
                if let Some(n) = node {
                    let v = self.volume_at(&n, pos.x, kind);
                    self.set_volume(hit.node_id, v, false, kind, cx);
                }
            }
            Button::Toggle => {
                if let Some(n) = node {
                    self.toggle_expanded(&n);
                }
            }
            Button::Pin => {
                if let Some(n) = node {
                    self.toggle_pinned(&n, cx);
                }
            }
            Button::Ports => {
                if let Some(n) = node {
                    let next = !self.is_connected_only(&n);
                    self.set_node_style(&n, "connectedOnly", serde_json::Value::Bool(next), cx);
                }
            }
            Button::OnOff => {
                let enabled = !hit.enabled;
                self.local_enabled_state.insert(hit.node_id, enabled);
                cx.ctl().set_plugin_enabled(hit.node_id, enabled);
                self.request_paint();
            }
            Button::Bypass => {
                let bypassed = !hit.bypassed;
                self.local_bypass_state.insert(hit.node_id, bypassed);
                cx.ctl().set_plugin_bypass(hit.node_id, bypassed);
                self.request_paint();
            }
            Button::Ui => {
                if hit.has_ui {
                    cx.ctl().open_plugin_ui(hit.node_id);
                }
            }
            Button::Params => cx.act(Action::OpenPluginParams(hit.node_id)),
            Button::Preset => self.open_preset_menu(hit.node_id, cx),
            Button::PresetSave => self.open_preset_save(hit.node_id, cx),
            Button::Open => self.enter_subgraph(&hit.subgraph_id, cx),
            Button::SgBypass => {
                cx.ctl().set_subgraph_bypass(hit.subgraph_id.clone(), !hit.bypassed);
                self.request_paint();
            }
        }
    }

    pub fn drag_volume(&mut self, pos: Point, cx: &mut Cx) {
        let Some(id) = self.volume_drag_node_id else {
            return;
        };
        if let Some(n) = self.find_node_data(id).cloned() {
            let kind = self.volume_drag_kind;
            let v = self.volume_at(&n, pos.x, kind);
            self.set_volume(n.id, v, false, kind, cx);
        }
    }

    pub fn finish_volume_drag(&mut self, pos: Point, cx: &mut Cx) {
        let released = self.volume_drag_node_id.and_then(|id| self.find_node_data(id).cloned());
        let kind = self.volume_drag_kind;
        self.volume_drag_node_id = None;
        self.volume_flush_at = None;
        self.volume_pending = None;
        if let Some(n) = released {
            let v = self.volume_at(&n, pos.x, kind);
            self.set_volume(n.id, v, true, kind, cx);
        }
    }

    pub fn start_block_drag(&mut self, port: u32, pos: Point) {
        self.connect_from_port_id = Some(port);
        self.connect_from_dir = self.get_port_direction(port);
        self.connect_blocking = true;
        self.connect_press = pos;
        self.connect_mouse = pos;
    }

    pub fn start_connect_drag(&mut self, port: u32, pos: Point) {
        self.pin_tip = None;
        self.connect_from_port_id = Some(port);
        self.connect_from_dir = self.get_port_direction(port);
        self.connect_mouse = pos;
        let dir = self.connect_from_dir.clone();
        self.connect_all_count = self.connect_all_sources(port, &dir).len();
        self.connect_all_pairs.clear();
    }

    pub fn drag_connection(&mut self, pos: Point, cx: &mut Cx) {
        if self.space_held {
            self.pan_by(pos.x - self.last.x, pos.y - self.last.y);
            if !self.space_panning {
                self.space_panning = true;
                self.update_cursor();
            }
        }
        self.last = pos;
        self.connect_mouse = pos;
        if !self.connect_blocking {
            let hover = self.find_port_at(pos.x, pos.y);
            if hover != self.connect_hover_port_id {
                self.connect_hover_port_id = hover;
                self.connect_target_blocked = match (hover, self.connect_from_port_id) {
                    (Some(h), Some(from)) if self.get_port_direction(h) != self.connect_from_dir => {
                        let dir = self.connect_from_dir.clone();
                        !self.blocked_reason_for(from, &dir, h, cx).is_empty()
                    }
                    _ => false,
                };
                self.refresh_connect_all(cx);
            }
        }
        self.request_paint();
    }

    pub fn finish_block_drag(&mut self, pos: Point, cx: &mut Cx) {
        let moved = (pos.x - self.connect_press.x).abs() > 4.0 || (pos.y - self.connect_press.y).abs() > 4.0;
        let from = self.connect_from_port_id;
        let dir = std::mem::take(&mut self.connect_from_dir);
        self.connect_from_port_id = None;
        self.connect_blocking = false;
        self.request_paint();
        let Some(from) = from else {
            return;
        };
        if !moved {
            self.open_port_menu(from);
            return;
        }
        if let Some(to) = self.find_port_at(pos.x, pos.y)
            && to != from
            && self.get_port_direction(to) != dir
            && self.get_port_node_id(to) != self.get_port_node_id(from)
        {
            if dir == "Output" {
                cx.ctl().block_ports(from, to);
            } else {
                cx.ctl().block_ports(to, from);
            }
        }
    }

    fn reset_connect(&mut self) {
        self.connect_from_port_id = None;
        self.connect_from_dir.clear();
        self.connect_hover_port_id = None;
        self.connect_target_blocked = false;
        self.connect_all_count = 0;
        self.connect_all_pairs.clear();
        self.request_paint();
    }

    pub fn finish_connect_all(&mut self, pos: Point, cx: &mut Cx) {
        self.connect_hover_port_id = self.find_port_at(pos.x, pos.y);
        self.shift_held = true;
        self.refresh_connect_all(cx);
        let pairs = self.connect_all_pairs.clone();
        let dir = self.connect_from_dir.clone();
        self.connect_all(&pairs, &dir, cx);
        self.reset_connect();
    }

    pub fn finish_connect(&mut self, pos: Point, cx: &mut Cx) {
        if let (Some(target), Some(origin)) = (self.find_port_at(pos.x, pos.y), self.connect_from_port_id)
            && target != origin
        {
            let target_dir = self.get_port_direction(target);
            let from_port = self.snap_target_port(origin);
            let to_port = self.snap_target_port(target);
            let from_node = self.get_port_node_id(from_port);
            let to_node = self.get_port_node_id(to_port);
            let dir = self.connect_from_dir.clone();
            if target_dir != dir && from_node != to_node && from_port != to_port {
                let why = self.blocked_reason_for(from_port, &dir, to_port, cx);
                let output = dir == "Output";
                let out_p = if output { from_port } else { to_port };
                let in_p = if output { to_port } else { from_port };
                let orig_out = if output { origin } else { target };
                let orig_in = if output { target } else { origin };
                let skipping = if out_p != orig_out || in_p != orig_in {
                    self.find_link_by_ports(orig_out, orig_in).cloned()
                } else {
                    None
                };
                if !why.is_empty() {
                    self.show_toast(format!("Blocked by rule {why}. Remove the block to connect."));
                } else if let Some(old) = skipping {
                    self.connect_replacing(out_p, in_p, &old, cx);
                } else {
                    self.connect_ports(out_p, in_p, cx);
                }
            }
        }
        self.reset_connect();
    }

    pub fn press_node(&mut self, node_id: u32, pos: Point) {
        let selected = self.selected_nodes.contains_key(&node_id);
        if self.modifiers.control() {
            self.toggle_node_selected(node_id, selected);
            return;
        }
        if selected && self.selected_node_ids().len() > 1 {
            self.start_group_drag(pos);
        } else {
            self.start_node_drag(node_id, pos);
        }
        self.request_paint();
    }

    pub fn toggle_node_selected(&mut self, node_id: u32, selected: bool) {
        if selected {
            self.selected_nodes.remove(&node_id);
        } else {
            let key = self.find_node_data(node_id).map(|n| n.key().to_string()).unwrap_or_default();
            self.selected_nodes.insert(node_id, key);
        }
        self.selected_links.clear();
        self.selected_blocks.clear();
        self.request_paint();
    }

    pub fn start_group_drag(&mut self, pos: Point) {
        self.group_dragging = true;
        for id in self.selected_node_ids() {
            self.mark_hand_placed(id);
            self.node_used(id);
        }
        self.group_drag_origin = self.to_canvas(pos.x, pos.y);
        self.group_drag_start = self
            .selected_nodes
            .keys()
            .filter_map(|id| self.node_positions.get(id).map(|p| (*id, *p)))
            .collect();
    }

    pub fn start_node_drag(&mut self, node_id: u32, pos: Point) {
        let key = self.find_node_data(node_id).map(|n| n.key().to_string()).unwrap_or_default();
        self.selected_nodes = BTreeMap::from([(node_id, key)]);
        self.selected_links.clear();
        self.selected_blocks.clear();
        self.drag_node_id = Some(node_id);
        self.mark_hand_placed(node_id);
        let c = self.to_canvas(pos.x, pos.y);
        let p = self.node_positions.get(&node_id).copied().unwrap_or(Point::ORIGIN);
        self.drag_offset = Point::new(c.x - p.x, c.y - p.y);
        self.drag_start_pos = Some(p);
    }

    pub fn drag_group(&mut self, pos: Point) {
        let c = self.to_canvas(pos.x, pos.y);
        let dx = c.x - self.group_drag_origin.x;
        let dy = c.y - self.group_drag_origin.y;
        let mut adj = (0.0, 0.0);
        self.active_snap_lines.clear();
        if let Some((ref_id, start)) = self.group_drag_start.iter().next().map(|(id, p)| (*id, *p)) {
            let raw = Point::new(start.x + dx, start.y + dy);
            if self.snap_to_grid {
                let g = self.grid_pos(raw);
                adj = (g.x - raw.x, g.y - raw.y);
            } else if self.modifiers.shift() {
                let skip: BTreeSet<u32> = self.selected_nodes.keys().copied().collect();
                let snap = self.compute_snap(ref_id, raw.x, raw.y, &skip);
                adj = (snap.x - raw.x, snap.y - raw.y);
                self.active_snap_lines = snap.lines;
            }
        }
        let starts: Vec<(u32, Point)> = self.group_drag_start.iter().map(|(id, p)| (*id, *p)).collect();
        for (id, p) in starts {
            self.node_positions.insert(id, Point::new(p.x + dx + adj.0, p.y + dy + adj.1));
        }
        self.cards_moved();
    }

    pub fn drag_node(&mut self, pos: Point, cx: &mut Cx) {
        let Some(id) = self.drag_node_id else {
            return;
        };
        let c = self.to_canvas(pos.x, pos.y);
        let raw = Point::new(c.x - self.drag_offset.x, c.y - self.drag_offset.y);
        if self.snap_to_grid {
            let g = self.grid_pos(raw);
            self.node_positions.insert(id, g);
            self.active_snap_lines.clear();
        } else if self.modifiers.shift() {
            let snap = self.compute_snap(id, raw.x, raw.y, &BTreeSet::new());
            self.node_positions.insert(id, Point::new(snap.x, snap.y));
            self.active_snap_lines = snap.lines;
        } else {
            self.node_positions.insert(id, raw);
            self.active_snap_lines.clear();
        }
        self.update_insert_preview(Some(id), cx);
        let docking = self.snap_preview.is_some();
        self.snap_preview = match self.find_node_data(id).cloned() {
            Some(m) if self.is_meter_node(&m) => self.meter_snap_candidate(&m, pos.x, pos.y),
            _ => None,
        };
        if self.snap_preview.is_some() {
            self.insert_preview = None;
        }
        if docking || self.snap_preview.is_some() {
            self.request_paint();
        } else {
            self.cards_moved();
        }
    }

    pub fn finish_group_drag(&mut self, cx: &mut Cx) {
        self.group_dragging = false;
        let skip: BTreeSet<u32> = self.selected_nodes.keys().copied().collect();
        for id in self.selected_node_ids() {
            if self.find_node_data(id).is_some() {
                self.resolve_node_overlap(id, &skip);
            }
        }
        let start = self.group_drag_start.clone();
        self.record_move("move", &start);
        self.persist_layout(cx);
        self.request_paint();
    }

    pub fn drop_meter_on_snap(&mut self, cx: &mut Cx) {
        let sp = self.snap_preview.take();
        self.insert_preview = None;
        let Some(id) = self.drag_node_id else {
            return;
        };
        if let Some(p) = self.drag_start_pos {
            self.node_positions.insert(id, p);
        }
        if let (Some(sp), Some(n)) = (sp, self.find_node_data(id).cloned()) {
            self.snap_meter(&n, &sp.side, cx);
        }
        self.persist_layout(cx);
        self.request_paint();
    }

    pub fn drop_node(&mut self, cx: &mut Cx) {
        let Some(id) = self.drag_node_id else {
            return;
        };
        let mut rewire = None;
        if let Some(link) = self.find_link_under_node(id)
            && self.find_node_data(id).is_some_and(|n| n.kind == "Plugin")
        {
            rewire = self.insert_rewire_entry(link, id, cx);
            cx.ctl().insert_node_on_link(link, id);
        }
        self.insert_preview = None;
        if self.find_node_data(id).is_some() {
            self.resolve_node_overlap(id, &BTreeSet::new());
        }
        let moved = self.drag_start_pos.and_then(|p| self.move_entry("move", &BTreeMap::from([(id, p)])));
        match (rewire, moved) {
            (Some(r), Some(m)) => self.push_undo(HistoryEntry::Group { label: "insert node".into(), parts: vec![m, r] }),
            (Some(r), None) => self.push_undo(r),
            (None, Some(m)) => self.push_undo(m),
            (None, None) => {}
        }
        self.persist_layout(cx);
        self.request_paint();
    }

    pub fn press_block(&mut self, block: &BlockGeom, ctrl: bool) {
        let key = block.pair.key();
        if ctrl {
            if self.selected_blocks.remove(&key).is_none() {
                self.selected_blocks.insert(key, block.pair.clone());
            }
            self.selected_nodes.clear();
        } else {
            self.selected_blocks = BTreeMap::from([(key, block.pair.clone())]);
            self.selected_links.clear();
            self.selected_nodes.clear();
        }
        self.request_paint();
    }

    pub fn press_link(&mut self, link_id: u32, ctrl: bool) {
        let sig = self.find_link_data(link_id).map(LinkSig::of);
        if ctrl {
            if self.selected_links.remove(&link_id).is_none()
                && let Some(s) = sig
            {
                self.selected_links.insert(link_id, s);
            }
        } else {
            self.selected_links = sig.map(|s| BTreeMap::from([(link_id, s)])).unwrap_or_default();
            self.selected_nodes.clear();
            self.selected_blocks.clear();
        }
        self.request_paint();
    }

    pub fn press_empty_canvas(&mut self, pos: Point) {
        let box_shift = self.modifiers.shift();
        let drag_selects = self.drag_action == "select";
        if drag_selects == box_shift {
            self.grab_panning = true;
            self.grab_moved = false;
            self.update_cursor();
            return;
        }
        self.select_additive = (box_shift && !drag_selects) || self.modifiers.control();
        if self.select_additive {
            self.select_base_nodes = self.selected_nodes.clone();
            self.select_base_links = self.selected_links.clone();
        } else {
            self.clear_selection();
        }
        self.select_dragging = true;
        self.select_start = pos;
        self.select_end = pos;
    }

    pub fn pan_with_space(&mut self, pos: Point) {
        if self.space_panning {
            self.pan_by(pos.x - self.last.x, pos.y - self.last.y);
        } else {
            self.space_panning = true;
            self.update_cursor();
        }
        self.last = pos;
    }

    pub fn pan_with_grab(&mut self, pos: Point) {
        if self.grab_panning
            && !self.grab_moved
            && ((pos.x - self.press.x).abs() > 4.0 || (pos.y - self.press.y).abs() > 4.0)
        {
            self.grab_moved = true;
        }
        self.pan_by(pos.x - self.last.x, pos.y - self.last.y);
        self.last = pos;
    }

    pub fn drag_rubber_band(&mut self, pos: Point) {
        self.select_end = pos;
    }

    pub fn finish_rubber_band(&mut self) {
        self.select_dragging = false;
        let dx = (self.select_end.x - self.select_start.x).abs();
        let dy = (self.select_end.y - self.select_start.y).abs();
        if dx > 5.0 || dy > 5.0 {
            let (a, b) = (self.select_start, self.select_end);
            let mut links = self.find_links_in_rect(a.x, a.y, b.x, b.y);
            let mut nodes = self.find_nodes_in_rect(a.x, a.y, b.x, b.y);
            if self.select_additive {
                let mut base_links = self.select_base_links.clone();
                base_links.append(&mut links);
                links = base_links;
                let mut base_nodes = self.select_base_nodes.clone();
                base_nodes.append(&mut nodes);
                nodes = base_nodes;
            }
            self.selected_links = links;
            self.selected_nodes = nodes;
        }
        self.select_additive = false;
        self.request_paint();
    }
}

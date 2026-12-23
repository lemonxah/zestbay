use std::collections::BTreeMap;
use std::sync::Arc;

use iced::{Point, Rectangle};

use super::types::{BlockGeom, Button, ButtonHit, LinkSig, NodeData};
use super::{ContextRequest, GraphView};
use super::types::WireId;
use crate::gui::backend::landing::{Aim, Drag, Drawn, Landing, Reach};
use crate::gui::backend::planner::{Ask, Ground};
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
                    self.open_node_profile_menu(&n);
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
                    let key = n.key().to_string();
                    cx.ctl().desk(move |desk, _| desk.toggle_expanded(&key));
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
            Button::Card(spot) => self.press_card_button(hit.node_id, spot, pos, cx),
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

    fn start_connect(&mut self, port: u32, pos: Point, cx: &mut Cx) {
        self.connect_from_port_id = Some(port);
        self.connect_from_dir = self.get_port_direction(port);
        self.connect_mouse = pos;
        self.reach = Reach::default();
        self.aim = Aim::default();
        cx.ctl().ask_desk(move |desk, _| desk.reach(port), move |graph, reach, _| {
            if graph.connect_from_port_id == Some(port) {
                graph.reach = reach;
                graph.request_paint();
            }
        });
    }

    pub fn start_block_drag(&mut self, port: u32, pos: Point, cx: &mut Cx) {
        self.start_connect(port, pos, cx);
        self.connect_blocking = true;
        self.connect_press = pos;
    }

    pub fn start_connect_drag(&mut self, port: u32, pos: Point, cx: &mut Cx) {
        self.pin_tip = None;
        self.start_connect(port, pos, cx);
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
                self.refresh_connect_target(cx);
            }
        }
        self.request_paint();
    }

    pub fn finish_block_drag(&mut self, pos: Point, cx: &mut Cx) {
        let moved = (pos.x - self.connect_press.x).abs() > 4.0 || (pos.y - self.connect_press.y).abs() > 4.0;
        let from = self.connect_from_port_id;
        self.end_connect();
        match (from, self.find_port_at(pos.x, pos.y)) {
            (Some(from), _) if !moved => self.open_port_menu(from),
            (Some(from), Some(to)) => cx.ctl().desk(move |desk, ctl| desk.block_between(from, to, ctl)),
            _ => {}
        }
    }

    pub fn finish_connect(&mut self, pos: Point, cx: &mut Cx) {
        if let (Some(drop), Some(from)) = (self.find_port_at(pos.x, pos.y), self.connect_from_port_id) {
            let all = self.modifiers.shift();
            cx.ctl().desk(move |desk, ctl| desk.join(from, drop, all, ctl));
        }
        self.end_connect();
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
    }

    pub fn toggle_node_selected(&mut self, node_id: u32, selected: bool) {
        let before = self.selected_nodes.clone();
        if selected {
            self.selected_nodes.remove(&node_id);
        } else {
            let key = self.find_node_data(node_id).map(|n| n.key().to_string()).unwrap_or_default();
            self.selected_nodes.insert(node_id, key);
        }
        self.selected_links.clear();
        self.selected_blocks.clear();
        self.selection_changed(&before);
    }

    fn start_drag(&mut self, ids: Vec<u32>, pos: Point) {
        for id in &ids {
            self.hold(*id);
        }
        let from = self.to_canvas(pos.x, pos.y);
        let cards = ids.into_iter().filter_map(|id| Some((id, *self.node_positions.get(&id)?))).collect();
        self.edge_pointer = None;
        self.drag_turn += 1;
        self.drag_changed = false;
        self.drag = Drag { turn: self.drag_turn, cards, from, pointer: from, ..Drag::default() };
        self.ground = Ground { turn: self.drag_turn, ..Ground::default() };
        self.let_go();
        self.renew_ground();
        self.plan_ground();
    }

    pub fn start_group_drag(&mut self, pos: Point) {
        self.group_dragging = true;
        self.drag_node_id = None;
        let ids = self.selected_node_ids();
        for id in &ids {
            self.node_used(*id);
        }
        self.start_drag(ids, pos);
    }

    pub fn start_node_drag(&mut self, node_id: u32, pos: Point) {
        let key = self.find_node_data(node_id).map(|n| n.key().to_string()).unwrap_or_default();
        let before = std::mem::replace(&mut self.selected_nodes, BTreeMap::from([(node_id, key)]));
        let wires = !self.selected_links.is_empty() || !self.selected_blocks.is_empty();
        self.selected_links.clear();
        self.selected_blocks.clear();
        if wires || before != self.selected_nodes {
            self.selection_changed(&before);
        }
        self.drag_node_id = Some(node_id);
        self.group_dragging = false;
        self.start_drag(vec![node_id], pos);
    }

    pub fn is_dragging_cards(&self) -> bool {
        self.group_dragging || self.drag_node_id.is_some()
    }

    pub(super) fn renew_ground(&mut self) {
        self.ground.board = Arc::new(self.board.clone());
        self.ground_changed = true;
    }

    pub(super) fn plan_ground(&mut self) {
        if self.drag.cards.is_empty() {
            return;
        }
        let in_hand = |id| self.drag.cards.contains_key(id);
        let drawn = self.links.iter().filter(|l| !in_hand(&l.output_node_id) && !in_hand(&l.input_node_id));
        let wires: Vec<Drawn> = drawn
            .filter_map(|link| {
                let (a, b) = (self.port_positions.get(&link.output_port_id)?, self.port_positions.get(&link.input_port_id)?);
                let line = || self.wire_polyline(a.cx, a.cy, b.cx, b.cy, Some(&WireId::Link(link.id)));
                (!self.is_snap_internal(a, b)).then(|| Drawn { link: link.id, cards: [a.node_id, b.node_id], line: line() })
            })
            .collect();
        if *self.ground.wires != wires {
            self.ground.wires = Arc::new(wires);
            self.ground_changed = true;
        }
    }

    pub fn take_asks(&mut self) -> Vec<Ask> {
        let ground = std::mem::take(&mut self.ground_changed).then(|| Ask::Ground(self.ground.clone()));
        let drag = std::mem::take(&mut self.drag_changed).then(|| Ask::Drag(self.drag.clone()));
        let job = self.route_job.take().filter(|job| self.asked_routes.as_ref() != Some(job));
        if job.is_some() {
            self.asked_routes.clone_from(&job);
        }
        ground.into_iter().chain(drag).chain(job.map(Ask::Routes)).collect()
    }

    pub fn drag_cards(&mut self, pos: Point) {
        self.edge_pointer = Some(pos);
        let corner = self.to_canvas(0.0, 0.0);
        self.drag.pointer = self.to_canvas(pos.x, pos.y);
        self.drag.guides = self.modifiers.shift();
        self.drag.seen = Rectangle { x: corner.x, y: corner.y, width: self.width() / self.zoom, height: self.height() / self.zoom };
        self.drag.moved = true;
        self.drag_changed = true;
    }

    pub fn show_landing(&mut self, landing: Landing, cx: &mut Cx) {
        if !self.is_dragging_cards() || landing.turn != self.drag.turn {
            return;
        }
        let docking = self.snap_preview.is_some() || landing.meter.is_some();
        self.board.node_positions.extend(landing.places);
        self.active_snap_lines = landing.lines;
        self.snap_preview = landing.meter;
        self.preview_insert(landing.link.zip(self.drag_node_id), cx);
        if docking {
            self.request_paint();
        } else {
            self.cards_moved();
        }
    }

    pub fn finish_drag(&mut self, cx: &mut Cx) {
        self.edge_pointer = None;
        self.clear_insert_preview();
        self.group_dragging = false;
        self.drag_node_id = None;
        self.snap_preview = None;
        self.drag_changed = false;
        self.ground_changed = false;
        let drag = std::mem::take(&mut self.drag);
        let wires = std::mem::take(&mut self.ground).wires;
        let ids: Vec<u32> = drag.cards.keys().copied().collect();
        self.sent_drop(&ids);
        cx.ctl().ask_desk(move |desk, ctl| desk.drop_cards(&drag, &wires, ctl), move |graph, (), _| graph.drop_settled(&ids));
    }

    pub fn toggle_pinned(&mut self, node: &NodeData, cx: &mut Cx) {
        let key = node.key().to_string();
        cx.ctl().desk(move |desk, _| desk.toggle_pinned(&key));
    }

    pub fn set_node_style(&mut self, node: &NodeData, field: &'static str, value: serde_json::Value, cx: &mut Cx) {
        let key = node.key().to_string();
        cx.ctl().desk(move |desk, _| desk.set_node_style(&key, field, value));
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
            let before = std::mem::replace(&mut self.selected_nodes, nodes);
            self.selection_changed(&before);
        }
        self.select_additive = false;
    }
}

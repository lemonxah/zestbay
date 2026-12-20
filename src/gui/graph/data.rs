use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use super::subgraphs::Viewport;
use super::types::{LinkData, NodeData};
use super::{GraphView, Held};
use crate::gui::backend::board::Board;
use crate::gui::screen::Cx;

impl GraphView {
    pub fn adopt(&mut self, board: Board, cx: &mut Cx) {
        let before = std::mem::replace(&mut self.board, board);
        if before.session != self.session {
            self.forget_session();
            self.show_view(Viewport::default(), cx);
        } else if before.current_subgraph != self.current_subgraph {
            self.leave_view(&before.current_subgraph, cx);
        }
        self.load_viewport_once(cx);
        self.keep_held_places(&before);
        self.tell_view(cx);
        if self.is_dragging_cards() {
            self.renew_ground();
        }
        if self.look != before.look {
            self.prune_selection();
            self.prune_local_plugin_state();
            self.prune_added_nodes();
            if self.insert_preview.is_some() && self.drag_node_id.is_some() {
                let asked = self.insert_asked.take();
                self.preview_insert(asked, cx);
            }
            self.fit_view_if_needed();
            self.request_paint();
        } else if self.node_positions != before.node_positions {
            self.cards_moved();
        }
    }

    fn forget_session(&mut self) {
        self.viewport_save_at = None;
        self.viewport_loaded = false;
        self.pending_plugin_position = None;
        self.added_nodes.clear();
        self.held.clear();
        self.drag_node_id = None;
        self.group_dragging = false;
        self.selected_nodes.clear();
        self.selected_links.clear();
        self.selected_blocks.clear();
        self.quiet_cues();
        self.main_viewport = None;
    }

    fn keep_held_places(&mut self, before: &Board) {
        let places = &mut self.board.node_positions;
        self.held.retain(|id, held| {
            let Some(place) = places.get_mut(id) else {
                return false;
            };
            held.place = *place;
            if let Some(here) = before.node_positions.get(id) {
                *place = *here;
            }
            true
        });
    }

    pub fn hold(&mut self, id: u32) {
        if let Some(place) = self.board.node_positions.get(&id) {
            self.held.entry(id).or_insert(Held { place: *place, drops: 0 });
        }
    }

    pub fn let_go(&mut self) {
        let dragged = self.is_dragging_cards().then_some(&self.drag.cards);
        let places = &mut self.board.node_positions;
        let mut moved = false;
        self.held.retain(|id, held| {
            let keep = held.drops > 0 || dragged.is_some_and(|cards| cards.contains_key(id));
            if !keep {
                moved |= places.insert(*id, held.place) != Some(held.place);
            }
            keep
        });
        if moved {
            self.cards_moved();
        }
    }

    pub fn sent_drop(&mut self, ids: &[u32]) {
        for id in ids {
            if let Some(held) = self.held.get_mut(id) {
                held.drops += 1;
            }
        }
    }

    pub fn drop_settled(&mut self, ids: &[u32]) {
        for id in ids {
            if let Some(held) = self.held.get_mut(id) {
                held.drops = held.drops.saturating_sub(1);
            }
        }
        self.let_go();
    }

    pub fn show_toast(&mut self, message: impl Into<String>) {
        self.toast = Some(super::Toast { text: message.into(), at: Instant::now() });
    }

    pub fn load_viewport_once(&mut self, cx: &mut Cx) {
        if self.viewport_loaded {
            return;
        }
        let vp = &cx.shown.viewport;
        let num = |k: &str| vp.get(k).and_then(|v| v.as_f64()).map(|v| v as f32);
        if let Some(v) = num("panX") {
            self.pan_x = v;
        }
        if let Some(v) = num("panY") {
            self.pan_y = v;
        }
        if let Some(v) = num("zoom") {
            self.zoom = v;
        }
        self.viewport_loaded = true;
        self.viewport_snapshot = (self.pan_x, self.pan_y, self.zoom);
    }

    pub fn prune_selection(&mut self) {
        let keep: BTreeMap<u32, String> = self
            .selected_nodes
            .iter()
            .filter(|(id, key)| self.find_node_data(**id).is_some_and(|n| n.key() == key.as_str() && !self.is_hidden_key(n.layout_key.as_deref())))
            .map(|(id, k)| (*id, k.clone()))
            .collect();
        if keep.len() != self.selected_nodes.len() {
            self.selected_nodes = keep;
        }
        let links: HashMap<u32, &LinkData> = self.board.links.iter().map(|l| (l.id, l)).collect();
        self.selected_links.retain(|id, sig| sig.matches(links.get(id).copied()));
    }

    pub fn prune_local_plugin_state(&mut self) {
        let nodes: HashMap<u32, &NodeData> = self.board.nodes.iter().map(|n| (n.id, n)).collect();
        self.local_bypass_state
            .retain(|id, _| nodes.get(id).is_some_and(|n| n.plugin_bypassed.is_none()));
        self.local_enabled_state
            .retain(|id, _| nodes.get(id).is_some_and(|n| n.plugin_enabled.is_none()));
    }

    pub fn fit_view_if_needed(&mut self) {
        let (w, h) = (self.width(), self.height());
        if !self.initial_view_checked && !self.nodes.is_empty() && w > 0.0 && h > 0.0 {
            self.initial_view_checked = true;
            if let Some(b) = self.content_bounds()
                && (b.right * self.zoom + self.pan_x < 0.0
                    || b.left * self.zoom + self.pan_x > w
                    || b.bottom * self.zoom + self.pan_y < 0.0
                    || b.top * self.zoom + self.pan_y > h)
            {
                self.fit_to_view();
            }
        }
        if self.fit_after_refresh && !self.nodes.is_empty() && w > 0.0 && h > 0.0 {
            self.fit_after_refresh = false;
            self.fit_later = true;
        }
    }
}

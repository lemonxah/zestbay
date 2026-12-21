use std::collections::BTreeMap;

use super::{ContextRequest, GraphView};
use crate::gui::backend::desk::{Chosen, Delete, Deletion};
use crate::gui::backend::landing::Aim;
use crate::gui::screen::Cx;

impl GraphView {
    fn live_selected_links(&self) -> Vec<u32> {
        self.selected_links
            .iter()
            .filter(|(id, sig)| sig.matches(self.find_link_data(**id)))
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn disconnect_links(&mut self, ids: Vec<u32>, cx: &mut Cx) {
        if !ids.is_empty() {
            cx.ctl().desk(move |desk, ctl| desk.disconnect_links(&ids, ctl));
        }
    }

    pub fn delete_selected_links(&mut self, cx: &mut Cx) {
        let ids = self.live_selected_links();
        if !ids.is_empty() {
            self.disconnect_links(ids, cx);
            self.selected_links.clear();
            self.request_paint();
        }
    }

    pub fn nudge_selection(&mut self, dx: f32, dy: f32, big: bool, cx: &mut Cx) -> bool {
        let ids = self.selected_node_ids();
        if ids.is_empty() {
            return false;
        }
        for id in &ids {
            self.node_used(*id);
        }
        cx.ctl().desk(move |desk, _| desk.nudge(&ids, dx, dy, big));
        true
    }

    pub fn delete_selection(&mut self, cx: &mut Cx) {
        let chosen = Chosen {
            nodes: self.selected_node_ids(),
            links: self.live_selected_links(),
            rules: self.selected_blocks.values().cloned().collect(),
        };
        cx.ctl().ask_desk(move |desk, ctl| desk.delete_chosen(&chosen, ctl), Self::answer_delete);
    }

    pub fn answer_delete(&mut self, answer: Deletion, _: &mut Cx) {
        match answer {
            Deletion::Nothing => {}
            Deletion::Done => self.clear_selection(),
            Deletion::Confirm(plan) => self.confirm_delete(*plan),
        }
    }

    pub fn confirm_delete(&mut self, plan: Delete) {
        self.delete_plan = Some(plan);
        self.context_request = Some(ContextRequest::DeleteSelection);
    }

    pub fn cancel_delete(&mut self) {
        self.delete_plan = None;
    }

    pub fn perform_delete(&mut self, cx: &mut Cx) {
        let Some(plan) = self.delete_plan.take() else {
            return;
        };
        cx.ctl().desk(move |desk, ctl| desk.delete(plan, ctl));
        self.clear_selection();
    }

    pub fn refresh_connect_target(&mut self, cx: &mut Cx) {
        let (Some(from), Some(hover), false) = (self.connect_from_port_id, self.connect_hover_port_id, self.connect_blocking) else {
            self.aim = Aim::default();
            return;
        };
        let all = self.shift_held;
        cx.ctl().ask_desk(move |desk, ctl| desk.aim(from, hover, all, ctl), move |graph, aim, _| {
            let asked = (Some(from), Some(hover), all);
            if asked == (graph.connect_from_port_id, graph.connect_hover_port_id, graph.shift_held) {
                graph.aim = aim;
                graph.request_paint();
            }
        });
    }

    pub fn block_links(&mut self, link_ids: &[u32], cx: &mut Cx) {
        let ids = link_ids.to_vec();
        cx.ctl().desk(move |desk, ctl| desk.block_links(&ids, ctl));
        self.selected_links.clear();
        self.request_paint();
    }

    pub fn block_selected_links(&mut self, cx: &mut Cx) {
        let ids = self.live_selected_links();
        if !ids.is_empty() {
            self.block_links(&ids, cx);
        }
    }

    pub fn clear_selection(&mut self) {
        if self.has_selection() {
            self.selected_links.clear();
            self.selected_blocks.clear();
            let before = std::mem::take(&mut self.selected_nodes);
            self.selection_changed(&before);
        }
    }

    pub fn selection_changed(&mut self, before: &BTreeMap<u32, String>) {
        let now = &self.selected_nodes;
        let gone = before.keys().filter(|id| !now.contains_key(*id));
        let new = now.keys().filter(|id| !before.contains_key(*id));
        self.repaint_nodes(gone.chain(new).copied());
        self.repaint_wires();
        if self.gradient_wires {
            self.flow_paths = self.compute_flow_paths();
        }
    }
}

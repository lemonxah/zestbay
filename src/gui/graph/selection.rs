use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, Instant};

use iced::Point;

use super::history::{counted, plural, HistoryEntry};
use super::types::NodeData;
use super::{ContextRequest, GraphView};
use crate::gui::screen::Cx;

pub const NUDGE_SETTLE: Duration = Duration::from_millis(700);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeletePlan {
    pub links: Vec<u32>,
    pub plugins: Vec<NodeData>,
    pub subgraphs: Vec<NodeData>,
    pub vdevs: Vec<NodeData>,
    pub hide: Vec<NodeData>,
    pub blocks: Vec<(String, String)>,
}

impl GraphView {
    fn live_selected_links(&self) -> Vec<u32> {
        self.selected_links
            .iter()
            .filter(|(id, sig)| sig.matches(self.find_link_data(**id)))
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn delete_selected_links(&mut self, cx: &mut Cx) {
        let ids = self.live_selected_links();
        if self.disconnect_links(&ids, cx) > 0 {
            self.selected_links.clear();
            self.request_paint();
        }
    }

    pub fn nudge_selection(&mut self, dx: f32, dy: f32, big: bool, cx: &mut Cx) -> bool {
        let _ = cx;
        let ids = self.selected_node_ids();
        if ids.is_empty() {
            return false;
        }
        let step = if self.snap_to_grid { self.grid_size } else if big { 10.0 } else { 1.0 };
        let mut from = BTreeMap::new();
        for id in &ids {
            let Some(p) = self.node_positions.get(id).copied() else {
                continue;
            };
            from.insert(*id, p);
            self.node_positions.insert(*id, Point::new(p.x + dx * step, p.y + dy * step));
            self.mark_hand_placed(*id);
            self.node_used(*id);
        }
        let continuing = self.nudge_at.is_some()
            && self.nudge_entry.is_some()
            && self.undo_stack.last() == self.nudge_entry.as_ref();
        if continuing {
            let positions: Vec<(String, Point)> = match self.undo_stack.last() {
                Some(HistoryEntry::Move { items, .. }) => items
                    .iter()
                    .filter_map(|it| {
                        let nid = self.node_id_for_key(&it.key)?;
                        self.node_positions.get(&nid).map(|p| (it.key.clone(), *p))
                    })
                    .collect(),
                _ => Vec::new(),
            };
            if let Some(HistoryEntry::Move { items, .. }) = self.undo_stack.last_mut() {
                for it in items.iter_mut() {
                    if let Some((_, p)) = positions.iter().find(|(k, _)| *k == it.key) {
                        it.to = *p;
                    }
                }
            }
            self.nudge_entry = self.undo_stack.last().cloned();
        } else {
            self.nudge_entry = self.record_move("move", &from);
        }
        self.nudge_at = Some(Instant::now() + NUDGE_SETTLE);
        self.request_paint();
        true
    }

    pub fn delete_selection(&mut self, cx: &mut Cx) {
        let mut plan = DeletePlan::default();
        let mut removed: HashSet<u32> = HashSet::new();
        for id in self.selected_node_ids() {
            let Some(n) = self.find_node_data(id).cloned() else {
                continue;
            };
            if n.kind == "Plugin" {
                removed.insert(n.id);
                plan.plugins.push(n);
            } else if n.kind == "Subgraph" {
                removed.insert(n.id);
                plan.subgraphs.push(n);
            } else if n.vdev_id.as_deref().is_some_and(|v| !v.is_empty()) {
                removed.insert(n.id);
                plan.vdevs.push(n);
            } else if n.kind != "SubgraphInput" && n.kind != "SubgraphOutput" && !n.key().is_empty() {
                plan.hide.push(n);
            }
        }
        for (id, sig) in &self.selected_links {
            if let Some(l) = self.find_link_data(*id)
                && sig.matches(Some(l))
                && !removed.contains(&l.output_node_id)
                && !removed.contains(&l.input_node_id)
            {
                plan.links.push(l.id);
            }
        }
        for sb in self.selected_blocks.values() {
            for live in &self.blocked_pairs {
                if live.rule_id == sb.rule_id && live.source == sb.source && live.target == sb.target {
                    let seen = plan.blocks.iter().any(|(r, _)| *r == live.rule_id);
                    if !seen {
                        plan.blocks.push((live.rule_id.clone(), live.label.clone()));
                    }
                }
            }
        }
        let destructive = plan.plugins.len() + plan.subgraphs.len() + plan.vdevs.len();
        if destructive + plan.hide.len() + plan.links.len() + plan.blocks.len() == 0 {
            return;
        }
        self.delete_plan = Some(plan);
        if destructive > 0 {
            self.context_request = Some(ContextRequest::DeleteSelection);
        } else {
            self.perform_delete(cx);
        }
    }

    pub fn delete_plan_lines(&self) -> Vec<String> {
        let Some(plan) = &self.delete_plan else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        if !plan.plugins.is_empty() {
            lines.push(format!("Remove {}", counted(plan.plugins.len(), "plugin", "plugins")));
        }
        if !plan.subgraphs.is_empty() {
            let inside_plugins: u32 = plan.subgraphs.iter().map(|s| s.member_count.unwrap_or(0)).sum();
            let inside_subgraphs: u32 = plan.subgraphs.iter().map(|s| s.nested_count.unwrap_or(0)).sum();
            let mut inside = Vec::new();
            if inside_plugins > 0 {
                inside.push(counted(inside_plugins as usize, "plugin", "plugins"));
            }
            if inside_subgraphs > 0 {
                inside.push(counted(inside_subgraphs as usize, "nested subgraph", "nested subgraphs"));
            }
            let tail = if inside.is_empty() {
                String::new()
            } else {
                format!(" and everything inside ({})", inside.join(", "))
            };
            lines.push(format!("Delete {}{tail}", counted(plan.subgraphs.len(), "subgraph", "subgraphs")));
        }
        if !plan.vdevs.is_empty() {
            lines.push(format!("Remove {}", counted(plan.vdevs.len(), "virtual device", "virtual devices")));
        }
        if !plan.hide.is_empty() {
            lines.push(format!(
                "Hide {} (devices and app streams can\u{2019}t be removed)",
                counted(plan.hide.len(), "node", "nodes")
            ));
        }
        if !plan.links.is_empty() {
            lines.push(format!("Disconnect {}", counted(plan.links.len(), "wire", "wires")));
        }
        if !plan.blocks.is_empty() {
            lines.push(format!(
                "Remove {}",
                counted(plan.blocks.len(), "do-not-connect rule", "do-not-connect rules")
            ));
        }
        lines
    }

    pub fn cancel_delete(&mut self) {
        self.delete_plan = None;
    }

    pub fn perform_delete(&mut self, cx: &mut Cx) {
        let Some(plan) = self.delete_plan.take() else {
            return;
        };
        self.disconnect_links(&plan.links, cx);
        if !plan.hide.is_empty() {
            let keys: Vec<String> = plan.hide.iter().map(|n| n.key().to_string()).collect();
            for k in &keys {
                self.hidden_nodes.insert(k.clone());
            }
            self.persist_hidden(cx);
            self.push_undo(HistoryEntry::Hide { label: format!("hide {}", plural(keys.len(), "node", "nodes")), keys });
        }
        for p in &plan.plugins {
            if let Some(n) = self.find_node_data(p.id).cloned() {
                self.forget_meter_when_gone(&n);
            }
            cx.ctl().remove_plugin(p.id);
        }
        for s in &plan.subgraphs {
            cx.ctl().delete_subgraph(s.subgraph_id.clone().unwrap_or_default());
        }
        for v in &plan.vdevs {
            cx.ctl().remove_virtual_device(v.vdev_id.clone().unwrap_or_default());
        }
        if !plan.blocks.is_empty() {
            let mut others = 0;
            for bp in &self.blocked_pairs {
                for (rule, _) in &plan.blocks {
                    if bp.rule_id == *rule && !self.selected_blocks.contains_key(&bp.key()) {
                        others += 1;
                    }
                }
            }
            for (rule, _) in &plan.blocks {
                cx.ctl().remove_rule(rule.clone());
            }
            let what = if plan.blocks.len() == 1 {
                format!("the rule \u{201c}{}\u{201d}", plan.blocks[0].1)
            } else {
                counted(plan.blocks.len(), "do-not-connect rule", "do-not-connect rules")
            };
            let extra = if others > 0 {
                format!(" (it also unblocks {})", counted(others, "other pair", "other pairs"))
            } else {
                String::new()
            };
            self.show_toast(format!("Removed {what}{extra}."));
        }
        self.selected_nodes.clear();
        self.selected_links.clear();
        self.selected_blocks.clear();
        if !plan.hide.is_empty() {
            self.show_toast(format!(
                "Hid {}. Ctrl+Z or right-click \u{203a} Unhide all brings them back.",
                counted(plan.hide.len(), "node", "nodes")
            ));
        }
        self.request_paint();
    }

    pub fn blocked_reason_for(&self, from_port: u32, from_dir: &str, to_port: u32, cx: &mut Cx) -> String {
        if from_dir == "Output" {
            cx.ctl().blocked_reason(from_port, to_port)
        } else {
            cx.ctl().blocked_reason(to_port, from_port)
        }
    }

    pub fn block_links(&mut self, link_ids: &[u32], cx: &mut Cx) {
        let mut pairs: HashSet<(u32, u32)> = HashSet::new();
        for id in link_ids {
            let Some(l) = self.find_link_data(*id) else {
                continue;
            };
            if !pairs.insert((l.output_node_id, l.input_node_id)) {
                continue;
            }
            let lid = l.id;
            cx.ctl().block_link(lid);
        }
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
            self.selected_nodes.clear();
            self.selected_blocks.clear();
            self.request_paint();
        }
    }
}

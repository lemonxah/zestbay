use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, Instant};

use iced::Point;
use serde::Deserialize;
use serde_json::Value;

use super::history::{HistoryEntry, LinkRecord};
use super::{Ctl, Desk, json};
use crate::gui::backend::board::DefaultRole;
use crate::gui::backend::shown::{parse, parse_list};
use crate::gui::backend::landing::{Drag, Drawn, Landing, SnapPreview};
use crate::gui::graph::history::{counted, plural};
use crate::gui::graph::types::{AudioDevice, BlockedPair, InsertPlan, NodeData};

const NUDGE_SETTLE: Duration = Duration::from_millis(700);
const PROFILE_CHECK: Duration = Duration::from_millis(3000);
const DUPLICATE_GAP: f32 = 40.0;
const DEVICE_RESET: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, PartialEq)]
pub struct ProfileSwitch {
    pub id: u32,
    pub index: i32,
    pub name: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Delete {
    pub links: Vec<u32>,
    pub hide: Vec<String>,
    pub plugins: Vec<u32>,
    pub subgraphs: Vec<String>,
    pub vdevs: Vec<String>,
    pub rules: Vec<(String, String)>,
    pub also_unblocked: usize,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chosen {
    pub nodes: Vec<u32>,
    pub links: Vec<u32>,
    pub rules: Vec<BlockedPair>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Deletion {
    Nothing,
    Done,
    Confirm(Box<Delete>),
}

impl Delete {
    pub fn hiding(node: &NodeData) -> Self {
        let lines = vec![format!("Hide \u{201c}{}\u{201d}", node.name)];
        Self { hide: vec![node.key().to_string()], lines, ..Self::default() }
    }

    pub fn removes_for_good(&self) -> bool {
        !(self.plugins.is_empty() && self.subgraphs.is_empty() && self.vdevs.is_empty())
    }

    pub fn only_hides(&self) -> bool {
        !self.hide.is_empty() && !self.removes_for_good() && self.links.is_empty() && self.rules.is_empty()
    }

    fn needs_a_yes(&self) -> bool {
        self.removes_for_good() || !self.hide.is_empty()
    }

    fn is_empty(&self) -> bool {
        !self.removes_for_good() && self.links.is_empty() && self.hide.is_empty() && self.rules.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Moved {
    pub id: u32,
    pub from: Point,
    pub to: Point,
}

fn is_unset(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Bool(on) => !on,
        Value::String(text) => text.is_empty(),
        _ => false,
    }
}

impl Desk {
    pub fn expect_plugin(&mut self, name: String, at: Point) {
        if !name.is_empty() {
            self.awaited_plugins.insert(name, at);
        }
    }

    pub fn toggle_pinned(&mut self, key: &str) {
        if key.is_empty() {
            return;
        }
        if !self.pinned_nodes.remove(key) {
            self.pinned_nodes.insert(key.to_string());
        }
        self.unsaved.pinned = true;
    }

    pub fn toggle_expanded(&mut self, key: &str) {
        if key.is_empty() {
            return;
        }
        if !self.expanded_nodes.remove(key) {
            self.expanded_nodes.insert(key.to_string());
        }
        self.measure();
    }

    pub fn set_node_style(&mut self, key: &str, field: &str, value: Value) {
        if key.is_empty() {
            return;
        }
        let mut entry = self.node_styles.remove(key).unwrap_or_default();
        if is_unset(&value) {
            entry.remove(field);
        } else {
            entry.insert(field.to_string(), value);
        }
        if !entry.is_empty() {
            self.node_styles.insert(key.to_string(), entry);
        }
        self.unsaved.styles = true;
        self.measure();
    }

    pub fn toggle_default_node(&mut self, key: &str, ctl: &mut Ctl) {
        if key.is_empty() {
            return;
        }
        let role = match self.find_node_by_layout_key(key) {
            _ if key == self.default_node_key => Some(DefaultRole::Audio),
            _ if key == self.default_midi_key => Some(DefaultRole::Midi),
            Some(node) => self.default_role(node),
            None => None,
        };
        let toggled = |current: &str| if key == current { String::new() } else { key.to_string() };
        match role {
            Some(DefaultRole::Audio) => {
                self.default_node_key = toggled(&self.default_node_key);
                ctl.as_mut().set_default_node(self.default_node_key.clone());
            }
            Some(DefaultRole::Midi) => {
                self.default_midi_key = toggled(&self.default_midi_key);
                ctl.as_mut().set_default_midi(self.default_midi_key.clone());
            }
            None => return,
        }
        self.measure();
    }

    pub fn hide(&mut self, keys: Vec<String>) {
        if keys.is_empty() {
            return;
        }
        self.hidden_nodes.extend(keys.iter().cloned());
        self.hidden_changed();
        self.push_undo(HistoryEntry::Hide { label: format!("hide {}", plural(keys.len(), "node", "nodes")), keys });
    }

    pub fn unhide(&mut self, key: &str) {
        if !self.hidden_nodes.remove(key) {
            return;
        }
        self.hidden_changed();
        let back: Vec<u32> = self.nodes.iter().filter(|n| n.key() == key).map(|n| n.id).collect();
        self.remark(move |graph, _| graph.note_appeared(&back));
    }

    pub fn unhide_all(&mut self) {
        self.snap_suspended.clear();
        self.snap_unanchored_since.clear();
        self.hidden_nodes.clear();
        self.hidden_changed();
    }

    pub fn remove_plugin(&mut self, node_id: u32, ctl: &mut Ctl) {
        if let Some(node) = self.find_node_data(node_id).cloned() {
            self.forget_meter_when_gone(&node);
        }
        ctl.as_mut().remove_plugin(node_id);
    }

    pub fn create_subgraph(&mut self, members: &[u32], config: String, at: Option<Point>, ctl: &mut Ctl) {
        let places = members.iter().filter_map(|id| self.node_positions.get(id).copied());
        let corner = places.reduce(|a, b| Point::new(a.x.min(b.x), a.y.min(b.y)));
        let id = ctl.as_mut().create_subgraph(json(&members.to_vec()), config);
        if let Some(at) = at.or(corner).filter(|_| !id.is_empty()) {
            let at = self.grid_pos(at);
            self.saved_layout.insert(format!("Subgraph:{id}"), [at.x, at.y]);
            self.unsaved.layout = true;
        }
    }

    pub fn duplicate_subgraph(&mut self, node_id: u32, ctl: &mut Ctl) {
        let (Some(node), Some(p)) = (self.find_node_data(node_id), self.node_positions.get(&node_id)) else {
            return;
        };
        let at = self.grid_pos(Point::new(p.x + self.get_node_width(node_id) + DUPLICATE_GAP, p.y));
        let id = node.subgraph_id.clone().unwrap_or_default();
        ctl.as_mut().duplicate_subgraph(id, f64::from(at.x), f64::from(at.y));
    }

    pub fn insert_template(&mut self, file: String, at: Point, ctl: &mut Ctl) {
        let at = self.grid_pos(at);
        let placed = ctl.as_mut().insert_subgraph_template(file, f64::from(at.x), f64::from(at.y));
        self.put_inserted_places(&placed);
    }

    pub fn put_inserted_places(&mut self, result: &str) {
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct Inserted {
            layout: HashMap<String, [f32; 2]>,
        }
        self.saved_layout.extend(parse::<Inserted>(result).layout);
        self.unsaved.layout = true;
    }

    fn put_moved(&mut self, moves: &[Moved]) -> BTreeMap<u32, Point> {
        let mut from = BTreeMap::new();
        for m in moves {
            if self.find_node_data(m.id).is_some() {
                self.node_positions.insert(m.id, m.to);
                self.mark_hand_placed(m.id);
                from.insert(m.id, m.from);
            }
        }
        from
    }

    pub fn drop_cards(&mut self, drag: &Drag, wires: &[Drawn], ctl: &mut Ctl) {
        let Landing { places, meter, link, .. } = if drag.moved { self.land(drag, wires) } else { Landing::default() };
        if let Some(SnapPreview { meter_id, side, .. }) = meter {
            return self.snap_meter(meter_id, &side, ctl);
        }
        let moves: Vec<Moved> = places.iter().map(|(id, to)| Moved { id: *id, from: drag.cards[id], to: *to }).collect();
        if moves.iter().all(|m| m.from == m.to) {
            if let [id] = drag.cards.keys().copied().collect::<Vec<_>>()[..] {
                self.mark_hand_placed(id);
            }
            return;
        }
        match (link, moves.as_slice()) {
            (Some(link), [one]) => self.drop_on_link(*one, link, ctl),
            _ => self.drop_nodes(&moves),
        }
    }

    pub(super) fn drop_nodes(&mut self, moves: &[Moved]) {
        let from = self.put_moved(moves);
        let together: BTreeSet<u32> = from.keys().copied().collect();
        for id in &together {
            self.resolve_node_overlap(*id, &together);
        }
        self.record_move("move", &from);
        self.remember_places();
    }

    fn drop_on_link(&mut self, moved: Moved, link: u32, ctl: &mut Ctl) {
        let from = self.put_moved(&[moved]);
        self.resolve_node_overlap(moved.id, &BTreeSet::new());
        let moves = self.move_entry("move", &from);
        let links: HashMap<u32, LinkRecord> = self.links.iter().map(|l| (l.id, self.link_record(l))).collect();
        let plan = InsertPlan::read(ctl.as_mut(), link, moved.id);
        ctl.as_mut().insert_node_on_link(link, moved.id);
        let rewire = plan.and_then(|plan| self.rewire_entry(&plan, &links));
        match (rewire, moves) {
            (Some(r), Some(m)) => self.push_undo(HistoryEntry::Group { label: "insert node".into(), parts: vec![m, r] }),
            (Some(entry), None) | (None, Some(entry)) => self.push_undo(entry),
            (None, None) => {}
        }
        self.remember_places();
    }

    pub fn nudge(&mut self, ids: &[u32], dx: f32, dy: f32, big: bool) {
        let step = if self.snap_to_grid { self.grid_size } else if big { 10.0 } else { 1.0 };
        let mut from = BTreeMap::new();
        for id in ids {
            let Some(p) = self.node_positions.get(id).copied() else {
                continue;
            };
            from.insert(*id, p);
            self.node_positions.insert(*id, Point::new(p.x + dx * step, p.y + dy * step));
            self.mark_hand_placed(*id);
        }
        let continuing =
            self.nudge_at.is_some() && self.nudge_entry.is_some() && self.undo_stack.last() == self.nudge_entry.as_ref();
        if continuing {
            let mut entry = self.undo_stack.pop();
            if let Some(HistoryEntry::Move { items, .. }) = &mut entry {
                for item in items {
                    if let Some(to) = self.node_id_for_key(&item.key).and_then(|id| self.node_positions.get(&id)) {
                        item.to = *to;
                    }
                }
            }
            self.undo_stack.extend(entry.clone());
            self.nudge_entry = entry;
        } else {
            self.nudge_entry = self.record_move("move", &from);
        }
        self.nudge_at = Some(Instant::now() + NUDGE_SETTLE);
    }

    pub fn delete_chosen(&mut self, chosen: &Chosen, ctl: &mut Ctl) -> Deletion {
        let blocked = parse_list(&ctl.as_mut().get_blocked_pairs_json());
        let plan = self.plan_delete(chosen, &blocked);
        if plan.is_empty() {
            Deletion::Nothing
        } else if plan.needs_a_yes() {
            Deletion::Confirm(Box::new(plan))
        } else {
            self.delete(plan, ctl);
            Deletion::Done
        }
    }

    pub(super) fn plan_delete(&self, chosen: &Chosen, blocked: &[BlockedPair]) -> Delete {
        let mut plan = Delete::default();
        let mut removed = BTreeSet::new();
        let mut hidden_name = "";
        let (mut inside_plugins, mut inside_subgraphs) = (0, 0);
        for n in chosen.nodes.iter().filter_map(|id| self.find_node_data(*id)) {
            let vdev = n.vdev_id.as_deref().filter(|v| !v.is_empty());
            if n.kind == "Plugin" {
                plan.plugins.push(n.id);
            } else if n.kind == "Subgraph" {
                inside_plugins += n.member_count.unwrap_or(0) as usize;
                inside_subgraphs += n.nested_count.unwrap_or(0) as usize;
                plan.subgraphs.push(n.subgraph_id.clone().unwrap_or_default());
            } else if let Some(vdev) = vdev {
                plan.vdevs.push(vdev.to_string());
            } else {
                if n.kind != "SubgraphInput" && n.kind != "SubgraphOutput" && !n.key().is_empty() {
                    plan.hide.push(n.key().to_string());
                    hidden_name = &n.name;
                }
                continue;
            }
            removed.insert(n.id);
        }
        let links = chosen.links.iter().filter_map(|id| self.find_link_data(*id));
        plan.links = links
            .filter(|l| !removed.contains(&l.output_node_id) && !removed.contains(&l.input_node_id))
            .map(|l| l.id)
            .collect();
        let is_chosen = |pair: &BlockedPair| chosen.rules.iter().any(|c| c.key() == pair.key());
        for pair in blocked.iter().filter(|pair| is_chosen(pair)) {
            if !plan.rules.iter().any(|(rule, _)| *rule == pair.rule_id) {
                plan.rules.push((pair.rule_id.clone(), pair.label.clone()));
            }
        }
        plan.also_unblocked = blocked
            .iter()
            .filter(|pair| plan.rules.iter().any(|(rule, _)| *rule == pair.rule_id) && !is_chosen(pair))
            .count();

        let mut inside = Vec::new();
        if inside_plugins > 0 {
            inside.push(counted(inside_plugins, "plugin", "plugins"));
        }
        if inside_subgraphs > 0 {
            inside.push(counted(inside_subgraphs, "nested subgraph", "nested subgraphs"));
        }
        let inside = if inside.is_empty() { String::new() } else { format!(" and everything inside ({})", inside.join(", ")) };
        let cant = " (devices and app streams can\u{2019}t be removed)";
        for (verb, count, one, many, tail) in [
            ("Remove", plan.plugins.len(), "plugin", "plugins", ""),
            ("Delete", plan.subgraphs.len(), "subgraph", "subgraphs", inside.as_str()),
            ("Remove", plan.vdevs.len(), "virtual device", "virtual devices", ""),
            ("Hide", plan.hide.len(), "node", "nodes", cant),
            ("Disconnect", plan.links.len(), "wire", "wires", ""),
            ("Remove", plan.rules.len(), "do-not-connect rule", "do-not-connect rules", ""),
        ] {
            if count == 1 && verb == "Hide" {
                plan.lines.push(format!("Hide \u{201c}{hidden_name}\u{201d}{tail}"));
            } else if count > 0 {
                plan.lines.push(format!("{verb} {}{tail}", counted(count, one, many)));
            }
        }
        plan
    }

    pub fn delete(&mut self, plan: Delete, ctl: &mut Ctl) {
        let Delete { links, hide, plugins, subgraphs, vdevs, rules, also_unblocked, .. } = plan;
        self.disconnect_links(&links, ctl);
        let hidden = hide.len();
        self.hide(hide);
        for id in plugins {
            self.remove_plugin(id, ctl);
        }
        for id in subgraphs {
            ctl.as_mut().delete_subgraph(id);
        }
        for id in vdevs {
            ctl.as_mut().remove_virtual_device(id);
        }
        for (rule, _) in &rules {
            ctl.as_mut().remove_rule(rule.clone());
        }
        if !rules.is_empty() {
            let what = match rules.as_slice() {
                [(_, label)] => format!("the rule \u{201c}{label}\u{201d}"),
                _ => counted(rules.len(), "do-not-connect rule", "do-not-connect rules"),
            };
            let extra = if also_unblocked > 0 {
                format!(" (it also unblocks {})", counted(also_unblocked, "other pair", "other pairs"))
            } else {
                String::new()
            };
            self.say(format!("Removed {what}{extra}."));
        }
        if hidden > 0 {
            self.say(format!(
                "Hid {}. Ctrl+Z or the warning triangle at the top right brings them back.",
                counted(hidden, "node", "nodes")
            ));
        }
    }

    pub fn pick_card_size(&mut self, row: f32, name: &str, size: &str) {
        let moved = self.set_card_size(row, self.node_max_width);
        let tail = if moved > 0 { format!("; {} moved apart (Ctrl+Z undoes)", counted(moved, "node", "nodes")) } else { String::new() };
        self.say(format!(
            "Card density: {name} ({size} px rows). Cards resized{tail}. Use Re-space now or Auto layout to tidy the rest."
        ));
    }

    pub fn switch_profile(&mut self, switch: ProfileSwitch, ctl: &mut Ctl) {
        ctl.as_mut().set_device_profile(switch.id, switch.index);
        self.say(format!("Switching {} to {}\u{2026}", switch.name, switch.label));
        self.profile_check = Some((Instant::now() + PROFILE_CHECK, switch));
    }

    pub(super) fn check_profile(&mut self, switch: &ProfileSwitch) {
        let ProfileSwitch { id, index, name, label } = switch;
        let on_it = |d: &AudioDevice| d.id == *id && d.current == Some(*index);
        if self.audio_devices.iter().any(on_it) {
            self.say(format!("{name} is now on {label}."));
        } else {
            self.say(format!(
                "{name} did not switch to {label}. The device may not support it while in use; try Reset device or Restart PipeWire."
            ));
        }
    }

    pub fn reset_device(&mut self, device_id: u32, ctl: &mut Ctl) {
        let Some(device) = self.audio_devices.iter().find(|d| d.id == device_id) else {
            return;
        };
        let off = device.profiles.iter().find(|p| p.name == "off").map(|p| p.index);
        let (Some(off), Some(current)) = (off, device.current.filter(|i| *i >= 0)) else {
            return;
        };
        if off == current {
            return;
        }
        let text = format!("Resetting {}\u{2026}", device.name);
        ctl.as_mut().set_device_profile(device_id, off);
        self.device_reset = Some((Instant::now() + DEVICE_RESET, device_id, current));
        self.say(text);
    }
}

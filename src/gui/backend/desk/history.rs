use std::collections::{BTreeMap, HashMap, HashSet};

use iced::Point;

use super::{Ctl, Desk};
use crate::gui::backend::landing::{Aim, ConnectPair, Wire};
use crate::gui::graph::history::{counted, plural};
use crate::gui::graph::types::{InsertPlan, LinkData};

pub const UNDO_LIMIT: usize = 50;

#[derive(Debug, Clone, PartialEq)]
pub struct MoveItem {
    pub key: String,
    pub from: Point,
    pub to: Point,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRecord {
    pub o: u32,
    pub i: u32,
    pub on_key: String,
    pub inn_key: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HistoryEntry {
    Move { label: String, items: Vec<MoveItem> },
    Hide { label: String, keys: Vec<String> },
    Snap { label: String, key: String, side: String, prev_side: String },
    Group { label: String, parts: Vec<HistoryEntry> },
    Rewire { label: String, removed: Vec<LinkRecord>, added: Vec<LinkRecord> },
    Connect { label: String, links: Vec<LinkRecord> },
    Disconnect { label: String, links: Vec<LinkRecord> },
}

impl HistoryEntry {
    pub fn label(&self) -> &str {
        match self {
            HistoryEntry::Move { label, .. }
            | HistoryEntry::Hide { label, .. }
            | HistoryEntry::Snap { label, .. }
            | HistoryEntry::Group { label, .. }
            | HistoryEntry::Rewire { label, .. }
            | HistoryEntry::Connect { label, .. }
            | HistoryEntry::Disconnect { label, .. } => label,
        }
    }

    pub fn item_count(&self) -> usize {
        match self {
            HistoryEntry::Move { items, .. } => items.len(),
            _ => 0,
        }
    }
}

impl Desk {
    pub fn push_undo(&mut self, entry: HistoryEntry) {
        self.undo_stack.push(entry);
        if self.undo_stack.len() > UNDO_LIMIT {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn clear_undo(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn node_id_for_key(&self, key: &str) -> Option<u32> {
        let mut ids: Vec<u32> = self.unique_key_by_id.iter().filter(|(_, k)| *k == key).map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids.first().copied()
    }

    pub fn record_move(&mut self, verb: &str, from_by_id: &BTreeMap<u32, Point>) -> Option<HistoryEntry> {
        let entry = self.move_entry(verb, from_by_id)?;
        self.push_undo(entry.clone());
        Some(entry)
    }

    pub fn move_entry(&self, verb: &str, from_by_id: &BTreeMap<u32, Point>) -> Option<HistoryEntry> {
        let mut items = Vec::new();
        for (id, from) in from_by_id {
            let Some(to) = self.node_positions.get(id) else {
                continue;
            };
            let Some(key) = self.unique_key_by_id.get(id).filter(|k| !k.is_empty()) else {
                continue;
            };
            if from.x == to.x && from.y == to.y {
                continue;
            }
            items.push(MoveItem { key: key.clone(), from: *from, to: *to });
        }
        if items.is_empty() {
            return None;
        }
        Some(HistoryEntry::Move { label: format!("{verb} {}", plural(items.len(), "node", "nodes")), items })
    }

    fn key_of(&self, node_id: Option<u32>) -> String {
        node_id.and_then(|id| self.unique_key_by_id.get(&id).cloned()).unwrap_or_default()
    }

    pub fn port_link_record(&self, out_port: u32, in_port: u32) -> LinkRecord {
        LinkRecord {
            o: out_port,
            i: in_port,
            on_key: self.key_of(self.get_port_node_id(out_port)),
            inn_key: self.key_of(self.get_port_node_id(in_port)),
        }
    }

    pub fn rewire_entry(&self, plan: &InsertPlan, links: &HashMap<u32, LinkRecord>) -> Option<HistoryEntry> {
        let removed: Vec<LinkRecord> = plan.remove.iter().filter_map(|id| links.get(id).cloned()).collect();
        let added: Vec<LinkRecord> = plan.add.iter().map(|(o, i)| self.port_link_record(*o, *i)).collect();
        if removed.is_empty() && added.is_empty() {
            return None;
        }
        Some(HistoryEntry::Rewire { label: "insert node".into(), removed, added })
    }

    pub fn apply_link_records(&mut self, recs: &[LinkRecord], make: bool, ctl: &mut Ctl) -> usize {
        let mut done = 0;
        for rec in recs {
            if !self.link_record_valid(rec) {
                continue;
            }
            let live = self.find_link_by_ports(rec.o, rec.i).map(|l| l.id);
            match (make, live) {
                (true, None) => {
                    ctl.as_mut().connect_ports(rec.o, rec.i);
                    done += 1;
                }
                (false, Some(id)) => {
                    ctl.as_mut().disconnect_link(id);
                    done += 1;
                }
                _ => {}
            }
        }
        done
    }

    pub fn link_record(&self, link: &LinkData) -> LinkRecord {
        LinkRecord {
            o: link.output_port_id,
            i: link.input_port_id,
            on_key: self.key_of(Some(link.output_node_id)),
            inn_key: self.key_of(Some(link.input_node_id)),
        }
    }

    pub fn link_record_valid(&self, rec: &LinkRecord) -> bool {
        let (Some(on), Some(inn)) = (self.get_port_node_id(rec.o), self.get_port_node_id(rec.i)) else {
            return false;
        };
        self.key_of(Some(on)) == rec.on_key && self.key_of(Some(inn)) == rec.inn_key
    }

    pub fn make_link(&mut self, out_port: u32, in_port: u32, ctl: &mut Ctl) -> LinkRecord {
        let record = self.port_link_record(out_port, in_port);
        for node in [self.get_port_node_id(out_port), self.get_port_node_id(in_port)].into_iter().flatten() {
            self.mark_hand_placed(node);
        }
        ctl.as_mut().connect_ports(out_port, in_port);
        record
    }

    pub fn join(&mut self, from: u32, drop: u32, all: bool, ctl: &mut Ctl) {
        if all && self.reach(from).sources.len() > 1 {
            self.connect_all(from, drop, ctl);
        } else {
            self.connect(from, drop, ctl);
        }
    }

    pub fn aim(&self, from: u32, hover: u32, all: bool, ctl: &mut Ctl) -> Aim {
        let outward = self.get_port_direction(from) == "Output";
        let mut is_blocked = |a, b| {
            let (out, inp) = if outward { (a, b) } else { (b, a) };
            !ctl.as_mut().blocked_reason(out, inp).is_empty()
        };
        let pairs = if all { self.connect_all_pairs(from, hover) } else { Vec::new() };
        Aim {
            blocked: self.get_port_direction(hover) != self.get_port_direction(from) && is_blocked(from, hover),
            pairs: pairs.into_iter().map(|(from, to)| ConnectPair { from, to, blocked: is_blocked(from, to) }).collect(),
        }
    }

    pub fn block_between(&self, a: u32, b: u32, ctl: &mut Ctl) {
        if self.get_port_node_id(a) == self.get_port_node_id(b) {
            return;
        }
        match (self.get_port_direction(a).as_str(), self.get_port_direction(b).as_str()) {
            ("Output", "Input") => ctl.as_mut().block_ports(a, b),
            ("Input", "Output") => ctl.as_mut().block_ports(b, a),
            _ => {}
        }
    }

    pub fn block_links(&self, ids: &[u32], ctl: &mut Ctl) {
        let mut pairs = HashSet::new();
        for link in ids.iter().filter_map(|id| self.find_link_data(*id)) {
            if pairs.insert((link.output_node_id, link.input_node_id)) {
                ctl.as_mut().block_link(link.id);
            }
        }
    }

    fn connect(&mut self, a: u32, b: u32, ctl: &mut Ctl) {
        let Some(wire) = self.wire_between(a, b) else {
            return;
        };
        let why = ctl.as_mut().blocked_reason(wire.from, wire.to);
        if !why.is_empty() {
            self.say(format!("Blocked by rule {why}. Remove the block to connect."));
            return;
        }
        let replaces = (wire.from, wire.to) != wire.asked;
        match self.find_link_by_ports(wire.asked.0, wire.asked.1).filter(|_| replaces).cloned() {
            Some(old) => self.connect_replacing(wire.from, wire.to, &old, ctl),
            None => {
                let record = self.make_link(wire.from, wire.to, ctl);
                self.push_undo(HistoryEntry::Connect { label: "connect".into(), links: vec![record] });
            }
        }
    }

    fn connect_all(&mut self, from: u32, drop: u32, ctl: &mut Ctl) {
        let pairs = self.connect_all_pairs(from, drop);
        let wires: Vec<Wire> = pairs.into_iter().filter_map(|(a, b)| self.wire_between(a, b)).collect();
        let mut recs = Vec::new();
        let mut blocked = 0;
        let mut existing = 0;
        for &Wire { from, to, asked } in &wires {
            if !ctl.as_mut().blocked_reason(asked.0, asked.1).is_empty() {
                blocked += 1;
                continue;
            }
            let (Some(on), Some(inn)) = (self.get_port_node_id(from), self.get_port_node_id(to)) else {
                continue;
            };
            if on == inn {
                continue;
            }
            if self.find_link_by_ports(from, to).is_some() {
                existing += 1;
                continue;
            }
            recs.push(self.make_link(from, to, ctl));
        }
        let count = recs.len();
        if count > 0 {
            self.push_undo(HistoryEntry::Connect { label: format!("connect {}", plural(count, "wire", "wires")), links: recs });
        }
        let mut notes = Vec::new();
        if blocked > 0 {
            notes.push(format!("{blocked} blocked by rules"));
        }
        if existing > 0 {
            notes.push(format!("{existing} already connected"));
        }
        if count > 0 && wires.len() > 1 {
            let extra = if notes.is_empty() { String::new() } else { format!(" ({})", notes.join(", ")) };
            self.say(format!("Connected {}{extra}", counted(count, "wire", "wires")));
        } else if count == 0 && !notes.is_empty() {
            self.say(format!("Nothing connected: {}", notes.join(", ")));
        }
    }

    pub fn disconnect_links(&mut self, ids: &[u32], ctl: &mut Ctl) {
        let mut recs = Vec::new();
        for id in ids {
            let Some(l) = self.find_link_data(*id).cloned() else {
                continue;
            };
            recs.push(self.link_record(&l));
            ctl.as_mut().disconnect_link(l.id);
        }
        let count = recs.len();
        if count > 0 {
            self.push_undo(HistoryEntry::Disconnect {
                label: format!("disconnect {}", plural(count, "wire", "wires")),
                links: recs,
            });
        }
    }

    pub fn apply_history(&mut self, entry: &HistoryEntry, undoing: bool, ctl: &mut Ctl) -> usize {
        let mut done = 0;
        match entry {
            HistoryEntry::Move { items, .. } => {
                for it in items {
                    let Some(nid) = self.node_id_for_key(&it.key) else {
                        continue;
                    };
                    self.node_positions.insert(nid, if undoing { it.from } else { it.to });
                    self.mark_hand_placed(nid);
                    done += 1;
                }
                if done > 0 {
                    self.remember_places();
                }
            }
            HistoryEntry::Hide { keys, .. } => {
                for key in keys {
                    if undoing {
                        self.hidden_nodes.remove(key);
                    } else {
                        self.hidden_nodes.insert(key.clone());
                    }
                    done += 1;
                }
                self.hidden_changed();
            }
            HistoryEntry::Snap { key, side, prev_side, .. } => {
                let to = if undoing {
                    if side.is_empty() { prev_side.clone() } else { String::new() }
                } else {
                    side.clone()
                };
                self.set_meter_snapped(key, &to, ctl);
                done += 1;
            }
            HistoryEntry::Group { parts, .. } => {
                let order: Vec<&HistoryEntry> = if undoing { parts.iter().rev().collect() } else { parts.iter().collect() };
                for part in order {
                    done += self.apply_history(part, undoing, ctl);
                }
            }
            HistoryEntry::Rewire { removed, added, .. } => {
                if undoing {
                    done += self.apply_link_records(added, false, ctl);
                    done += self.apply_link_records(removed, true, ctl);
                } else {
                    done += self.apply_link_records(removed, false, ctl);
                    done += self.apply_link_records(added, true, ctl);
                }
            }
            HistoryEntry::Connect { links, .. } => done += self.apply_link_records(links, !undoing, ctl),
            HistoryEntry::Disconnect { links, .. } => done += self.apply_link_records(links, undoing, ctl),
        }
        done
    }

    pub fn undo(&mut self, ctl: &mut Ctl) {
        let Some(entry) = self.undo_stack.pop() else {
            self.say("Nothing to undo");
            return;
        };
        if self.apply_history(&entry, true, ctl) > 0 {
            self.say(format!("Undo: {}", entry.label()));
            self.redo_stack.push(entry);
        } else {
            self.say(format!("Can\u{2019}t undo \u{201c}{}\u{201d}: it is no longer there", entry.label()));
        }
    }

    pub fn redo(&mut self, ctl: &mut Ctl) {
        let Some(entry) = self.redo_stack.pop() else {
            self.say("Nothing to redo");
            return;
        };
        if self.apply_history(&entry, false, ctl) > 0 {
            self.say(format!("Redo: {}", entry.label()));
            self.undo_stack.push(entry);
        } else {
            self.say(format!("Can\u{2019}t redo \u{201c}{}\u{201d}: it is no longer there", entry.label()));
        }
    }
}

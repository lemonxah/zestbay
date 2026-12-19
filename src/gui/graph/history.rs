use std::collections::BTreeMap;

use iced::Point;

use super::GraphView;
use super::types::LinkData;
use crate::gui::screen::Cx;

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

pub fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { one.to_string() } else { format!("{n} {many}") }
}

pub fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl GraphView {
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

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

    pub fn mark_hand_placed(&mut self, node_id: u32) {
        self.auto_placed.remove(&node_id);
        self.placed_key_by_id.remove(&node_id);
        self.awaiting_link_placement.remove(&node_id);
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

    pub fn insert_rewire_entry(&self, link_id: u32, node_id: u32, cx: &mut Cx) -> Option<HistoryEntry> {
        #[derive(serde::Deserialize, Default)]
        struct Plan {
            #[serde(default)]
            remove: Vec<u32>,
            #[serde(default)]
            add: Vec<(u32, u32)>,
        }
        let json = cx.ctl().insert_on_link_preview_json(link_id, node_id);
        if json.is_empty() {
            return None;
        }
        let plan = serde_json::from_str::<Option<Plan>>(&json).ok().flatten()?;
        let removed: Vec<LinkRecord> = plan
            .remove
            .iter()
            .filter_map(|id| self.find_link_data(*id))
            .map(|l| self.link_record(l))
            .collect();
        let added: Vec<LinkRecord> = plan.add.iter().map(|(o, i)| self.port_link_record(*o, *i)).collect();
        if removed.is_empty() && added.is_empty() {
            return None;
        }
        Some(HistoryEntry::Rewire { label: "insert node".into(), removed, added })
    }

    pub fn apply_link_records(&mut self, recs: &[LinkRecord], make: bool, cx: &mut Cx) -> usize {
        let mut done = 0;
        for rec in recs {
            if !self.link_record_valid(rec) {
                continue;
            }
            let live = self.find_link_by_ports(rec.o, rec.i).map(|l| l.id);
            match (make, live) {
                (true, None) => {
                    cx.ctl().connect_ports(rec.o, rec.i);
                    done += 1;
                }
                (false, Some(id)) => {
                    cx.ctl().disconnect_link(id);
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

    pub fn find_link_by_ports(&self, out_port: u32, in_port: u32) -> Option<&LinkData> {
        self.links.iter().find(|l| l.output_port_id == out_port && l.input_port_id == in_port)
    }

    pub fn connect_ports(&mut self, out_port: u32, in_port: u32, cx: &mut Cx) {
        let on = self.get_port_node_id(out_port);
        let inn = self.get_port_node_id(in_port);
        if let Some(id) = on {
            self.mark_hand_placed(id);
        }
        if let Some(id) = inn {
            self.mark_hand_placed(id);
        }
        cx.ctl().connect_ports(out_port, in_port);
        let rec = LinkRecord { o: out_port, i: in_port, on_key: self.key_of(on), inn_key: self.key_of(inn) };
        self.push_undo(HistoryEntry::Connect { label: "connect".into(), links: vec![rec] });
    }

    pub fn connect_all(&mut self, pairs: &[super::ConnectPair], from_dir: &str, cx: &mut Cx) -> usize {
        let mut recs = Vec::new();
        let mut blocked = 0;
        let mut existing = 0;
        for pair in pairs {
            if pair.blocked {
                blocked += 1;
                continue;
            }
            let from = self.snap_target_port(pair.from);
            let to = self.snap_target_port(pair.to);
            let (out_p, in_p) = if from_dir == "Output" { (from, to) } else { (to, from) };
            let (Some(on), Some(inn)) = (self.get_port_node_id(out_p), self.get_port_node_id(in_p)) else {
                continue;
            };
            if on == inn {
                continue;
            }
            if self.find_link_by_ports(out_p, in_p).is_some() {
                existing += 1;
                continue;
            }
            self.mark_hand_placed(on);
            self.mark_hand_placed(inn);
            cx.ctl().connect_ports(out_p, in_p);
            recs.push(LinkRecord { o: out_p, i: in_p, on_key: self.key_of(Some(on)), inn_key: self.key_of(Some(inn)) });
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
        if count > 0 && pairs.len() > 1 {
            let extra = if notes.is_empty() { String::new() } else { format!(" ({})", notes.join(", ")) };
            self.show_toast(format!("Connected {}{extra}", counted(count, "wire", "wires")));
        } else if count == 0 && !notes.is_empty() {
            self.show_toast(format!("Nothing connected: {}", notes.join(", ")));
        }
        count
    }

    pub fn disconnect_links(&mut self, ids: &[u32], cx: &mut Cx) -> usize {
        let mut recs = Vec::new();
        for id in ids {
            let Some(l) = self.find_link_data(*id).cloned() else {
                continue;
            };
            recs.push(self.link_record(&l));
            cx.ctl().disconnect_link(l.id);
        }
        let count = recs.len();
        if count > 0 {
            self.push_undo(HistoryEntry::Disconnect {
                label: format!("disconnect {}", plural(count, "wire", "wires")),
                links: recs,
            });
        }
        count
    }

    pub fn apply_history(&mut self, entry: &HistoryEntry, undoing: bool, cx: &mut Cx) -> usize {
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
                    self.persist_layout(cx);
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
                self.persist_hidden(cx);
            }
            HistoryEntry::Snap { key, side, prev_side, .. } => {
                let to = if undoing {
                    if side.is_empty() { prev_side.clone() } else { String::new() }
                } else {
                    side.clone()
                };
                self.set_meter_snapped(key, &to, cx);
                done += 1;
            }
            HistoryEntry::Group { parts, .. } => {
                let order: Vec<&HistoryEntry> = if undoing { parts.iter().rev().collect() } else { parts.iter().collect() };
                for part in order {
                    done += self.apply_history(part, undoing, cx);
                }
            }
            HistoryEntry::Rewire { removed, added, .. } => {
                if undoing {
                    done += self.apply_link_records(added, false, cx);
                    done += self.apply_link_records(removed, true, cx);
                } else {
                    done += self.apply_link_records(removed, false, cx);
                    done += self.apply_link_records(added, true, cx);
                }
            }
            HistoryEntry::Connect { links, .. } => done += self.apply_link_records(links, !undoing, cx),
            HistoryEntry::Disconnect { links, .. } => done += self.apply_link_records(links, undoing, cx),
        }
        self.request_paint();
        done
    }

    pub fn undo(&mut self, cx: &mut Cx) {
        let Some(entry) = self.undo_stack.pop() else {
            self.show_toast("Nothing to undo");
            return;
        };
        if self.apply_history(&entry, true, cx) > 0 {
            self.show_toast(format!("Undo: {}", entry.label()));
            self.redo_stack.push(entry);
        } else {
            self.show_toast(format!("Can\u{2019}t undo \u{201c}{}\u{201d}: it is no longer there", entry.label()));
        }
    }

    pub fn redo(&mut self, cx: &mut Cx) {
        let Some(entry) = self.redo_stack.pop() else {
            self.show_toast("Nothing to redo");
            return;
        };
        if self.apply_history(&entry, false, cx) > 0 {
            self.show_toast(format!("Redo: {}", entry.label()));
            self.undo_stack.push(entry);
        } else {
            self.show_toast(format!("Can\u{2019}t redo \u{201c}{}\u{201d}: it is no longer there", entry.label()));
        }
    }

    pub fn selected_node_ids(&self) -> Vec<u32> {
        self.selected_nodes
            .iter()
            .filter(|(id, key)| self.find_node_data(**id).is_some_and(|n| n.key() == key.as_str()))
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn select_all(&mut self) {
        let nodes: BTreeMap<u32, String> = self
            .nodes
            .iter()
            .filter(|n| !self.is_hidden_key(n.layout_key.as_deref()) && self.node_positions.contains_key(&n.id))
            .map(|n| (n.id, n.key().to_string()))
            .collect();
        let links = self
            .links
            .iter()
            .filter(|l| match (self.port_positions.get(&l.output_port_id), self.port_positions.get(&l.input_port_id)) {
                (Some(a), Some(b)) => !self.is_snap_internal(a, b),
                _ => false,
            })
            .map(|l| (l.id, super::types::LinkSig::of(l)))
            .collect();
        self.selected_nodes = nodes;
        self.selected_links = links;
        self.request_paint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plural_and_counted_follow_the_js_wording() {
        assert_eq!(plural(1, "node", "nodes"), "node");
        assert_eq!(plural(3, "node", "nodes"), "3 nodes");
        assert_eq!(counted(1, "wire", "wires"), "1 wire");
        assert_eq!(counted(2, "wire", "wires"), "2 wires");
    }
}

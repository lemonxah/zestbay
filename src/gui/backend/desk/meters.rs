use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use iced::Point;

use super::history::HistoryEntry;
use super::{Ctl, Desk};
use crate::gui::backend::board::Board;
use crate::gui::graph::types::{LinkData, NodeData};

const SNAP_GRACE: Duration = Duration::from_millis(10_000);
const SNAP_FIRST_GRACE: Duration = Duration::from_millis(30_000);
const ORPHAN_INTERVAL: Duration = Duration::from_millis(1000);

pub fn meter_chunks(mut n: usize) -> Vec<usize> {
    let mut out = Vec::new();
    while n > 0 {
        let c = if n >= 8 { 8 } else { n.min(6) };
        out.push(c);
        n -= c;
    }
    out
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

fn strip_number_suffix(s: &str) -> &str {
    if let Some(at) = s.rfind(" #")
        && digits(&s[at + 2..])
    {
        return &s[..at];
    }
    s
}

pub fn is_auto_meter_name(name: &str) -> bool {
    let base = strip_number_suffix(name);
    if let Some(rest) = base.strip_prefix("Meter (")
        && let Some(mid) = rest.strip_suffix(" ch)")
        && mid.len() == 1
        && digits(mid)
    {
        return true;
    }
    let Some(head) = base.strip_suffix(" meter") else {
        return false;
    };
    let mut parts: Vec<&str> = head.rsplitn(3, ' ').collect();
    parts.reverse();
    let tail = parts.last().copied().unwrap_or("");
    if tail == "in" || tail == "out" {
        return parts.len() >= 2;
    }
    if parts.len() < 3 {
        return false;
    }
    let side = parts[1];
    let range_ok = match tail.split_once('-') {
        Some((a, b)) => digits(a) && digits(b),
        None => digits(tail),
    };
    (side == "in" || side == "out") && range_ok
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeterJob {
    pub name: String,
    pub host_id: u32,
    pub side: String,
    pub host_ports: Vec<u32>,
    pub t: Instant,
    pub hidden: bool,
}

impl Desk {
    pub fn update_snap_states(&mut self) {
        let now = Instant::now();
        let mut forgot = false;
        let removed: Vec<(String, Instant)> = self.removed_meter_keys.iter().map(|(k, t)| (k.clone(), *t)).collect();
        for (rk, t) in removed {
            if self.find_node_by_layout_key(&rk).is_none() {
                self.docked_meters.remove(&rk);
                self.hidden_nodes.remove(&rk);
                self.snap_suspended.remove(&rk);
                self.snap_unanchored_since.remove(&rk);
                self.snap_seen_anchored.remove(&rk);
                self.removed_meter_keys.remove(&rk);
                forgot = true;
            } else if now.duration_since(t) > Duration::from_millis(15_000) {
                self.removed_meter_keys.remove(&rk);
            }
        }
        let mut waiting = false;
        let docked: Vec<(String, String)> = self.docked_meters.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (k, side) in docked {
            let Some(meter) = self.find_node_by_layout_key(&k).filter(|m| self.is_meter_node(m)).cloned() else {
                self.snap_unanchored_since.remove(&k);
                continue;
            };
            if self.snap_anchor_count(&meter, &side) > 0 {
                self.snap_unanchored_since.remove(&k);
                self.snap_seen_anchored.insert(k.clone());
                if self.snap_suspended.contains(&k) || !self.hidden_nodes.contains(&k) {
                    self.snap_suspended.remove(&k);
                    self.hidden_nodes.insert(k.clone());
                }
            } else if !self.snap_suspended.contains(&k) {
                self.snap_unanchored_since.entry(k.clone()).or_insert(now);
                waiting = true;
            }
        }
        if forgot {
            self.unsaved.docked = true;
            self.hidden_changed();
        }
        if waiting && self.orphan_at.is_none() {
            self.orphan_at = Some(now + ORPHAN_INTERVAL);
        }
    }

    pub fn suspend_orphaned_snaps(&mut self, now: Instant) {
        let mut shown = 0;
        let mut waiting = false;
        let entries: Vec<(String, Instant)> = self.snap_unanchored_since.iter().map(|(k, t)| (k.clone(), *t)).collect();
        for (k, since) in entries {
            if !self.docked_meters.contains_key(&k) || self.snap_suspended.contains(&k) {
                self.snap_unanchored_since.remove(&k);
                continue;
            }
            let grace = if self.snap_seen_anchored.contains(&k) { SNAP_GRACE } else { SNAP_FIRST_GRACE };
            if now.duration_since(since) < grace {
                waiting = true;
                continue;
            }
            self.snap_unanchored_since.remove(&k);
            self.snap_suspended.insert(k.clone());
            self.hidden_nodes.remove(&k);
            shown += 1;
        }
        if shown > 0 {
            self.say(if shown > 1 {
                format!("{shown} snapped meters shown as cards until the ports they sit on are back")
            } else {
                "Snapped meter shown as a card until the port it sits on is back".to_string()
            });
        }
        if waiting {
            self.orphan_at = Some(now + ORPHAN_INTERVAL);
        }
    }

    pub fn forget_meter_when_gone(&mut self, node: &NodeData) {
        if !self.is_meter_node(node) || node.key().is_empty() {
            return;
        }
        self.removed_meter_keys.insert(node.key().to_string(), Instant::now());
    }

    pub fn forget_stale_meter_keys(&mut self, name: &str) {
        let stale: Vec<String> = self
            .docked_meters
            .keys()
            .filter(|k| {
                let tail = k.find(':').map_or(k.as_str(), |i| &k[i + 1..]);
                tail == name && self.find_node_by_layout_key(k).is_none()
            })
            .cloned()
            .collect();
        for k in &stale {
            self.docked_meters.remove(k);
            self.hidden_nodes.remove(k);
            self.snap_suspended.remove(k);
            self.snap_unanchored_since.remove(k);
            self.snap_seen_anchored.remove(k);
        }
        if !stale.is_empty() {
            self.unsaved.docked = true;
            self.hidden_changed();
        }
    }

    pub fn connect_replacing(&mut self, out_port: u32, in_port: u32, old: &LinkData, ctl: &mut Ctl) {
        let mut parts = Vec::new();
        if self.find_link_by_ports(out_port, in_port).is_none() {
            let rec = self.make_link(out_port, in_port, ctl);
            parts.push(HistoryEntry::Connect { label: "connect".into(), links: vec![rec] });
        }
        let rec = self.link_record(old);
        ctl.as_mut().disconnect_link(old.id);
        parts.push(HistoryEntry::Disconnect { label: "disconnect".into(), links: vec![rec] });
        self.push_undo(HistoryEntry::Group { label: "route through meter".into(), parts });
    }

    pub fn add_meters_to(&mut self, host_id: u32, outputs: bool, ctl: &mut Ctl) {
        if !self.find_node_data(host_id).is_some_and(|n| self.can_meter_ports(n, outputs)) {
            return;
        }
        let ports = self.audio_ports_of(host_id, outputs);
        let side = if outputs { "source" } else { "dest" };
        let mut rest = ports.as_slice();
        for chunk in meter_chunks(ports.len()) {
            let (mine, others) = rest.split_at(chunk);
            rest = others;
            let name = ctl.as_mut().add_meter(chunk as i32);
            if !name.is_empty() {
                self.forget_stale_meter_keys(&name);
                let host_ports = mine.to_vec();
                let job = MeterJob { name, host_id, side: side.into(), host_ports, t: Instant::now(), hidden: false };
                self.pending_meter_attach.push(job);
            }
        }
    }

    pub fn add_meter(&mut self, channels: i32, at: Point, ctl: &mut Ctl) {
        let name = ctl.as_mut().add_meter(channels);
        if !name.is_empty() {
            self.forget_stale_meter_keys(&name);
            self.awaited_plugins.insert(name, at);
        }
    }

    pub fn remove_meters(&mut self, keys: &[String], ctl: &mut Ctl) {
        for key in keys {
            if let Some(id) = self.find_node_by_layout_key(key).map(|n| n.id) {
                self.remove_plugin(id, ctl);
            }
        }
    }

    pub fn unsnap_meters(&mut self, keys: &[String], ctl: &mut Ctl) {
        let parts: Vec<HistoryEntry> = keys
            .iter()
            .filter_map(|key| {
                Some(HistoryEntry::Snap {
                    label: "unsnap meter".into(),
                    key: key.clone(),
                    side: String::new(),
                    prev_side: self.docked_meters.get(key)?.clone(),
                })
            })
            .collect();
        if parts.is_empty() {
            return;
        }
        for key in keys {
            self.set_meter_snapped(key, "", ctl);
        }
        match <[HistoryEntry; 1]>::try_from(parts) {
            Ok([one]) => self.push_undo(one),
            Err(parts) => {
                let label = format!("unsnap {} meters", parts.len());
                self.push_undo(HistoryEntry::Group { label, parts });
            }
        }
    }

    pub fn unsnap_all_meters(&mut self, ctl: &mut Ctl) {
        let keys: Vec<String> = self.docked_meters.keys().cloned().collect();
        self.unsnap_meters(&keys, ctl);
    }

    pub fn hidden_changed(&mut self) {
        let parked: Vec<String> = self
            .docked_meters
            .keys()
            .filter(|k| !self.hidden_nodes.contains(*k) && !self.snap_suspended.contains(*k))
            .cloned()
            .collect();
        for key in &parked {
            self.docked_meters.remove(key);
            self.snap_unanchored_since.remove(key);
        }
        self.unsaved.docked |= !parked.is_empty();
        self.unsaved.hidden = true;
    }

    pub fn hidden_to_save(&self) -> BTreeSet<&String> {
        let waiting = self.snap_suspended.iter().filter(|k| self.docked_meters.contains_key(*k));
        self.hidden_nodes.iter().chain(waiting).collect()
    }

    pub fn process_pending_meter_attach(&mut self, ctl: &mut Ctl) {
        if self.pending_meter_attach.is_empty() {
            return;
        }
        let jobs = std::mem::take(&mut self.pending_meter_attach);
        let mut keep = Vec::new();
        let mut changed = false;
        let expired = |job: &MeterJob| job.t.elapsed() > Duration::from_millis(15_000);
        for mut job in jobs {
            let meter = self.nodes.iter().find(|n| self.is_meter_node(n) && n.name == job.name).cloned();
            let host = self.find_node_data(job.host_id).cloned();
            let Some(host) = host.filter(|_| meter.is_some() || !expired(&job)) else {
                let who = self.find_node_data(job.host_id).map(|h| h.name.clone()).unwrap_or_else(|| "the node".into());
                self.say(format!("Could not meter {who}: the meter did not start"));
                continue;
            };
            let Some(meter) = meter.filter(|m| !m.key().is_empty()) else {
                keep.push(job);
                continue;
            };
            if !job.hidden {
                job.hidden = true;
                self.hidden_nodes.insert(meter.key().to_string());
                self.docked_meters.insert(meter.key().to_string(), job.side.clone());
                let a = self.adjacent_anchor(&meter, &host, job.side == "dest");
                let spot = self.find_free_spot(&meter, a.x, a.y, a.dir).unwrap_or(Point::new(a.x, a.y));
                self.node_positions.insert(meter.id, spot);
                self.mark_hand_placed(meter.id);
                self.auto_placed.remove(&meter.id);
                let base = self.snap_meter_name(host.id, &job.side, &job.host_ports);
                self.rename_meter(meter.id, &base, ctl);
                if let Some(renamed) = self.find_node_data(meter.id) {
                    job.name = renamed.name.clone();
                }
                changed = true;
            }
            let ins = self.audio_ports_of(meter.id, false);
            let outs = self.audio_ports_of(meter.id, true);
            if ins.len() < job.host_ports.len() || outs.len() < job.host_ports.len() {
                if expired(&job) {
                    self.say(format!("Could not wire the meter on {}: its ports did not appear", host.name));
                } else {
                    keep.push(job);
                }
                continue;
            }
            let mut drop: Vec<u32> = Vec::new();
            for (k, &hp) in job.host_ports.iter().enumerate() {
                let olds: Vec<LinkData> = self
                    .links
                    .iter()
                    .filter(|l| if job.side == "source" { l.output_port_id == hp } else { l.input_port_id == hp })
                    .cloned()
                    .collect();
                if job.side == "source" {
                    ctl.as_mut().connect_ports(hp, ins[k]);
                    for o in &olds {
                        ctl.as_mut().connect_ports(outs[k], o.input_port_id);
                    }
                } else {
                    ctl.as_mut().connect_ports(outs[k], hp);
                    for o in &olds {
                        ctl.as_mut().connect_ports(o.output_port_id, ins[k]);
                    }
                }
                drop.extend(olds.iter().map(|l| l.id));
            }
            for id in drop {
                ctl.as_mut().disconnect_link(id);
            }
        }
        self.pending_meter_attach = keep;
        if changed {
            self.hidden_changed();
            self.unsaved.docked = true;
            self.remember_places();
        }
    }

    pub fn resolve_meter_key(&self, key: &str) -> String {
        let mut key = key.to_string();
        let mut seen = 0;
        while let Some(next) = self.meter_key_alias.get(&key) {
            if seen >= 32 {
                break;
            }
            seen += 1;
            key = next.clone();
        }
        key
    }

    pub fn snap_meter_name(&self, host_id: u32, side: &str, anchor_ports: &[u32]) -> String {
        let Some(host) = self.find_node_data(host_id) else {
            return String::new();
        };
        let all = self.audio_ports_of(host_id, side == "source");
        let mut idx: Vec<usize> = anchor_ports
            .iter()
            .filter_map(|p| all.iter().position(|a| a == p).map(|i| i + 1))
            .collect();
        idx.sort_unstable();
        let range = if !idx.is_empty() && idx.len() < all.len() {
            if idx.len() == 1 {
                format!(" {}", idx[0])
            } else {
                format!(" {}-{}", idx[0], idx[idx.len() - 1])
            }
        } else {
            String::new()
        };
        format!("{} {}{range} meter", host.name, if side == "source" { "out" } else { "in" })
    }

    pub fn snap_meter_name_from_links(&self, meter: &NodeData, side: &str) -> String {
        let mut anchors = Vec::new();
        let mut host: Option<u32> = None;
        for c in self.meter_channel_ports(meter) {
            let Some(a) = Board::anchor_of(&c, side) else {
                continue;
            };
            let nid = self.get_port_node_id(a);
            if host.is_none() {
                host = nid;
            }
            if nid == host {
                anchors.push(a);
            }
        }
        match host {
            Some(h) => self.snap_meter_name(h, side, &anchors),
            None => String::new(),
        }
    }

    pub fn rename_meter(&mut self, meter_id: u32, base: &str, ctl: &mut Ctl) {
        let Some(meter) = self.find_node_data(meter_id).cloned() else {
            return;
        };
        if !is_auto_meter_name(&meter.name) {
            return;
        }
        if base.is_empty() && !meter.key().is_empty() && self.docked_meters.contains_key(meter.key()) {
            return;
        }
        let name = ctl.as_mut().rename_meter(meter_id, base.to_string());
        self.meter_renamed(&meter, name);
    }

    fn meter_renamed(&mut self, meter: &NodeData, name: String) {
        let old_key = meter.key().to_string();
        if name.is_empty() || old_key.is_empty() || name == meter.name {
            return;
        }
        let prefix = old_key.find(':').map_or("", |i| &old_key[..=i]);
        let new_key = format!("{prefix}{name}");
        if self.hidden_nodes.remove(&old_key) {
            self.hidden_nodes.insert(new_key.clone());
        }
        if let Some(v) = self.docked_meters.remove(&old_key) {
            self.docked_meters.insert(new_key.clone(), v);
        }
        if self.pinned_nodes.remove(&old_key) {
            self.pinned_nodes.insert(new_key.clone());
        }
        if self.snap_seen_anchored.remove(&old_key) {
            self.snap_seen_anchored.insert(new_key.clone());
        }
        if self.snap_suspended.remove(&old_key) {
            self.snap_suspended.insert(new_key.clone());
        }
        if let Some(v) = self.snap_unanchored_since.remove(&old_key) {
            self.snap_unanchored_since.insert(new_key.clone(), v);
        }
        if let Some(v) = self.removed_meter_keys.remove(&old_key) {
            self.removed_meter_keys.insert(new_key.clone(), v);
        }
        self.meter_key_alias.insert(old_key, new_key.clone());
        self.meter_key_alias.remove(&new_key);
        for job in self.pending_meter_attach.iter_mut().filter(|job| job.name == meter.name) {
            job.name = name.clone();
        }
        if let Some(n) = self.nodes.iter_mut().find(|n| n.id == meter.id) {
            n.name = name;
            n.layout_key = Some(new_key);
        }
        self.unsaved.docked = true;
        self.hidden_changed();
        self.unsaved.pinned = true;
    }

    pub fn set_meter_snapped(&mut self, key: &str, side: &str, ctl: &mut Ctl) {
        let key = self.resolve_meter_key(key);
        self.snap_suspended.remove(&key);
        self.snap_unanchored_since.remove(&key);
        if side.is_empty() {
            self.docked_meters.remove(&key);
            self.hidden_nodes.remove(&key);
        } else {
            self.docked_meters.insert(key.clone(), side.to_string());
            self.hidden_nodes.insert(key.clone());
        }
        self.unsaved.docked = true;
        self.hidden_changed();
        if let Some(meter) = self.find_node_by_layout_key(&key).cloned() {
            let base = if side.is_empty() { String::new() } else { self.snap_meter_name_from_links(&meter, side) };
            self.rename_meter(meter.id, &base, ctl);
        }
    }

    pub fn snap_meter(&mut self, node_id: u32, side: &str, ctl: &mut Ctl) {
        let Some(node) = self.find_node_data(node_id).filter(|n| self.can_snap_meter(n, side)) else {
            return;
        };
        let key = node.key().to_string();
        self.set_meter_snapped(&key, side, ctl);
        self.push_undo(HistoryEntry::Snap { label: "snap meter".into(), key, side: side.into(), prev_side: String::new() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_meter_names_match_the_js_patterns() {
        assert!(is_auto_meter_name("Meter (2 ch)"));
        assert!(is_auto_meter_name("Meter (8 ch) #3"));
        assert!(is_auto_meter_name("Speakers out meter"));
        assert!(is_auto_meter_name("Speakers in 3 meter"));
        assert!(is_auto_meter_name("My Mic out 1-2 meter #2"));
        assert!(!is_auto_meter_name("Meter (12 ch)"));
        assert!(!is_auto_meter_name("My meter"));
        assert!(!is_auto_meter_name("Speakers out x meter"));
    }

    #[test]
    fn meter_chunks_split_like_the_js() {
        assert_eq!(meter_chunks(2), vec![2]);
        assert_eq!(meter_chunks(8), vec![8]);
        assert_eq!(meter_chunks(10), vec![8, 2]);
        assert_eq!(meter_chunks(7), vec![6, 1]);
    }
}

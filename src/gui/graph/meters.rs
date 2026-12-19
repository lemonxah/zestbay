use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use iced::{Point, Rectangle};

use super::history::{HistoryEntry, LinkRecord};
use super::types::{LinkData, NodeData, PortData, PortPos};
use super::GraphView;
use crate::gui::screen::Cx;

pub const METER_FLOOR_DB: f32 = -60.0;
pub const DOCK_BAR_W: f32 = 64.0;
const LEVEL_STEPS: f32 = 400.0;
pub const DOCK_BAR_H: f32 = 3.0;
pub const SNAP_GRACE: Duration = Duration::from_millis(10_000);
pub const SNAP_FIRST_GRACE: Duration = Duration::from_millis(30_000);
pub const ORPHAN_INTERVAL: Duration = Duration::from_millis(1000);

pub fn meter_hot_frac() -> f32 {
    (-12.0 - METER_FLOOR_DB) / -METER_FLOOR_DB
}

pub fn meter_clip_frac() -> f32 {
    (-3.0 - METER_FLOOR_DB) / -METER_FLOOR_DB
}

pub fn level_fraction(level: f32) -> f32 {
    if level.is_nan() || level <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * level.log10();
    ((db - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0)
}

fn level_mark(levels: &[(u64, Vec<f32>)]) -> u64 {
    levels
        .iter()
        .flat_map(|(id, values)| values.iter().enumerate().map(move |(channel, level)| (id, channel, level)))
        .map(|(id, channel, level)| {
            let mut hasher = DefaultHasher::new();
            (id, channel, (level_fraction(*level) * LEVEL_STEPS).round() as u32).hash(&mut hasher);
            hasher.finish()
        })
        .fold(0, u64::wrapping_add)
}

pub fn levels_moved() -> bool {
    static SHOWN: AtomicU64 = AtomicU64::new(0);
    let mark = level_mark(&crate::ladspa::builtin::levels());
    SHOWN.swap(mark, Ordering::Relaxed) != mark
}

pub fn is_audio_row(port: &PortData) -> bool {
    port.media_type != "Midi" && port.media_type != "Video"
}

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
pub struct MeterChannel {
    pub in_port: Option<u32>,
    pub out_port: Option<u32>,
    pub src: Option<u32>,
    pub srcs: Vec<u32>,
    pub dests: Vec<u32>,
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

#[derive(Debug, Clone, PartialEq)]
pub struct SnapPreview {
    pub meter_id: u32,
    pub node_id: u32,
    pub side: String,
    pub ports: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DockFrame {
    pub meter_id: u32,
    pub meter_key: String,
    pub channel: usize,
    pub node_id: u32,
    pub output: bool,
    pub cx: f32,
    pub cy: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeterFrame {
    pub sx: f32,
    pub sy: f32,
    pub w: f32,
    pub h: f32,
    pub zoom: f32,
    pub alpha: f32,
    pub channels: u32,
    pub rows: Vec<usize>,
}

impl GraphView {
    pub fn meter_rows(&self, node: &NodeData) -> Vec<usize> {
        self.node_layout(node)
            .inputs
            .iter()
            .enumerate()
            .filter(|(_, p)| is_audio_row(p))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn meter_bar_rect(&self, nw: f32, row: usize) -> Rectangle {
        let m = &self.metrics;
        let row_h = m.node_port_row;
        let h = (row_h * 0.32).round().max(4.0);
        let x0 = m.node_pad_x + 14.0;
        let x1 = nw - m.node_pad_x;
        Rectangle {
            x: x0,
            y: m.node_header + m.node_ports_top + row as f32 * row_h + (row_h - h) / 2.0,
            width: x1 - x0,
            height: h,
        }
    }

    pub fn update_meter_node_ids(&mut self) {
        let ids: Vec<u32> = self.nodes.iter().filter(|n| self.is_meter_node(n)).map(|n| n.id).collect();
        if ids.is_empty() {
            self.meter_levels.clear();
        }
        self.meter_node_ids = ids;
    }

    pub fn is_snap_internal(&self, from: &PortPos, to: &PortPos) -> bool {
        (from.alias || to.alias) && from.cx == to.cx && from.cy == to.cy
    }

    fn anchor_of(c: &MeterChannel, side: &str) -> Option<u32> {
        if side == "source" { c.src } else { c.dests.first().copied() }
    }

    pub fn snap_anchor_count(&self, meter: &NodeData, side: &str) -> usize {
        self.meter_channel_ports(meter)
            .iter()
            .filter(|c| Self::anchor_of(c, side).is_some())
            .count()
    }

    pub fn update_snap_states(&mut self, cx: &mut Cx) {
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
                    self.selected_nodes.remove(&meter.id);
                }
            } else if !self.snap_suspended.contains(&k) {
                self.snap_unanchored_since.entry(k.clone()).or_insert(now);
                waiting = true;
            }
        }
        if forgot {
            self.persist_docked(cx);
            self.persist_hidden(cx);
        }
        if waiting && self.orphan_at.is_none() {
            self.orphan_at = Some(now + ORPHAN_INTERVAL);
        }
    }

    pub fn suspend_orphaned_snaps(&mut self) {
        let now = Instant::now();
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
            self.show_toast(if shown > 1 {
                format!("{shown} snapped meters shown as cards until the ports they sit on are back")
            } else {
                "Snapped meter shown as a card until the port it sits on is back".to_string()
            });
            self.request_paint();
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

    pub fn forget_stale_meter_keys(&mut self, name: &str, cx: &mut Cx) {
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
            self.persist_docked(cx);
            self.persist_hidden(cx);
        }
    }

    pub fn snapped_meter_count(&self) -> usize {
        self.docked_meters.len()
    }

    pub fn unsnap_all_meters(&mut self, cx: &mut Cx) {
        let parts: Vec<HistoryEntry> = self
            .docked_meters
            .iter()
            .map(|(k, side)| HistoryEntry::Snap {
                label: "unsnap meter".into(),
                key: k.clone(),
                side: String::new(),
                prev_side: side.clone(),
            })
            .collect();
        for p in &parts {
            if let HistoryEntry::Snap { key, .. } = p {
                self.set_meter_snapped(&key.clone(), "", cx);
            }
        }
        if !parts.is_empty() {
            let label = if parts.len() > 1 { format!("unsnap {} meters", parts.len()) } else { "unsnap meter".into() };
            self.push_undo(HistoryEntry::Group { label, parts });
        }
    }

    pub fn meter_snap_candidate(&self, meter: &NodeData, sx: f32, sy: f32) -> Option<SnapPreview> {
        if !self.is_meter_node(meter) {
            return None;
        }
        let c = self.to_canvas(sx, sy);
        let target = self.nodes.iter().rev().find(|n| {
            if n.id == meter.id || self.is_hidden_key(n.layout_key.as_deref()) {
                return false;
            }
            self.node_positions.get(&n.id).is_some_and(|p| {
                c.x >= p.x
                    && c.x <= p.x + self.get_node_width(n.id)
                    && c.y >= p.y
                    && c.y <= p.y + self.calculate_node_height(n)
            })
        })?;
        let target_id = target.id;
        let chans = self.meter_channel_ports(meter);
        for side in ["source", "dest"] {
            if !self.can_snap_meter(meter, side) {
                continue;
            }
            let mut ports = Vec::new();
            let mut ok = true;
            for ch in &chans {
                let Some(a) = Self::anchor_of(ch, side) else {
                    continue;
                };
                if self.get_port_node_id(a) != Some(target_id) {
                    ok = false;
                    break;
                }
                ports.push(a);
            }
            if ok && !ports.is_empty() {
                return Some(SnapPreview { meter_id: meter.id, node_id: target_id, side: side.into(), ports });
            }
        }
        None
    }

    pub fn dock_bar_rect(&self, cx: f32, cy: f32, output: bool) -> Rectangle {
        let m = &self.metrics;
        Rectangle {
            x: if output { cx - m.node_pad_x - DOCK_BAR_W } else { cx + m.node_pad_x },
            y: cy + m.node_port_row / 2.0 - DOCK_BAR_H - 2.0,
            width: DOCK_BAR_W,
            height: DOCK_BAR_H,
        }
    }

    pub fn connect_replacing(&mut self, out_port: u32, in_port: u32, old: &LinkData, cx: &mut Cx) {
        let mut parts = Vec::new();
        if self.find_link_by_ports(out_port, in_port).is_none() {
            let on = self.get_port_node_id(out_port);
            let inn = self.get_port_node_id(in_port);
            if let Some(id) = on {
                self.mark_hand_placed(id);
            }
            if let Some(id) = inn {
                self.mark_hand_placed(id);
            }
            cx.ctl().connect_ports(out_port, in_port);
            let key = |id: Option<u32>| id.and_then(|i| self.unique_key_by_id.get(&i).cloned()).unwrap_or_default();
            parts.push(HistoryEntry::Connect {
                label: "connect".into(),
                links: vec![LinkRecord { o: out_port, i: in_port, on_key: key(on), inn_key: key(inn) }],
            });
        }
        let rec = self.link_record(old);
        cx.ctl().disconnect_link(old.id);
        parts.push(HistoryEntry::Disconnect { label: "disconnect".into(), links: vec![rec] });
        self.push_undo(HistoryEntry::Group { label: "route through meter".into(), parts });
    }

    pub fn audio_ports_of(&self, node_id: u32, outputs: bool) -> Vec<u32> {
        let sp = self.get_sorted_ports(node_id);
        let ports = if outputs { &sp.outputs } else { &sp.inputs };
        ports.iter().filter(|p| is_audio_row(p)).map(|p| p.id).collect()
    }

    pub fn can_meter_ports(&self, node: &NodeData, outputs: bool) -> bool {
        !self.is_meter_node(node)
            && node.kind != "Subgraph"
            && node.kind != "SubgraphInput"
            && node.kind != "SubgraphOutput"
            && !self.audio_ports_of(node.id, outputs).is_empty()
    }

    pub fn add_meters_to(&mut self, node: &NodeData, outputs: bool, cx: &mut Cx) {
        if !self.can_meter_ports(node, outputs) {
            return;
        }
        let ports = self.audio_ports_of(node.id, outputs);
        let mut start = 0;
        for chunk in meter_chunks(ports.len()) {
            let name = cx.ctl().add_meter(chunk as i32);
            if !name.is_empty() {
                self.forget_stale_meter_keys(&name, cx);
                self.pending_meter_attach.push(MeterJob {
                    name,
                    host_id: node.id,
                    side: if outputs { "source".into() } else { "dest".into() },
                    host_ports: ports[start..(start + chunk).min(ports.len())].to_vec(),
                    t: Instant::now(),
                    hidden: false,
                });
            }
            start += chunk;
        }
    }

    pub fn process_pending_meter_attach(&mut self, cx: &mut Cx) {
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
                self.show_toast(format!("Could not meter {who}: the meter did not start"));
                continue;
            };
            let Some(mut meter) = meter.filter(|m| !m.key().is_empty()) else {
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
                self.rename_meter(meter.id, &base, cx);
                if let Some(m) = self.find_node_data(meter.id) {
                    meter = m.clone();
                }
                job.name = meter.name.clone();
                changed = true;
            }
            let ins = self.audio_ports_of(meter.id, false);
            let outs = self.audio_ports_of(meter.id, true);
            if ins.len() < job.host_ports.len() || outs.len() < job.host_ports.len() {
                if expired(&job) {
                    self.show_toast(format!("Could not wire the meter on {}: its ports did not appear", host.name));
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
                    cx.ctl().connect_ports(hp, ins[k]);
                    for o in &olds {
                        cx.ctl().connect_ports(outs[k], o.input_port_id);
                    }
                } else {
                    cx.ctl().connect_ports(outs[k], hp);
                    for o in &olds {
                        cx.ctl().connect_ports(o.output_port_id, ins[k]);
                    }
                }
                drop.extend(olds.iter().map(|l| l.id));
            }
            for id in drop {
                cx.ctl().disconnect_link(id);
            }
        }
        self.pending_meter_attach = keep;
        if changed {
            self.persist_hidden(cx);
            self.persist_docked(cx);
            self.persist_layout(cx);
            self.request_paint();
        }
    }

    pub fn remove_meters_on(&mut self, node_id: u32, cx: &mut Cx) {
        for key in self.meters_snapped_on(node_id) {
            if let Some(m) = self.find_node_by_layout_key(&key).cloned() {
                self.forget_meter_when_gone(&m);
                cx.ctl().remove_plugin(m.id);
            }
        }
    }

    pub fn snap_target_port(&self, port_id: u32) -> u32 {
        self.snap_redirect.get(&port_id).copied().unwrap_or(port_id)
    }

    pub fn persist_docked(&mut self, cx: &mut Cx) {
        let json = serde_json::to_string(&self.docked_meters).unwrap_or_else(|_| "{}".into());
        cx.ctl().save_docked_meters(json);
    }

    pub fn is_docked_meter(&self, n: &NodeData) -> bool {
        self.is_meter_node(n) && !n.key().is_empty() && self.docked_meters.contains_key(n.key())
    }

    pub fn meter_channel_ports(&self, node: &NodeData) -> Vec<MeterChannel> {
        let sp = self.get_sorted_ports(node.id);
        let ins: Vec<u32> = sp.inputs.iter().filter(|p| is_audio_row(p)).map(|p| p.id).collect();
        let outs: Vec<u32> = sp.outputs.iter().filter(|p| is_audio_row(p)).map(|p| p.id).collect();
        let mut chans = Vec::new();
        for k in 0..ins.len().max(outs.len()) {
            let in_port = ins.get(k).copied();
            let out_port = outs.get(k).copied();
            let mut srcs = Vec::new();
            let mut dests = Vec::new();
            for l in &self.links {
                if in_port == Some(l.input_port_id) {
                    srcs.push(l.output_port_id);
                }
                if out_port == Some(l.output_port_id) {
                    dests.push(l.input_port_id);
                }
            }
            chans.push(MeterChannel { in_port, out_port, src: srcs.first().copied(), srcs, dests });
        }
        chans
    }

    pub fn can_snap_meter(&self, node: &NodeData, side: &str) -> bool {
        if !self.is_meter_node(node) || node.key().is_empty() {
            return false;
        }
        let mut any = false;
        for c in self.meter_channel_ports(node) {
            if side == "source" {
                if c.srcs.len() > 1 || (!c.dests.is_empty() && c.srcs.is_empty()) {
                    return false;
                }
                if c.srcs.len() == 1 {
                    any = true;
                }
            } else {
                if c.dests.len() > 1 || (!c.srcs.is_empty() && c.dests.is_empty()) {
                    return false;
                }
                if c.dests.len() == 1 {
                    any = true;
                }
            }
        }
        any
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
            let Some(a) = Self::anchor_of(&c, side) else {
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

    pub fn rename_meter(&mut self, meter_id: u32, base: &str, cx: &mut Cx) {
        let Some(meter) = self.find_node_data(meter_id).cloned() else {
            return;
        };
        if !is_auto_meter_name(&meter.name) {
            return;
        }
        if base.is_empty() && !meter.key().is_empty() && self.docked_meters.contains_key(meter.key()) {
            return;
        }
        let old_key = meter.key().to_string();
        let name = cx.ctl().rename_meter(meter.id, base.to_string());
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
        if let Some(n) = self.nodes.iter_mut().find(|n| n.id == meter_id) {
            n.name = name;
            n.layout_key = Some(new_key);
        }
        self.persist_docked(cx);
        self.persist_hidden(cx);
        self.persist_pinned(cx);
    }

    pub fn set_meter_snapped(&mut self, key: &str, side: &str, cx: &mut Cx) {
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
        self.persist_docked(cx);
        self.persist_hidden(cx);
        if let Some(meter) = self.find_node_by_layout_key(&key).cloned() {
            let base = if side.is_empty() { String::new() } else { self.snap_meter_name_from_links(&meter, side) };
            self.rename_meter(meter.id, &base, cx);
        }
        self.request_paint();
    }

    pub fn snap_meter(&mut self, node: &NodeData, side: &str, cx: &mut Cx) {
        if !self.can_snap_meter(node, side) {
            return;
        }
        self.selected_nodes.remove(&node.id);
        let key = node.key().to_string();
        self.set_meter_snapped(&key, side, cx);
        self.push_undo(HistoryEntry::Snap { label: "snap meter".into(), key, side: side.into(), prev_side: String::new() });
    }

    pub fn meters_snapped_on(&self, node_id: u32) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for f in self.dock_bar_frames.values() {
            if f.node_id == node_id && !keys.contains(&f.meter_key) {
                keys.push(f.meter_key.clone());
            }
        }
        keys
    }

    pub fn unsnap_meters_on(&mut self, node_id: u32, cx: &mut Cx) {
        let keys = self.meters_snapped_on(node_id);
        let mut parts = Vec::new();
        for k in keys {
            parts.push(HistoryEntry::Snap {
                label: "unsnap meter".into(),
                key: k.clone(),
                side: String::new(),
                prev_side: self.docked_meters.get(&k).cloned().unwrap_or_default(),
            });
            self.set_meter_snapped(&k, "", cx);
        }
        if !parts.is_empty() {
            let label = if parts.len() > 1 { format!("unsnap {} meters", parts.len()) } else { "unsnap meter".into() };
            self.push_undo(HistoryEntry::Group { label, parts });
        }
    }

    pub fn add_meter(&mut self, channels: i32, cx: &mut Cx) {
        if let Some(p) = self.context_canvas_pos {
            self.pending_plugin_position = Some(p);
        }
        let name = cx.ctl().add_meter(channels);
        if name.is_empty() {
            self.pending_plugin_position = None;
        } else {
            self.forget_stale_meter_keys(&name, cx);
            self.expect_plugin(name);
        }
    }

    pub fn poll_meter_levels(&mut self, cx: &mut Cx) {
        let levels: std::collections::HashMap<String, Vec<f32>> = Cx::json(&cx.ctl().meter_levels_json());
        self.meter_levels = levels
            .into_iter()
            .filter_map(|(k, v)| k.parse::<u32>().ok().map(|id| (id, v)))
            .collect();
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

    #[test]
    fn only_a_visible_change_of_level_counts() {
        let mark = |a: f32, b: f32| level_mark(&[(1, vec![a, b]), (2, vec![0.0])]);
        assert_eq!(mark(0.5, 0.1), mark(0.500_01, 0.1));
        assert_ne!(mark(0.5, 0.1), mark(0.6, 0.1));
        assert_ne!(mark(0.5, 0.1), mark(0.1, 0.5));
        assert_eq!(level_mark(&[(1, vec![0.5]), (2, vec![0.1])]), level_mark(&[(2, vec![0.1]), (1, vec![0.5])]));
    }

    #[test]
    fn level_fraction_maps_the_db_range() {
        assert_eq!(level_fraction(0.0), 0.0);
        assert!((level_fraction(1.0) - 1.0).abs() < 1e-6);
        assert!((level_fraction(0.001) - 0.0).abs() < 1e-6);
    }
}

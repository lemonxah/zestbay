use std::collections::{BTreeMap, BTreeSet};

use iced::{Point, Rectangle};

use super::board::Board;
use super::routing::{Pt, samples};
use crate::gui::graph::types::{NodeData, PortData};

const SNAP_THRESHOLD: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Axis {
    X,
    Y,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapLine {
    pub axis: Axis,
    pub pos: f32,
}

#[derive(Debug, Clone, PartialEq)]
struct Snap {
    at: Point,
    lines: Vec<SnapLine>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obstacle {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wire {
    pub from: u32,
    pub to: u32,
    pub asked: (u32, u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SnapPreview {
    pub meter_id: u32,
    pub node_id: u32,
    pub side: String,
    pub ports: Vec<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drag {
    pub turn: u64,
    pub cards: BTreeMap<u32, Point>,
    pub from: Point,
    pub pointer: Point,
    pub guides: bool,
    pub seen: Rectangle,
    pub moved: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Landing {
    pub turn: u64,
    pub places: BTreeMap<u32, Point>,
    pub lines: Vec<SnapLine>,
    pub meter: Option<SnapPreview>,
    pub link: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub link: u32,
    pub cards: [u32; 2],
    pub line: Vec<Pt>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reach {
    pub sources: Vec<u32>,
    pub targets: BTreeSet<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConnectPair {
    pub from: u32,
    pub to: u32,
    pub blocked: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Aim {
    pub blocked: bool,
    pub pairs: Vec<ConnectPair>,
}

fn media_compatible(a: &str, b: &str) -> bool {
    a.is_empty() || a == "Unknown" || b.is_empty() || b == "Unknown" || a == b
}

impl Board {
    pub fn land(&self, drag: &Drag, wires: &[Drawn]) -> Landing {
        let by = drag.pointer - drag.from;
        let mut landing = Landing { turn: drag.turn, ..Landing::default() };
        let Some((first, start)) = drag.cards.iter().next() else {
            return landing;
        };
        let raw = *start + by;
        let at = if self.snap_to_grid {
            self.grid_pos(raw)
        } else if drag.guides {
            let snap = self.compute_snap(*first, raw, drag);
            landing.lines = snap.lines;
            snap.at
        } else {
            raw
        };
        let by = by + (at - raw);
        landing.places = drag.cards.iter().map(|(id, start)| (*id, *start + by)).collect();
        landing.places.insert(*first, at);
        if drag.cards.len() == 1 {
            landing.meter = self.find_node_data(*first).and_then(|meter| self.meter_snap_candidate(meter, drag.pointer));
            if landing.meter.is_none() {
                landing.link = self.link_under(*first, at, wires);
            }
        }
        landing
    }

    fn link_under(&self, card: u32, at: Point, wires: &[Drawn]) -> Option<u32> {
        let node = self.find_node_data(card).filter(|n| n.kind == "Plugin")?;
        let (w, h) = (self.get_node_width(card), self.calculate_node_height(node));
        let is_audio = |port| self.port_media_types.get(port).is_some_and(|media| media == "Audio");
        let mut best = None;
        let mut best_dist = f32::INFINITY;
        for wire in wires.iter().filter(|wire| !wire.cards.contains(&card)) {
            let Some(link) = self.find_link_data(wire.link) else {
                continue;
            };
            let own = link.output_node_id == card || link.input_node_id == card;
            if own || !is_audio(&link.output_port_id) || !is_audio(&link.input_port_id) {
                continue;
            }
            let touch = samples(&wire.line, 8.0)
                .into_iter()
                .find(|s| s[0] >= at.x && s[0] <= at.x + w && s[1] >= at.y && s[1] <= at.y + h);
            if let Some([x, y]) = touch {
                let (dx, dy) = (x - (at.x + w / 2.0), y - (at.y + h / 2.0));
                let dist = dx * dx + dy * dy;
                if dist < best_dist {
                    best_dist = dist;
                    best = Some(wire.link);
                }
            }
        }
        best
    }

    fn compute_snap(&self, node_id: u32, raw: Point, drag: &Drag) -> Snap {
        let Point { x: raw_x, y: raw_y } = raw;
        let w = self.get_node_width(node_id);
        let h = self.find_node_data(node_id).map(|n| self.calculate_node_height(n)).unwrap_or(80.0);
        let gap = self.snap_gap;
        let mut bx: Option<(f32, f32)> = None;
        let mut bdx = SNAP_THRESHOLD + 1.0;
        let mut by: Option<(f32, f32)> = None;
        let mut bdy = SNAP_THRESHOLD + 1.0;
        let mut try_x = |value: f32, guide: f32| {
            let d = (raw_x - value).abs();
            if d < bdx {
                bdx = d;
                bx = Some((value, guide));
            }
        };
        let mut ys: Vec<(f32, f32)> = Vec::new();
        let (vis_l, vis_t) = (drag.seen.x, drag.seen.y);
        let (vis_r, vis_b) = (vis_l + drag.seen.width, vis_t + drag.seen.height);
        for other in &self.nodes {
            if drag.cards.contains_key(&other.id) || self.is_hidden_key(other.layout_key.as_deref()) {
                continue;
            }
            let Some(o) = self.node_positions.get(&other.id).copied() else {
                continue;
            };
            let ow = self.get_node_width(other.id);
            let oh = self.calculate_node_height(other);
            if o.x + ow < vis_l || o.x > vis_r || o.y + oh < vis_t || o.y > vis_b {
                continue;
            }
            try_x(o.x, o.x);
            try_x(o.x + ow + gap, o.x + ow);
            try_x(o.x - gap - w, o.x);
            ys.push((o.y, o.y));
            ys.push((o.y + oh - h, o.y + oh));
            ys.push((o.y + oh + gap, o.y + oh));
            ys.push((o.y - gap - h, o.y));
        }
        for (value, guide) in ys {
            let d = (raw_y - value).abs();
            if d < bdy {
                bdy = d;
                by = Some((value, guide));
            }
        }
        let mut snap = Snap { at: raw, lines: Vec::new() };
        if let Some((v, g)) = bx
            && bdx <= SNAP_THRESHOLD
        {
            snap.at.x = v;
            snap.lines.push(SnapLine { axis: Axis::X, pos: g });
        }
        if let Some((v, g)) = by
            && bdy <= SNAP_THRESHOLD
        {
            snap.at.y = v;
            snap.lines.push(SnapLine { axis: Axis::Y, pos: g });
        }
        snap
    }

    fn meter_snap_candidate(&self, meter: &NodeData, c: Point) -> Option<SnapPreview> {
        if !self.is_meter_node(meter) {
            return None;
        }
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
                let Some(a) = Board::anchor_of(ch, side) else {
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

    fn connect_all_sources(&self, from_port_id: u32) -> Vec<PortData> {
        let Some(node_id) = self.get_port_node_id(from_port_id) else {
            return Vec::new();
        };
        let sorted = self.get_sorted_ports(node_id);
        let mt = self.port_media_types.get(&from_port_id).cloned().unwrap_or_default();
        let list = if self.get_port_direction(from_port_id) == "Output" { sorted.outputs } else { sorted.inputs };
        list.into_iter().filter(|p| media_compatible(&mt, &p.media_type)).collect()
    }

    fn snap_target(&self, port: u32) -> u32 {
        let mut covered = BTreeSet::new();
        for meter in self.nodes.iter().filter(|n| self.is_docked_meter(n)) {
            let to_source = self.docked_meters.get(meter.key()).is_some_and(|side| side == "source");
            for channel in self.meter_channel_ports(meter) {
                let anchor = if to_source { channel.src } else { channel.dests.first().copied() };
                let end = if to_source { channel.out_port } else { channel.in_port };
                let (Some(anchor), Some(end)) = (anchor, end) else {
                    continue;
                };
                if covered.contains(&anchor) {
                    continue;
                }
                if anchor == port {
                    return end;
                }
                covered.insert(end);
            }
        }
        port
    }

    pub fn wire_between(&self, a: u32, b: u32) -> Option<Wire> {
        let (from, to) = (self.get_port_direction(a), self.get_port_direction(b));
        if from == to || a == b {
            return None;
        }
        let asked = if from == "Output" { (a, b) } else { (b, a) };
        let wire = Wire { from: self.snap_target(asked.0), to: self.snap_target(asked.1), asked };
        (self.get_port_node_id(wire.from) != self.get_port_node_id(wire.to)).then_some(wire)
    }

    fn may_connect(&self, from: u32, port: &PortData, node_id: u32) -> bool {
        let media = self.port_media_types.get(&from).map(String::as_str).unwrap_or("");
        port.id != from
            && port.direction != self.get_port_direction(from)
            && self.get_port_node_id(from) != Some(node_id)
            && (media.is_empty() || media == "Unknown" || port.media_type.is_empty() || port.media_type == media)
    }

    pub fn reach(&self, from: u32) -> Reach {
        let ports = self.ports_by_node.iter().flat_map(|(node, ports)| ports.iter().map(move |port| (*node, port)));
        Reach {
            sources: self.connect_all_sources(from).iter().map(|p| p.id).collect(),
            targets: ports.filter(|(node, port)| self.may_connect(from, port, *node)).map(|(_, port)| port.id).collect(),
        }
    }

    pub fn connect_all_pairs(&self, from: u32, drop: u32) -> Vec<(u32, u32)> {
        let (Some(port), Some(node)) = (self.port_by_id(drop), self.get_port_node_id(drop)) else {
            return Vec::new();
        };
        if !self.may_connect(from, port, node) {
            return Vec::new();
        }
        let media = self.port_media_types.get(&from).map(String::as_str).unwrap_or("");
        let sorted = self.get_sorted_ports(node);
        let side = if self.get_port_direction(from) == "Output" { sorted.inputs } else { sorted.outputs };
        let targets = side.iter().filter(|p| media_compatible(media, &p.media_type)).map(|p| p.id).skip_while(|id| *id != drop);
        self.connect_all_sources(from).iter().map(|p| p.id).zip(targets).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_compatibility_treats_unknown_as_wildcard() {
        assert!(media_compatible("Audio", "Audio"));
        assert!(media_compatible("Unknown", "Midi"));
        assert!(media_compatible("", "Midi"));
        assert!(!media_compatible("Audio", "Midi"));
    }
}

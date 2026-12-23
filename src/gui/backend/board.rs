use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use iced::Point;
use zestbay_ctl::CardHide;
use serde_json::{Map, Value};

use super::routing::js_round;
use crate::gui::graph::nodes::{COLLAPSE_MIN_HIDDEN, port_font, subgraph_count_tag, tag_font, title_font};
use crate::gui::backend::landing::Obstacle;
use crate::gui::graph::cards::{Look, rename};
use crate::gui::graph::types::{AudioDevice, LinkData, NodeData, NodeLayout, PortData, SortedPorts, VolKind};
use crate::gui::graph::viewport::Bounds;
use crate::gui::theme::Metrics;
use crate::gui::widgets;

const CARD_ROW: f32 = 22.0;
const NODE_MAX_WIDTH: f32 = 320.0;

#[derive(Debug, Clone, PartialEq)]
pub struct MeterChannel {
    pub in_port: Option<u32>,
    pub out_port: Option<u32>,
    pub src: Option<u32>,
    pub srcs: Vec<u32>,
    pub dests: Vec<u32>,
}

pub fn is_audio_row(port: &PortData) -> bool {
    port.media_type != "Midi" && port.media_type != "Video"
}

#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    pub session: u64,
    pub look: u64,
    pub current_subgraph: String,
    pub metrics: Metrics,
    pub card_row: f32,
    pub node_max_width: f32,
    pub node_spacing: f32,
    pub snap_gap: f32,
    pub snap_to_grid: bool,
    pub grid_size: f32,
    pub nodes: Vec<NodeData>,
    pub links: Vec<LinkData>,
    pub node_index: HashMap<u32, usize>,
    pub ports_by_node: HashMap<u32, Vec<PortData>>,
    pub sorted_ports_by_node: HashMap<u32, SortedPorts>,
    pub port_owner: HashMap<u32, u32>,
    pub port_media_types: HashMap<u32, String>,
    pub connected_ports: HashSet<u32>,
    pub node_layouts: HashMap<u32, NodeLayout>,
    pub node_heights: HashMap<u32, f32>,
    pub node_widths: HashMap<u32, f32>,
    pub expanded_nodes: HashSet<String>,
    pub unique_key_by_id: HashMap<u32, String>,
    pub audio_devices: Vec<AudioDevice>,
    pub meter_node_ids: Vec<u32>,
    pub node_positions: HashMap<u32, Point>,
    pub hidden_nodes: BTreeSet<String>,
    pub pinned_nodes: BTreeSet<String>,
    pub node_styles: BTreeMap<String, Map<String, Value>>,
    pub docked_meters: BTreeMap<String, String>,
    pub looks: HashMap<u32, Arc<Look>>,
    pub default_node_key: String,
    pub default_midi_key: String,
    pub undo: Option<String>,
    pub redo: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultRole {
    Audio,
    Midi,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            session: 0,
            look: 0,
            current_subgraph: String::new(),
            metrics: Metrics::new(CARD_ROW, NODE_MAX_WIDTH),
            card_row: CARD_ROW,
            node_max_width: NODE_MAX_WIDTH,
            node_spacing: 20.0,
            snap_gap: 10.0,
            snap_to_grid: true,
            grid_size: 24.0,
            nodes: Vec::new(),
            links: Vec::new(),
            node_index: HashMap::new(),
            ports_by_node: HashMap::new(),
            sorted_ports_by_node: HashMap::new(),
            port_owner: HashMap::new(),
            port_media_types: HashMap::new(),
            connected_ports: HashSet::new(),
            node_layouts: HashMap::new(),
            node_heights: HashMap::new(),
            node_widths: HashMap::new(),
            expanded_nodes: HashSet::new(),
            unique_key_by_id: HashMap::new(),
            audio_devices: Vec::new(),
            meter_node_ids: Vec::new(),
            node_positions: HashMap::new(),
            hidden_nodes: BTreeSet::new(),
            pinned_nodes: BTreeSet::new(),
            node_styles: BTreeMap::new(),
            docked_meters: BTreeMap::new(),
            looks: HashMap::new(),
            default_node_key: String::new(),
            default_midi_key: String::new(),
            undo: None,
            redo: None,
        }
    }
}

impl Board {
    pub fn looks_like(&self, other: &Self) -> bool {
        let still = |board: &Self| Self {
            look: 0,
            node_positions: HashMap::new(),
            undo: None,
            redo: None,
            ..board.clone()
        };
        still(self) == still(other)
    }

    pub fn can_undo(&self) -> bool {
        self.undo.is_some()
    }

    pub fn can_redo(&self) -> bool {
        self.redo.is_some()
    }

    pub fn is_default_node(&self, node: &NodeData) -> bool {
        !node.key().is_empty() && (node.key() == self.default_node_key || node.key() == self.default_midi_key)
    }

    pub fn default_role(&self, node: &NodeData) -> Option<DefaultRole> {
        if node.kind == "Subgraph" || self.is_meter_node(node) {
            return None;
        }
        let ports = self.ports_by_node.get(&node.id).map_or(&[][..], Vec::as_slice);
        let midi_only = node.media_type == "Midi" || (!ports.is_empty() && ports.iter().all(|p| p.media() == "Midi"));
        if midi_only {
            let sends = ports.iter().any(|p| p.media() == "Midi" && p.direction == "Output");
            return sends.then_some(DefaultRole::Midi);
        }
        let takes = ports.is_empty() || ports.iter().any(|p| p.media() != "Midi" && p.direction == "Input");
        (takes && matches!(node.kind.as_str(), "Sink" | "Duplex" | "Plugin")).then_some(DefaultRole::Audio)
    }

    pub fn is_hidden_key(&self, key: Option<&str>) -> bool {
        key.is_some_and(|k| !k.is_empty() && self.hidden_nodes.contains(k))
    }

    pub fn node_style(&self, node: &NodeData) -> Option<&serde_json::Map<String, serde_json::Value>> {
        if node.key().is_empty() {
            return None;
        }
        self.node_styles.get(node.key())
    }

    pub fn is_connected_only(&self, node: &NodeData) -> bool {
        self.node_style(node)
            .and_then(|s| s.get("connectedOnly"))
            .is_some_and(|v| match v {
                serde_json::Value::Bool(b) => *b,
                serde_json::Value::Null => false,
                serde_json::Value::String(s) => !s.is_empty(),
                serde_json::Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
                _ => true,
            })
    }

    pub fn find_node_data(&self, node_id: u32) -> Option<&NodeData> {
        self.node_index.get(&node_id).and_then(|&i| self.nodes.get(i)).filter(|n| n.id == node_id)
    }

    pub fn visible_port_count(&self, ports: &[PortData]) -> usize {
        let last = ports
            .iter()
            .enumerate()
            .filter(|(_, p)| self.connected_ports.contains(&p.id))
            .map(|(i, _)| i as i64)
            .max()
            .unwrap_or(-1);
        ports.len().min(((last + 1).max(3)) as usize)
    }

    pub fn has_volume(&self, n: &NodeData) -> bool {
        n.volume.is_some()
    }

    pub fn has_hw_volume(&self, n: &NodeData) -> bool {
        n.hw_volume.is_some()
    }

    pub fn volume_kinds(&self, n: &NodeData) -> Vec<VolKind> {
        let mut kinds = Vec::new();
        if self.has_volume(n) {
            kinds.push(VolKind::Pw);
        }
        if self.has_hw_volume(n) {
            kinds.push(VolKind::Hw);
        }
        kinds
    }

    pub fn node_device(&self, n: &NodeData) -> Option<&AudioDevice> {
        let id = n.device_id?;
        self.audio_devices.iter().find(|d| d.id == id)
    }

    pub fn has_profile_row(&self, n: &NodeData) -> bool {
        n.kind == "Sink" && self.node_device(n).is_some()
    }

    pub fn is_meter_node(&self, n: &NodeData) -> bool {
        n.kind == "Plugin" && n.meter_channels.unwrap_or(0) > 0
    }

    pub fn compute_node_layout(&self, node: &NodeData, sorted: &SortedPorts) -> NodeLayout {
        let m = &self.metrics;
        let mut ins = sorted.inputs.clone();
        let mut outs = sorted.outputs.clone();
        let mut hidden_in = 0;
        let mut hidden_out = 0;
        let meter = self.is_meter_node(node);
        if !meter && self.is_connected_only(node) {
            ins.retain(|p| self.connected_ports.contains(&p.id));
            outs.retain(|p| self.connected_ports.contains(&p.id));
        } else if node.kind == "Plugin" && !meter {
            hidden_in = ins.len() - self.visible_port_count(&ins);
            hidden_out = outs.len() - self.visible_port_count(&outs);
            if hidden_in < COLLAPSE_MIN_HIDDEN {
                hidden_in = 0;
            }
            if hidden_out < COLLAPSE_MIN_HIDDEN {
                hidden_out = 0;
            }
        }
        let expandable = hidden_in + hidden_out > 0;
        let expanded = expandable && !node.key().is_empty() && self.expanded_nodes.contains(node.key());
        if expandable && !expanded {
            ins.truncate(ins.len() - hidden_in);
            outs.truncate(outs.len() - hidden_out);
        }
        let rows = ins.len().max(outs.len()).max(1);
        let card = self.card(node);
        let top = m.node_header + m.node_ports_top;
        let ports = rows as f32 * m.node_port_row;
        let body = card.map_or(ports, |c| ports.max(self.center_height(c)));
        let (ports_top, body_bottom) = (top + (body - ports) / 2.0, top + body);
        let more = if expandable { m.node_port_row } else { 0.0 };
        let mut h = body_bottom + more + m.node_ports_bottom + 2.0 + self.footer_height(node);
        if let Some(c) = card {
            h += self.card_rows_height(c);
            rename(&mut ins, &c.inputs);
            rename(&mut outs, &c.outputs);
        }
        if node.kind == "Plugin" && !meter {
            h += m.node_preset_row;
        }
        h += m.node_volume_row * (self.volume_kinds(node).len() + usize::from(self.has_profile_row(node))) as f32;
        NodeLayout { inputs: ins, outputs: outs, rows, expandable, expanded, hidden_in, hidden_out, ports_top, body_bottom, height: h }
    }

    pub fn node_layout(&self, node: &NodeData) -> NodeLayout {
        match self.node_layouts.get(&node.id) {
            Some(l) => l.clone(),
            None => self.compute_node_layout(node, &self.get_sorted_ports(node.id)),
        }
    }

    pub fn calculate_node_height(&self, node: &NodeData) -> f32 {
        match self.node_heights.get(&node.id) {
            Some(h) => *h,
            None => self.node_layout(node).height,
        }
    }

    pub fn tag_need(text: &str, m_size: f32) -> f32 {
        widgets::text_width(text, tag_font(), m_size) + 8.0 + 6.0
    }

    pub fn header_need(&self, node: &NodeData) -> f32 {
        let m = &self.metrics;
        let is_meter = self.is_meter_node(node);
        let tag = |t: &str| Self::tag_need(t, m.size_node_tag);
        let hides_pin = self.card_hides(node, CardHide::Pin);
        let tagged = !self.card_hides(node, CardHide::Tags);
        let mut need = 10.0 + self.badge_width(node) + 8.0 + 2.0;
        need += widgets::text_width(&self.card_title(node), title_font(), m.size_node_title);
        need += self.card_header_need(node);
        need += if hides_pin { 10.0 } else { 8.0 + 18.0 + 4.0 };
        if !node.key().is_empty() && !is_meter && !hides_pin {
            need += 16.0;
        }
        if tagged
            && node.kind == "Plugin"
            && !is_meter
            && let Some(f) = node.plugin_format.as_deref().filter(|f| !f.is_empty())
        {
            need += tag(f);
        }
        if tagged && node.kind == "Subgraph" {
            need += tag(&subgraph_count_tag(node));
            if node.as_sink == Some(true) || node.as_source == Some(true) {
                need += tag("DEV");
            }
            if node.off == Some(true) || node.subgraph_off == Some(true) {
                need += tag("OFF");
            }
        }
        if self.is_default_node(node) {
            need += widgets::text_width("default", tag_font(), m.size_node_tag) + 17.0 + 6.0;
        }
        need
    }

    pub fn ports_need(&self, node: &NodeData) -> f32 {
        if self.is_meter_node(node) {
            return 0.0;
        }
        let m = &self.metrics;
        let lay = self.node_layout(node);
        let widest = |ports: &[PortData]| {
            ports
                .iter()
                .map(|p| widgets::text_width(&p.name, port_font(), m.size_mono))
                .fold(0.0f32, f32::max)
        };
        let in_w = widest(&lay.inputs);
        let out_w = widest(&lay.outputs);
        let pad = 2.0 * m.node_pad_x + 2.0;
        if !lay.inputs.is_empty() && !lay.outputs.is_empty() {
            return pad + 8.0 + 2.0 * in_w.max(out_w);
        }
        pad + in_w.max(out_w)
    }

    pub fn fitted_node_width(&self, node: &NodeData, base: f32) -> f32 {
        let base = self.card(node).and_then(|c| c.width).map_or(base, |w| base.max(w as f32));
        let max = base.max(self.node_max_width);
        if max <= base {
            return base;
        }
        let body = self.card(node).map_or(0.0, |_| self.card_body_need(node, &self.node_layout(node)));
        let need = self.header_need(node).max(self.ports_need(node)).max(body);
        max.min(base.max(need.ceil()))
    }

    pub fn get_node_width(&self, node_id: u32) -> f32 {
        match self.node_widths.get(&node_id) {
            Some(w) if *w != 0.0 => *w,
            _ => self.metrics.node_width,
        }
    }

    pub fn port_by_id(&self, port_id: u32) -> Option<&PortData> {
        let node = self.port_owner.get(&port_id)?;
        self.ports_by_node.get(node)?.iter().find(|p| p.id == port_id)
    }

    pub fn get_sorted_ports(&self, node_id: u32) -> SortedPorts {
        self.sorted_ports_by_node.get(&node_id).cloned().unwrap_or_default()
    }

    pub fn get_port_direction(&self, port_id: u32) -> String {
        self.port_by_id(port_id).map(|p| p.direction.clone()).unwrap_or_default()
    }

    pub fn get_port_node_id(&self, port_id: u32) -> Option<u32> {
        self.port_owner.get(&port_id).copied()
    }

    pub fn find_link_data(&self, link_id: u32) -> Option<&LinkData> {
        self.links.iter().find(|l| l.id == link_id)
    }

    pub fn find_link_by_ports(&self, out_port: u32, in_port: u32) -> Option<&LinkData> {
        self.links.iter().find(|l| l.output_port_id == out_port && l.input_port_id == in_port)
    }

    pub fn bounds_of<'a>(&self, nodes: impl Iterator<Item = &'a NodeData>) -> Option<Bounds> {
        let mut b: Option<Bounds> = None;
        for node in nodes {
            if self.is_hidden_key(node.layout_key.as_deref()) {
                continue;
            }
            let Some(pos) = self.node_positions.get(&node.id) else {
                continue;
            };
            let r = pos.x + self.get_node_width(node.id);
            let btm = pos.y + self.calculate_node_height(node);
            b = Some(match b {
                None => Bounds { left: pos.x, top: pos.y, right: r, bottom: btm },
                Some(b) => Bounds {
                    left: b.left.min(pos.x),
                    top: b.top.min(pos.y),
                    right: b.right.max(r),
                    bottom: b.bottom.max(btm),
                },
            });
        }
        b
    }

    pub fn content_bounds(&self) -> Option<Bounds> {
        self.bounds_of(self.nodes.iter())
    }

    pub fn place_column_gap(&self) -> f32 {
        js_round(self.node_spacing * 2.5)
    }

    pub fn floor_grid(&self, v: f32) -> f32 {
        (v / self.grid_size).floor() * self.grid_size
    }

    pub fn ceil_grid(&self, v: f32) -> f32 {
        (v / self.grid_size).ceil() * self.grid_size
    }

    pub fn grid_down(&self, v: f32) -> f32 {
        if self.snap_to_grid { self.floor_grid(v) } else { v }
    }

    pub fn grid_up(&self, v: f32) -> f32 {
        if self.snap_to_grid { self.ceil_grid(v) } else { v }
    }

    pub fn grid_pos(&self, p: Point) -> Point {
        if !self.snap_to_grid {
            return p;
        }
        Point::new(
            js_round(p.x / self.grid_size) * self.grid_size,
            js_round(p.y / self.grid_size) * self.grid_size,
        )
    }

    pub fn node_id_is_hidden(&self, node_id: u32) -> bool {
        self.find_node_data(node_id).is_some_and(|n| self.is_hidden_key(n.layout_key.as_deref()))
    }

    pub fn node_is_pinned(&self, node: &NodeData) -> bool {
        !node.key().is_empty() && self.pinned_nodes.contains(node.key())
    }

    pub fn placement_obstacles(&self, except: u32) -> Vec<Obstacle> {
        self.nodes
            .iter()
            .filter(|o| o.id != except && !self.is_hidden_key(o.layout_key.as_deref()))
            .filter_map(|o| {
                self.node_positions.get(&o.id).map(|p| Obstacle {
                    x: p.x,
                    y: p.y,
                    w: self.get_node_width(o.id),
                    h: self.calculate_node_height(o),
                })
            })
            .collect()
    }

    pub fn spot_is_free(x: f32, y: f32, w: f32, h: f32, obstacles: &[Obstacle], gap: f32) -> bool {
        let eps = 1e-6;
        !obstacles.iter().any(|o| {
            x < o.x + o.w + gap - eps && x + w + gap - eps > o.x && y < o.y + o.h + gap - eps && y + h + gap - eps > o.y
        })
    }

    pub fn hidden_cards(&self) -> Vec<&NodeData> {
        let mut cards: Vec<&NodeData> = self
            .nodes
            .iter()
            .filter(|n| self.is_hidden_key(n.layout_key.as_deref()) && !self.docked_meters.contains_key(n.key()))
            .collect();
        cards.sort_by_cached_key(|n| (n.name.to_lowercase(), n.id));
        cards
    }

    pub fn visible_node_count(&self) -> usize {
        self.nodes.iter().filter(|n| !self.is_hidden_key(n.layout_key.as_deref())).count()
    }

    pub fn pinned_visible_count(&self) -> usize {
        self.nodes
            .iter()
            .filter(|n| !self.is_hidden_key(n.layout_key.as_deref()) && self.node_is_pinned(n))
            .count()
    }

    pub fn find_node_by_layout_key(&self, key: &str) -> Option<&NodeData> {
        if key.is_empty() {
            return None;
        }
        self.nodes.iter().find(|n| n.key() == key)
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

    pub fn anchor_of(c: &MeterChannel, side: &str) -> Option<u32> {
        if side == "source" { c.src } else { c.dests.first().copied() }
    }

    pub fn snap_anchor_count(&self, meter: &NodeData, side: &str) -> usize {
        self.meter_channel_ports(meter)
            .iter()
            .filter(|c| Self::anchor_of(c, side).is_some())
            .count()
    }

    pub fn snapped_meter_count(&self) -> usize {
        self.docked_meters.len()
    }
}

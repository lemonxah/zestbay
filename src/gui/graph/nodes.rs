use std::time::{Duration, Instant};

use iced::Color;

use super::types::{AudioDevice, NodeData, NodeLayout, PortData, SortedPorts, VolKind};
use super::{ConnectPair, GraphView};
use crate::gui::screen::Cx;
use crate::gui::widgets;

pub const COLLAPSE_MIN_HIDDEN: usize = 3;
pub const NODE_COLOR_TOKENS: [&str; 8] =
    ["catHardware", "catVirtual", "catSubgraph", "accent", "catApp", "catPlugin", "catMidi", "textDestructive"];
pub const VOLUME_FLUSH: Duration = Duration::from_millis(35);

pub fn title_font() -> iced::Font {
    widgets::sans(widgets::SEMIBOLD)
}

pub fn tag_font() -> iced::Font {
    widgets::mono(widgets::MEDIUM)
}

pub fn port_font() -> iced::Font {
    widgets::MONO
}

pub fn node_title(node: &NodeData) -> String {
    match node.media_name.as_deref() {
        Some(m) if !m.is_empty() => format!("{} \u{2014} {}", node.name, m),
        _ => node.name.clone(),
    }
}

pub fn volume_db_text(level: f32, offset: f32) -> String {
    if level <= 0.001 {
        return "-\u{221e} dB".to_string();
    }
    format!("{:.1} dB", 60.0 * level.log10() + offset)
}

pub fn media_compatible(a: &str, b: &str) -> bool {
    a.is_empty() || a == "Unknown" || b.is_empty() || b == "Unknown" || a == b
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Category {
    pub color: Color,
    pub glyph: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalVolume {
    pub v: f32,
    pub t: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalMute {
    pub m: bool,
    pub t: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumePending {
    pub id: u32,
    pub v: f32,
    pub kind: VolKind,
}

impl GraphView {
    pub fn is_hidden_key(&self, key: Option<&str>) -> bool {
        key.is_some_and(|k| !k.is_empty() && self.hidden_nodes.contains(k))
    }

    pub fn persist_hidden(&mut self, cx: &mut Cx) {
        let mut arr: Vec<String> = self.hidden_nodes.iter().cloned().collect();
        arr.sort();
        for sk in &self.snap_suspended {
            if self.docked_meters.contains_key(sk) && !self.hidden_nodes.contains(sk) {
                arr.push(sk.clone());
            }
        }
        cx.ctl().save_hidden(serde_json::to_string(&arr).unwrap_or_else(|_| "[]".into()));
        let prune: Vec<String> = self
            .docked_meters
            .keys()
            .filter(|k| !self.hidden_nodes.contains(*k) && !self.snap_suspended.contains(*k))
            .cloned()
            .collect();
        for k in &prune {
            self.docked_meters.remove(k);
            self.snap_unanchored_since.remove(k);
        }
        if !prune.is_empty() {
            self.persist_docked(cx);
        }
    }

    pub fn node_style(&self, node: &NodeData) -> Option<&serde_json::Map<String, serde_json::Value>> {
        if node.key().is_empty() {
            return None;
        }
        self.node_styles.get(node.key())
    }

    pub fn set_node_style(&mut self, node: &NodeData, field: &str, value: serde_json::Value, cx: &mut Cx) {
        let key = node.key().to_string();
        if key.is_empty() {
            return;
        }
        let falsy = match &value {
            serde_json::Value::Null => true,
            serde_json::Value::Bool(b) => !b,
            serde_json::Value::String(s) => s.is_empty(),
            _ => false,
        };
        let mut entry = self.node_styles.remove(&key).unwrap_or_default();
        if falsy {
            entry.remove(field);
        } else {
            entry.insert(field.to_string(), value);
        }
        if !entry.is_empty() {
            self.node_styles.insert(key, entry);
        }
        cx.ctl().save_node_styles(serde_json::to_string(&self.node_styles).unwrap_or_else(|_| "{}".into()));
        let lay = self.compute_node_layout(node, &self.get_sorted_ports(node.id));
        self.node_heights.insert(node.id, lay.height);
        self.node_layouts.insert(node.id, lay);
        self.widths_dirty = true;
        self.request_paint();
    }

    pub fn custom_node_color(&self, node: &NodeData) -> Option<Color> {
        let token = self.node_style(node)?.get("color")?.as_str()?;
        if !NODE_COLOR_TOKENS.contains(&token) {
            return None;
        }
        self.colors.token(token)
    }

    pub fn node_color(&self, node: &NodeData) -> Color {
        self.custom_node_color(node).unwrap_or_else(|| self.node_category(node).color)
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

    pub fn persist_pinned(&mut self, cx: &mut Cx) {
        let mut arr: Vec<&String> = self.pinned_nodes.iter().collect();
        arr.sort();
        let json = serde_json::to_string(&arr).unwrap_or_else(|_| "[]".into());
        if self.defer_save_depth > 0 {
            self.pending_pinned_json = Some(json);
        } else {
            cx.ctl().save_pinned(json);
        }
    }

    pub fn is_node_bypassed(&self, node: &NodeData) -> bool {
        self.local_bypass_state.get(&node.id).copied().unwrap_or(node.plugin_bypassed == Some(true))
    }

    pub fn is_node_enabled(&self, node: &NodeData) -> bool {
        self.local_enabled_state.get(&node.id).copied().unwrap_or(node.plugin_enabled != Some(false))
    }

    pub fn node_title(&self, node: &NodeData) -> String {
        node_title(node)
    }

    pub fn find_node_data(&self, node_id: u32) -> Option<&NodeData> {
        self.node_index.get(&node_id).and_then(|&i| self.nodes.get(i)).filter(|n| n.id == node_id)
    }

    pub fn node_category(&self, node: &NodeData) -> Category {
        let c = &self.colors;
        let kind = node.kind.as_str();
        let cat = |color: Color, glyph: &'static str| Category { color, glyph };
        if node.media_type == "Midi" || node.key().starts_with("MidiBridge:") {
            return cat(c.cat_midi, "din");
        }
        match kind {
            "Plugin" => return cat(c.cat_plugin, "plug"),
            "Subgraph" => return cat(c.cat_subgraph, "subgraph"),
            "SubgraphInput" | "SubgraphOutput" => return cat(c.cat_subgraph, "arrow"),
            "StreamOutput" | "StreamInput" => return cat(c.cat_app, "wave"),
            _ => {}
        }
        if node.media_type == "Video" {
            return cat(c.cat_hardware, "camera");
        }
        if node.is_virtual {
            return cat(c.cat_virtual, if kind == "Source" { "mic" } else { "speaker" });
        }
        match kind {
            "Source" => cat(c.cat_hardware, "mic"),
            "Sink" | "Duplex" => cat(c.cat_hardware, "headphones"),
            _ => cat(c.cat_hardware, "speaker"),
        }
    }

    pub fn signal_color(&self, media_type: &str) -> Color {
        match media_type {
            "Midi" => self.colors.sig_midi,
            "Video" => self.colors.sig_video,
            _ => self.colors.sig_audio,
        }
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

    pub fn volume_has_db(&self, n: &NodeData) -> bool {
        n.volume_scale.as_deref() != Some("range")
    }

    pub fn volume_in_db(&self, n: &NodeData) -> bool {
        self.volume_db && self.volume_has_db(n)
    }

    pub fn volume_db_offset(&self, n: &NodeData) -> f32 {
        n.volume_db_offset.unwrap_or(0.0)
    }

    pub fn volume_db_text(&self, level: f32, n: &NodeData) -> String {
        volume_db_text(level, self.volume_db_offset(n))
    }

    pub fn step_volume_level(&self, n: &NodeData, kind: VolKind, level: f32, notches: i32) -> f32 {
        if notches == 0 {
            return level;
        }
        let level = level as f64;
        let notches = notches as f64;
        if kind == VolKind::Hw || !self.volume_in_db(n) {
            let pct = self.volume_step_percent.max(1) as f64 / 100.0;
            let stepped = ((level + notches * pct) / pct + 0.5).floor() * pct;
            return stepped.clamp(0.0, 1.0) as f32;
        }
        let floor = -60.0f64;
        let step = self.volume_step_db.max(1) as f64;
        let offset = self.volume_db_offset(n) as f64;
        if level <= 0.0 {
            if notches < 0.0 {
                return 0.0;
            }
            let first = ((floor + offset) / step).ceil() * step;
            return 10f64.powf((first + (notches - 1.0) * step - offset).min(0.0) / 60.0) as f32;
        }
        let db = 60.0 * level.min(1.0).log10() + offset;
        let grid = if notches > 0.0 { (db / step + 1e-9).floor() } else { (db / step - 1e-9).ceil() };
        let target = (grid + notches) * step - offset;
        if target < floor {
            return 0.0;
        }
        10f64.powf(target.min(0.0) / 60.0) as f32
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

    pub fn current_profile_label(&self, n: &NodeData) -> String {
        let Some(dev) = self.node_device(n) else {
            return String::new();
        };
        dev.profiles
            .iter()
            .find(|p| Some(p.index) == dev.current)
            .map(|p| p.description.clone())
            .unwrap_or_else(|| "Profile\u{2026}".to_string())
    }

    pub fn has_mute_switch(&self, n: &NodeData, kind: VolKind) -> bool {
        kind != VolKind::Hw || n.hw_muted.is_some()
    }

    pub fn node_volume(&self, n: &NodeData, kind: VolKind) -> f32 {
        let dragging = self.volume_drag_node_id == Some(n.id) && self.volume_drag_kind == kind;
        if let Some(local) = self.local_volume.get(&(kind, n.id))
            && (dragging || local.t.elapsed() < Duration::from_millis(1000))
        {
            return local.v;
        }
        match kind {
            VolKind::Hw => n.hw_volume.unwrap_or(0.0),
            VolKind::Pw => n.volume.unwrap_or(0.0),
        }
    }

    pub fn node_muted(&self, n: &NodeData, kind: VolKind) -> bool {
        if let Some(local) = self.local_mute.get(&(kind, n.id))
            && local.t.elapsed() < Duration::from_millis(1000)
        {
            return local.m;
        }
        match kind {
            VolKind::Hw => n.hw_muted == Some(true),
            VolKind::Pw => n.muted == Some(true),
        }
    }

    fn send_volume(&mut self, node_id: u32, v: f32, kind: VolKind, cx: &mut Cx) {
        self.volume_sent_at = Some(Instant::now());
        match kind {
            VolKind::Hw => cx.ctl().set_node_hw_volume(node_id, v as f64),
            VolKind::Pw => cx.ctl().set_node_volume(node_id, v as f64),
        }
    }

    pub fn set_volume(&mut self, node_id: u32, value: f32, force: bool, kind: VolKind, cx: &mut Cx) {
        let v = value.clamp(0.0, 1.0);
        self.local_volume.insert((kind, node_id), LocalVolume { v, t: Instant::now() });
        let stale = self.volume_sent_at.is_none_or(|t| t.elapsed() > Duration::from_millis(30));
        if force || stale {
            self.send_volume(node_id, v, kind, cx);
        } else {
            self.volume_pending = Some(VolumePending { id: node_id, v, kind });
            self.volume_flush_at = Some(Instant::now() + VOLUME_FLUSH);
        }
        self.request_paint();
    }

    pub fn flush_volume(&mut self, cx: &mut Cx) {
        self.volume_flush_at = None;
        if let Some(p) = self.volume_pending.take() {
            self.send_volume(p.id, p.v, p.kind, cx);
        }
    }

    pub fn toggle_mute(&mut self, n: &NodeData, kind: VolKind, cx: &mut Cx) {
        if !self.has_mute_switch(n, kind) {
            return;
        }
        let m = !self.node_muted(n, kind);
        self.local_mute.insert((kind, n.id), LocalMute { m, t: Instant::now() });
        match kind {
            VolKind::Hw => cx.ctl().set_node_hw_mute(n.id, m),
            VolKind::Pw => cx.ctl().set_node_mute(n.id, m),
        }
        self.request_paint();
    }

    pub fn volume_at(&self, n: &NodeData, sx: f32, kind: VolKind) -> f32 {
        let Some(pos) = self.node_positions.get(&n.id).copied() else {
            return self.node_volume(n, kind);
        };
        let vr = self.volume_rects(n, pos.x, pos.y, self.calculate_node_height(n), kind);
        let c = self.to_canvas(sx, 0.0);
        ((c.x - vr.track.x) / vr.track.width).clamp(0.0, 1.0)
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
        let mut h = m.node_header
            + m.node_ports_top
            + m.node_port_row * (rows + usize::from(expandable)) as f32
            + m.node_ports_bottom
            + 2.0;
        if (node.kind == "Plugin" && !meter) || node.kind == "Subgraph" {
            h += m.node_footer;
        }
        if node.kind == "Plugin" && !meter {
            h += m.node_preset_row;
        }
        h += m.node_volume_row * (self.volume_kinds(node).len() + usize::from(self.has_profile_row(node))) as f32;
        NodeLayout { inputs: ins, outputs: outs, rows, expandable, expanded, hidden_in, hidden_out, height: h }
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

    fn tag_need(text: &str, m_size: f32) -> f32 {
        widgets::text_width(text, tag_font(), m_size) + 8.0 + 6.0
    }

    pub fn header_need(&self, node: &NodeData) -> f32 {
        let m = &self.metrics;
        let is_meter = self.is_meter_node(node);
        let tag = |t: &str| Self::tag_need(t, m.size_node_tag);
        let mut need = 10.0 + m.node_chip + 8.0 + 2.0;
        need += widgets::text_width(&node_title(node), title_font(), m.size_node_title);
        need += 8.0 + 18.0 + 4.0;
        if !node.key().is_empty() && !is_meter {
            need += 16.0;
        }
        if node.kind == "Plugin" && !is_meter
            && let Some(f) = node.plugin_format.as_deref().filter(|f| !f.is_empty())
        {
            need += tag(f);
        }
        if node.kind == "Subgraph" {
            need += tag(&subgraph_count_tag(node));
            if node.as_sink == Some(true) || node.as_source == Some(true) {
                need += tag("DEV");
            }
            if node.off == Some(true) || node.subgraph_off == Some(true) {
                need += tag("OFF");
            }
        }
        if !self.default_node_key.is_empty() && node.key() == self.default_node_key {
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
        let max = base.max(self.node_max_width);
        if max <= base {
            return base;
        }
        let need = self.header_need(node).max(self.ports_need(node));
        max.min(base.max(need.ceil()))
    }

    pub fn calculate_node_widths(&mut self) {
        let mut widths = std::collections::HashMap::new();
        for node in &self.nodes {
            let base = if node.kind == "Plugin" || node.kind == "Subgraph" {
                self.metrics.node_width_plugin
            } else {
                self.metrics.node_width
            };
            widths.insert(node.id, self.fitted_node_width(node, base));
        }
        self.node_widths = widths;
    }

    pub fn get_node_width(&self, node_id: u32) -> f32 {
        match self.node_widths.get(&node_id) {
            Some(w) if *w != 0.0 => *w,
            _ => self.metrics.node_width,
        }
    }

    pub fn toggle_expanded(&mut self, node: &NodeData) {
        let key = node.key().to_string();
        if key.is_empty() {
            return;
        }
        if !self.expanded_nodes.remove(&key) {
            self.expanded_nodes.insert(key);
        }
        let lay = self.compute_node_layout(node, &self.get_sorted_ports(node.id));
        self.node_heights.insert(node.id, lay.height);
        self.node_layouts.insert(node.id, lay);
        self.widths_dirty = true;
        self.request_paint();
    }

    pub fn node_matches_search(&self, node: &NodeData) -> bool {
        if self.search_text.is_empty() {
            return true;
        }
        let q = self.search_text.to_lowercase();
        if node.name.to_lowercase().contains(&q) {
            return true;
        }
        if node.media_name.as_deref().unwrap_or("").to_lowercase().contains(&q) {
            return true;
        }
        self.ports_by_node
            .get(&node.id)
            .is_some_and(|ports| ports.iter().any(|p| p.name.to_lowercase().contains(&q)))
    }

    pub fn port_matches_search(&self, port: &PortData) -> bool {
        !self.search_text.is_empty() && port.name.to_lowercase().contains(&self.search_text.to_lowercase())
    }

    pub fn connect_from_node_id(&self) -> Option<u32> {
        self.connect_from_port_id.and_then(|p| self.get_port_node_id(p))
    }

    pub fn port_by_id(&self, port_id: u32) -> Option<&PortData> {
        let node = self.port_owner.get(&port_id)?;
        self.ports_by_node.get(node)?.iter().find(|p| p.id == port_id)
    }

    pub fn connect_all_sources(&self, from_port_id: u32, from_dir: &str) -> Vec<PortData> {
        let Some(node_id) = self.get_port_node_id(from_port_id) else {
            return Vec::new();
        };
        let sorted = self.get_sorted_ports(node_id);
        let mt = self.port_media_types.get(&from_port_id).cloned().unwrap_or_default();
        let list = if from_dir == "Output" { sorted.outputs } else { sorted.inputs };
        list.into_iter().filter(|p| media_compatible(&mt, &p.media_type)).collect()
    }

    pub fn connect_all_plan(&self, from_port_id: u32, from_dir: &str, drop_port_id: u32, cx: &mut Cx) -> Vec<ConnectPair> {
        let Some(drop) = self.port_by_id(drop_port_id) else {
            return Vec::new();
        };
        let Some(drop_node) = self.get_port_node_id(drop_port_id) else {
            return Vec::new();
        };
        if !self.is_valid_drop_target(drop, drop_node) {
            return Vec::new();
        }
        let mt = self.port_media_types.get(&from_port_id).cloned().unwrap_or_default();
        let sorted = self.get_sorted_ports(drop_node);
        let targets: Vec<PortData> = (if from_dir == "Output" { sorted.inputs } else { sorted.outputs })
            .into_iter()
            .filter(|p| media_compatible(&mt, &p.media_type))
            .collect();
        let Some(start) = targets.iter().position(|p| p.id == drop_port_id) else {
            return Vec::new();
        };
        let sources = self.connect_all_sources(from_port_id, from_dir);
        let mut pairs = Vec::new();
        for (k, src) in sources.iter().enumerate() {
            let Some(target) = targets.get(start + k) else {
                break;
            };
            let blocked = !self.blocked_reason_for(src.id, from_dir, target.id, cx).is_empty();
            pairs.push(ConnectPair { from: src.id, to: target.id, blocked });
        }
        pairs
    }

    pub fn refresh_connect_all(&mut self, cx: &mut Cx) {
        let active = self.connect_from_port_id.is_some()
            && !self.connect_blocking
            && self.shift_held
            && self.connect_all_count > 1;
        self.connect_all_pairs = match (active, self.connect_from_port_id, self.connect_hover_port_id) {
            (true, Some(from), Some(hover)) => {
                let dir = self.connect_from_dir.clone();
                self.connect_all_plan(from, &dir, hover, cx)
            }
            _ => Vec::new(),
        };
    }

    pub fn connect_all_text(&self) -> String {
        let n = self.connect_all_count;
        if !self.shift_held {
            return format!("Hold Shift to connect all {n} ports");
        }
        let pairs = &self.connect_all_pairs;
        if pairs.is_empty() {
            return format!("Drop on the first port to connect all {n}");
        }
        let blocked = pairs.iter().filter(|p| p.blocked).count();
        let mut text = if pairs.len() == n {
            format!("Connect all {n} ports")
        } else {
            format!("Connect {} of {n} ports", pairs.len())
        };
        if blocked > 0 {
            text.push_str(&format!(" ({blocked} blocked by rules)"));
        }
        text
    }

    pub fn is_valid_drop_target(&self, port: &PortData, node_id: u32) -> bool {
        let Some(from) = self.connect_from_port_id else {
            return false;
        };
        if port.id == from || port.direction == self.connect_from_dir {
            return false;
        }
        if self.connect_from_node_id() == Some(node_id) {
            return false;
        }
        let from_mt = self.port_media_types.get(&from).map(String::as_str).unwrap_or("");
        from_mt.is_empty() || from_mt == "Unknown" || port.media_type.is_empty() || port.media_type == from_mt
    }

    pub fn get_sorted_ports(&self, node_id: u32) -> SortedPorts {
        self.sorted_ports_by_node.get(&node_id).cloned().unwrap_or_default()
    }
}

pub fn subgraph_count_tag(node: &NodeData) -> String {
    let count = node.member_count.unwrap_or(0);
    let missing = node.missing.unwrap_or(0);
    if missing > 0 {
        format!("{}/{}", count as i64 - missing as i64, count)
    } else {
        format!("{count}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_text_matches_the_js_format() {
        assert_eq!(volume_db_text(0.0, 0.0), "-\u{221e} dB");
        assert_eq!(volume_db_text(1.0, 0.0), "0.0 dB");
        assert_eq!(volume_db_text(0.1, 0.0), "-60.0 dB");
        assert_eq!(volume_db_text(1.0, 6.0), "6.0 dB");
    }

    #[test]
    fn media_compatibility_treats_unknown_as_wildcard() {
        assert!(media_compatible("Audio", "Audio"));
        assert!(media_compatible("Unknown", "Midi"));
        assert!(media_compatible("", "Midi"));
        assert!(!media_compatible("Audio", "Midi"));
    }

    #[test]
    fn subgraph_tag_shows_missing_members() {
        let mut n = NodeData { member_count: Some(4), missing: Some(1), ..Default::default() };
        assert_eq!(subgraph_count_tag(&n), "3/4");
        n.missing = None;
        assert_eq!(subgraph_count_tag(&n), "4");
    }
}

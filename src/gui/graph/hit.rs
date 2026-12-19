use std::collections::BTreeMap;

use iced::{Point, Rectangle};

use super::types::{
    BlockGeom, BlockedPair, Button, ButtonHit, FooterButton, FooterKey, InsertPreview, LinkSig, NodeData, NodeLayout,
    PresetInfo, PresetList, PresetRects, ProfileRects, VolKind, VolumeRects, WireId, in_rect,
};
use super::{ContextRequest, GraphView, LINK_HIT_PX};
use crate::gui::screen::Cx;

pub struct WireHit {
    pub link: Option<u32>,
    pub block: Option<BlockGeom>,
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle { x, y, width: w, height: h }
}

impl GraphView {
    pub fn refresh_blocked(&mut self, cx: &mut Cx) {
        self.blocked_pairs = Cx::json::<Vec<BlockedPair>>(&cx.ctl().get_blocked_pairs_json());
        self.prune_selected_blocks();
        self.request_paint();
    }

    pub fn prune_selected_blocks(&mut self) {
        let live: std::collections::HashSet<String> = self.blocked_pairs.iter().map(|b| b.key()).collect();
        self.selected_blocks.retain(|k, _| live.contains(k));
        if !self.hovered_block_key.is_empty() && !live.contains(&self.hovered_block_key) {
            self.hovered_block_key.clear();
        }
    }

    pub fn block_hit(&self, sx: f32, sy: f32) -> Option<(BlockGeom, f32)> {
        let c = self.to_canvas(sx, sy);
        let threshold = LINK_HIT_PX / self.zoom;
        let mut best: Option<&BlockGeom> = None;
        let mut best_dist = threshold + 1.0;
        for g in &self.block_geom {
            let dm = ((c.x - g.mx).powi(2) + (c.y - g.my).powi(2)).sqrt();
            let d = if dm <= 10.0 / self.zoom {
                0.0
            } else {
                self.dist_to_wire(c.x, c.y, g.x1, g.y1, g.x2, g.y2, Some(&WireId::Block(g.pair.key())))
            };
            if d < best_dist {
                best_dist = d;
                best = Some(g);
            }
        }
        best.filter(|_| best_dist <= threshold).map(|g| (g.clone(), best_dist))
    }

    pub fn find_block_at(&self, sx: f32, sy: f32) -> Option<BlockGeom> {
        self.block_hit(sx, sy).map(|(g, _)| g)
    }

    pub fn wire_at(&self, sx: f32, sy: f32) -> WireHit {
        let lh = self.link_hit(sx, sy);
        if let Some((g, bd)) = self.block_hit(sx, sy)
            && lh.is_none_or(|(_, ld)| bd <= ld)
        {
            return WireHit { link: None, block: Some(g) };
        }
        WireHit { link: lh.map(|(id, _)| id), block: None }
    }

    pub fn update_insert_preview(&mut self, node_id: Option<u32>, cx: &mut Cx) {
        let node = node_id.and_then(|id| self.find_node_data(id));
        let link_id = match (node, node_id) {
            (Some(n), Some(id)) if n.kind == "Plugin" => self.find_link_under_node(id),
            _ => None,
        };
        let (Some(link_id), Some(node_id)) = (link_id, node_id) else {
            self.insert_preview = None;
            return;
        };
        if self.insert_preview.as_ref().is_some_and(|p| p.link_id == link_id && p.node_id == node_id) {
            return;
        }
        #[derive(serde::Deserialize, Default)]
        struct Plan {
            #[serde(default)]
            remove: Vec<u32>,
            #[serde(default)]
            add: Vec<(u32, u32)>,
        }
        let json = cx.ctl().insert_on_link_preview_json(link_id, node_id);
        let plan: Option<Plan> = if json.is_empty() { None } else { serde_json::from_str::<Option<Plan>>(&json).ok().flatten() };
        self.insert_preview = plan.map(|p| InsertPreview {
            link_id,
            node_id,
            remove: p.remove.into_iter().collect(),
            add: p.add,
        });
    }

    pub fn covered_above(&self, cx: f32, cy: f32, z: i64) -> bool {
        for i in (0..self.nodes.len()).rev() {
            if (i as i64) <= z {
                break;
            }
            let n = &self.nodes[i];
            if self.is_hidden_key(n.layout_key.as_deref()) {
                continue;
            }
            let Some(pos) = self.node_positions.get(&n.id) else {
                continue;
            };
            if cx >= pos.x
                && cx <= pos.x + self.get_node_width(n.id)
                && cy >= pos.y
                && cy <= pos.y + self.calculate_node_height(n)
            {
                return true;
            }
        }
        false
    }

    pub fn find_port_at(&self, sx: f32, sy: f32) -> Option<u32> {
        let hit_radius = self.port_radius() * self.zoom * 2.5;
        let c = self.to_canvas(sx, sy);
        let mut best = None;
        let mut best_dist = hit_radius + 1.0;
        for (&pid, pp) in &self.port_positions {
            if pp.alias {
                continue;
            }
            let screen_x = pp.cx * self.zoom + self.pan_x;
            let screen_y = pp.cy * self.zoom + self.pan_y;
            let dist = ((sx - screen_x).powi(2) + (sy - screen_y).powi(2)).sqrt();
            if dist < best_dist && !self.covered_above(c.x, c.y, pp.z) {
                best_dist = dist;
                best = Some(pid);
            }
        }
        best.filter(|_| best_dist <= hit_radius)
    }

    pub fn find_port_label_at(&self, sx: f32, sy: f32) -> Option<u32> {
        let c = self.to_canvas(sx, sy);
        let half = self.metrics.node_port_row / 2.0;
        for (&pid, pp) in &self.port_positions {
            let Some(x0) = pp.label_x0 else {
                continue;
            };
            if c.y < pp.cy - half || c.y > pp.cy + half || c.x < x0 || c.x > pp.label_x1 {
                continue;
            }
            if !self.covered_above(c.x, c.y, pp.z) {
                return Some(pid);
            }
        }
        None
    }

    pub fn links_of_port(&self, port_id: u32) -> Vec<u32> {
        self.links
            .iter()
            .filter(|l| l.output_port_id == port_id || l.input_port_id == port_id)
            .map(|l| l.id)
            .collect()
    }

    pub fn visible_links_of_port(&self, port_id: u32) -> Vec<u32> {
        let Some(&meter_port) = self.snap_redirect.get(&port_id) else {
            return self.links_of_port(port_id);
        };
        let meter_node = self.get_port_node_id(meter_port);
        let mut out = Vec::new();
        for id in self.links_of_port(port_id) {
            if let Some(l) = self.find_link_data(id)
                && Some(l.output_node_id) != meter_node
                && Some(l.input_node_id) != meter_node
            {
                out.push(id);
            }
        }
        for id in self.links_of_port(meter_port) {
            if let Some(m) = self.find_link_data(id)
                && m.output_port_id != port_id
                && m.input_port_id != port_id
                && !out.contains(&id)
            {
                out.push(id);
            }
        }
        out
    }

    pub fn open_port_menu(&mut self, port_id: u32) {
        let Some(node_id) = self.get_port_node_id(port_id) else {
            return;
        };
        self.context_node_id = Some(node_id);
        self.context_node = self.find_node_data(node_id).cloned();
        self.context_port_id = Some(port_id);
        self.context_request = Some(ContextRequest::Port { node_id, port_id, at: self.window_point(self.pointer) });
    }

    pub fn get_port_direction(&self, port_id: u32) -> String {
        self.port_by_id(port_id).map(|p| p.direction.clone()).unwrap_or_default()
    }

    pub fn get_port_node_id(&self, port_id: u32) -> Option<u32> {
        self.port_owner.get(&port_id).copied()
    }

    pub fn find_node_at(&self, sx: f32, sy: f32) -> Option<u32> {
        let c = self.to_canvas(sx, sy);
        for n in self.nodes.iter().rev() {
            if self.is_hidden_key(n.layout_key.as_deref()) {
                continue;
            }
            let Some(pos) = self.node_positions.get(&n.id) else {
                continue;
            };
            let h = self.calculate_node_height(n);
            if c.x >= pos.x && c.x <= pos.x + self.get_node_width(n.id) && c.y >= pos.y && c.y <= pos.y + h {
                return Some(n.id);
            }
        }
        None
    }

    pub fn refresh_preset_info(&mut self, cx: &mut Cx) {
        let map: BTreeMap<String, PresetInfo> = Cx::json(&cx.ctl().get_plugin_presets_all_json());
        self.preset_info = map.into_iter().filter_map(|(k, v)| k.parse::<u32>().ok().map(|id| (id, v))).collect();
    }

    pub fn preset_rects(&self, n: &NodeData, nx: f32, ny: f32, nh: f32) -> PresetRects {
        let margin = 10.0;
        let gap = 6.0;
        let save_w = 44.0;
        let m = &self.metrics;
        let h = m.node_footer_btn;
        let w = self.get_node_width(n.id);
        let y = ny + nh - m.node_footer - m.node_preset_row + (m.node_preset_row - h) / 2.0;
        PresetRects {
            name: rect(nx + margin, y, w - 2.0 * margin - gap - save_w, h),
            save: rect(nx + w - margin - save_w, y, save_w, h),
        }
    }

    pub fn volume_rects(&self, n: &NodeData, nx: f32, ny: f32, nh: f32, kind: VolKind) -> VolumeRects {
        let m = &self.metrics;
        let row = m.node_volume_row;
        let w = self.get_node_width(n.id);
        let below = if self.has_hw_volume(n) { 1.0 } else { 0.0 };
        let from_bottom = if kind == VolKind::Hw {
            1.0
        } else {
            1.0 + below + if self.has_profile_row(n) { 1.0 } else { 0.0 }
        };
        let plugin = n.kind == "Plugin" && !self.is_meter_node(n);
        let chrome = (if plugin || n.kind == "Subgraph" { m.node_footer } else { 0.0 })
            + if plugin { m.node_preset_row } else { 0.0 };
        let y0 = ny + nh - chrome - row * from_bottom;
        let cy = y0 + row / 2.0;
        let pad = m.node_pad_x;
        let mute = rect(nx + pad - 3.0, cy - 10.0, 20.0, 20.0);
        let tag_w = if kind == VolKind::Hw { 22.0 } else { 0.0 };
        let in_db = if kind == VolKind::Hw { self.volume_db } else { self.volume_in_db(n) };
        let text_w = if in_db { 58.0 } else { 34.0 };
        let track_x = mute.x + mute.width + 6.0 + tag_w;
        let track_r = nx + w - pad - text_w;
        let track_w = (track_r - track_x).max(10.0);
        VolumeRects {
            row: rect(nx, y0, w, row),
            mute,
            tag: Point::new(mute.x + mute.width + 4.0, cy),
            track: rect(track_x, cy - 2.0, track_w, 4.0),
            hit: rect(track_x - 6.0, y0 + 2.0, track_w + 12.0, row - 4.0),
            text: Point::new(nx + w - pad, cy),
        }
    }

    pub fn profile_rect(&self, n: &NodeData, nx: f32, ny: f32, nh: f32) -> ProfileRects {
        let m = &self.metrics;
        let row = m.node_volume_row;
        let w = self.get_node_width(n.id);
        let y0 = ny + nh - row * (1.0 + if self.has_hw_volume(n) { 1.0 } else { 0.0 });
        let h = m.node_footer_btn;
        let pad = m.node_pad_x;
        ProfileRects {
            row: rect(nx, y0, w, row),
            b: rect(nx + pad - 3.0, y0 + (row - h) / 2.0, w - 2.0 * pad + 6.0, h),
        }
    }

    pub fn open_preset_menu(&mut self, node_id: u32, cx: &mut Cx) {
        let info: PresetList = Cx::json(&cx.ctl().get_plugin_presets_json(node_id));
        self.preset_menu_node_id = Some(node_id);
        self.preset_menu_names = info.presets;
        self.preset_menu_selected = info.selected;
        self.preset_menu_default = info.default_name;
        self.preset_menu_changes = info.changes;
        let (Some(pos), Some(n)) = (self.node_positions.get(&node_id).copied(), self.find_node_data(node_id)) else {
            return;
        };
        let r = self.preset_rects(n, pos.x, pos.y, self.calculate_node_height(n)).name;
        let sp = self.to_screen(r.x, r.y + r.height);
        self.context_request = Some(ContextRequest::Preset {
            node_id,
            at: self.window_point(Point::new(sp.x, sp.y + 2.0)),
        });
    }

    pub fn open_preset_save(&mut self, node_id: u32, cx: &mut Cx) {
        let info: PresetList = Cx::json(&cx.ctl().get_plugin_presets_json(node_id));
        self.preset_save_node_id = Some(node_id);
        self.preset_save_names = info.presets;
        self.context_request = Some(ContextRequest::PresetSave { node_id, selected_name: info.selected });
    }

    pub fn preset_changed(&mut self, cx: &mut Cx) {
        self.refresh_preset_info(cx);
        self.request_paint();
    }

    pub fn footer_buttons(&self, n: &NodeData, nx: f32, ny: f32, nh: f32) -> Vec<FooterButton> {
        let m = &self.metrics;
        let y = ny + nh - m.node_footer + (m.node_footer - m.node_footer_btn) / 2.0;
        let base: &[(FooterKey, f32)] = if n.kind == "Subgraph" {
            &[(FooterKey::Bypass, 50.0), (FooterKey::Open, 110.0)]
        } else {
            &[(FooterKey::OnOff, 40.0), (FooterKey::Bypass, 50.0), (FooterKey::Ui, 28.0), (FooterKey::Params, 52.0)]
        };
        let margin = 10.0;
        let gap = 6.0;
        let nw = self.get_node_width(n.id);
        let avail = nw - 2.0 * margin - gap * (base.len() as f32 - 1.0);
        let total: f32 = base.iter().map(|b| b.1).sum();
        let mut x = nx + margin;
        let mut out = Vec::with_capacity(base.len());
        for (i, (key, bw)) in base.iter().enumerate() {
            let w = if i == base.len() - 1 {
                nx + nw - margin - x
            } else {
                (avail * bw / total).round()
            };
            out.push(FooterButton { key: *key, rect: rect(x, y, w, m.node_footer_btn) });
            x += w + gap;
        }
        out
    }

    pub fn pin_rect(&self, n: &NodeData, nx: f32, ny: f32) -> Rectangle {
        let s = 18.0;
        rect(nx + self.get_node_width(n.id) - 8.0 - s, ny + (self.metrics.node_header - s) / 2.0, s, s)
    }

    pub fn ports_rect(&self, n: &NodeData, nx: f32, ny: f32) -> Rectangle {
        let r = self.pin_rect(n, nx, ny);
        rect(r.x - r.width, r.y, r.width, r.height)
    }

    pub fn has_unconnected_ports(&self, node: &NodeData) -> bool {
        let sorted = self.get_sorted_ports(node.id);
        sorted
            .inputs
            .iter()
            .chain(sorted.outputs.iter())
            .any(|p| !self.connected_ports.contains(&p.id))
    }

    pub fn show_ports_button(&self, node: &NodeData) -> bool {
        if node.key().is_empty() || self.is_meter_node(node) {
            return false;
        }
        if self.is_connected_only(node) {
            return true;
        }
        self.hovered_node_id == Some(node.id) && self.has_unconnected_ports(node)
    }

    pub fn toggle_pinned(&mut self, node: &NodeData, cx: &mut Cx) {
        let key = node.key();
        if key.is_empty() {
            return;
        }
        if !self.pinned_nodes.remove(key) {
            self.pinned_nodes.insert(key.to_string());
        }
        self.persist_pinned(cx);
        self.request_paint();
    }

    pub fn toggle_row_rect(&self, n: &NodeData, lay: &NodeLayout, nx: f32, ny: f32) -> Option<Rectangle> {
        if !lay.expandable {
            return None;
        }
        let m = &self.metrics;
        Some(rect(
            nx,
            ny + m.node_header + m.node_ports_top + lay.rows as f32 * m.node_port_row,
            self.get_node_width(n.id),
            m.node_port_row,
        ))
    }

    pub fn find_button_at(&self, sx: f32, sy: f32) -> Option<ButtonHit> {
        let top = self.find_node_at(sx, sy)?;
        let n = self.find_node_data(top)?;
        let pos = *self.node_positions.get(&n.id)?;
        let c = self.to_canvas(sx, sy);
        let hit = |button: Button| ButtonHit {
            button,
            node_id: n.id,
            subgraph_id: String::new(),
            enabled: false,
            bypassed: false,
            has_ui: false,
        };
        if in_rect(c, self.pin_rect(n, pos.x, pos.y)) {
            return Some(hit(Button::Pin));
        }
        if self.show_ports_button(n) && in_rect(c, self.ports_rect(n, pos.x, pos.y)) {
            return Some(hit(Button::Ports));
        }
        let lay = self.node_layout(n);
        if let Some(tr) = self.toggle_row_rect(n, &lay, pos.x, pos.y)
            && in_rect(c, tr)
        {
            return Some(hit(Button::Toggle));
        }
        let nh = self.calculate_node_height(n);
        if self.has_profile_row(n) && in_rect(c, self.profile_rect(n, pos.x, pos.y, nh).b) {
            return Some(hit(Button::Profile));
        }
        for kind in self.volume_kinds(n) {
            let vr = self.volume_rects(n, pos.x, pos.y, nh, kind);
            if in_rect(c, vr.mute) {
                return Some(hit(Button::Mute(kind)));
            }
            if in_rect(c, vr.hit) {
                return Some(hit(Button::Volume(kind)));
            }
        }
        if n.kind != "Plugin" && n.kind != "Subgraph" {
            return None;
        }
        if self.is_meter_node(n) {
            return None;
        }
        if n.kind == "Plugin" {
            let pr = self.preset_rects(n, pos.x, pos.y, nh);
            if in_rect(c, pr.name) {
                return Some(hit(Button::Preset));
            }
            if in_rect(c, pr.save) {
                return Some(hit(Button::PresetSave));
            }
        }
        for b in self.footer_buttons(n, pos.x, pos.y, nh) {
            if !in_rect(c, b.rect) {
                continue;
            }
            let sg = n.subgraph_id.clone().unwrap_or_default();
            return Some(match b.key {
                FooterKey::Open => ButtonHit { subgraph_id: sg, ..hit(Button::Open) },
                FooterKey::OnOff => ButtonHit { enabled: self.is_node_enabled(n), ..hit(Button::OnOff) },
                FooterKey::Bypass if n.kind == "Subgraph" => ButtonHit {
                    subgraph_id: sg,
                    bypassed: n.bypassed == Some(true),
                    ..hit(Button::SgBypass)
                },
                FooterKey::Bypass => ButtonHit { bypassed: self.is_node_bypassed(n), ..hit(Button::Bypass) },
                FooterKey::Ui => ButtonHit { has_ui: n.plugin_has_ui != Some(false), ..hit(Button::Ui) },
                FooterKey::Params => hit(Button::Params),
            });
        }
        None
    }

    pub fn link_hit(&self, sx: f32, sy: f32) -> Option<(u32, f32)> {
        let c = self.to_canvas(sx, sy);
        let threshold = LINK_HIT_PX / self.zoom;
        let mut best = None;
        let mut best_dist = threshold + 1.0;
        for link in &self.links {
            let (Some(a), Some(b)) = (self.port_positions.get(&link.output_port_id), self.port_positions.get(&link.input_port_id)) else {
                continue;
            };
            if self.is_snap_internal(a, b) {
                continue;
            }
            let wid = WireId::Link(link.id);
            let wb = self.wire_bounds(a.cx, a.cy, b.cx, b.cy, Some(&wid));
            if c.x < wb.x0 - threshold || c.x > wb.x1 + threshold || c.y < wb.y0 - threshold || c.y > wb.y1 + threshold {
                continue;
            }
            let dist = self.dist_to_wire(c.x, c.y, a.cx, a.cy, b.cx, b.cy, Some(&wid));
            if dist < best_dist {
                best_dist = dist;
                best = Some(link.id);
            }
        }
        best.filter(|_| best_dist <= threshold).map(|id| (id, best_dist))
    }

    pub fn find_link_at(&self, sx: f32, sy: f32) -> Option<u32> {
        self.link_hit(sx, sy).map(|(id, _)| id)
    }

    pub fn find_link_under_node(&self, node_id: u32) -> Option<u32> {
        let pos = *self.node_positions.get(&node_id)?;
        let node = self.find_node_data(node_id)?;
        let nw = self.get_node_width(node_id);
        let nh = self.calculate_node_height(node);
        let (nx, ny) = (pos.x, pos.y);
        let mut best = None;
        let mut best_dist = f32::INFINITY;
        for link in &self.links {
            if link.output_node_id == node_id || link.input_node_id == node_id {
                continue;
            }
            if self.port_media_types.get(&link.output_port_id).map(String::as_str) != Some("Audio")
                || self.port_media_types.get(&link.input_port_id).map(String::as_str) != Some("Audio")
            {
                continue;
            }
            let (Some(a), Some(b)) = (self.port_positions.get(&link.output_port_id), self.port_positions.get(&link.input_port_id)) else {
                continue;
            };
            if self.is_snap_internal(a, b) || a.node_id == node_id || b.node_id == node_id {
                continue;
            }
            for s in self.wire_samples(a.cx, a.cy, b.cx, b.cy, Some(&WireId::Link(link.id)), 8.0) {
                let (bx, by) = (s[0], s[1]);
                if bx >= nx && bx <= nx + nw && by >= ny && by <= ny + nh {
                    let dx = bx - (nx + nw / 2.0);
                    let dy = by - (ny + nh / 2.0);
                    let d = dx * dx + dy * dy;
                    if d < best_dist {
                        best_dist = d;
                        best = Some(link.id);
                    }
                    break;
                }
            }
        }
        best
    }

    #[allow(clippy::too_many_arguments)]
    pub fn dist_to_wire(&self, px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32, wid: Option<&WireId>) -> f32 {
        let pts = self.wire_polyline(x1, y1, x2, y2, wid);
        let mut min_sq = f32::INFINITY;
        for i in 1..pts.len() {
            let (ax, ay) = (pts[i - 1][0], pts[i - 1][1]);
            let (sx, sy) = (pts[i][0] - ax, pts[i][1] - ay);
            let len = sx * sx + sy * sy;
            let k = if len > 0.0 { (((px - ax) * sx + (py - ay) * sy) / len).clamp(0.0, 1.0) } else { 0.0 };
            let dx = px - (ax + k * sx);
            let dy = py - (ay + k * sy);
            min_sq = min_sq.min(dx * dx + dy * dy);
        }
        min_sq.sqrt()
    }

    pub fn wire_intersects_rect(&self, a: Point, b: Point, wid: Option<&WireId>, r: Rectangle) -> bool {
        self.wire_samples(a.x, a.y, b.x, b.y, wid, 6.0)
            .iter()
            .any(|p| p[0] >= r.x && p[0] <= r.x + r.width && p[1] >= r.y && p[1] <= r.y + r.height)
    }

    pub fn find_links_in_rect(&self, sx1: f32, sy1: f32, sx2: f32, sy2: f32) -> BTreeMap<u32, LinkSig> {
        let c1 = self.to_canvas(sx1.min(sx2), sy1.min(sy2));
        let c2 = self.to_canvas(sx1.max(sx2), sy1.max(sy2));
        let r = rect(c1.x, c1.y, c2.x - c1.x, c2.y - c1.y);
        let mut result = BTreeMap::new();
        for link in &self.links {
            let (Some(a), Some(b)) = (self.port_positions.get(&link.output_port_id), self.port_positions.get(&link.input_port_id)) else {
                continue;
            };
            if !self.is_snap_internal(a, b)
                && self.wire_intersects_rect(Point::new(a.cx, a.cy), Point::new(b.cx, b.cy), Some(&WireId::Link(link.id)), r)
            {
                result.insert(link.id, LinkSig::of(link));
            }
        }
        result
    }

    pub fn find_nodes_in_rect(&self, sx1: f32, sy1: f32, sx2: f32, sy2: f32) -> BTreeMap<u32, String> {
        let c1 = self.to_canvas(sx1.min(sx2), sy1.min(sy2));
        let c2 = self.to_canvas(sx1.max(sx2), sy1.max(sy2));
        let mut result = BTreeMap::new();
        for n in &self.nodes {
            if self.is_hidden_key(n.layout_key.as_deref()) {
                continue;
            }
            let Some(pos) = self.node_positions.get(&n.id) else {
                continue;
            };
            let nr = pos.x + self.get_node_width(n.id);
            let nb = pos.y + self.calculate_node_height(n);
            if pos.x < c2.x && nr > c1.x && pos.y < c2.y && nb > c1.y {
                result.insert(n.id, n.key().to_string());
            }
        }
        result
    }
}

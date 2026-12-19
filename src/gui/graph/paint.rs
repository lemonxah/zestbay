use std::collections::{BTreeMap, HashMap, HashSet};
use std::f32::consts::PI;
use std::time::Instant;

use iced::advanced::svg::Svg;
use iced::alignment::Vertical;
use iced::widget::canvas::path::Builder;
use iced::widget::canvas::{Frame, LineCap, LineDash, LineJoin, Path, Stroke, Text};
use iced::widget::text::{Alignment, Shaping};
use iced::{Color, Font, Pixels, Point, Rectangle, Size, Vector};

use super::meters::{level_fraction, meter_clip_frac, meter_hot_frac, DockFrame, MeterFrame, DOCK_BAR_H, DOCK_BAR_W};
use super::nodes::{node_title, port_font, subgraph_count_tag, tag_font, title_font};
use super::types::{BlockGeom, Button, FooterKey, NodeData, NodeLayout, PortData, PortPos, VolKind, WireId};
use super::wires::WirePaint;
use super::GraphView;
use crate::gui::theme::{radius, size, tint};
use crate::gui::{glyphs, widgets};

pub const TIP_SIZE: f32 = 11.0;

#[derive(Debug, Clone, PartialEq)]
pub struct DragWire {
    pub from: Point,
    pub to: Point,
    pub color: Color,
    pub wid: WireId,
    pub marker: Option<Point>,
}

pub fn fade(c: Color, alpha: f32) -> Color {
    Color { a: c.a * alpha, ..c }
}

pub fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    let r = r.min(w.abs() / 2.0).min(h.abs() / 2.0).max(0.0);
    Path::new(|p| {
        p.move_to(Point::new(x + r, y));
        p.line_to(Point::new(x + w - r, y));
        p.arc_to(Point::new(x + w, y), Point::new(x + w, y + r), r);
        p.line_to(Point::new(x + w, y + h - r));
        p.arc_to(Point::new(x + w, y + h), Point::new(x + w - r, y + h), r);
        p.line_to(Point::new(x + r, y + h));
        p.arc_to(Point::new(x, y + h), Point::new(x, y + h - r), r);
        p.line_to(Point::new(x, y + r));
        p.arc_to(Point::new(x, y), Point::new(x + r, y), r);
        p.close();
    })
}

pub(super) fn circle(c: Point, r: f32) -> Path {
    Path::circle(c, r.max(0.0))
}

fn stroke(color: Color, width: f32) -> Stroke<'static> {
    Stroke::default().with_color(color).with_width(width).with_line_cap(LineCap::Round).with_line_join(LineJoin::Round)
}

fn dashed<'a>(color: Color, width: f32, dash: &'a [f32]) -> Stroke<'a> {
    Stroke { line_dash: LineDash { segments: dash, offset: 0 }, ..stroke(color, width) }
}

pub fn js_elide(content: &str, font: Font, size: f32, max_w: f32) -> String {
    if content.is_empty() {
        return String::new();
    }
    if widgets::text_width(content, font, size) <= max_w {
        return content.to_string();
    }
    let chars: Vec<char> = content.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "\u{2026}";
        if widgets::text_width(&candidate, font, size) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>() + "\u{2026}"
}

fn stack_levels(cards: &[Rectangle]) -> Vec<usize> {
    let mut levels: Vec<usize> = Vec::with_capacity(cards.len());
    for (i, card) in cards.iter().enumerate() {
        let below = cards[..i].iter().zip(&levels).filter(|(other, _)| card.intersects(other));
        let level = below.map(|(_, level)| level + 1).max().unwrap_or(0);
        levels.push(level);
    }
    levels
}

pub fn tip_size(text: &str) -> (f32, f32) {
    let m = widgets::measure(text, widgets::SANS, TIP_SIZE);
    (m.width + 22.0, m.height + 16.0)
}

fn put_text(frame: &mut Frame, content: &str, at: Point, font: Font, size: f32, color: Color, align: Alignment) {
    if content.is_empty() {
        return;
    }
    frame.fill_text(Text {
        content: content.to_string(),
        position: at,
        max_width: f32::INFINITY,
        color,
        size: Pixels(size),
        font,
        align_x: align,
        align_y: Vertical::Center,
        shaping: Shaping::Advanced,
        ..Text::default()
    });
}

pub fn draw_glyph(frame: &mut Frame, name: &str, x: f32, y: f32, size: f32, color: Color) {
    let Some(handle) = glyphs::handle(name) else {
        return;
    };
    let svg = Svg::new(handle).color(Color { a: 1.0, ..color }).opacity(color.a);
    frame.draw_svg(Rectangle { x, y, width: size, height: size }, svg);
}

fn pin_fill_path(x: f32, y: f32) -> Path {
    Path::new(|p: &mut Builder| {
        p.move_to(Point::new(x + 5.0, y + 1.5));
        p.line_to(Point::new(x + 7.0, y + 1.5));
        p.line_to(Point::new(x + 7.0, y + 4.5));
        p.line_to(Point::new(x + 9.0, y + 7.0));
        p.line_to(Point::new(x + 3.0, y + 7.0));
        p.line_to(Point::new(x + 5.0, y + 4.5));
        p.close();
    })
}

fn left_strip_path(nx: f32, ny: f32, nh: f32, r: f32, strip: f32) -> Path {
    let r = r.min(nh / 2.0);
    let edge = |y: f32| -> f32 {
        let dy = if y < ny + r {
            r - (y - ny)
        } else if y > ny + nh - r {
            y - (ny + nh - r)
        } else {
            0.0
        };
        nx + r - (r * r - dy * dy).max(0.0).sqrt()
    };
    let steps = 24;
    let mut left = Vec::new();
    for k in 0..=steps {
        let y = ny + nh * k as f32 / steps as f32;
        left.push(Point::new(edge(y).min(nx + strip), y));
    }
    Path::new(|p| {
        p.move_to(left[0]);
        for pt in &left[1..] {
            p.line_to(*pt);
        }
        p.line_to(Point::new(nx + strip, ny + nh));
        p.line_to(Point::new(nx + strip, ny));
        p.close();
    })
}

fn top_round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    let r = r.min(w / 2.0).min(h);
    Path::new(|p| {
        p.move_to(Point::new(x, y + h));
        p.line_to(Point::new(x, y + r));
        p.arc_to(Point::new(x, y), Point::new(x + r, y), r);
        p.line_to(Point::new(x + w - r, y));
        p.arc_to(Point::new(x + w, y), Point::new(x + w, y + r), r);
        p.line_to(Point::new(x + w, y + h));
        p.close();
    })
}

pub struct HeaderLayout {
    pub tags: Vec<(String, f32)>,
    pub default_right: Option<f32>,
    pub title: String,
    pub title_x: f32,
    pub truncated: bool,
}

impl GraphView {
    fn hovered(&self, node_id: u32, button: Button) -> bool {
        self.hovered_button == Some((node_id, button))
    }

    pub(crate) fn compute_frame(&mut self) {
        if self.widths_dirty {
            self.calculate_node_widths();
            self.widths_dirty = false;
        }
        let mut positions = self.compute_port_positions();
        let mut frames = BTreeMap::new();
        let mut ids = Vec::new();
        let mut redirect = HashMap::new();
        let mut bypass = HashSet::new();
        self.place_docked_meters(&mut positions, &mut frames, &mut ids, &mut redirect, &mut bypass);
        self.wire_lanes = self.compute_wire_lanes(&positions);
        self.update_wire_routes(&positions);
        self.block_geom = self.compute_block_geom();
        self.port_positions = positions;
        self.meter_frames = self.compute_meter_frames();
        self.dock_bar_frames = frames;
        self.snap_redirect = redirect;
        self.bypass_links = bypass;
        if ids != self.dock_bar_ids {
            self.dock_bar_ids = ids;
        }
        self.drag_wires = self.compute_drag_wires();
        let truncated: HashMap<u32, bool> = self
            .nodes
            .iter()
            .filter(|n| !self.is_hidden_key(n.layout_key.as_deref()))
            .filter_map(|n| {
                let p = self.node_positions.get(&n.id)?;
                Some((n.id, self.header_layout(n, p.x, p.y).truncated))
            })
            .collect();
        self.name_truncated = truncated;
        self.flow_paths = self.compute_flow_paths();
        self.update_scroll_bars();
        self.prune_node_caches();
    }

    fn compute_port_positions(&self) -> BTreeMap<u32, PortPos> {
        let m = &self.metrics;
        let row_h = m.node_port_row;
        let ports_top = m.node_header + m.node_ports_top;
        let mut out = BTreeMap::new();
        for (ni, node) in self.nodes.iter().enumerate() {
            if self.is_hidden_key(node.layout_key.as_deref()) {
                continue;
            }
            let Some(pos) = self.node_positions.get(&node.id).copied() else {
                continue;
            };
            let lay = self.node_layout(node);
            let nw = self.get_node_width(node.id);
            let both = !lay.inputs.is_empty() && !lay.outputs.is_empty();
            let label_w = if both { (nw - 2.0 * m.node_pad_x - 8.0) / 2.0 } else { nw - 2.0 * m.node_pad_x };
            for (i, p) in lay.inputs.iter().enumerate() {
                out.insert(
                    p.id,
                    PortPos {
                        cx: pos.x,
                        cy: pos.y + ports_top + i as f32 * row_h + row_h / 2.0,
                        node_id: node.id,
                        z: ni as i64,
                        label_x0: Some(pos.x + m.node_pad_x),
                        label_x1: pos.x + m.node_pad_x + label_w,
                        alias: false,
                    },
                );
            }
            for (i, p) in lay.outputs.iter().enumerate() {
                out.insert(
                    p.id,
                    PortPos {
                        cx: pos.x + nw,
                        cy: pos.y + ports_top + i as f32 * row_h + row_h / 2.0,
                        node_id: node.id,
                        z: ni as i64,
                        label_x0: Some(pos.x + nw - m.node_pad_x - label_w),
                        label_x1: pos.x + nw - m.node_pad_x,
                        alias: false,
                    },
                );
            }
        }
        out
    }

    fn place_docked_meters(
        &self,
        positions: &mut BTreeMap<u32, PortPos>,
        frames: &mut BTreeMap<String, DockFrame>,
        ids: &mut Vec<String>,
        redirect: &mut HashMap<u32, u32>,
        bypass: &mut HashSet<u32>,
    ) {
        for dm in &self.nodes {
            if !self.is_docked_meter(dm) {
                continue;
            }
            let to_source = self.docked_meters.get(dm.key()).map(String::as_str) == Some("source");
            for (dk, dc) in self.meter_channel_ports(dm).iter().enumerate() {
                let anchor_id = if to_source { dc.src } else { dc.dests.first().copied() };
                let meter_port = if to_source { dc.out_port } else { dc.in_port };
                let (Some(anchor_id), Some(meter_port)) = (anchor_id, meter_port) else {
                    continue;
                };
                let Some(anchor) = positions.get(&anchor_id).copied().filter(|a| !a.alias) else {
                    continue;
                };
                let alias = PortPos { label_x0: None, label_x1: 0.0, alias: true, ..anchor };
                positions.insert(meter_port, alias);
                let other = if to_source { dc.in_port } else { dc.out_port };
                let fan = if to_source { dc.srcs.len() } else { dc.dests.len() };
                if let Some(o) = other
                    && fan > 1
                {
                    positions.insert(o, alias);
                }
                redirect.entry(anchor_id).or_insert(meter_port);
                for l in &self.links {
                    let hit = if to_source {
                        l.output_port_id == anchor_id && Some(l.input_port_id) != dc.in_port
                    } else {
                        l.input_port_id == anchor_id && Some(l.output_port_id) != dc.out_port
                    };
                    if hit {
                        bypass.insert(l.id);
                    }
                }
                let key = format!("{}:{}", dm.id, dk);
                ids.push(key.clone());
                frames.insert(
                    key,
                    DockFrame {
                        meter_id: dm.id,
                        meter_key: dm.key().to_string(),
                        channel: dk,
                        node_id: anchor.node_id,
                        output: to_source,
                        cx: anchor.cx,
                        cy: anchor.cy,
                    },
                );
            }
        }
    }

    fn compute_block_geom(&mut self) -> Vec<BlockGeom> {
        let mut out = Vec::new();
        let pairs = self.blocked_pairs.clone();
        for bp in pairs {
            let (Some(sp), Some(tp)) = (self.node_positions.get(&bp.source).copied(), self.node_positions.get(&bp.target).copied())
            else {
                continue;
            };
            let (Some(sn), Some(tn)) = (self.find_node_data(bp.source), self.find_node_data(bp.target)) else {
                continue;
            };
            if self.is_hidden_key(sn.layout_key.as_deref()) || self.is_hidden_key(tn.layout_key.as_deref()) {
                continue;
            }
            let x1 = sp.x + self.get_node_width(bp.source);
            let y1 = sp.y + 17.0;
            let x2 = tp.x;
            let y2 = tp.y + 17.0;
            let wid = WireId::Block(bp.key());
            self.route_extra_wire(wid.clone(), x1, y1, x2, y2);
            let mid = self.wire_midpoint(x1, y1, x2, y2, Some(&wid));
            out.push(BlockGeom { x1, y1, x2, y2, mx: mid.x, my: mid.y, pair: bp });
        }
        out
    }

    fn compute_meter_frames(&self) -> BTreeMap<u32, MeterFrame> {
        let mut out = BTreeMap::new();
        for n in &self.nodes {
            if self.is_hidden_key(n.layout_key.as_deref()) || !self.is_meter_node(n) {
                continue;
            }
            let Some(p) = self.node_positions.get(&n.id).copied() else {
                continue;
            };
            let search = if self.node_matches_search(n) { 1.0 } else { 0.35 };
            let snap = if self.snap_preview.as_ref().is_some_and(|s| s.meter_id == n.id) { 0.45 } else { 1.0 };
            out.insert(
                n.id,
                MeterFrame {
                    sx: self.pan_x + p.x * self.zoom,
                    sy: self.pan_y + p.y * self.zoom,
                    w: self.get_node_width(n.id),
                    h: self.calculate_node_height(n),
                    zoom: self.zoom,
                    alpha: search * snap,
                    channels: n.meter_channels.unwrap_or(0),
                    rows: self.meter_rows(n),
                },
            );
        }
        out
    }

    pub(super) fn media_of_link(&self, out_port: u32, in_port: u32) -> String {
        let mt = self.port_media_types.get(&out_port).cloned().unwrap_or_default();
        if mt.is_empty() || mt == "Unknown" {
            return self.port_media_types.get(&in_port).cloned().unwrap_or_default();
        }
        mt
    }

    fn compute_drag_wires(&mut self) -> Vec<DragWire> {
        let Some(from_port) = self.connect_from_port_id else {
            return Vec::new();
        };
        let fan_out = !self.connect_blocking && self.shift_held && self.connect_all_count > 1;
        let dir = self.connect_from_dir.clone();
        let mouse = self.to_canvas(self.connect_mouse.x, self.connect_mouse.y);
        let mut out = Vec::new();
        if fan_out {
            let mut wires: Vec<(Point, Point, u32, bool)> = Vec::new();
            if !self.connect_all_pairs.is_empty() {
                for pair in &self.connect_all_pairs {
                    if let (Some(a), Some(b)) = (self.port_positions.get(&pair.from), self.port_positions.get(&pair.to)) {
                        wires.push((Point::new(a.cx, a.cy), Point::new(b.cx, b.cy), pair.from, pair.blocked));
                    }
                }
            } else {
                for src in self.connect_all_sources(from_port, &dir) {
                    if let Some(a) = self.port_positions.get(&src.id) {
                        wires.push((Point::new(a.cx, a.cy), mouse, src.id, false));
                    }
                }
            }
            for (i, (a, b, port, blocked)) in wires.into_iter().enumerate() {
                let color = if blocked {
                    self.colors.text_destructive
                } else {
                    self.signal_color(self.port_media_types.get(&port).map(String::as_str).unwrap_or(""))
                };
                let wid = WireId::Drag(i);
                let (from, to) = if dir == "Input" { (b, a) } else { (a, b) };
                self.route_extra_wire(wid.clone(), from.x, from.y, to.x, to.y);
                out.push(DragWire { from, to, color, wid, marker: None });
            }
            return out;
        }
        let Some(start) = self.port_positions.get(&from_port).copied() else {
            return out;
        };
        let blocked = self.connect_blocking || self.connect_target_blocked;
        let color = if blocked {
            self.colors.text_destructive
        } else {
            self.signal_color(self.port_media_types.get(&from_port).map(String::as_str).unwrap_or(""))
        };
        let a = Point::new(start.cx, start.cy);
        let (from, to) = if dir == "Input" { (mouse, a) } else { (a, mouse) };
        let wid = WireId::Drag(0);
        self.route_extra_wire(wid.clone(), from.x, from.y, to.x, to.y);
        out.push(DragWire { from, to, color, wid, marker: if blocked { Some(mouse) } else { None } });
        out
    }

    pub fn header_layout(&self, node: &NodeData, nx: f32, ny: f32) -> HeaderLayout {
        let m = &self.metrics;
        let hdr = m.node_header;
        let is_meter = self.is_meter_node(node);
        let mut tag_right = self.pin_rect(node, nx, ny).x - 4.0;
        if self.show_ports_button(node) {
            tag_right = self.ports_rect(node, nx, ny).x - 2.0;
        }
        let tag_w = |t: &str| widgets::text_width(t, tag_font(), m.size_node_tag) + 8.0;
        let mut tags = Vec::new();
        let mut push = |text: String, right: &mut f32| {
            let w = tag_w(&text);
            tags.push((text, *right));
            *right = *right - w - 6.0;
        };
        if node.kind == "Plugin" && !is_meter
            && let Some(f) = node.plugin_format.as_deref().filter(|f| !f.is_empty())
        {
            push(f.to_string(), &mut tag_right);
        }
        if node.kind == "Subgraph" {
            push(subgraph_count_tag(node), &mut tag_right);
            if node.as_sink == Some(true) || node.as_source == Some(true) {
                push("DEV".into(), &mut tag_right);
            }
            if node.off == Some(true) || node.subgraph_off == Some(true) {
                push("OFF".into(), &mut tag_right);
            }
        }
        let mut default_right = None;
        if !self.default_node_key.is_empty() && node.key() == self.default_node_key {
            default_right = Some(tag_right);
            tag_right = tag_right - (widgets::text_width("default", tag_font(), m.size_node_tag) + 8.0 + 9.0) - 6.0;
        }
        let title_x = nx + 10.0 + m.node_chip + 8.0;
        let full = node_title(node);
        let title = js_elide(&full, title_font(), m.size_node_title, tag_right - title_x - 2.0);
        let truncated = title != full;
        let _ = hdr;
        HeaderLayout { tags, default_right, title, title_x, truncated }
    }

    pub(super) fn apply_view(&self, frame: &mut Frame) {
        frame.translate(Vector::new(self.pan_x, self.pan_y));
        frame.scale(self.zoom);
    }

    fn visible_canvas(&self) -> Rectangle {
        let l = -self.pan_x / self.zoom;
        let t = -self.pan_y / self.zoom;
        Rectangle { x: l, y: t, width: self.width() / self.zoom, height: self.height() / self.zoom }
    }

    pub fn draw_base(&self, frame: &mut Frame) {
        let c = &self.colors;
        frame.fill_rectangle(Point::ORIGIN, Size::new(self.width(), self.height()), c.bg_canvas);
        frame.with_save(|f| {
            self.apply_view(f);
            self.paint_grid(f);
            self.paint_links(f);
            self.paint_blocked_pairs(f);
        });
    }

    fn paint_grid(&self, frame: &mut Frame) {
        let v = self.visible_canvas();
        let mut pitch = self.grid_size.max(1.0);
        while pitch * self.zoom < 10.0 {
            pitch *= 2.0;
        }
        let dot = 1.5 / self.zoom;
        let gx0 = (v.x / pitch).floor() * pitch;
        let gy0 = (v.y / pitch).floor() * pitch;
        let right = v.x + v.width;
        let bottom = v.y + v.height;
        let mut gx = gx0;
        while gx <= right {
            let mut gy = gy0;
            while gy <= bottom {
                frame.fill_rectangle(Point::new(gx, gy), Size::new(dot, dot), self.colors.grid_dot);
                gy += pitch;
            }
            gx += pitch;
        }
    }

    fn wire_accented(&self, link: u32, a: &PortPos, b: &PortPos) -> bool {
        self.selected_links.contains_key(&link)
            || self.selected_nodes.contains_key(&a.node_id)
            || self.selected_nodes.contains_key(&b.node_id)
    }

    pub(super) fn wire_gradient(&self, link: u32, a: &PortPos, b: &PortPos, media: &str) -> Option<(Color, Color)> {
        if !self.gradient_wires || media != "Audio" || self.wire_accented(link, a, b) {
            return None;
        }
        Some((self.node_color(self.find_node_data(a.node_id)?), self.node_color(self.find_node_data(b.node_id)?)))
    }

    fn paint_links(&self, frame: &mut Frame) {
        let c = &self.colors;
        for link in &self.links {
            let (Some(a), Some(b)) = (self.port_positions.get(&link.output_port_id), self.port_positions.get(&link.input_port_id)) else {
                continue;
            };
            if self.is_snap_internal(a, b) {
                continue;
            }
            let accented = self.wire_accented(link.id, a, b);
            let hovered = self.hovered_link_id == Some(link.id);
            let mt = self.media_of_link(link.output_port_id, link.input_port_id);
            let wid = WireId::Link(link.id);
            let from = Point::new(a.cx, a.cy);
            let to = Point::new(b.cx, b.cy);
            if self.insert_preview.as_ref().is_some_and(|p| p.remove.contains(&link.id)) {
                let col = fade(self.signal_color(&mt), 0.3);
                self.draw_wire(frame, from, to, col.into(), c.wire_width, Some(&wid), &[3.0, 5.0]);
                continue;
            }
            let alpha = if accented || hovered {
                1.0
            } else if link.active == Some(false) {
                0.35
            } else {
                c.wire_opacity
            };
            let dash: &[f32] = if self.bypass_links.contains(&link.id) { &[5.0, 4.0] } else { &[] };
            let paint = match self.wire_gradient(link.id, a, b, &mt) {
                Some((ca, cb)) => WirePaint::Gradient(fade(ca, alpha), fade(cb, alpha)),
                None => fade(if accented { c.accent } else { self.signal_color(&mt) }, alpha).into(),
            };
            let width = if accented || hovered { c.wire_width_active } else { c.wire_width };
            self.draw_wire(frame, from, to, paint, width, Some(&wid), dash);
        }
    }

    fn paint_blocked_pairs(&self, frame: &mut Frame) {
        let c = &self.colors;
        for g in &self.block_geom {
            let key = g.pair.key();
            let sel = self.selected_blocks.contains_key(&key);
            let ctx_hot = self.context_block.as_ref().is_some_and(|b| {
                b.pair.rule_id == g.pair.rule_id && b.pair.source == g.pair.source && b.pair.target == g.pair.target
            });
            let hot = sel || self.hovered_block_key == key || ctx_hot;
            let wid = WireId::Block(key);
            let a = Point::new(g.x1, g.y1);
            let b = Point::new(g.x2, g.y2);
            if sel {
                self.draw_wire(frame, a, b, tint(c.text_destructive, 0.28).into(), 8.0, Some(&wid), &[]);
            }
            let alpha = if hot { 1.0 } else { 0.8 };
            let width = if hot { c.wire_width_active + if sel { 0.5 } else { 0.0 } } else { c.wire_width };
            self.draw_wire(frame, a, b, fade(c.text_destructive, alpha).into(), width, Some(&wid), &[6.0, 4.0]);
            let m = Point::new(g.mx, g.my);
            let r = if hot { 8.5 } else { 7.0 };
            let ring = circle(m, r);
            frame.fill(&ring, c.bg_canvas);
            if hot {
                frame.fill(&ring, tint(c.text_destructive, if sel { 0.35 } else { 0.18 }));
            }
            let w = if hot { 2.0 } else { 1.5 };
            frame.stroke(&ring, stroke(c.text_destructive, w));
            let k = if hot { 5.2 } else { 4.5 };
            let slash = Path::line(Point::new(m.x - k, m.y + k), Point::new(m.x + k, m.y - k));
            frame.stroke(&slash, stroke(c.text_destructive, w));
        }
    }

    pub fn node_screen_bounds(&self, node: &NodeData) -> Option<Rectangle> {
        let p = self.node_positions.get(&node.id)?;
        let margin = 20.0;
        let a = self.to_screen(p.x - margin, p.y - margin);
        let w = (self.get_node_width(node.id) + 2.0 * margin + 4.0) * self.zoom;
        let h = (self.calculate_node_height(node) + 2.0 * margin + 4.0) * self.zoom;
        Some(Rectangle { x: a.x, y: a.y, width: w, height: h })
    }

    pub fn node_is_drawn(&self, node: &NodeData) -> bool {
        if self.is_hidden_key(node.layout_key.as_deref()) {
            return false;
        }
        let Some(r) = self.node_screen_bounds(node) else {
            return false;
        };
        r.x < self.width() && r.y < self.height() && r.x + r.width > 0.0 && r.y + r.height > 0.0
    }

    pub fn node_layers(&self) -> Vec<Vec<&NodeData>> {
        let (nodes, cards): (Vec<&NodeData>, Vec<Rectangle>) = self
            .nodes
            .iter()
            .filter(|n| self.node_is_drawn(n))
            .filter_map(|n| {
                let p = self.node_positions.get(&n.id)?;
                let size = Size::new(self.get_node_width(n.id), self.calculate_node_height(n));
                Some((n, Rectangle::new(Point::new(p.x, p.y), size)))
            })
            .unzip();
        let mut layers: Vec<Vec<&NodeData>> = Vec::new();
        for (node, level) in nodes.into_iter().zip(stack_levels(&cards)) {
            if layers.len() <= level {
                layers.resize_with(level + 1, Vec::new);
            }
            layers[level].push(node);
        }
        layers
    }

    pub fn has_overlay(&self) -> bool {
        self.snap_preview.is_some()
            || self.insert_preview.is_some()
            || self.select_dragging
            || !self.drag_wires.is_empty()
            || !self.active_snap_lines.is_empty()
            || !self.meter_node_ids.is_empty()
            || !self.dock_bar_ids.is_empty()
    }

    pub fn node_pulsing(&self, node_id: u32, now: Instant) -> bool {
        self.node_cues
            .get(&node_id)
            .is_some_and(|c| now.duration_since(c.t) < super::viewport::CUE_PULSE)
    }

    pub fn draw_node(&self, frame: &mut Frame, node: &NodeData, now: Instant) {
        let Some(p) = self.node_positions.get(&node.id).copied() else {
            return;
        };
        frame.with_save(|f| {
            self.apply_view(f);
            self.paint_node(f, node, p.x, p.y, now);
        });
    }

    fn paint_node(&self, f: &mut Frame, node: &NodeData, nx: f32, ny: f32, now: Instant) {
        let m = &self.metrics;
        let lay = self.node_layout(node);
        let nw = self.get_node_width(node.id);
        let nh = self.calculate_node_height(node);
        let is_plugin = node.kind == "Plugin";
        let is_meter = self.is_meter_node(node);
        let is_subgraph = node.kind == "Subgraph";
        let selected = self.selected_nodes.contains_key(&node.id);
        let is_default = !self.default_node_key.is_empty() && node.key() == self.default_node_key;
        let mut cat = self.node_category(node);
        let custom = self.custom_node_color(node);
        if let Some(cc) = custom {
            cat.color = cc;
        }
        let mut alpha = if self.node_matches_search(node) { 1.0 } else { 0.35 };
        if self.snap_preview.as_ref().is_some_and(|s| s.meter_id == node.id) {
            alpha *= 0.45;
        }
        self.paint_backdrop(f, node, nx, ny, nw, nh, alpha, selected, now);
        self.paint_card(f, node, nx, ny, nw, nh, alpha, selected, is_subgraph);
        if let Some(cc) = custom {
            f.fill(&top_round_rect(nx, ny, nw, m.node_header, m.radius_card), fade(tint(cc, self.colors.chip_alpha * 0.6), alpha));
            f.fill(&left_strip_path(nx, ny, nh, m.radius_card, 3.0), fade(cc, alpha));
        }
        self.paint_header(f, node, cat.color, cat.glyph, nx, ny, nw, alpha, is_default);
        self.paint_ports(f, node, &lay, nx, ny, nw, is_meter, selected, alpha);
        if let Some(tr) = self.toggle_row_rect(node, &lay, nx, ny) {
            self.paint_toggle_row(f, node, &lay, nx, nw, tr, alpha);
        }
        for kind in self.volume_kinds(node) {
            self.paint_volume_row(f, node, nx, ny, nw, nh, kind, alpha);
        }
        if self.has_profile_row(node) {
            self.paint_profile_row(f, node, nx, ny, nw, nh, alpha);
        }
        if is_subgraph {
            self.paint_subgraph_footer(f, node, nx, ny, nw, nh, alpha);
        }
        if is_plugin && !is_meter {
            self.paint_preset_row(f, node, nx, ny, nh, alpha);
            self.paint_plugin_footer(f, node, nx, ny, nw, nh, alpha);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_backdrop(&self, f: &mut Frame, node: &NodeData, nx: f32, ny: f32, nw: f32, nh: f32, alpha: f32, selected: bool, now: Instant) {
        let c = &self.colors;
        let rc = self.metrics.radius_card;
        for sh in 0..3 {
            let s = sh as f32;
            let path = round_rect(nx - s * 2.0, ny - s * 2.0 + c.shadow_node_y * 0.5, nw + s * 4.0, nh + s * 4.0, rc + s * 2.0);
            f.fill(&path, fade(c.shadow_node, alpha * 0.35));
        }
        if selected {
            f.stroke(&round_rect(nx - 2.5, ny - 2.5, nw + 5.0, nh + 5.0, rc + 2.5), stroke(fade(c.accent_ring, alpha), 3.0));
        }
        if self.is_added(node.id) {
            let (halo, ring) = (6.0, 3.0);
            f.stroke(&round_rect(nx - halo, ny - halo, nw + 2.0 * halo, nh + 2.0 * halo, rc + halo), stroke(fade(c.accent_ring, alpha), 6.0));
            f.stroke(&round_rect(nx - ring, ny - ring, nw + 2.0 * ring, nh + 2.0 * ring, rc + ring), stroke(fade(c.accent, alpha), 2.0));
        }
        if let Some(cue) = self.node_cues.get(&node.id) {
            let age = now.duration_since(cue.t);
            if age < super::viewport::CUE_PULSE {
                let ck = age.as_secs_f32() / super::viewport::CUE_PULSE.as_secs_f32();
                let grow = 3.0 + 13.0 * ck;
                let path = round_rect(nx - grow, ny - grow, nw + 2.0 * grow, nh + 2.0 * grow, rc + grow);
                f.stroke(&path, stroke(fade(c.accent, alpha * (1.0 - ck)), 2.0));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_card(&self, f: &mut Frame, node: &NodeData, nx: f32, ny: f32, nw: f32, nh: f32, alpha: f32, selected: bool, is_subgraph: bool) {
        let c = &self.colors;
        let rc = self.metrics.radius_card;
        if is_subgraph {
            let back = round_rect(nx + 4.0, ny + 4.0, nw, nh, rc);
            f.fill(&back, fade(c.bg_surface, alpha));
            f.stroke(&back, stroke(fade(c.border_strong, alpha), 1.0));
        }
        let hovered = self.hovered_node_id == Some(node.id) && !selected;
        let card = round_rect(nx, ny, nw, nh, rc);
        f.fill(&card, fade(c.bg_surface, alpha));
        if hovered {
            f.fill(&card, fade(c.accent_faint, alpha));
        }
        let col = if selected || hovered { c.accent } else { c.border_strong };
        let a = if hovered { alpha * 0.7 } else { alpha };
        f.stroke(&card, stroke(fade(col, a), 1.0));
        if self.snap_preview.as_ref().is_some_and(|s| s.node_id == node.id) {
            f.fill(&card, fade(c.accent_faint, alpha));
            f.stroke(&round_rect(nx - 3.0, ny - 3.0, nw + 6.0, nh + 6.0, rc + 3.0), stroke(fade(c.accent, alpha), 2.0));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_header(&self, f: &mut Frame, node: &NodeData, cat_color: Color, glyph: &str, nx: f32, ny: f32, nw: f32, alpha: f32, is_default: bool) {
        let c = &self.colors;
        let m = &self.metrics;
        let hdr = m.node_header;
        let chip = m.node_chip;
        let chip_x = nx + 10.0;
        let chip_y = ny + (hdr - chip) / 2.0;
        f.fill(&round_rect(chip_x, chip_y, chip, chip, m.radius_chip), fade(tint(cat_color, c.chip_alpha), alpha));
        let g = m.node_glyph;
        draw_glyph(f, glyph, chip_x + (chip - g) / 2.0, chip_y + (chip - g) / 2.0, g, fade(cat_color, alpha));
        self.paint_pin_button(f, node, nx, ny, alpha);
        if self.show_ports_button(node) {
            self.paint_ports_button(f, node, nx, ny, alpha);
        }
        let head = self.header_layout(node, nx, ny);
        let cy = ny + hdr / 2.0;
        for (text, right) in &head.tags {
            self.paint_tag(f, text, *right, cy, alpha);
        }
        if is_default && let Some(right) = head.default_right {
            self.paint_default_chip(f, right, cy, alpha);
        }
        put_text(f, &head.title, Point::new(head.title_x, cy + 0.5), title_font(), m.size_node_title, fade(c.text_primary, alpha), Alignment::Left);
        f.fill_rectangle(Point::new(nx + 1.0, ny + hdr), Size::new(nw - 2.0, 1.0), fade(c.border_hairline, alpha));
    }

    fn paint_tag(&self, f: &mut Frame, text: &str, right: f32, cy: f32, alpha: f32) {
        let c = &self.colors;
        let m = &self.metrics;
        let tw = widgets::text_width(text, tag_font(), m.size_node_tag) + 8.0;
        let th = 14.0;
        f.stroke(&round_rect(right - tw, cy - th / 2.0, tw, th, m.radius_tag), stroke(fade(c.border_strong, alpha), 1.0));
        put_text(f, text, Point::new(right - tw / 2.0, cy + 0.5), tag_font(), m.size_node_tag, fade(c.text_muted, alpha), Alignment::Center);
    }

    fn paint_default_chip(&self, f: &mut Frame, right: f32, cy: f32, alpha: f32) {
        let c = &self.colors;
        let m = &self.metrics;
        let label = "default";
        let tw = widgets::text_width(label, tag_font(), m.size_node_tag) + 8.0 + 9.0;
        let th = 16.0;
        f.fill(&round_rect(right - tw, cy - th / 2.0, tw, th, m.radius_tag), fade(c.accent_faint, alpha));
        f.fill(&circle(Point::new(right - tw + 7.0, cy), 2.5), fade(c.accent, alpha));
        put_text(f, label, Point::new(right - tw + 12.0, cy + 0.5), tag_font(), m.size_node_tag, fade(c.accent, alpha), Alignment::Left);
    }

    fn paint_pin_button(&self, f: &mut Frame, node: &NodeData, nx: f32, ny: f32, alpha: f32) {
        let c = &self.colors;
        let pinned = !node.key().is_empty() && self.pinned_nodes.contains(node.key());
        let hover = self.hovered(node.id, Button::Pin);
        let pr = self.pin_rect(node, nx, ny);
        let col = if pinned || hover { c.text_icon } else { c.text_disabled };
        let a = if !pinned && !hover { alpha * 0.6 } else { alpha };
        if pinned {
            f.fill(&pin_fill_path(pr.x + 3.0, pr.y + 3.0), fade(col, a));
        }
        draw_glyph(f, "pin", pr.x + 3.0, pr.y + 3.0, 12.0, fade(col, a));
    }

    fn paint_ports_button(&self, f: &mut Frame, node: &NodeData, nx: f32, ny: f32, alpha: f32) {
        let c = &self.colors;
        let fr = self.ports_rect(node, nx, ny);
        let filtering = self.is_connected_only(node);
        let hover = self.hovered(node.id, Button::Ports);
        let a = if !filtering && !hover { alpha * 0.6 } else { alpha };
        let col = if filtering {
            c.accent
        } else if hover {
            c.text_icon
        } else {
            c.text_disabled
        };
        draw_glyph(f, "portsFilter", fr.x + 3.0, fr.y + 3.0, 12.0, fade(col, a));
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_ports(&self, f: &mut Frame, node: &NodeData, lay: &NodeLayout, nx: f32, ny: f32, nw: f32, is_meter: bool, selected: bool, alpha: f32) {
        let c = &self.colors;
        let m = &self.metrics;
        let row_h = m.node_port_row;
        let ports_top = m.node_header + m.node_ports_top;
        let both = !lay.inputs.is_empty() && !lay.outputs.is_empty();
        let label_w = if both { (nw - 2.0 * m.node_pad_x - 8.0) / 2.0 } else { nw - 2.0 * m.node_pad_x };
        let mut meter_channel = 0;
        for (i, pin) in lay.inputs.iter().enumerate() {
            let py = ny + ports_top + i as f32 * row_h + row_h / 2.0;
            let meter_row = is_meter && super::meters::is_audio_row(pin);
            if meter_row {
                meter_channel += 1;
            }
            let label = if meter_row { meter_channel.to_string() } else { js_elide(&pin.name, port_font(), m.size_mono, label_w) };
            put_text(f, &label, Point::new(nx + m.node_pad_x, py), port_font(), m.size_mono, fade(c.text_secondary, alpha), Alignment::Left);
            if meter_row {
                let mb = self.meter_bar_rect(nw, i);
                f.fill(&round_rect(nx + mb.x, ny + mb.y, mb.width, mb.height, mb.height / 2.0), fade(c.meter_track, alpha));
            }
            self.paint_pin(f, pin, node.id, nx, py, selected, alpha);
        }
        for (o, pout) in lay.outputs.iter().enumerate() {
            let py = ny + ports_top + o as f32 * row_h + row_h / 2.0;
            if !is_meter {
                let label = js_elide(&pout.name, port_font(), m.size_mono, label_w);
                put_text(f, &label, Point::new(nx + nw - m.node_pad_x, py), port_font(), m.size_mono, fade(c.text_secondary, alpha), Alignment::Right);
            }
            self.paint_pin(f, pout, node.id, nx + nw, py, selected, alpha);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_pin(&self, f: &mut Frame, port: &PortData, node_id: u32, cx: f32, cy: f32, node_selected: bool, alpha: f32) {
        let c = &self.colors;
        let m = &self.metrics;
        let connected = self.connected_ports.contains(&port.id);
        let mut col = self.signal_color(&port.media_type);
        if node_selected && connected {
            col = c.accent;
        }
        let r = if self.hovered_port_id == Some(port.id) { m.node_pin_hover / 2.0 } else { m.node_pin / 2.0 };
        let at = Point::new(cx, cy);
        if self.connect_from_port_id.is_some() && self.is_valid_drop_target(port, node_id) {
            f.fill(&circle(at, r + 4.0), fade(c.accent_ring, alpha));
        }
        if connected {
            f.fill(&circle(at, r), fade(col, alpha));
        } else {
            f.fill(&circle(at, r), fade(c.bg_surface, alpha));
            f.stroke(&circle(at, r - 1.0), stroke(fade(col, alpha), 2.0));
        }
        if self.port_matches_search(port) {
            f.stroke(&circle(at, r + 3.0), stroke(fade(c.accent, alpha), 2.0));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_toggle_row(&self, f: &mut Frame, node: &NodeData, lay: &NodeLayout, nx: f32, nw: f32, tr: Rectangle, alpha: f32) {
        let c = &self.colors;
        let m = &self.metrics;
        let hidden = lay.hidden_in + lay.hidden_out;
        let what = if lay.hidden_in > 0 && lay.hidden_out > 0 {
            "ports"
        } else if lay.hidden_out > 0 {
            if hidden == 1 { "output" } else { "outputs" }
        } else if hidden == 1 {
            "input"
        } else {
            "inputs"
        };
        let label = if lay.expanded { "show fewer".to_string() } else { format!("{hidden} more {what}") };
        let hover = self.hovered(node.id, Button::Toggle);
        let font = widgets::MONO;
        let lw = widgets::text_width(&label, font, size::BADGE) + 12.0;
        let lx = if lay.hidden_in > 0 && lay.hidden_out == 0 {
            nx + m.node_pad_x
        } else if lay.hidden_out > 0 && lay.hidden_in == 0 {
            nx + nw - m.node_pad_x - lw
        } else {
            nx + (nw - lw) / 2.0
        };
        let cy = tr.y + tr.height / 2.0;
        let col = fade(if hover { c.text_primary } else { c.text_muted }, alpha);
        if lay.expanded {
            f.with_save(|g| {
                g.translate(Vector::new(lx + 4.0, cy));
                g.rotate(PI);
                draw_glyph(g, "chevronDown", -4.0, -4.0, 8.0, col);
            });
        } else {
            draw_glyph(f, "chevronDown", lx, cy - 4.0, 8.0, col);
        }
        put_text(f, &label, Point::new(lx + 12.0, cy), font, size::BADGE, col, Alignment::Left);
    }

    fn footer_hairline(&self, f: &mut Frame, nx: f32, y: f32, nw: f32, alpha: f32) {
        f.fill_rectangle(Point::new(nx + 1.0, y), Size::new(nw - 2.0, 1.0), fade(self.colors.border_hairline, alpha));
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_subgraph_footer(&self, f: &mut Frame, node: &NodeData, nx: f32, ny: f32, nw: f32, nh: f32, alpha: f32) {
        let c = &self.colors;
        let m = &self.metrics;
        self.footer_hairline(f, nx, ny + nh - m.node_footer, nw, alpha);
        let btns = self.footer_buttons(node, nx, ny, nh);
        let (Some(bb), Some(ob)) = (btns.first().map(|b| b.rect), btns.get(1).map(|b| b.rect)) else {
            return;
        };
        let own = node.bypassed == Some(true);
        let inherited = !own && node.subgraph_bypassed == Some(true);
        let hover_b = self.hovered(node.id, Button::SgBypass);
        let fill = if own || inherited {
            c.bypass_faint
        } else if hover_b {
            c.subtle_hover
        } else {
            c.bg_subtle
        };
        f.fill(&round_rect(bb.x, bb.y, bb.width, bb.height, radius::SMALL), fade(fill, alpha));
        let font = widgets::sans(if own { widgets::SEMIBOLD } else { widgets::MEDIUM });
        let col = if own || inherited { c.bypass } else { c.text_muted };
        put_text(f, "Bypass", Point::new(bb.x + bb.width / 2.0, bb.y + bb.height / 2.0 + 0.5), font, 11.0, fade(col, alpha), Alignment::Center);
        let hover_o = self.hovered(node.id, Button::Open);
        f.fill(&round_rect(ob.x, ob.y, ob.width, ob.height, radius::SMALL), fade(if hover_o { c.subtle_hover } else { c.bg_subtle }, alpha));
        let font = widgets::sans(widgets::MEDIUM);
        let open = js_elide("Open subgraph", font, 11.0, ob.width - 12.0 - 18.0 - 12.0);
        let open_w = 12.0 + 6.0 + widgets::text_width(&open, font, 11.0);
        let ox = ob.x + (ob.width - open_w) / 2.0;
        draw_glyph(f, "enter", ox, ob.y + (ob.height - 12.0) / 2.0, 12.0, fade(c.text_icon, alpha));
        put_text(f, &open, Point::new(ox + 18.0, ob.y + ob.height / 2.0 + 0.5), font, 11.0, fade(c.text_icon, alpha), Alignment::Left);
    }

    fn paint_preset_row(&self, f: &mut Frame, node: &NodeData, nx: f32, ny: f32, nh: f32, alpha: f32) {
        let c = &self.colors;
        let info = self.preset_info.get(&node.id).cloned().unwrap_or_default();
        let pr = self.preset_rects(node, nx, ny, nh);
        let hover_name = self.hovered(node.id, Button::Preset);
        let hover_save = self.hovered(node.id, Button::PresetSave);
        let n = pr.name;
        f.fill(&round_rect(n.x, n.y, n.width, n.height, radius::SMALL), fade(if hover_name { c.subtle_hover } else { c.bg_subtle }, alpha));
        let has_name = !info.name.is_empty();
        let label = if has_name {
            format!("{}{}{}", if info.is_default { "\u{2605} " } else { "" }, info.name, if info.modified { " *" } else { "" })
        } else if info.count > 0 {
            "Preset\u{2026}".to_string()
        } else {
            "No presets".to_string()
        };
        let font = widgets::sans(widgets::MEDIUM);
        let shown = js_elide(&label, font, 11.0, n.width - 12.0 - 18.0);
        let col = if has_name { c.text_primary } else { c.text_muted };
        put_text(f, &shown, Point::new(n.x + 8.0, n.y + n.height / 2.0 + 0.5), font, 11.0, fade(col, alpha), Alignment::Left);
        let chx = n.x + n.width - 12.0;
        let chy = n.y + n.height / 2.0;
        let chevron = Path::new(|p| {
            p.move_to(Point::new(chx - 3.5, chy - 1.5));
            p.line_to(Point::new(chx, chy + 2.0));
            p.line_to(Point::new(chx + 3.5, chy - 1.5));
        });
        f.stroke(&chevron, stroke(fade(c.text_icon, alpha), 1.5));
        let s = pr.save;
        f.fill(&round_rect(s.x, s.y, s.width, s.height, radius::SMALL), fade(if hover_save { c.subtle_hover } else { c.bg_subtle }, alpha));
        put_text(f, "Save", Point::new(s.x + s.width / 2.0, s.y + s.height / 2.0 + 0.5), font, 11.0, fade(c.text_icon, alpha), Alignment::Center);
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_plugin_footer(&self, f: &mut Frame, node: &NodeData, nx: f32, ny: f32, nw: f32, nh: f32, alpha: f32) {
        let c = &self.colors;
        let m = &self.metrics;
        self.footer_hairline(f, nx, ny + nh - m.node_footer, nw, alpha);
        let bypassed = self.is_node_bypassed(node);
        let enabled = self.is_node_enabled(node);
        let has_ui = node.plugin_has_ui != Some(false);
        for bt in self.footer_buttons(node, nx, ny, nh) {
            let r = bt.rect;
            let button = match bt.key {
                FooterKey::OnOff => Button::OnOff,
                FooterKey::Bypass => Button::Bypass,
                FooterKey::Ui => Button::Ui,
                FooterKey::Params => Button::Params,
                FooterKey::Open => Button::Open,
            };
            let hover = self.hovered(node.id, button);
            let on = bt.key == FooterKey::OnOff && enabled && node.subgraph_off != Some(true);
            let byp = bt.key == FooterKey::Bypass && bypassed;
            let byp_sg = bt.key == FooterKey::Bypass && !bypassed && node.subgraph_bypassed == Some(true);
            let fill = if on {
                c.accent_faint
            } else if byp || byp_sg {
                c.bypass_faint
            } else if hover {
                c.subtle_hover
            } else {
                c.bg_subtle
            };
            f.fill(&round_rect(r.x, r.y, r.width, r.height, radius::SMALL), fade(fill, alpha));
            let txt = match bt.key {
                FooterKey::OnOff => {
                    if on {
                        "On"
                    } else {
                        "Off"
                    }
                }
                FooterKey::Bypass => "Bypass",
                FooterKey::Ui => "UI",
                _ => "Params",
            };
            let col = if on {
                c.accent
            } else if byp || byp_sg {
                c.bypass
            } else if bt.key == FooterKey::Ui && !has_ui {
                c.text_disabled
            } else if bt.key == FooterKey::OnOff || bt.key == FooterKey::Bypass {
                c.text_muted
            } else {
                c.text_icon
            };
            let col = fade(col, alpha);
            let font = widgets::sans(if on || byp { widgets::SEMIBOLD } else { widgets::MEDIUM });
            if bt.key == FooterKey::OnOff {
                let group_w = 6.0 + 5.0 + widgets::text_width(txt, font, 11.0);
                let gx = r.x + (r.width - group_w) / 2.0;
                let dot = circle(Point::new(gx + 3.0, r.y + r.height / 2.0), 3.0);
                if on {
                    f.fill(&dot, col);
                } else {
                    f.stroke(&dot, stroke(col, 1.25));
                }
                put_text(f, txt, Point::new(gx + 11.0, r.y + r.height / 2.0 + 0.5), font, 11.0, col, Alignment::Left);
            } else {
                put_text(f, txt, Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0 + 0.5), font, 11.0, col, Alignment::Center);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_profile_row(&self, f: &mut Frame, node: &NodeData, nx: f32, ny: f32, nw: f32, nh: f32, alpha: f32) {
        let c = &self.colors;
        let pr = self.profile_rect(node, nx, ny, nh);
        let b = pr.b;
        let hover = self.hovered(node.id, Button::Profile);
        self.footer_hairline(f, nx, pr.row.y, nw, alpha);
        f.fill(&round_rect(b.x, b.y, b.width, b.height, radius::SMALL), fade(if hover { c.subtle_hover } else { c.bg_subtle }, alpha));
        draw_glyph(f, "settings", b.x + 6.0, b.y + (b.height - 12.0) / 2.0, 12.0, fade(c.text_icon, alpha));
        let font = widgets::sans(widgets::MEDIUM);
        let label = js_elide(&self.current_profile_label(node), font, 11.0, b.width - 24.0 - 18.0);
        put_text(f, &label, Point::new(b.x + 24.0, b.y + b.height / 2.0 + 0.5), font, 11.0, fade(c.text_primary, alpha), Alignment::Left);
        draw_glyph(f, "chevronDown", b.x + b.width - 14.0, b.y + (b.height - 8.0) / 2.0, 8.0, fade(c.text_muted, alpha));
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_volume_row(&self, f: &mut Frame, node: &NodeData, nx: f32, ny: f32, nw: f32, nh: f32, kind: VolKind, alpha: f32) {
        let c = &self.colors;
        let vr = self.volume_rects(node, nx, ny, nh, kind);
        let vol = self.node_volume(node, kind);
        let muted = self.node_muted(node, kind);
        let can_mute = self.has_mute_switch(node, kind);
        let hover_mute = can_mute && self.hovered(node.id, Button::Mute(kind));
        let hover_vol = self.hovered(node.id, Button::Volume(kind))
            || (self.volume_drag_node_id == Some(node.id) && self.volume_drag_kind == kind);
        self.footer_hairline(f, nx, vr.row.y, nw, alpha);
        let mr = vr.mute;
        if hover_mute {
            f.fill(&round_rect(mr.x, mr.y, mr.width, mr.height, radius::SMALL), fade(c.subtle_hover, alpha));
        }
        let icon = if muted {
            c.text_destructive
        } else if hover_mute {
            c.text_primary
        } else if can_mute {
            c.text_icon
        } else {
            c.text_disabled
        };
        draw_glyph(f, "speaker", mr.x + 3.0, mr.y + 3.0, 14.0, fade(icon, alpha));
        if muted {
            let slash = Path::line(Point::new(mr.x + 3.0, mr.y + 3.0), Point::new(mr.x + mr.width - 3.0, mr.y + mr.height - 3.0));
            f.stroke(&slash, stroke(fade(c.text_destructive, alpha), 1.6));
        }
        if kind == VolKind::Hw {
            put_text(f, "HW", Point::new(vr.tag.x, vr.tag.y + 0.5), widgets::mono(widgets::SEMIBOLD), size::BADGE, fade(c.text_muted, alpha), Alignment::Left);
        }
        let t = vr.track;
        f.fill(&round_rect(t.x, t.y, t.width, t.height, t.height / 2.0), fade(c.border_strong, alpha));
        let fill_col = if muted {
            c.text_disabled
        } else if kind == VolKind::Hw {
            c.accent_alt
        } else {
            c.accent
        };
        if vol > 0.0 {
            f.fill(&round_rect(t.x, t.y, t.height.max(t.width * vol), t.height, t.height / 2.0), fade(fill_col, alpha));
        }
        let knob = circle(Point::new(t.x + t.width * vol, t.y + t.height / 2.0), if hover_vol { 6.0 } else { 5.0 });
        f.fill(&knob, fade(c.bg_surface, alpha));
        f.stroke(&knob, stroke(fade(fill_col, alpha), 2.0));
        let text = if muted {
            "muted".to_string()
        } else if kind == VolKind::Hw
            && self.volume_db
            && node.hw_db.is_some()
            && self.volume_drag_node_id != Some(node.id)
        {
            let db = node.hw_db.unwrap_or(0.0);
            if db <= -99.0 { "-\u{221e} dB".to_string() } else { format!("{db:.1} dB") }
        } else if kind != VolKind::Hw && self.volume_in_db(node) {
            self.volume_db_text(vol, node)
        } else {
            format!("{}%", super::wires::js_round(vol * 100.0) as i64)
        };
        let col = if muted { c.text_disabled } else { c.text_secondary };
        put_text(f, &text, Point::new(vr.text.x, vr.text.y + 0.5), widgets::MONO, size::BADGE, fade(col, alpha), Alignment::Right);
    }

    pub fn draw_overlay(&self, frame: &mut Frame) {
        let c = &self.colors;
        frame.with_save(|f| {
            self.apply_view(f);
            if let Some(sp) = &self.snap_preview {
                for port in &sp.ports {
                    if let Some(pp) = self.port_positions.get(port) {
                        let r = self.dock_bar_rect(pp.cx, pp.cy, sp.side == "source");
                        f.fill(&round_rect(r.x, r.y, r.width, r.height, r.height / 2.0), c.accent);
                    }
                }
            }
            if let Some(ip) = &self.insert_preview {
                for (o, i) in &ip.add {
                    let (Some(a), Some(b)) = (self.port_positions.get(o), self.port_positions.get(i)) else {
                        continue;
                    };
                    let mt = self.media_of_link(*o, *i);
                    let col = self.signal_color(&mt);
                    self.draw_wire(f, Point::new(a.cx, a.cy), Point::new(b.cx, b.cy), fade(col, 0.85).into(), c.wire_width_active, None, &[6.0, 4.0]);
                    f.fill(&circle(Point::new(a.cx, a.cy), 3.0), col);
                    f.fill(&circle(Point::new(b.cx, b.cy), 3.0), col);
                }
            }
            for w in &self.drag_wires {
                self.draw_wire(f, w.from, w.to, w.color.into(), c.wire_width_active, Some(&w.wid), &[4.0, 4.0]);
                if let Some(p) = w.marker {
                    let br = 6.0 / self.zoom;
                    let s = stroke(c.text_destructive, 1.5 / self.zoom);
                    f.stroke(&circle(p, br), s);
                    f.stroke(&Path::line(Point::new(p.x - br * 0.7, p.y + br * 0.7), Point::new(p.x + br * 0.7, p.y - br * 0.7)), s);
                }
            }
            if self.select_dragging {
                let a = self.to_canvas(self.select_start.x, self.select_start.y);
                let b = self.to_canvas(self.select_end.x, self.select_end.y);
                let rect = Path::rectangle(Point::new(a.x.min(b.x), a.y.min(b.y)), Size::new((b.x - a.x).abs(), (b.y - a.y).abs()));
                f.fill(&rect, c.accent_faint);
                f.stroke(&rect, Stroke::default().with_color(c.accent).with_width(1.0 / self.zoom));
            }
            if !self.active_snap_lines.is_empty() {
                let v = self.visible_canvas();
                let dash = [4.0 / self.zoom, 4.0 / self.zoom];
                for sl in &self.active_snap_lines {
                    let line = match sl.axis {
                        super::placement::Axis::X => Path::line(Point::new(sl.pos, v.y), Point::new(sl.pos, v.y + v.height)),
                        super::placement::Axis::Y => Path::line(Point::new(v.x, sl.pos), Point::new(v.x + v.width, sl.pos)),
                    };
                    let s = Stroke {
                        line_cap: LineCap::Butt,
                        ..dashed(c.text_muted, 1.0 / self.zoom, &dash)
                    };
                    f.stroke(&line, s);
                }
            }
        });
    }

    fn paint_meter_segments(&self, f: &mut Frame, r: Rectangle, frac: f32, alpha: f32) {
        let (x, y, w, h) = (r.x, r.y, r.width, r.height);
        let c = &self.colors;
        let hot = meter_hot_frac();
        let clip = meter_clip_frac();
        let low_w = w * frac.min(hot);
        if low_w > 0.0 {
            f.fill(&round_rect(x, y, low_w, h, h / 2.0), fade(c.meter_low, alpha));
        }
        let hot_w = w * (frac.min(clip) - hot).max(0.0);
        if hot_w > 0.0 {
            f.fill_rectangle(Point::new(x + w * hot, y), Size::new(hot_w, h), fade(c.meter_hot, alpha));
        }
        let clip_w = w * (frac - clip).max(0.0);
        if clip_w > 0.0 {
            f.fill_rectangle(Point::new(x + w * clip, y), Size::new(clip_w, h), fade(c.meter_clip, alpha));
        }
    }

    pub fn draw_meters(&self, frame: &mut Frame) {
        for id in &self.meter_node_ids {
            let Some(mf) = self.meter_frames.get(id) else {
                continue;
            };
            let levels = self.meter_levels.get(id);
            frame.with_save(|f| {
                f.translate(Vector::new(mf.sx, mf.sy));
                f.scale(mf.zoom);
                for index in 0..mf.channels as usize {
                    let row = mf.rows.get(index).copied().unwrap_or(index);
                    let r = self.meter_bar_rect(mf.w, row);
                    let level = levels.and_then(|l| l.get(index)).copied().unwrap_or(0.0);
                    let frac = level_fraction(level);
                    self.paint_meter_segments(f, r, frac, mf.alpha);
                }
            });
        }
        let c = &self.colors;
        for key in &self.dock_bar_ids {
            let Some(df) = self.dock_bar_frames.get(key) else {
                continue;
            };
            let level = self.meter_levels.get(&df.meter_id).and_then(|l| l.get(df.channel)).copied().unwrap_or(0.0);
            let frac = level_fraction(level);
            let r = self.dock_bar_rect(df.cx, df.cy, df.output);
            frame.with_save(|f| {
                f.translate(Vector::new(self.pan_x + r.x * self.zoom, self.pan_y + r.y * self.zoom));
                f.scale(self.zoom);
                f.fill(&round_rect(0.0, 0.0, DOCK_BAR_W, DOCK_BAR_H, DOCK_BAR_H / 2.0), c.meter_track);
                self.paint_meter_segments(f, Rectangle::new(Point::ORIGIN, Size::new(DOCK_BAR_W, DOCK_BAR_H)), frac, 1.0);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elide_keeps_short_text() {
        assert_eq!(js_elide("", widgets::SANS, 12.0, 10.0), "");
        assert_eq!(js_elide("ab", widgets::SANS, 12.0, 1000.0), "ab");
    }

    fn card(x: f32, y: f32) -> Rectangle {
        Rectangle::new(Point::new(x, y), Size::new(100.0, 50.0))
    }

    #[test]
    fn cards_that_do_not_overlap_share_one_layer() {
        let cards = [card(0.0, 0.0), card(108.0, 0.0), card(0.0, 58.0), card(108.0, 58.0)];
        assert_eq!(stack_levels(&cards), [0, 0, 0, 0]);
    }

    #[test]
    fn a_card_goes_above_every_earlier_card_it_covers() {
        let cards = [card(0.0, 0.0), card(60.0, 20.0), card(120.0, 40.0), card(400.0, 0.0), card(20.0, 10.0)];
        assert_eq!(stack_levels(&cards), [0, 1, 2, 0, 2]);
    }

    #[test]
    fn elide_ends_with_ellipsis_when_cut() {
        let out = js_elide("a fairly long node title here", widgets::SANS, 12.0, 40.0);
        assert!(out.ends_with('\u{2026}'));
    }
}

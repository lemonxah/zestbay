use std::time::{Duration, Instant};

use iced::Point;

use super::GraphView;
use super::types::NodeData;
use super::wires::js_round;

pub const MIN_ZOOM: f32 = 0.25;
pub const MAX_ZOOM: f32 = 3.0;
pub const MIN_VISIBLE_CONTENT: f32 = 80.0;
pub const CUE_PULSE: Duration = Duration::from_millis(1600);
pub const CUE_MARKER: Duration = Duration::from_millis(12_000);
pub const CUE_QUIET: Duration = Duration::from_millis(2500);
pub const CUE_TICK: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrollBar {
    pub range_lo: f32,
    pub range_len: f32,
    pub size: f32,
    pub position: f32,
    pub pressed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cue {
    pub born: Instant,
    pub t: Instant,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EdgeMarker {
    pub id: u32,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub angle: f32,
}

impl GraphView {
    pub fn to_canvas(&self, sx: f32, sy: f32) -> Point {
        Point::new((sx - self.pan_x) / self.zoom, (sy - self.pan_y) / self.zoom)
    }

    pub fn to_screen(&self, cx: f32, cy: f32) -> Point {
        Point::new(cx * self.zoom + self.pan_x, cy * self.zoom + self.pan_y)
    }

    fn bounds_of<'a>(&self, nodes: impl Iterator<Item = &'a NodeData>) -> Option<Bounds> {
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

    fn pan_limits(&self) -> Option<[(f32, f32); 2]> {
        let b = self.content_bounds()?;
        let (w, h) = (self.width(), self.height());
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let limits = |low: f32, high: f32, view: f32| {
            let keep = MIN_VISIBLE_CONTENT.min((high - low) * self.zoom).min(view);
            (keep - high * self.zoom, view - keep - low * self.zoom)
        };
        Some([limits(b.left, b.right, w), limits(b.top, b.bottom, h)])
    }

    pub fn clamp_pan(&mut self) {
        if let Some([x, y]) = self.pan_limits() {
            self.pan_x = self.pan_x.min(x.1).max(x.0);
            self.pan_y = self.pan_y.min(y.1).max(y.0);
        }
    }

    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        let (x, y) = (self.pan_x, self.pan_y);
        self.set_pan(x + dx, y + dy);
        if let Some([lx, ly]) = self.pan_limits() {
            self.pan_x = self.pan_x.min(lx.1.max(x)).max(lx.0.min(x));
            self.pan_y = self.pan_y.min(ly.1.max(y)).max(ly.0.min(y));
        }
        self.request_paint();
    }

    pub fn set_pan(&mut self, x: f32, y: f32) {
        self.pan_x = x;
        self.pan_y = y;
    }

    pub fn zoom_at(&mut self, sx: f32, sy: f32, new_zoom: f32) {
        self.hide_name_tip();
        let new_zoom = new_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let c = self.to_canvas(sx, sy);
        self.pan_x += c.x * (self.zoom - new_zoom);
        self.pan_y += c.y * (self.zoom - new_zoom);
        self.zoom = new_zoom;
        self.request_paint();
    }

    pub fn zoom_in(&mut self) {
        let (w, h) = (self.width(), self.height());
        self.zoom_at(w / 2.0, h / 2.0, self.zoom * 1.1);
    }

    pub fn zoom_out(&mut self) {
        let (w, h) = (self.width(), self.height());
        self.zoom_at(w / 2.0, h / 2.0, self.zoom / 1.1);
    }

    pub fn reset_zoom(&mut self) {
        let (w, h) = (self.width(), self.height());
        self.zoom_at(w / 2.0, h / 2.0, 1.0);
    }

    pub fn fit_to_view(&mut self) {
        self.fit_bounds(self.content_bounds());
    }

    pub fn frame_selection(&mut self) {
        let selected: Vec<NodeData> = self
            .selected_nodes
            .keys()
            .filter_map(|id| self.find_node_data(*id).cloned())
            .collect();
        let b = self.bounds_of(selected.iter()).or_else(|| self.content_bounds());
        self.fit_bounds(b);
    }

    pub fn fit_bounds(&mut self, b: Option<Bounds>) {
        let (w, h) = (self.width(), self.height());
        let Some(b) = b.filter(|_| w > 0.0 && h > 0.0) else {
            self.zoom = 1.0;
            self.pan_x = 0.0;
            self.pan_y = 0.0;
            self.request_paint();
            return;
        };
        let margin = 40.0;
        let (top, bottom) = (58.0, 52.0);
        let bw = (b.right - b.left).max(1.0);
        let bh = (b.bottom - b.top).max(1.0);
        let avail_h = (h - top - bottom).max(1.0);
        let z = ((w - 2.0 * margin) / bw).min(avail_h / bh).min(1.0);
        self.zoom = z.max(MIN_ZOOM);
        self.pan_x = w / 2.0 - (b.left + bw / 2.0) * self.zoom;
        self.pan_y = top + avail_h / 2.0 - (b.top + bh / 2.0) * self.zoom;
        self.request_paint();
    }

    pub fn scroll_range(&self, lo: f32, hi: f32, view_lo: f32, view_len: f32) -> (f32, f32) {
        let pad = 40.0 / self.zoom;
        let a = (lo - pad).min(view_lo);
        let e = (hi + pad).max(view_lo + view_len);
        (a, e - a)
    }

    pub fn update_scroll_bars(&mut self) {
        let b = self.content_bounds();
        let view_w = self.width() / self.zoom;
        let view_h = self.height() / self.zoom;
        let view_l = -self.pan_x / self.zoom;
        let view_t = -self.pan_y / self.zoom;
        let Some(b) = b else {
            self.h_scroll.size = 1.0;
            self.v_scroll.size = 1.0;
            return;
        };
        if !self.h_scroll.pressed {
            let (lo, len) = self.scroll_range(b.left, b.right, view_l, view_w);
            self.h_scroll.range_lo = lo;
            self.h_scroll.range_len = len;
            self.h_scroll.size = (view_w / len).min(1.0);
            self.h_scroll.position = (view_l - lo) / len;
        }
        if !self.v_scroll.pressed {
            let (lo, len) = self.scroll_range(b.top, b.bottom, view_t, view_h);
            self.v_scroll.range_lo = lo;
            self.v_scroll.range_len = len;
            self.v_scroll.size = (view_h / len).min(1.0);
            self.v_scroll.position = (view_t - lo) / len;
        }
    }

    pub fn quiet_cues(&mut self) {
        self.cue_quiet = true;
        self.node_cues.clear();
        self.edge_markers.clear();
        self.cue_quiet_at = Some(Instant::now() + CUE_QUIET);
    }

    pub fn note_appeared(&mut self, ids: &[u32]) {
        if ids.is_empty() {
            return;
        }
        if self.cue_quiet {
            self.cue_quiet_at = Some(Instant::now() + CUE_QUIET);
            return;
        }
        if ids.len() > 4 {
            return;
        }
        let now = Instant::now();
        let mut added = false;
        for id in ids {
            let Some(n) = self.find_node_data(*id) else {
                continue;
            };
            if self.is_added(*id) || self.is_hidden_key(n.layout_key.as_deref()) {
                continue;
            }
            self.node_cues.insert(*id, Cue { born: now, t: now });
            added = true;
        }
        if added {
            self.cue_running = true;
        }
    }

    pub fn node_on_screen(&self, node: &NodeData) -> bool {
        let Some(p) = self.node_positions.get(&node.id) else {
            return false;
        };
        let a = self.to_screen(p.x, p.y);
        let b = self.to_screen(p.x + self.get_node_width(node.id), p.y + self.calculate_node_height(node));
        b.x > 0.0 && a.x < self.width() && b.y > 0.0 && a.y < self.height()
    }

    pub fn update_cues(&mut self) {
        let now = Instant::now();
        let mut markers = Vec::new();
        let mut left = 0;
        self.ping_added_nodes(now);
        let ids: Vec<u32> = self.node_cues.keys().copied().collect();
        for id in ids {
            let Some(cue) = self.node_cues.get(&id).copied() else {
                continue;
            };
            let Some(n) = self.find_node_data(id).filter(|n| !self.is_hidden_key(n.layout_key.as_deref())).cloned() else {
                self.node_cues.remove(&id);
                self.request_paint();
                continue;
            };
            let on_screen = self.node_on_screen(&n);
            let expired = if on_screen {
                now.duration_since(cue.t) > CUE_PULSE
            } else {
                now.duration_since(cue.born) > CUE_MARKER
            };
            if expired && !self.is_added(id) {
                self.node_cues.remove(&id);
                self.request_paint();
                continue;
            }
            left += 1;
            if on_screen {
                continue;
            }
            if let Some(c) = self.node_cues.get_mut(&id) {
                c.t = now;
            }
            let Some(p) = self.node_positions.get(&n.id).copied() else {
                continue;
            };
            let c = self.to_screen(p.x + self.get_node_width(n.id) / 2.0, p.y + self.calculate_node_height(&n) / 2.0);
            let mx = c.x.min(self.width() - 90.0).max(90.0);
            let my = c.y.min(self.height() - 64.0).max(70.0);
            markers.push(EdgeMarker {
                id: n.id,
                name: n.name.clone(),
                x: js_round(mx),
                y: js_round(my),
                angle: js_round((c.y - my).atan2(c.x - mx).to_degrees()),
            });
        }
        if markers != self.edge_markers {
            self.edge_markers = markers;
        }
        if left == 0 && self.added_nodes.is_empty() {
            self.cue_running = false;
        }
    }

    pub fn reveal_node(&mut self, node_id: u32) {
        let Some(n) = self.find_node_data(node_id).cloned() else {
            return;
        };
        let Some(p) = self.node_positions.get(&node_id).copied() else {
            return;
        };
        self.pan_x = self.width() / 2.0 - (p.x + self.get_node_width(node_id) / 2.0) * self.zoom;
        self.pan_y = self.height() / 2.0 - (p.y + self.calculate_node_height(&n) / 2.0) * self.zoom;
        self.clamp_pan();
        let now = Instant::now();
        self.node_cues.insert(node_id, Cue { born: now, t: now });
        self.cue_running = true;
        self.request_paint();
    }

    pub fn set_scroll_position(&mut self, horizontal: bool, position: f32) {
        if horizontal {
            self.h_scroll.position = position;
            self.pan_x = -(self.h_scroll.range_lo + position * self.h_scroll.range_len) * self.zoom;
        } else {
            self.v_scroll.position = position;
            self.pan_y = -(self.v_scroll.range_lo + position * self.v_scroll.range_len) * self.zoom;
        }
        self.request_paint();
    }

    pub fn set_scroll_pressed(&mut self, horizontal: bool, pressed: bool) {
        if horizontal {
            self.h_scroll.pressed = pressed;
        } else {
            self.v_scroll.pressed = pressed;
        }
        self.request_paint();
    }
}

use std::time::{Duration, Instant};

use iced::Point;

use super::GraphView;
use super::placement::Obstacle;
use super::types::NodeData;
use super::viewport::Cue;
use crate::gui::screen::Cx;

pub const PING_EVERY: Duration = Duration::from_millis(3000);
pub const PINGS: u8 = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct AddedNode {
    pub name: String,
    pub asked: Point,
    pub pings: u8,
}

fn gap_to(at: Point, x: f32, y: f32, w: f32, h: f32) -> f32 {
    let dx = (x - at.x).max(at.x - x - w).max(0.0);
    let dy = (y - at.y).max(at.y - y - h).max(0.0);
    dx.hypot(dy)
}

impl GraphView {
    pub fn expect_plugin(&mut self, name: String) {
        let at = self
            .pending_plugin_position
            .take()
            .unwrap_or_else(|| self.to_canvas(self.width() / 2.0, self.height() / 2.0));
        self.awaited_plugins.insert(name, at);
    }

    pub fn is_awaited(&self, n: &NodeData) -> bool {
        n.kind == "Plugin" && self.awaited_plugins.contains_key(&n.name)
    }

    pub fn place_awaited(&mut self, n: &NodeData, cx: &mut Cx) -> bool {
        if !self.is_awaited(n) {
            return false;
        }
        let Some(asked) = self.awaited_plugins.remove(&n.name) else {
            return false;
        };
        if self.hidden_nodes.remove(n.key()) {
            self.persist_hidden(cx);
        }
        let spot = self.nearest_free_spot(n, asked);
        self.node_positions.insert(n.id, spot);
        self.added_nodes.insert(n.id, AddedNode { name: n.name.clone(), asked, pings: 0 });
        self.cue_running = true;
        self.persist_layout(cx);
        true
    }

    pub fn settle_added_nodes(&mut self, cx: &mut Cx) {
        let nodes = &self.nodes;
        self.added_nodes.retain(|id, a| nodes.iter().find(|n| n.id == *id).is_none_or(|n| n.name == a.name));
        let added: Vec<(u32, Point)> = self.added_nodes.iter().map(|(id, a)| (*id, a.asked)).collect();
        let mut moved = false;
        for (id, asked) in added {
            if !self.is_fresh(id) || !self.placed_key_by_id.contains_key(&id) {
                continue;
            }
            let (Some(n), Some(p)) = (self.find_node_data(id).cloned(), self.node_positions.get(&id).copied()) else {
                continue;
            };
            let (w, h) = (self.get_node_width(id), self.calculate_node_height(&n));
            if !Self::spot_is_free(p.x, p.y, w, h, &self.placement_obstacles(id), 0.0) {
                let spot = self.nearest_free_spot(&n, asked);
                self.node_positions.insert(id, spot);
                moved = true;
            }
        }
        if moved {
            self.persist_layout(cx);
        }
    }

    pub fn nearest_free_spot(&self, node: &NodeData, at: Point) -> Point {
        let w = self.get_node_width(node.id);
        let h = self.calculate_node_height(node);
        let gap = self.node_spacing;
        let obstacles = self.placement_obstacles(node.id);
        let start = self.grid_pos(at);
        let mut xs = vec![start.x, self.grid_down(at.x - w)];
        let mut ys = vec![start.y, self.grid_down(at.y - h)];
        for Obstacle { x, y, w: ow, h: oh } in &obstacles {
            xs.extend([self.grid_up(x + ow + gap), self.grid_down(x - w - gap)]);
            ys.extend([self.grid_up(y + oh + gap), self.grid_down(y - h - gap)]);
        }
        let mut best = start;
        let mut best_cost = (f32::INFINITY, f32::INFINITY);
        for &x in &xs {
            for &y in &ys {
                let cost = (gap_to(at, x, y, w, h), (x - start.x).hypot(y - start.y));
                if cost < best_cost && Self::spot_is_free(x, y, w, h, &obstacles, gap) {
                    best_cost = cost;
                    best = Point::new(x, y);
                }
            }
        }
        best
    }

    pub fn is_added(&self, node_id: u32) -> bool {
        self.added_nodes.contains_key(&node_id)
    }

    pub fn ping_added_nodes(&mut self, now: Instant) {
        let ids: Vec<u32> = self.added_nodes.keys().copied().collect();
        for id in ids {
            let Some(on_screen) = self.find_node_data(id).map(|n| self.node_on_screen(n)) else {
                continue;
            };
            let cue = self.node_cues.get(&id);
            let wanted = if on_screen {
                cue.is_none_or(|c| now.duration_since(c.t) >= PING_EVERY) && !self.done_pinging(id)
            } else {
                cue.is_none()
            };
            if wanted {
                self.node_cues.insert(id, Cue { born: now, t: now });
                if on_screen && let Some(added) = self.added_nodes.get_mut(&id) {
                    added.pings += 1;
                }
            }
        }
    }

    pub fn done_pinging(&self, node_id: u32) -> bool {
        self.added_nodes.get(&node_id).is_none_or(|a| a.pings >= PINGS)
    }

    pub fn node_used(&mut self, node_id: u32) {
        if self.added_nodes.remove(&node_id).is_some() {
            self.node_cues.remove(&node_id);
            self.edge_markers.retain(|m| m.id != node_id);
            self.request_paint();
        }
    }

    pub fn use_node_at(&mut self, pos: Point) {
        if self.added_nodes.is_empty() {
            return;
        }
        let id = match self.find_port_at(pos.x, pos.y) {
            Some(port) => self.get_port_node_id(port),
            None => self.find_node_at(pos.x, pos.y),
        };
        if let Some(id) = id {
            self.node_used(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use iced::{Rectangle, mouse};

    use super::*;
    use crate::gui::graph::input::GraphEvent;
    use crate::gui::theme::Colors;
    use crate::ui::controller::AppController;

    const PLUGIN: u32 = 50;
    const CLICK: Point = Point::new(480.0, 240.0);

    fn plugin(id: u32, name: &str, key: &str) -> NodeData {
        NodeData {
            id,
            name: name.into(),
            kind: "Plugin".into(),
            layout_key: Some(key.into()),
            ready: true,
            ..NodeData::default()
        }
    }

    fn show(g: &mut GraphView, nodes: Vec<NodeData>) {
        g.node_index = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        g.nodes = nodes;
        g.rebuild_node_layouts();
        g.unique_key_by_id = g.build_unique_layout_keys();
        g.calculate_node_widths();
    }

    fn graph() -> GraphView {
        let mut g = GraphView::new(Colors::resolve("zest", true));
        g.bounds = Rectangle { x: 0.0, y: 0.0, width: 1200.0, height: 800.0 };
        g.layout_loaded = true;
        g.defer_save_depth = 1;
        g
    }

    fn with_cx<R>(f: impl FnOnce(&mut Cx) -> R) -> R {
        let mut controller = AppController::default();
        let mut actions = Vec::new();
        f(&mut Cx { controller: &mut controller, colors: Colors::resolve("zest", true), actions: &mut actions })
    }

    fn add(g: &mut GraphView, cx: &mut Cx, name: &str, key: &str) {
        g.pending_plugin_position = Some(CLICK);
        g.expect_plugin(name.into());
        let mut nodes = g.nodes.clone();
        nodes.push(plugin(PLUGIN, name, key));
        show(g, nodes);
        g.pinned_nodes.insert(key.into());
        g.place_appeared_nodes(cx);
    }

    fn overlaps(g: &GraphView, id: u32) -> bool {
        let p = g.node_positions[&id];
        let n = g.find_node_data(id).expect("the node is shown");
        !GraphView::spot_is_free(p.x, p.y, g.get_node_width(id), g.calculate_node_height(n), &g.placement_obstacles(id), 0.0)
    }

    #[test]
    fn a_plugin_lands_on_the_click_and_not_where_an_old_one_was() {
        with_cx(|cx| {
            let mut g = graph();
            g.saved_layout.insert("LV2:Gate".into(), [-4000.0, 3000.0]);
            add(&mut g, cx, "Gate", "LV2:Gate");
            assert_eq!(g.node_positions[&PLUGIN], CLICK);
            assert_eq!(g.saved_layout["LV2:Gate"], [CLICK.x, CLICK.y]);
        });
    }

    #[test]
    fn learning_the_plugin_format_later_does_not_move_it() {
        with_cx(|cx| {
            let mut g = graph();
            g.saved_layout.insert("LV2:Gate".into(), [-4000.0, 3000.0]);
            add(&mut g, cx, "Gate", "Plugin:Gate");
            show(&mut g, vec![plugin(PLUGIN, "Gate", "LV2:Gate")]);
            g.place_appeared_nodes(cx);
            assert_eq!(g.node_positions[&PLUGIN], CLICK);
            assert_eq!(g.saved_layout["LV2:Gate"], [CLICK.x, CLICK.y]);
        });
    }

    #[test]
    fn resizing_the_window_does_not_change_the_spot() {
        with_cx(|cx| {
            let mut g = graph();
            g.pending_plugin_position = Some(g.to_canvas(CLICK.x, CLICK.y));
            g.handle_event(GraphEvent::Bounds(Rectangle { x: 0.0, y: 0.0, width: 420.0, height: 800.0 }), cx);
            g.expect_plugin("Gate".into());
            show(&mut g, vec![plugin(PLUGIN, "Gate", "LV2:Gate")]);
            g.pinned_nodes.insert("LV2:Gate".into());
            g.place_appeared_nodes(cx);
            assert_eq!(g.node_positions[&PLUGIN], CLICK);
        });
    }

    #[test]
    fn a_taken_spot_gives_the_closest_free_one() {
        with_cx(|cx| {
            let mut g = graph();
            let mut nodes = Vec::new();
            let mut spots = HashMap::new();
            for i in 0..25u32 {
                nodes.push(plugin(i + 1, &format!("Busy {i}"), &format!("LV2:Busy {i}")));
                spots.insert(i + 1, Point::new((i % 5) as f32 * 216.0, (i / 5) as f32 * 120.0));
            }
            show(&mut g, nodes);
            g.node_positions = spots;
            add(&mut g, cx, "Gate", "LV2:Gate");
            assert!(!overlaps(&g, PLUGIN));
            let p = g.node_positions[&PLUGIN];
            let (w, h) = (g.get_node_width(PLUGIN), g.calculate_node_height(&g.nodes[25]));
            assert!(gap_to(CLICK, p.x, p.y, w, h) < 400.0, "{p:?}");
        });
    }

    #[test]
    fn two_plugins_added_quickly_keep_their_own_spots() {
        with_cx(|cx| {
            let mut g = graph();
            let second = Point::new(960.0, 480.0);
            g.pending_plugin_position = Some(CLICK);
            g.expect_plugin("Slow".into());
            g.pending_plugin_position = Some(second);
            g.expect_plugin("Quick".into());
            show(&mut g, vec![plugin(2, "Quick", "LV2:Quick"), plugin(1, "Slow", "LV2:Slow")]);
            g.pinned_nodes.extend(["LV2:Quick".into(), "LV2:Slow".into()]);
            g.place_appeared_nodes(cx);
            assert_eq!((g.node_positions[&1], g.node_positions[&2]), (CLICK, second));
        });
    }

    #[test]
    fn the_highlight_stays_until_the_node_is_pressed() {
        with_cx(|cx| {
            let mut g = graph();
            add(&mut g, cx, "Gate", "LV2:Gate");
            g.update_cues(Instant::now());
            assert!(g.node_cues.contains_key(&PLUGIN) && g.edge_markers.is_empty());
            let old = Instant::now().checked_sub(Duration::from_secs(60)).expect("a minute of uptime");
            g.node_cues.insert(PLUGIN, Cue { born: old, t: old });
            g.update_cues(Instant::now());
            assert!(g.node_pulsing(PLUGIN, Instant::now()));
            g.quiet_cues();
            g.update_cues(Instant::now());
            assert!(g.is_added(PLUGIN) && g.node_cues.contains_key(&PLUGIN));
            let empty = Point::new(20.0, 700.0);
            g.handle_event(GraphEvent::Pressed(mouse::Button::Left, empty), cx);
            g.handle_event(GraphEvent::Released(mouse::Button::Left, empty), cx);
            assert!(g.is_added(PLUGIN));
            let on_it = Point::new(CLICK.x + 60.0, CLICK.y + 12.0);
            g.handle_event(GraphEvent::Pressed(mouse::Button::Left, on_it), cx);
            assert!(!g.is_added(PLUGIN) && g.node_cues.is_empty());
        });
    }

    #[test]
    fn a_new_node_pulses_a_few_times_and_then_only_keeps_its_ring() {
        with_cx(|cx| {
            let mut g = graph();
            add(&mut g, cx, "Gate", "LV2:Gate");
            let old = Instant::now().checked_sub(Duration::from_secs(60)).expect("a minute of uptime");
            let mut pulses = 0;
            for _ in 0..20 {
                g.update_cues(Instant::now());
                pulses += u8::from(g.animating(Instant::now()));
                if let Some(cue) = g.node_cues.get_mut(&PLUGIN) {
                    *cue = Cue { born: old, t: old };
                }
            }
            assert_eq!(pulses, PINGS);
            assert!(g.is_added(PLUGIN) && g.node_cues.is_empty() && !g.animating(Instant::now()));
            let later = Instant::now() + Duration::from_secs(60);
            g.tick(later, cx);
            g.tick(later + Duration::from_secs(60), cx);
            assert_eq!(g.next_deadline(later + Duration::from_secs(60)), None);
            g.pan_x = -3000.0;
            g.update_cues(Instant::now());
            assert!(g.edge_markers.len() == 1 && !g.animating(Instant::now()));
        });
    }

    #[test]
    fn out_of_view_the_marker_points_at_it_for_as_long_as_it_takes() {
        with_cx(|cx| {
            let mut g = graph();
            add(&mut g, cx, "Gate", "LV2:Gate");
            g.pan_x = -3000.0;
            g.update_cues(Instant::now());
            let old = Instant::now().checked_sub(Duration::from_secs(60)).expect("a minute of uptime");
            g.node_cues.insert(PLUGIN, Cue { born: old, t: old });
            g.update_cues(Instant::now());
            assert_eq!(g.edge_markers.len(), 1);
            assert!(g.edge_markers[0].angle.abs() > 150.0, "{}", g.edge_markers[0].angle);
            assert!(!g.animating(Instant::now()));
            g.reveal_node(PLUGIN);
            g.update_cues(Instant::now());
            assert!(g.edge_markers.is_empty() && g.is_added(PLUGIN));
        });
    }
}

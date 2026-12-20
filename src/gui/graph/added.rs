use std::time::{Duration, Instant};

use iced::Point;

use super::GraphView;
use super::viewport::Cue;

pub const PING_EVERY: Duration = Duration::from_millis(3000);
pub const PINGS: u8 = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct AddedNode {
    pub name: String,
    pub pings: u8,
}

impl GraphView {
    pub fn asked_place(&mut self) -> Point {
        let middle = self.to_canvas(self.width() / 2.0, self.height() / 2.0);
        self.pending_plugin_position.take().unwrap_or(middle)
    }

    pub fn plugin_added(&mut self, id: u32, name: String) {
        self.added_nodes.insert(id, AddedNode { name, pings: 0 });
        self.cue_running = true;
    }

    pub fn prune_added_nodes(&mut self) {
        let nodes = &self.board.nodes;
        self.added_nodes.retain(|id, a| nodes.iter().find(|n| n.id == *id).is_none_or(|n| n.name == a.name));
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
    use iced::{Rectangle, mouse};

    use super::*;
    use crate::gui::backend::desk::tests::Bench;
    use crate::gui::graph::input::GraphEvent;
    use crate::gui::screen::{Cx, with_cx};
    use crate::gui::theme::Colors;

    const PLUGIN: u32 = 50;
    const CLICK: Point = Point::new(480.0, 240.0);

    fn with_a_new_plugin(cx: &mut Cx) -> GraphView {
        let mut g = GraphView::new(Colors::resolve("zest", true));
        g.bounds = Rectangle { x: 0.0, y: 0.0, width: 1200.0, height: 800.0 };
        let mut backend = Bench::new();
        backend.add_gate(PLUGIN);
        backend.publish(&mut g, cx);
        g
    }

    #[test]
    fn resizing_the_window_does_not_change_the_asked_spot() {
        with_cx(|cx| {
            let mut g = GraphView::new(Colors::resolve("zest", true));
            g.pending_plugin_position = Some(CLICK);
            g.handle_event(GraphEvent::Bounds(Rectangle { x: 0.0, y: 0.0, width: 420.0, height: 800.0 }), cx);
            assert_eq!(g.asked_place(), CLICK);
            assert_eq!(g.asked_place(), Point::new(210.0, 400.0));
        });
    }

    #[test]
    fn the_highlight_stays_until_the_node_is_pressed() {
        with_cx(|cx| {
            let mut g = with_a_new_plugin(cx);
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
            let mut g = with_a_new_plugin(cx);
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
            let mut g = with_a_new_plugin(cx);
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

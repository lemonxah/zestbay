use std::time::{Duration, Instant};

use iced::keyboard::{Key, Modifiers, key::Named};
use iced::mouse::{self, ScrollDelta};
use iced::{Point, Rectangle};

use crate::gui::backend::landing::{Aim, Reach};
use super::types::{BlockGeom, Button, VolKind};
use super::{GraphView, Tip};
use crate::gui::screen::Cx;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Buttons {
    pub left: bool,
    pub middle: bool,
    pub right: bool,
}

impl Buttons {
    pub fn none(&self) -> bool {
        !self.left && !self.middle && !self.right
    }

    fn set(&mut self, button: mouse::Button, down: bool) {
        match button {
            mouse::Button::Left => self.left = down,
            mouse::Button::Middle => self.middle = down,
            mouse::Button::Right => self.right = down,
            _ => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum GraphEvent {
    Pressed(mouse::Button, Point),
    DoubleClicked(mouse::Button, Point),
    Released(mouse::Button, Point),
    Moved(Point),
    Exited,
    Wheel(ScrollDelta, Point),
    Modifiers(Modifiers),
    KeyReleased(Key),
    Bounds(Rectangle),
    DrawnBy { software: bool },
    FocusLost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BurstKind {
    Volume,
    Pan,
    Zoom,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelBurst {
    pub mods: u8,
    pub kind: BurstKind,
    pub node_id: u32,
    pub volume_kind: VolKind,
    pub rest: f32,
    pub touchpad: bool,
    pub t: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wheel {
    pub pos: Point,
    pub angle_x: f32,
    pub angle_y: f32,
    pub pixel_x: f32,
    pub pixel_y: f32,
    pub touchpad: bool,
}

impl Wheel {
    pub fn from_delta(delta: ScrollDelta, pos: Point) -> Self {
        match delta {
            ScrollDelta::Lines { x, y } => Self {
                pos,
                angle_x: x * 120.0,
                angle_y: y * 120.0,
                pixel_x: 0.0,
                pixel_y: 0.0,
                touchpad: false,
            },
            ScrollDelta::Pixels { x, y } => Self { pos, angle_x: x, angle_y: y, pixel_x: x, pixel_y: y, touchpad: true },
        }
    }

    fn is_empty(&self) -> bool {
        self.angle_x == 0.0 && self.angle_y == 0.0
    }
}

#[derive(Default)]
struct Hover {
    port: Option<u32>,
    link: Option<u32>,
    button: Option<(u32, Button)>,
    node: Option<u32>,
    block: Option<BlockGeom>,
    empty: bool,
}

impl Hover {
    fn block_key(&self) -> String {
        self.block.as_ref().map(|b| b.pair.key()).unwrap_or_default()
    }
}

const WHEEL_SCROLL_LINES: f32 = 3.0;
const WHEEL_BURST: Duration = Duration::from_millis(250);
const PIN_TIP_DELAY: Duration = Duration::from_millis(300);
const NAME_TIP_DELAY: Duration = Duration::from_millis(350);

impl GraphView {
    pub fn handle_event(&mut self, event: GraphEvent, cx: &mut Cx) {
        match event {
            GraphEvent::DrawnBy { .. } => {}
            GraphEvent::Bounds(b) => {
                if b != self.bounds {
                    self.bounds = b;
                    self.fit_view_if_needed();
                    self.tell_view(cx);
                    self.request_paint();
                }
            }
            GraphEvent::Modifiers(m) => self.set_modifiers(m, cx),
            GraphEvent::KeyReleased(key) => self.key_released(&key),
            GraphEvent::Pressed(button, pos) => {
                self.buttons.set(button, true);
                self.pointer = pos;
                self.pointer_pressed(button, pos, cx);
            }
            GraphEvent::DoubleClicked(button, pos) => {
                self.buttons.set(button, true);
                self.pointer = pos;
                self.pointer_pressed(button, pos, cx);
                self.pointer_double_clicked(button, pos, cx);
            }
            GraphEvent::Released(button, pos) => {
                self.buttons.set(button, false);
                self.pointer = pos;
                self.pointer_released(button, pos, cx);
            }
            GraphEvent::Moved(pos) => {
                self.pointer = pos;
                self.pointer_position_changed(pos, cx);
            }
            GraphEvent::Exited => self.update_hover(-1.0, -1.0),
            GraphEvent::FocusLost => self.focus_lost(),
            GraphEvent::Wheel(delta, pos) => {
                self.pointer = pos;
                self.pointer_wheel(Wheel::from_delta(delta, pos), cx);
            }
        }
    }

    pub fn set_modifiers(&mut self, m: Modifiers, cx: &mut Cx) {
        self.modifiers = m;
        let shift = m.shift();
        if shift != self.shift_held {
            self.shift_held = shift;
            self.shift_changed(cx);
        }
    }

    fn set_shift_held(&mut self, shift: bool, cx: &mut Cx) {
        if shift != self.shift_held {
            self.shift_held = shift;
            self.shift_changed(cx);
        }
    }

    fn shift_changed(&mut self, cx: &mut Cx) {
        self.update_cursor();
        if self.connect_from_port_id.is_some() {
            self.refresh_connect_target(cx);
            self.request_paint();
        }
    }

    pub fn override_state(&self) -> &'static str {
        if self.space_held {
            return "pan";
        }
        if self.shift_held
            && self.drag_node_id.is_none()
            && !self.group_dragging
            && self.connect_from_port_id.is_none()
            && !self.grab_panning
            && !self.select_dragging
        {
            return if self.drag_action == "select" { "pan" } else { "select" };
        }
        ""
    }

    fn show_pin_tip(&mut self, text: String, at: Point) {
        self.pin_tip = Some(Tip { text, at, since: Instant::now() + PIN_TIP_DELAY });
    }

    fn hover_at(&self, sx: f32, sy: f32) -> Hover {
        let mut hover = Hover::default();
        if sx < 0.0 || self.connect_from_port_id.is_some() || self.drag_node_id.is_some() || self.group_dragging {
            return hover;
        }
        hover.port = self.find_port_at(sx, sy);
        hover.node = self.find_node_at(sx, sy);
        if hover.node.is_none()
            && let Some(pp) = hover.port.and_then(|p| self.port_positions.get(&p))
        {
            hover.node = Some(pp.node_id);
        }
        if hover.port.is_none() {
            if let Some(hit) = self.find_button_at(sx, sy) {
                hover.button = Some((hit.node_id, hit.button));
            } else if hover.node.is_none() {
                let wire = self.wire_at(sx, sy);
                hover.link = wire.link;
                hover.block = wire.block;
                hover.empty = hover.link.is_none() && hover.block.is_none();
            }
        }
        hover
    }

    fn hover_differs(&self, hover: &Hover) -> bool {
        hover.node != self.hovered_node_id
            || hover.block_key() != self.hovered_block_key
            || hover.port != self.hovered_port_id
            || hover.link != self.hovered_link_id
            || hover.button != self.hovered_button
    }

    pub fn move_matters(&self, pos: Point) -> bool {
        if !self.buttons.none()
            || self.space_held
            || self.select_dragging
            || self.group_dragging
            || self.volume_drag_node_id.is_some()
            || self.connect_from_port_id.is_some()
            || self.drag_node_id.is_some()
            || self.modifiers.shift() != self.shift_held
            || self.wanted_cursor() != self.cursor
        {
            return true;
        }
        let hover = self.hover_at(pos.x, pos.y);
        hover.empty != self.hover_empty || self.hover_differs(&hover)
    }

    fn hovered_cards(&self) -> Vec<u32> {
        let port = self.hovered_port_id;
        let drawn_on = port.and_then(|p| Some(self.port_positions.get(&p)?.node_id));
        let owner = port.and_then(|p| self.get_port_node_id(p));
        let button = self.hovered_button.map(|(id, _)| id);
        [self.hovered_node_id, button, drawn_on, owner].into_iter().flatten().collect()
    }

    pub fn update_hover(&mut self, sx: f32, sy: f32) {
        let hover = self.hover_at(sx, sy);
        let changed = self.hover_differs(&hover);
        let mut cards = self.hovered_cards();
        let wire_changed = hover.link != self.hovered_link_id || hover.block_key() != self.hovered_block_key;
        let block_key = hover.block_key();
        let Hover { port, link, button: btn, node: node_under, block: block_under, empty } = hover;
        let node_changed = node_under != self.hovered_node_id;
        self.hovered_block_key = block_key;
        self.hovered_port_id = port;
        self.hovered_link_id = link;
        self.hovered_button = btn;
        self.hovered_node_id = node_under;
        self.hover_empty = empty;
        self.update_cursor();
        if node_changed || port.is_some() || btn.is_some() {
            self.hide_name_tip();
            if let Some(n) = node_under
                && port.is_none()
                && btn.is_none()
                && self.name_truncated.get(&n).copied().unwrap_or(false)
            {
                self.name_tip_at = Some(Instant::now() + NAME_TIP_DELAY);
            }
        }
        if changed {
            if let Some(pp) = port.and_then(|p| self.port_positions.get(&p).copied()) {
                let sp = self.to_screen(pp.cx, pp.cy);
                let name = self.port_name(port.unwrap_or_default());
                self.show_pin_tip(name, Point::new(sp.x + 10.0, sp.y + 10.0));
            } else if let Some((nid, Button::Pin)) = btn {
                if let Some(pn) = self.find_node_data(nid)
                    && let Some(pos) = self.node_positions.get(&nid).copied()
                {
                    let pinned = !pn.key().is_empty() && self.pinned_nodes.contains(pn.key());
                    let r = self.pin_rect(pn, pos.x, pos.y);
                    let tp = self.to_screen(r.x + r.width, r.y + r.height);
                    let text = if pinned { "Pinned \u{2014} click to unpin" } else { "Pin (keep this position)" };
                    self.show_pin_tip(text.into(), Point::new(tp.x, tp.y + 4.0));
                }
            } else if let Some((nid, Button::Ports)) = btn {
                if let Some(fnode) = self.find_node_data(nid)
                    && let Some(pos) = self.node_positions.get(&nid).copied()
                {
                    let fr = self.ports_rect(fnode, pos.x, pos.y);
                    let tp = self.to_screen(fr.x + fr.width, fr.y + fr.height);
                    let text = if self.is_connected_only(fnode) {
                        "Showing connected ports only \u{2014} click to show all"
                    } else {
                        "Show connected ports only"
                    };
                    self.show_pin_tip(text.into(), Point::new(tp.x, tp.y + 4.0));
                }
            } else if let Some((text, at)) = btn.and_then(|(nid, b)| match b {
                Button::Card(spot) => self.card_tip(nid, spot),
                _ => None,
            }) {
                let tp = self.to_screen(at.x, at.y);
                self.show_pin_tip(text, Point::new(tp.x, tp.y + 4.0));
            } else if let Some(b) = &block_under {
                let text = format!("Do not connect: {}. Click to select; Delete removes the rule.", b.pair.label);
                self.show_pin_tip(text, Point::new(sx + 12.0, sy + 16.0));
            } else {
                self.pin_tip = None;
            }
            cards.extend(self.hovered_cards());
            self.refresh_cards(&cards);
            if wire_changed {
                self.repaint_wires();
            }
        }
    }

    fn wanted_cursor(&self) -> mouse::Interaction {
        use mouse::Interaction;
        let state = self.override_state();
        if self.grab_panning || self.space_panning || self.middle_panning {
            Interaction::Grabbing
        } else if self.space_held {
            Interaction::Grab
        } else if self.hovered_button.is_some()
            || self.hovered_port_id.is_some()
            || self.hovered_node_id.is_some_and(|id| self.card_clicks(id))
        {
            Interaction::Pointer
        } else if state == "select" && self.hover_empty {
            Interaction::Crosshair
        } else if self.hover_empty && (state == "pan" || self.drag_action == "pan") {
            Interaction::Grab
        } else {
            Interaction::Idle
        }
    }

    pub fn update_cursor(&mut self) {
        self.cursor = self.wanted_cursor();
    }

    pub fn port_name(&self, port_id: u32) -> String {
        self.port_by_id(port_id).map(|p| p.name.clone()).unwrap_or_default()
    }

    pub fn hide_name_tip(&mut self) {
        self.name_tip_at = None;
        self.name_tip = None;
    }

    pub fn show_name_tip(&mut self) {
        let Some(n) = self.hovered_node_id.and_then(|id| self.find_node_data(id)) else {
            return;
        };
        let Some(pos) = self.node_positions.get(&n.id).copied() else {
            return;
        };
        if !self.name_truncated.get(&n.id).copied().unwrap_or(false)
            || self.hovered_port_id.is_some()
            || self.hovered_button.is_some()
            || self.drag_node_id.is_some()
            || self.group_dragging
            || self.grab_panning
            || self.space_panning
            || self.middle_panning
        {
            return;
        }
        let text = self.card_title(n);
        let s = self.to_screen(pos.x, pos.y);
        let (w, h) = super::paint::tip_size(&text);
        let w = w.min(420.0f32.min(self.width() - 16.0));
        let x = (s.x).min(self.width() - w - 8.0).max(8.0);
        let above = s.y - h - 6.0;
        let y = if above >= 8.0 { above } else { s.y + self.metrics.node_header * self.zoom + 4.0 };
        self.name_tip = Some(Tip { text, at: Point::new(x, y), since: Instant::now() });
    }

    pub fn key_pressed(&mut self, key: &Key, modifiers: Modifiers, repeat: bool, cx: &mut Cx) -> bool {
        let ctrl = modifiers.control();
        let shift = modifiers.shift();
        let plain = !(modifiers.control() || modifiers.alt() || modifiers.logo());
        let named = match key {
            Key::Named(n) => Some(*n),
            _ => None,
        };
        let ch = match key {
            Key::Character(c) => c.to_lowercase(),
            _ => String::new(),
        };
        if named == Some(Named::Shift) {
            return true;
        }
        if named == Some(Named::Space) && plain {
            if !repeat && !self.space_held {
                self.space_held = true;
                self.space_panning = false;
                self.hide_name_tip();
                self.update_cursor();
            }
            return true;
        }
        if named == Some(Named::Delete) || named == Some(Named::Backspace) {
            self.delete_selection(cx);
            return true;
        }
        if named == Some(Named::Home) {
            self.fit_to_view();
            return true;
        }
        if ch == "f" && plain && !repeat {
            self.frame_selection();
            return true;
        }
        if ch == "w" && plain && !shift && !repeat {
            let next = if self.drag_action == "select" { "pan" } else { "select" };
            cx.ctl().set_preference("drag_action".into(), next.into());
            self.drag_action = next.into();
            self.update_cursor();
            self.show_toast(if next == "select" {
                "Dragging on empty canvas now selects. Hold Shift or Space to pan."
            } else {
                "Dragging on empty canvas now pans. Hold Shift to select."
            });
            return true;
        }
        if (ch == "?" || (ch == "/" && shift)) && !ctrl {
            self.show_shortcuts = true;
            return true;
        }
        if ch == "l" && !repeat && plain {
            self.auto_layout(shift, cx);
            return true;
        }
        if ctrl && ch == "a" {
            self.select_all();
            return true;
        }
        if ctrl && ch == "z" {
            if shift {
                cx.ctl().desk(|desk, ctl| desk.redo(ctl));
            } else {
                cx.ctl().desk(|desk, ctl| desk.undo(ctl));
            }
            return true;
        }
        if ctrl && ch == "y" {
            cx.ctl().desk(|desk, ctl| desk.redo(ctl));
            return true;
        }
        let (w, h) = (self.width(), self.height());
        if ctrl && (ch == "+" || ch == "=") {
            self.zoom_at(w / 2.0, h / 2.0, self.zoom * 1.1);
            return true;
        }
        if ctrl && ch == "-" {
            self.zoom_at(w / 2.0, h / 2.0, self.zoom / 1.1);
            return true;
        }
        if ctrl && ch == "0" {
            self.zoom_at(w / 2.0, h / 2.0, 1.0);
            return true;
        }
        let arrow = match named {
            Some(Named::ArrowLeft) => Some((-1.0, 0.0)),
            Some(Named::ArrowRight) => Some((1.0, 0.0)),
            Some(Named::ArrowUp) => Some((0.0, -1.0)),
            Some(Named::ArrowDown) => Some((0.0, 1.0)),
            _ => None,
        };
        if let Some((dx, dy)) = arrow {
            if ctrl {
                return false;
            }
            return self.nudge_selection(dx, dy, shift, cx);
        }
        if named == Some(Named::Escape) {
            if self.connect_from_port_id.is_some() {
                self.end_connect();
            } else if self.has_selection() {
                self.clear_selection();
            } else if !self.current_subgraph.is_empty() {
                self.exit_subgraph(cx);
            } else {
                return false;
            }
            return true;
        }
        false
    }

    pub fn end_connect(&mut self) {
        self.connect_from_port_id = None;
        self.connect_from_dir.clear();
        self.connect_blocking = false;
        self.connect_hover_port_id = None;
        self.reach = Reach::default();
        self.aim = Aim::default();
        self.request_paint();
    }

    pub fn key_released(&mut self, key: &Key) {
        match key {
            Key::Named(Named::Shift) => {
                self.shift_held = false;
                self.update_cursor();
            }
            Key::Named(Named::Space) => {
                self.space_held = false;
                self.space_panning = false;
                self.update_cursor();
            }
            _ => {}
        }
    }

    pub fn focus_lost(&mut self) {
        self.edge_pointer = None;
        self.space_held = false;
        self.space_panning = false;
        self.shift_held = false;
        self.update_cursor();
    }

    fn pointer_double_clicked(&mut self, button: mouse::Button, pos: Point, cx: &mut Cx) {
        if button != mouse::Button::Left {
            return;
        }
        let hit = self.find_button_at(pos.x, pos.y);
        if let Some(h) = &hit {
            match h.button {
                Button::Volume(VolKind::Pw) => {
                    self.set_volume(h.node_id, 1.0, true, VolKind::Pw, cx);
                    return;
                }
                Button::Volume(VolKind::Hw) | Button::Mute(_) => return,
                Button::Card(spot) => {
                    self.press_card_button(h.node_id, spot, pos, cx);
                    return;
                }
                _ => {}
            }
        }
        let node = self.find_node_at(pos.x, pos.y);
        if node.is_some_and(|id| self.card_clicks(id)) {
            self.left_pressed(pos, cx);
            return;
        }
        let sg = node
            .and_then(|id| self.find_node_data(id))
            .filter(|n| n.kind == "Subgraph")
            .map(|n| n.subgraph_id.clone().unwrap_or_default());
        if let Some(id) = sg {
            self.enter_subgraph(&id, cx);
        }
    }

    fn pointer_pressed(&mut self, button: mouse::Button, pos: Point, cx: &mut Cx) {
        self.last = pos;
        self.press = pos;
        self.hide_name_tip();
        self.grab_panning = false;
        self.space_panning = false;
        let shift = self.modifiers.shift();
        self.set_shift_held(shift, cx);
        if button != mouse::Button::Middle && !self.space_held {
            self.use_node_at(pos);
        }
        match button {
            mouse::Button::Middle => {
                self.middle_panning = true;
                self.update_cursor();
            }
            mouse::Button::Right => self.right_pressed(pos, cx),
            mouse::Button::Left => self.left_pressed(pos, cx),
            _ => {}
        }
    }

    fn right_pressed(&mut self, pos: Point, cx: &mut Cx) {
        if let Some(port) = self.find_port_at(pos.x, pos.y) {
            self.start_block_drag(port, pos, cx);
            return;
        }
        if let Some(port) = self.find_port_label_at(pos.x, pos.y) {
            self.open_port_menu(port);
            return;
        }
        let node_id = self.find_node_at(pos.x, pos.y);
        let menu_link = if node_id.is_none() { self.find_link_at(pos.x, pos.y) } else { None };
        if let Some(link) = menu_link {
            self.open_link_menu(link);
        } else if node_id.is_none() && self.find_block_at(pos.x, pos.y).is_some() {
            self.open_block_menu(pos);
        } else if let Some(id) = node_id {
            self.open_node_menu(id);
        } else {
            self.open_canvas_menu(pos, cx);
        }
    }

    fn left_pressed(&mut self, pos: Point, cx: &mut Cx) {
        if self.space_held {
            self.space_panning = true;
            self.update_cursor();
            return;
        }
        if let Some(hit) = self.find_button_at(pos.x, pos.y) {
            self.press_node_button(hit, pos, cx);
            return;
        }
        if let Some(port) = self.find_port_at(pos.x, pos.y) {
            self.start_connect_drag(port, pos, cx);
            return;
        }
        if let Some(node) = self.find_node_at(pos.x, pos.y) {
            self.press_node(node, pos);
            return;
        }
        let wire = self.wire_at(pos.x, pos.y);
        let ctrl = self.modifiers.control();
        if let Some(block) = wire.block {
            self.press_block(&block, ctrl);
            return;
        }
        if let Some(link) = wire.link {
            self.press_link(link, ctrl);
            return;
        }
        self.press_empty_canvas(pos);
    }

    fn pointer_position_changed(&mut self, pos: Point, cx: &mut Cx) {
        let shift = self.modifiers.shift();
        self.set_shift_held(shift, cx);
        if self.volume_drag_node_id.is_some() {
            self.drag_volume(pos, cx);
            return;
        }
        if self.space_held && self.connect_from_port_id.is_none() && !self.select_dragging {
            self.pan_with_space(pos);
            return;
        }
        if self.buttons.middle || (self.grab_panning && self.buttons.left) {
            self.pan_with_grab(pos);
            return;
        }
        if self.is_dragging_cards() && self.buttons.left {
            self.drag_cards(pos);
            return;
        }
        if self.connect_from_port_id.is_some() {
            self.drag_connection(pos, cx);
            return;
        }
        if self.select_dragging {
            self.drag_rubber_band(pos);
            return;
        }
        if self.buttons.none() {
            self.update_hover(pos.x, pos.y);
        }
    }

    fn pointer_released(&mut self, button: mouse::Button, pos: Point, cx: &mut Cx) {
        self.active_snap_lines.clear();
        if self.connect_from_port_id.is_some() {
            self.use_node_at(pos);
        }
        if self.volume_drag_node_id.is_some() && button == mouse::Button::Left {
            self.finish_volume_drag(pos, cx);
            return;
        }
        if button == mouse::Button::Middle {
            self.middle_panning = false;
            self.update_cursor();
        }
        if button == mouse::Button::Right && self.connect_blocking {
            self.finish_block_drag(pos, cx);
            return;
        }
        if button == mouse::Button::Left {
            self.left_released(pos, cx);
        }
    }

    fn left_released(&mut self, pos: Point, cx: &mut Cx) {
        if self.grab_panning {
            self.grab_panning = false;
            if !self.grab_moved {
                self.clear_selection();
            }
            self.update_cursor();
        }
        if self.space_panning {
            self.space_panning = false;
            self.update_cursor();
        }
        if self.connect_from_port_id.is_some() {
            self.finish_connect(pos, cx);
        }
        if self.group_dragging || self.drag_node_id.is_some() {
            self.finish_card_click(pos, cx);
            self.finish_drag(cx);
        }
        if self.select_dragging {
            self.finish_rubber_band();
        }
        if self.buttons.none() {
            self.update_hover(pos.x, pos.y);
        }
    }

    fn pointer_wheel(&mut self, wheel: Wheel, cx: &mut Cx) {
        if wheel.is_empty() || self.buttons.middle || self.grab_panning || self.space_panning {
            return;
        }
        let ctrl = self.modifiers.control();
        let shift = self.modifiers.shift();
        let now = Instant::now();
        let mods = (if ctrl { 1 } else { 0 }) | (if shift { 2 } else { 0 });
        let recent = self.wheel_burst.filter(|b| now.duration_since(b.t) < WHEEL_BURST);
        if wheel.touchpad && recent.is_some_and(|b| !b.touchpad) {
            return;
        }
        let mut burst = match recent {
            Some(b) if b.mods == mods && b.touchpad == wheel.touchpad => b,
            _ => {
                let mut b = WheelBurst { mods, kind: BurstKind::Zoom, node_id: 0, volume_kind: VolKind::Pw, rest: 0.0, touchpad: wheel.touchpad, t: now };
                let hit = self.find_button_at(wheel.pos.x, wheel.pos.y);
                let vol = hit.as_ref().and_then(|h| match h.button {
                    Button::Mute(k) | Button::Volume(k) => Some((h.node_id, k)),
                    _ => None,
                });
                match vol {
                    Some((node_id, kind)) if wheel.angle_y != 0.0 => {
                        b.kind = BurstKind::Volume;
                        b.node_id = node_id;
                        b.volume_kind = kind;
                    }
                    _ => {
                        let pan_by_default = self.wheel_mode == "pan" || wheel.touchpad;
                        let sideways = wheel.angle_y == 0.0;
                        let pan = shift || sideways || if pan_by_default { !ctrl } else { ctrl };
                        b.kind = if pan { BurstKind::Pan } else { BurstKind::Zoom };
                    }
                }
                b
            }
        };
        burst.t = now;
        if burst.kind == BurstKind::Volume {
            self.wheel_volume(&mut burst, wheel.angle_y, cx);
            self.wheel_burst = Some(burst);
            return;
        }
        self.wheel_burst = Some(burst);
        if burst.kind == BurstKind::Pan {
            self.pan_by_wheel(&wheel);
            return;
        }
        if wheel.angle_y == 0.0 {
            return;
        }
        self.zoom_at(wheel.pos.x, wheel.pos.y, self.zoom * 1.1f32.powf(wheel.angle_y / 120.0));
    }

    fn wheel_volume(&mut self, burst: &mut WheelBurst, delta: f32, cx: &mut Cx) {
        let Some(wn) = self.find_node_data(burst.node_id).cloned() else {
            return;
        };
        if delta == 0.0 {
            return;
        }
        if burst.rest != 0.0 && (burst.rest > 0.0) != (delta > 0.0) {
            burst.rest = 0.0;
        }
        burst.rest += delta;
        let notches = if burst.rest > 0.0 { (burst.rest / 120.0).floor() } else { (burst.rest / 120.0).ceil() };
        if notches == 0.0 {
            return;
        }
        burst.rest -= notches * 120.0;
        self.node_used(wn.id);
        let level = self.node_volume(&wn, burst.volume_kind);
        let stepped = self.step_volume_level(&wn, burst.volume_kind, level, notches as i32);
        self.set_volume(wn.id, stepped, true, burst.volume_kind, cx);
    }

    pub fn pan_by_wheel(&mut self, wheel: &Wheel) {
        let step = WHEEL_SCROLL_LINES * 20.0;
        let mut dx = if wheel.pixel_x != 0.0 { wheel.pixel_x } else { wheel.angle_x / 120.0 * step };
        let mut dy = if wheel.pixel_y != 0.0 { wheel.pixel_y } else { wheel.angle_y / 120.0 * step };
        if self.modifiers.shift() {
            dx = if dx != 0.0 { dx } else { dy };
            dy = 0.0;
        }
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        self.hide_name_tip();
        self.pan_by(dx, dy);
    }
}

use iced::widget::text::Alignment;
use iced::{Color, Font, Point, Rectangle};
use zestbay_ctl::{Card, CardAction, CardHide, CardPart, CardPartKind, CardWires, NodeKind, NodeRef, Tone};

use super::GraphView;
use super::nodes::{node_title, port_font};
use super::paint::{draw_glyph, fade, js_elide, round_rect, stroke};
use super::pen::Pen;
use super::types::{Button, ButtonHit, LinkData, NodeData, NodeLayout, PortData};
use crate::gui::backend::board::Board;
use crate::gui::screen::Cx;
use crate::gui::theme::{hex_color, radius, tint};
use crate::gui::widgets;

const PART_TEXT: f32 = 11.0;
const PART_ICON: f32 = 12.0;
const ICON_GAP: f32 = 6.0;
const BUTTON_PAD: f32 = 9.0;
const PART_GAP: f32 = 6.0;
const STACK_GAP: f32 = 4.0;
const MARGIN: f32 = 10.0;
const DIMMED: f32 = 0.6;
const CLICK_SLOP: f32 = 4.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub ext: String,
    pub card: Card,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CardPlace {
    Header,
    Center,
    Row(u8),
    Footer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CardSpot {
    pub place: CardPlace,
    pub at: u8,
}

pub struct Placed<'a> {
    pub spot: CardSpot,
    pub rect: Rectangle,
    pub part: &'a CardPart,
}

fn part_font(part: &CardPart) -> Font {
    if part.mono { widgets::mono(widgets::MEDIUM) } else { widgets::sans(widgets::MEDIUM) }
}

fn content_width(part: &CardPart) -> f32 {
    let text = widgets::text_width(&part.label, part_font(part), PART_TEXT);
    match (part.icon.is_empty(), part.label.is_empty()) {
        (true, _) => text,
        (false, true) => PART_ICON,
        (false, false) => PART_ICON + ICON_GAP + text,
    }
}

fn part_need(part: &CardPart) -> f32 {
    let pad = if part.kind == CardPartKind::Button { 2.0 * BUTTON_PAD } else { 2.0 };
    (content_width(part) + pad).ceil()
}

fn shared_need(parts: &[CardPart]) -> f32 {
    let widest = parts.iter().map(part_need).fold(0.0, f32::max);
    widest * parts.len() as f32 + PART_GAP * parts.len().saturating_sub(1) as f32
}

fn share_width<'a>(parts: &'a [CardPart], place: CardPlace, room: Rectangle, out: &mut Vec<Placed<'a>>) {
    let n = parts.len() as f32;
    let width = (room.width - PART_GAP * (n - 1.0)) / n;
    for (i, part) in parts.iter().enumerate() {
        let rect = Rectangle { x: room.x + i as f32 * (width + PART_GAP), width, ..room };
        out.push(Placed { spot: CardSpot { place, at: i as u8 }, rect, part });
    }
}

fn is_for(card: &Card, node: &NodeData) -> bool {
    let subgraph = card.subgraph.as_deref().is_some_and(|want| {
        node.kind == "Subgraph" && (node.subgraph_id.as_deref() == Some(want) || node.name == want)
    });
    subgraph
        || match &card.node {
            Some(NodeRef::Id(id)) => node.id == *id,
            Some(NodeRef::Name(name)) => node.key() == name || node.name == *name,
            None => false,
        }
}

pub fn node_kind(node: &NodeData) -> NodeKind {
    match node.kind.as_str() {
        "Subgraph" => NodeKind::Subgraph,
        _ if node.vdev_id.as_deref().is_some_and(|v| !v.is_empty()) => NodeKind::Virtual,
        "Plugin" => NodeKind::Plugin,
        "StreamOutput" | "StreamInput" => NodeKind::App,
        _ => NodeKind::Device,
    }
}

pub fn node_payload(node: &NodeData) -> String {
    serde_json::json!({
        "id": node.id,
        "name": node.name,
        "type": node.kind,
        "subgraphId": node.subgraph_id.clone().unwrap_or_default(),
        "vdevId": node.vdev_id.clone().unwrap_or_default(),
        "kind": node_kind(node),
    })
    .to_string()
}

pub fn pick_look<'a>(looks: &'a [Look], node: &NodeData) -> Option<&'a Look> {
    let edge = matches!(node.kind.as_str(), "SubgraphInput" | "SubgraphOutput");
    let kind = node_kind(node);
    looks
        .iter()
        .find(|l| is_for(&l.card, node))
        .or_else(|| looks.iter().find(|l| !edge && l.card.nodes.contains(&kind)))
}

pub fn rename(ports: &mut [PortData], names: &[String]) {
    for (port, name) in ports.iter_mut().zip(names).filter(|(_, name)| !name.is_empty()) {
        port.name.clone_from(name);
    }
}

fn widest_label(ports: &[PortData], size: f32) -> f32 {
    ports.iter().map(|p| widgets::text_width(&p.name, port_font(), size)).fold(0.0, f32::max)
}

impl Board {
    pub fn card(&self, node: &NodeData) -> Option<&Card> {
        self.looks.get(&node.id).map(|l| &l.card)
    }

    pub fn card_hides(&self, node: &NodeData, what: CardHide) -> bool {
        self.card(node).is_some_and(|c| c.hides(what))
    }

    pub fn link_wires(&self, link: &LinkData) -> Option<CardWires> {
        let from = self.looks.get(&link.output_node_id).and_then(|l| l.card.output_wires);
        let to = self.looks.get(&link.input_node_id).and_then(|l| l.card.input_wires);
        from.max(to)
    }

    pub fn card_title(&self, node: &NodeData) -> String {
        self.card(node).and_then(|c| c.title.clone()).unwrap_or_else(|| node_title(node))
    }

    fn part_height(&self, part: &CardPart) -> f32 {
        if part.kind == CardPartKind::Button { self.metrics.node_footer_btn } else { (self.metrics.node_footer_btn * 0.75).round() }
    }

    fn row_height(&self, parts: &[CardPart]) -> f32 {
        parts.iter().map(|p| self.part_height(p)).fold(0.0, f32::max)
    }

    pub fn center_height(&self, card: &Card) -> f32 {
        let gaps = STACK_GAP * card.center.len().saturating_sub(1) as f32;
        card.center.iter().map(|p| self.part_height(p)).sum::<f32>() + gaps
    }

    pub fn card_rows_height(&self, card: &Card) -> f32 {
        card.rows.iter().map(|r| self.row_height(r) + STACK_GAP).sum()
    }

    pub fn footer_height(&self, node: &NodeData) -> f32 {
        let shown = match self.card(node).and_then(|c| c.footer.as_ref()) {
            Some(footer) => !footer.is_empty(),
            None => node.kind == "Subgraph" || (node.kind == "Plugin" && !self.is_meter_node(node)),
        };
        if shown { self.metrics.node_footer } else { 0.0 }
    }

    pub fn badge_width(&self, node: &NodeData) -> f32 {
        let chip = self.metrics.node_chip;
        match self.card(node).and_then(|c| c.badge.as_ref()).filter(|b| !b.text.is_empty()) {
            Some(b) => {
                let pad = if b.plain { 0.0 } else { 6.0 };
                chip.max((widgets::text_width(&b.text, widgets::mono(widgets::MEDIUM), self.metrics.size_node_tag + 1.0) + pad).ceil())
            }
            None => chip,
        }
    }

    pub fn card_header_need(&self, node: &NodeData) -> f32 {
        self.card(node).map_or(0.0, |c| c.header.iter().map(|p| part_need(p) + PART_GAP).sum())
    }

    pub fn card_body_need(&self, node: &NodeData, lay: &NodeLayout) -> f32 {
        let Some(card) = self.card(node) else {
            return 0.0;
        };
        let rows = card.rows.iter().chain(&card.footer).map(|r| shared_need(r) + 2.0 * MARGIN).fold(0.0, f32::max);
        if card.center.is_empty() {
            return rows;
        }
        let m = &self.metrics;
        let label = widest_label(&lay.inputs, m.size_mono).max(widest_label(&lay.outputs, m.size_mono));
        let center = card.center.iter().map(part_need).fold(0.0, f32::max);
        rows.max(2.0 * (m.node_pad_x + label + MARGIN) + center)
    }

    pub fn port_label_width(&self, node: &NodeData, lay: &NodeLayout) -> f32 {
        let m = &self.metrics;
        let room = self.get_node_width(node.id) - 2.0 * m.node_pad_x;
        if self.card(node).is_some_and(|c| !c.center.is_empty()) {
            let widest = widest_label(&lay.inputs, m.size_mono).max(widest_label(&lay.outputs, m.size_mono));
            return widest.ceil().min(room / 3.0);
        }
        if lay.inputs.is_empty() || lay.outputs.is_empty() { room } else { (room - 8.0) / 2.0 }
    }

    pub fn card_header_left(&self, node: &NodeData, nx: f32) -> f32 {
        let right = nx + self.get_node_width(node.id);
        let edge = if self.card_hides(node, CardHide::Pin) { right - MARGIN } else { right - 30.0 };
        edge - (self.card_header_need(node) - PART_GAP).max(0.0)
    }

    pub fn placed_parts(&self, node: &NodeData, lay: &NodeLayout, nx: f32, ny: f32) -> Vec<Placed<'_>> {
        let mut out = Vec::new();
        let Some(card) = self.card(node) else {
            return out;
        };
        let m = &self.metrics;
        let (nw, nh) = (self.get_node_width(node.id), lay.height);
        let h = m.node_footer_btn;
        let mut x = self.card_header_left(node, nx);
        for (i, part) in card.header.iter().enumerate() {
            let width = part_need(part);
            let rect = Rectangle { x, y: ny + (m.node_header - h) / 2.0, width, height: h };
            out.push(Placed { spot: CardSpot { place: CardPlace::Header, at: i as u8 }, rect, part });
            x += width + PART_GAP;
        }
        let side = m.node_pad_x + self.port_label_width(node, lay) + MARGIN;
        let top = m.node_header + m.node_ports_top;
        let mut y = ny + top + (lay.body_bottom - top - self.center_height(card)) / 2.0;
        for (i, part) in card.center.iter().enumerate() {
            let height = self.part_height(part);
            let rect = Rectangle { x: nx + side, y, width: (nw - 2.0 * side).max(0.0), height };
            out.push(Placed { spot: CardSpot { place: CardPlace::Center, at: i as u8 }, rect, part });
            y += height + STACK_GAP;
        }
        let inner = Rectangle { x: nx + MARGIN, y: 0.0, width: nw - 2.0 * MARGIN, height: 0.0 };
        let mut y = ny + lay.body_bottom + if lay.expandable { m.node_port_row } else { 0.0 } + STACK_GAP;
        for (i, row) in card.rows.iter().enumerate() {
            let height = self.row_height(row);
            share_width(row, CardPlace::Row(i as u8), Rectangle { y, height, ..inner }, &mut out);
            y += height + STACK_GAP;
        }
        let y = ny + nh - (m.node_footer + h) / 2.0;
        share_width(card.footer.as_deref().unwrap_or_default(), CardPlace::Footer, Rectangle { y, height: h, ..inner }, &mut out);
        out
    }

    pub fn part_works(&self, node: &NodeData, part: &CardPart) -> bool {
        part.enabled && part.kind == CardPartKind::Button && part.action.is_none_or(|a| a.works_on(node_kind(node)))
    }

    pub fn card_part(&self, node: &NodeData, spot: CardSpot) -> Option<&CardPart> {
        let card = self.card(node)?;
        let parts = match spot.place {
            CardPlace::Header => &card.header,
            CardPlace::Center => &card.center,
            CardPlace::Row(row) => card.rows.get(row as usize)?,
            CardPlace::Footer => card.footer.as_ref()?,
        };
        parts.get(spot.at as usize)
    }
}

impl GraphView {
    pub fn tone_color(&self, tone: Tone) -> Color {
        let c = &self.colors;
        match tone {
            Tone::Neutral => c.text_icon,
            Tone::Accent => c.accent,
            Tone::Good => c.cat_hardware,
            Tone::Warning => c.bypass,
            Tone::Danger => c.text_destructive,
            Tone::Muted => c.text_muted,
            custom @ Tone::Custom(_) => hex_color(&String::from(custom)),
        }
    }

    pub fn card_alpha(&self, node: &NodeData) -> f32 {
        if self.card(node).is_some_and(|c| c.dim) { DIMMED } else { 1.0 }
    }

    pub fn card_border(&self, node: &NodeData) -> Option<Color> {
        self.card(node)?.tone.map(|t| self.tone_color(t))
    }

    pub fn card_button_at(&self, node: &NodeData, lay: &NodeLayout, corner: Point, at: Point) -> Option<CardSpot> {
        self.placed_parts(node, lay, corner.x, corner.y)
            .into_iter()
            .find(|p| self.part_works(node, p.part) && super::types::in_rect(at, p.rect))
            .map(|p| p.spot)
    }

    pub fn card_tip(&self, node_id: u32, spot: CardSpot) -> Option<(String, Point)> {
        let node = self.find_node_data(node_id)?;
        let corner = *self.node_positions.get(&node_id)?;
        let lay = self.node_layout(node);
        let placed = self.placed_parts(node, &lay, corner.x, corner.y).into_iter().find(|p| p.spot == spot)?;
        let r = placed.rect;
        (!placed.part.tip.is_empty()).then(|| (placed.part.tip.clone(), Point::new(r.x, r.y + r.height)))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_badge(&self, f: &mut Pen, node: &NodeData, color: Color, glyph: &str, nx: f32, ny: f32, alpha: f32) {
        let m = &self.metrics;
        let badge = self.card(node).and_then(|c| c.badge.as_ref());
        let color = badge.and_then(|b| b.tone).map_or(color, |t| self.tone_color(t));
        let (chip, width) = (m.node_chip, self.badge_width(node));
        let (x, y) = (nx + MARGIN, ny + (m.node_header - chip) / 2.0);
        if !badge.is_some_and(|b| b.plain) {
            f.fill(&round_rect(x, y, width, chip, m.radius_chip), fade(tint(color, self.colors.chip_alpha), alpha));
        }
        if let Some(b) = badge.filter(|b| !b.text.is_empty()) {
            let at = Point::new(x + width / 2.0, y + chip / 2.0 + 0.5);
            f.put_text(&b.text, at, widgets::mono(widgets::MEDIUM), m.size_node_tag + 1.0, fade(color, alpha), Alignment::Center);
            return;
        }
        let glyph = badge.map(|b| b.icon.as_str()).filter(|i| !i.is_empty()).unwrap_or(glyph);
        let g = m.node_glyph;
        draw_glyph(f, glyph, x + (width - g) / 2.0, y + (chip - g) / 2.0, g, fade(color, alpha));
    }

    pub fn paint_card_parts(&self, f: &mut Pen, node: &NodeData, lay: &NodeLayout, nx: f32, ny: f32, alpha: f32) {
        for placed in self.placed_parts(node, lay, nx, ny) {
            self.paint_part(f, node, &placed, alpha);
        }
    }

    fn paint_part(&self, f: &mut Pen, node: &NodeData, placed: &Placed, alpha: f32) {
        let c = &self.colors;
        let Placed { spot, rect: r, part } = placed;
        let tone = part.tone.unwrap_or_default();
        let coloured = !matches!(tone, Tone::Neutral | Tone::Muted);
        let mut color = self.tone_color(tone);
        if part.kind == CardPartKind::Button {
            let hover = self.hovered(node.id, Button::Card(*spot));
            let shape = round_rect(r.x, r.y, r.width, r.height, radius::SMALL);
            if !self.part_works(node, part) {
                color = c.text_disabled;
                f.fill(&shape, fade(c.bg_subtle, alpha));
            } else if coloured {
                f.fill(&shape, fade(tint(color, if hover { 0.26 } else { 0.16 }), alpha));
                f.stroke(&shape, stroke(fade(tint(color, 0.6), alpha), 1.0));
            } else {
                f.fill(&shape, fade(if hover { c.subtle_hover } else { c.bg_subtle }, alpha));
            }
        } else if part.tone.is_none() {
            color = c.text_secondary;
        }
        let color = fade(color, alpha);
        let font = part_font(part);
        let pad = if part.kind == CardPartKind::Button { BUTTON_PAD - 1.0 } else { 0.0 };
        let icon = if part.icon.is_empty() { 0.0 } else { PART_ICON + if part.label.is_empty() { 0.0 } else { ICON_GAP } };
        let label = js_elide(&part.label, font, PART_TEXT, r.width - 2.0 * pad - icon);
        let width = icon + widgets::text_width(&label, font, PART_TEXT);
        let (x, cy) = (r.x + (r.width - width) / 2.0, r.y + r.height / 2.0);
        if !part.icon.is_empty() {
            draw_glyph(f, &part.icon, x, cy - PART_ICON / 2.0, PART_ICON, color);
        }
        f.put_text(&label, Point::new(x + icon, cy + 0.5), font, PART_TEXT, color, Alignment::Left);
    }

    fn tell_extension(&self, node: &NodeData, item: &str, cx: &mut Cx) {
        if let Some(look) = self.looks.get(&node.id).filter(|_| !item.is_empty()) {
            cx.ctl().run_extension_card_item(look.ext.clone(), item.to_string(), node_payload(node));
        }
    }

    pub fn press_card_button(&mut self, node_id: u32, spot: CardSpot, pos: Point, cx: &mut Cx) {
        let Some(node) = self.find_node_data(node_id).cloned() else {
            return;
        };
        let Some(part) = self.card_part(&node, spot).cloned() else {
            return;
        };
        self.pin_tip = None;
        if let Some(action) = part.action {
            self.run_card_action(&node, action, pos, cx);
        }
        self.tell_extension(&node, &part.id, cx);
    }

    fn run_card_action(&mut self, node: &NodeData, action: CardAction, pos: Point, cx: &mut Cx) {
        let subgraph = node.kind == "Subgraph";
        let subgraph_id = node.subgraph_id.clone().unwrap_or_default();
        let button = match action {
            CardAction::Power if subgraph => {
                cx.ctl().set_subgraph_off(subgraph_id, node.off != Some(true));
                return;
            }
            CardAction::Open => Button::Open,
            CardAction::Bypass if subgraph => Button::SgBypass,
            CardAction::Bypass => Button::Bypass,
            CardAction::Power => Button::OnOff,
            CardAction::Ui => Button::Ui,
            CardAction::Params => Button::Params,
        };
        let hit = ButtonHit {
            button,
            node_id: node.id,
            subgraph_id,
            enabled: self.is_node_enabled(node),
            bypassed: if subgraph { node.bypassed == Some(true) } else { self.is_node_bypassed(node) },
            has_ui: node.plugin_has_ui != Some(false),
        };
        self.press_node_button(hit, pos, cx);
    }

    pub fn card_clicks(&self, node_id: u32) -> bool {
        self.looks.get(&node_id).is_some_and(|l| !l.card.click.is_empty())
    }

    pub fn finish_card_click(&mut self, pos: Point, cx: &mut Cx) {
        let still = (pos.x - self.press.x).abs() <= CLICK_SLOP && (pos.y - self.press.y).abs() <= CLICK_SLOP;
        let Some(node) = self.drag_node_id.filter(|_| still).and_then(|id| self.find_node_data(id)).cloned() else {
            return;
        };
        if let Some(item) = self.card(&node).map(|c| c.click.clone()) {
            self.tell_extension(&node, &item, cx);
        }
    }
}

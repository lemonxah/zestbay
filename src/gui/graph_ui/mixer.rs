use std::cmp::Ordering;

use iced::alignment::{Horizontal, Vertical};
use iced::mouse::ScrollDelta;
use iced::widget::{button, canvas, column, container, mouse_area, opaque, pin, row, space, stack, text};
use iced::{Border, Color, Length, Padding};
use crate::gui::Element;

use super::controls::{fader, hclip, scroll_bar, MuteSlash, StripName};
use super::{Hover, Msg, State};
use crate::gui::graph::input::Wheel;
use crate::gui::graph::types::{NodeData, VolKind};
use crate::gui::graph::GraphView;
use crate::gui::screen::Cx;
use crate::gui::theme::{dim, radius, size, Colors};
use crate::gui::widgets::{self, MONO, SANS};

pub const STRIP_HEIGHT: f32 = 260.0;
pub const NAME_WIDTH: f32 = 16.0;
pub const FADER_WIDTH: f32 = 36.0;
pub const HEADER: f32 = 32.0;
pub const GROUP_ORDER: [&str; 6] = ["Sink", "Source", "StreamOutput", "StreamInput", "Duplex", "Plugin"];

#[derive(Debug, Clone)]
pub enum MixerMsg {
    Close,
    Wheel(ScrollDelta),
    Bar(f32),
    Move(u32, VolKind, f32),
    Release(u32, VolKind, f32),
    FaderWheel(u32, VolKind, ScrollDelta),
    Mute(u32, VolKind),
    Swallow,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FaderSpec {
    pub id: u32,
    pub kind: VolKind,
    pub tag: &'static str,
}

pub fn group_index(kind: &str) -> usize {
    GROUP_ORDER.iter().position(|k| *k == kind).unwrap_or(GROUP_ORDER.len())
}

pub fn locale_cmp(a: &str, b: &str) -> Ordering {
    let fold = |s: &str| s.chars().flat_map(char::to_lowercase).collect::<String>();
    fold(a).cmp(&fold(b)).then_with(|| b.cmp(a))
}

fn any_volume(n: &NodeData) -> bool {
    n.volume.is_some() || n.hw_volume.is_some()
}

pub fn strip_nodes(nodes: &[NodeData], hidden: impl Fn(&str) -> bool, title: impl Fn(&NodeData) -> String) -> Vec<&NodeData> {
    let mut list: Vec<&NodeData> = nodes
        .iter()
        .filter(|n| n.ready && any_volume(n))
        .filter(|n| n.key().is_empty() || !hidden(n.key()))
        .collect();
    let paired: Vec<u32> = list.iter().filter_map(|n| n.out_node_id).collect();
    list.retain(|n| !paired.contains(&n.id));
    list.sort_by(|a, b| {
        group_index(&a.kind)
            .cmp(&group_index(&b.kind))
            .then_with(|| locale_cmp(&title(a), &title(b)))
    });
    list
}

pub fn faders_for<'a>(n: &NodeData, find: impl Fn(u32) -> Option<&'a NodeData>) -> Vec<FaderSpec> {
    let mut out = Vec::new();
    let partner = n.out_node_id.and_then(&find).filter(|p| p.volume.is_some());
    let own = n.volume.is_some();
    if let Some(p) = partner {
        let own_in = n.kind == "Sink" || n.kind == "StreamInput";
        let other = FaderSpec { id: p.id, kind: VolKind::Pw, tag: if own_in { "OUT" } else { "IN" } };
        let mine = FaderSpec { id: n.id, kind: VolKind::Pw, tag: if own_in { "IN" } else { "OUT" } };
        if !own_in {
            out.push(other.clone());
        }
        if own {
            out.push(mine);
        }
        if own_in {
            out.push(other);
        }
    } else if own {
        out.push(FaderSpec { id: n.id, kind: VolKind::Pw, tag: "" });
    }
    if n.hw_volume.is_some() {
        out.push(FaderSpec { id: n.id, kind: VolKind::Hw, tag: "HW" });
    }
    out
}

pub fn strip_width(faders: usize, group_start: bool) -> f32 {
    NAME_WIDTH + 6.0 + faders as f32 * FADER_WIDTH + if group_start { 9.0 } else { 0.0 }
}

pub fn js_round_percent(v: f32) -> i64 {
    (v as f64 * 100.0 + 0.5).floor() as i64
}

pub fn hw_db_text(db: f32) -> String {
    if db <= -99.0 { "-\u{221e}".to_string() } else { format!("{db:.1}") }
}

pub fn wheel_angle(delta: ScrollDelta) -> (f32, f32) {
    let w = Wheel::from_delta(delta, iced::Point::ORIGIN);
    (w.angle_x, w.angle_y)
}

pub fn notches(rest: &mut f32, d: f32) -> i32 {
    if *rest != 0.0 && (*rest > 0.0) != (d > 0.0) {
        *rest = 0.0;
    }
    *rest += d;
    let n = if *rest > 0.0 { (*rest / 120.0).floor() } else { (*rest / 120.0).ceil() } as i32;
    if n != 0 {
        *rest -= n as f32 * 120.0;
    }
    n
}

struct Strip<'a> {
    node: &'a NodeData,
    title: String,
    faders: Vec<FaderSpec>,
    group_start: bool,
}

fn strips<'a>(graph: &'a GraphView) -> Vec<Strip<'a>> {
    let nodes = strip_nodes(&graph.nodes, |k| graph.hidden_nodes.contains(k), |n| graph.node_title(n));
    let mut out: Vec<Strip<'a>> = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        let group_start = i > 0 && group_index(&nodes[i - 1].kind) != group_index(&n.kind);
        out.push(Strip {
            node: n,
            title: graph.node_title(n),
            faders: faders_for(n, |id| graph.find_node_data(id)),
            group_start,
        });
    }
    out
}

fn content_width(strips: &[Strip]) -> f32 {
    let sum: f32 = strips.iter().map(|s| strip_width(s.faders.len(), s.group_start)).sum();
    sum + 4.0 * strips.len().saturating_sub(1) as f32
}

fn max_scroll(graph: &GraphView, max_width: f32) -> (f32, f32) {
    let strips = strips(graph);
    let content = content_width(&strips);
    let view = (content + 16.0).min(max_width) - 16.0;
    (content, (content - view).max(0.0))
}

pub fn max_width(graph: &GraphView) -> f32 {
    (graph.width() - 24.0 - dim::SCROLL_BAR_WIDTH).max(0.0)
}

pub(super) fn update(state: &mut State, msg: MixerMsg, graph: &mut GraphView, cx: &mut Cx) {
    match msg {
        MixerMsg::Close => {
            graph.mixer_open = false;
            state.clear_mixer_hover();
        }
        MixerMsg::Wheel(delta) => {
            let (x, y) = wheel_angle(delta);
            let d = if x != 0.0 { x } else { y };
            let (_, max) = max_scroll(graph, max_width(graph));
            state.mixer_scroll = (state.mixer_scroll - d).clamp(0.0, max);
        }
        MixerMsg::Bar(pos) => {
            let (content, max) = max_scroll(graph, max_width(graph));
            state.mixer_scroll = (pos * content).clamp(0.0, max);
        }
        MixerMsg::Move(id, kind, v) => {
            state.mixer_drag = Some((id, kind, v));
            graph.set_volume(id, v, false, kind, cx);
        }
        MixerMsg::Release(id, kind, v) => {
            state.mixer_drag = None;
            graph.set_volume(id, v, true, kind, cx);
        }
        MixerMsg::FaderWheel(id, kind, delta) => {
            let (x, y) = wheel_angle(delta);
            let d = if y != 0.0 { y } else { -x };
            let rest = state.wheel_rest.entry((id, kind)).or_insert(0.0);
            let n = notches(rest, d);
            let Some(node) = graph.find_node_data(id).cloned() else {
                return;
            };
            if n == 0 {
                return;
            }
            let level = graph.node_volume(&node, kind);
            let target = graph.step_volume_level(&node, kind, level, n);
            graph.set_volume(id, target, true, kind, cx);
        }
        MixerMsg::Swallow => {}
        MixerMsg::Mute(id, kind) => {
            if let Some(node) = graph.find_node_data(id).cloned() {
                graph.toggle_mute(&node, kind, cx);
            }
        }
    }
}

fn category_color(c: Colors, n: &NodeData) -> Color {
    if n.kind == "StreamOutput" || n.kind == "StreamInput" {
        c.cat_app
    } else if n.kind == "Plugin" {
        c.cat_plugin
    } else if n.is_virtual {
        c.cat_virtual
    } else {
        c.cat_hardware
    }
}

fn m(msg: MixerMsg) -> Msg {
    Msg::Mixer(msg)
}

fn value_text(graph: &GraphView, node: &NodeData, kind: VolKind, value: f32, pressed: bool) -> String {
    if kind == VolKind::Hw {
        match node.hw_db {
            Some(db) if graph.volume_db && !pressed => format!("{} dB", hw_db_text(db)),
            _ => format!("{}%", js_round_percent(value)),
        }
    } else if graph.volume_in_db(node) {
        graph.volume_db_text(value, node)
    } else {
        format!("{}%", js_round_percent(value))
    }
}

fn tooltip_text(graph: &GraphView, title: &str, node: &NodeData, spec: &FaderSpec, value: f32) -> String {
    let which = if spec.kind == VolKind::Hw {
        " (hardware)".to_string()
    } else if spec.tag.is_empty() {
        String::new()
    } else {
        format!(" ({})", spec.tag.to_lowercase())
    };
    let tail = match (spec.kind, node.hw_db) {
        (VolKind::Hw, Some(db)) => format!(", {db:.1} dB"),
        (VolKind::Pw, _) if graph.volume_has_db(node) => format!(", {}", graph.volume_db_text(value, node)),
        _ => String::new(),
    };
    format!("{title}{which}: {}%{tail}", js_round_percent(value))
}

fn small_button_style(c: Colors) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match status {
            button::Status::Pressed => Some(c.border_strong.into()),
            button::Status::Hovered => Some(c.hover_overlay.into()),
            _ => None,
        },
        border: Border { radius: radius::SMALL.into(), ..Border::default() },
        ..button::Style::default()
    }
}

fn fader_column<'a>(state: &'a State, graph: &'a GraphView, c: Colors, title: &str, spec: &FaderSpec) -> Element<'a, Msg> {
    let Some(node) = graph.find_node_data(spec.id) else {
        return space().width(FADER_WIDTH).height(Length::Fill).into();
    };
    let kind = spec.kind;
    let id = spec.id;
    let drag = state.mixer_drag.filter(|(i, k, _)| *i == id && *k == kind);
    let pressed = drag.is_some();
    let value = drag.map(|(_, _, v)| v).unwrap_or_else(|| graph.node_volume(node, kind));
    let muted = graph.node_muted(node, kind);
    let can_mute = graph.has_mute_switch(node, kind);
    let tint = if muted {
        c.text_disabled
    } else if kind == VolKind::Hw {
        c.accent_alt
    } else {
        c.accent
    };
    let tag = container(text(spec.tag).size(size::BADGE).font(widgets::mono(widgets::SEMIBOLD)).color(c.text_muted))
        .height(12)
        .width(Length::Fill)
        .align_x(Horizontal::Center);
    let value_line = container(
        text(value_text(graph, node, kind, value, pressed))
            .size(size::BADGE)
            .font(MONO)
            .color(if muted { c.text_disabled } else { c.text_secondary })
            .wrapping(text::Wrapping::None),
    )
    .width(Length::Fill)
    .align_x(Horizontal::Center);
    let slider: Element<'a, Msg> = fader(
        c,
        value,
        tint,
        move |v| m(MixerMsg::Move(id, kind, v)),
        move |v| m(MixerMsg::Release(id, kind, v)),
        move |delta| m(MixerMsg::FaderWheel(id, kind, delta)),
    )
    .into();
    let slider = widgets::with_tooltip_if(c, slider, tooltip_text(graph, title, node, spec, value), !pressed);
    let hovered = state.hover.contains(&Hover::Mute(id, kind));
    let icon_color = if muted {
        c.text_destructive
    } else if !can_mute {
        c.text_disabled
    } else if hovered {
        c.text_primary
    } else {
        c.text_icon
    };
    let mut glyph = stack![container(widgets::icon("speaker", 14.0, icon_color)).center(24)];
    if muted {
        glyph = glyph.push(canvas(MuteSlash { color: c.text_destructive }).width(24).height(24));
    }
    let mute = button(glyph)
        .padding(0)
        .width(24)
        .height(24)
        .style(small_button_style(c))
        .on_press_maybe(can_mute.then_some(m(MixerMsg::Mute(id, kind))));
    let mute = mouse_area(widgets::with_tooltip(c, mute, if muted { "Unmute" } else { "Mute" }))
        .on_enter(Msg::Hover(Hover::Mute(id, kind)))
        .on_exit(Msg::Unhover(Hover::Mute(id, kind)));
    column![
        space().height(6),
        tag,
        space().height(2),
        value_line,
        space().height(6),
        container(slider).width(Length::Fill).height(Length::Fill).align_x(Horizontal::Center),
        space().height(6),
        container(mute).width(Length::Fill).align_x(Horizontal::Center),
        space().height(6),
    ]
    .width(FADER_WIDTH)
    .height(Length::Fill)
    .into()
}

fn strip_view<'a>(state: &'a State, graph: &'a GraphView, c: Colors, s: &Strip<'a>) -> Element<'a, Msg> {
    let font = widgets::sans(widgets::MEDIUM);
    let box_w = STRIP_HEIGHT - 34.0;
    let shown = widgets::elide(&s.title, font, size::CAPTION, box_w);
    let truncated = shown != s.title;
    let name: Element<'a, Msg> = canvas(StripName { text: shown, dot: category_color(c, s.node), color: c.text_primary })
        .width(NAME_WIDTH + 6.0)
        .height(STRIP_HEIGHT)
        .into();
    let name = if truncated { widgets::with_tooltip(c, name, s.title.clone()) } else { name };
    let mut strip_row = row![name].height(STRIP_HEIGHT);
    for spec in &s.faders {
        strip_row = strip_row.push(fader_column(state, graph, c, &s.title, spec));
    }
    let row_w = NAME_WIDTH + 6.0 + s.faders.len() as f32 * FADER_WIDTH;
    let hovered = state.hover.contains(&Hover::Strip(s.node.id));
    let bg = container(
        container(space())
            .width(row_w)
            .height(STRIP_HEIGHT - 8.0)
            .style(widgets::rounded_style(if hovered { c.hover_overlay } else { Color::TRANSPARENT }, Color::TRANSPARENT, radius::SMALL)),
    )
    .width(row_w)
    .height(STRIP_HEIGHT)
    .padding(Padding { top: 4.0, ..Padding::ZERO });
    let shift = if s.group_start { 9.0 } else { 0.0 };
    let body = container(stack![bg, strip_row]).padding(Padding { left: shift, ..Padding::ZERO });
    let mut layers = stack![];
    if s.group_start {
        layers = layers.push(
            pin(container(space()).width(1).height(STRIP_HEIGHT - 16.0).style(widgets::fill_style(c.border_hairline)))
                .x(2.0)
                .y(8.0),
        );
    }
    layers = layers.push(body);
    let id = s.node.id;
    mouse_area(container(layers).width(strip_width(s.faders.len(), s.group_start)).height(STRIP_HEIGHT))
        .on_enter(Msg::Hover(Hover::Strip(id)))
        .on_exit(Msg::Unhover(Hover::Strip(id)))
        .into()
}

pub(super) fn view<'a>(state: &'a State, graph: &'a GraphView, c: Colors) -> Element<'a, Msg> {
    let list = strips(graph);
    let content = content_width(&list);
    let max_w = max_width(graph);
    let empty = list.is_empty();
    let width = if empty { (16.0f32 + 220.0).min(max_w) } else { (content + 16.0).min(max_w) };
    let view_w = (width - 16.0).max(0.0);
    let max_scroll = (content - view_w).max(0.0);
    let scroll = state.mixer_scroll.clamp(0.0, max_scroll);
    let bar_visible = content > view_w + 0.5;
    let close_hover = state.hover.contains(&Hover::MixerClose);
    let close = button(container(widgets::icon("close", 12.0, if close_hover { c.text_primary } else { c.text_muted })).center(22))
        .padding(0)
        .width(22)
        .height(22)
        .style(small_button_style(c))
        .on_press(m(MixerMsg::Close));
    let close = mouse_area(close).on_enter(Msg::Hover(Hover::MixerClose)).on_exit(Msg::Unhover(Hover::MixerClose));
    let header = container(
        row![
            text("MIXER").size(size::SECTION).font(widgets::sans(widgets::SEMIBOLD)).color(c.text_muted),
            space::horizontal(),
            close,
        ]
        .align_y(Vertical::Center),
    )
    .padding(Padding { left: 12.0, right: 6.0, ..Padding::ZERO })
    .height(HEADER)
    .center_y(HEADER);
    let strip_area: Element<'a, Msg> = if empty {
        container(
            text("No nodes with a volume control")
                .size(size::BODY)
                .font(SANS)
                .color(c.text_muted)
                .width(220)
                .align_x(Horizontal::Center),
        )
        .width(view_w)
        .height(STRIP_HEIGHT)
        .center_x(view_w)
        .center_y(STRIP_HEIGHT)
        .into()
    } else {
        let mut strips_row = row![].spacing(4).height(STRIP_HEIGHT);
        for s in &list {
            strips_row = strips_row.push(strip_view(state, graph, c, s));
        }
        mouse_area(hclip(strips_row, scroll, view_w, STRIP_HEIGHT)).on_scroll(|d| m(MixerMsg::Wheel(d))).into()
    };
    let mut col = column![header, container(strip_area).padding(Padding { left: 8.0, right: 8.0, ..Padding::ZERO })];
    if bar_visible {
        let size_frac = if content > 0.0 { view_w / content } else { 1.0 };
        let pos = if content > 0.0 { scroll / content } else { 0.0 };
        col = col
            .push(space().height(10))
            .push(
                container(scroll_bar(c, true, size_frac, pos, |p| m(MixerMsg::Bar(p))))
                    .padding(Padding { left: 8.0, right: 8.0, ..Padding::ZERO }),
            )
            .push(space().height(4));
    } else {
        col = col.push(space().height(14));
    }
    let panel = container(col).width(width).style(move |_| container::Style {
        background: Some(c.bg_panel.into()),
        border: Border { color: c.border_strong, width: 1.0, radius: radius::CONTROL.into() },
        ..container::Style::default()
    });
    opaque(mouse_area(panel).on_scroll(|_| m(MixerMsg::Swallow)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u32, kind: &str, name: &str) -> NodeData {
        NodeData { id, kind: kind.into(), name: name.into(), ready: true, volume: Some(0.5), ..NodeData::default() }
    }

    #[test]
    fn strips_group_by_kind_then_name() {
        let nodes = vec![
            node(1, "Plugin", "b"),
            node(2, "Sink", "zeta"),
            node(3, "Sink", "Alpha"),
            node(4, "StreamOutput", "app"),
            NodeData { id: 5, kind: "Sink".into(), ready: true, ..NodeData::default() },
        ];
        let ids: Vec<u32> = strip_nodes(&nodes, |_| false, |n| n.name.clone()).iter().map(|n| n.id).collect();
        assert_eq!(ids, vec![3, 2, 4, 1]);
    }

    #[test]
    fn paired_nodes_fold_into_their_partner() {
        let mut sink = node(1, "Sink", "Chain In");
        sink.out_node_id = Some(2);
        let out = node(2, "Source", "Chain Out");
        let nodes = vec![sink.clone(), out.clone()];
        let ids: Vec<u32> = strip_nodes(&nodes, |_| false, |n| n.name.clone()).iter().map(|n| n.id).collect();
        assert_eq!(ids, vec![1]);
        let faders = faders_for(&sink, |id| nodes.iter().find(|n| n.id == id));
        assert_eq!(faders.iter().map(|f| (f.id, f.tag)).collect::<Vec<_>>(), vec![(1, "IN"), (2, "OUT")]);
        let mut src = node(7, "Source", "x");
        src.out_node_id = Some(2);
        src.hw_volume = Some(0.3);
        let faders = faders_for(&src, |id| nodes.iter().find(|n| n.id == id));
        assert_eq!(
            faders.iter().map(|f| (f.id, f.tag, f.kind)).collect::<Vec<_>>(),
            vec![(2, "IN", VolKind::Pw), (7, "OUT", VolKind::Pw), (7, "HW", VolKind::Hw)]
        );
    }

    #[test]
    fn wheel_notches_accumulate_and_reset_on_reversal() {
        let mut rest = 0.0;
        assert_eq!(notches(&mut rest, 60.0), 0);
        assert_eq!(notches(&mut rest, 60.0), 1);
        assert_eq!(rest, 0.0);
        assert_eq!(notches(&mut rest, 100.0), 0);
        assert_eq!(notches(&mut rest, -240.0), -2);
    }

    #[test]
    fn value_formatting_rounds_like_the_labels() {
        assert_eq!(js_round_percent(0.125), 13);
        assert_eq!(hw_db_text(-120.0), "-\u{221e}");
        assert_eq!(hw_db_text(-6.25), "-6.2");
        assert_eq!(strip_width(2, true), 16.0 + 6.0 + 72.0 + 9.0);
        assert_eq!(locale_cmp("alpha", "Beta"), Ordering::Less);
    }
}

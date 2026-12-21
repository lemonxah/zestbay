use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, mouse_area, opaque, pin, row, space, stack, svg, text};
use iced::{Border, Color, Length, Padding};
use crate::gui::Element;

use super::controls::scroll_bar;
use super::{mixer, Hover, Msg, State};
use crate::gui::glyphs;
use crate::gui::graph::GraphView;
use crate::gui::graph::types::NodeData;
use crate::gui::screen::{Cx, Vcx};
use crate::gui::theme::{blend, dim, radius, size, Colors};
use crate::gui::widgets::{self, MONO, SANS};

const HIDDEN_NAME_WIDTH: f32 = 220.0;

#[derive(Debug, Clone)]
pub enum ToolMsg {
    AutoLayout,
    Unhide(String),
    Swallow,
    Help,
    ToggleMixer,
    Crumb(String),
    Reveal(u32),
    Scroll(bool, f32),
    ScrollPressed(bool, bool),
}

pub(super) fn update(state: &mut State, msg: ToolMsg, graph: &mut GraphView, cx: &mut Cx) {
    match msg {
        ToolMsg::AutoLayout => {
            let all = graph.shift_held;
            graph.auto_layout(all, cx);
        }
        ToolMsg::Unhide(key) => cx.ctl().desk(move |desk, _| desk.unhide(&key)),
        ToolMsg::Swallow => {}
        ToolMsg::Help => graph.show_shortcuts = true,
        ToolMsg::ToggleMixer => {
            graph.toggle_mixer();
            state.clear_mixer_hover();
        }
        ToolMsg::Crumb(id) => graph.goto_subgraph(&id, cx),
        ToolMsg::Reveal(id) => graph.reveal_node(id),
        ToolMsg::Scroll(horizontal, pos) => {
            let pressed = if horizontal { graph.h_scroll.pressed } else { graph.v_scroll.pressed };
            if pressed {
                graph.set_scroll_position(horizontal, pos);
            }
        }
        ToolMsg::ScrollPressed(horizontal, pressed) => graph.set_scroll_pressed(horizontal, pressed),
    }
}

fn t(msg: ToolMsg) -> Msg {
    Msg::Tool(msg)
}

fn cell_style(c: Colors, round: f32, idle: Option<Color>, hover: Option<Color>) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match status {
            button::Status::Pressed => Some(c.border_strong.into()),
            button::Status::Hovered => hover.map(Into::into),
            _ => idle.map(Into::into),
        },
        border: Border { radius: round.into(), ..Border::default() },
        ..button::Style::default()
    }
}

fn framed<'a>(content: impl Into<Element<'a, Msg>>, w: f32, h: f32, round: f32, bg: Color, border: Color) -> Element<'a, Msg> {
    container(content)
        .width(w)
        .height(h)
        .center_x(w)
        .center_y(h)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border { color: border, width: 1.0, radius: round.into() },
            ..container::Style::default()
        })
        .into()
}

fn hoverable<'a>(content: impl Into<Element<'a, Msg>>, key: Hover) -> Element<'a, Msg> {
    mouse_area(content).on_enter(Msg::Hover(key)).on_exit(Msg::Unhover(key)).into()
}

fn auto_layout_button<'a>(state: &State, c: Colors) -> Element<'a, Msg> {
    let hovered = state.hover.contains(&Hover::AutoLayout);
    let cell = button(container(widgets::icon("autoLayout", 18.0, if hovered { c.text_primary } else { c.text_icon })).center(28))
        .padding(0)
        .width(28)
        .height(28)
        .style(cell_style(c, radius::SMALL, None, Some(c.hover_overlay)))
        .on_press(t(ToolMsg::AutoLayout));
    let cell = widgets::with_tooltip(
        c,
        hoverable(cell, Hover::AutoLayout),
        "Auto layout (L). Pinned nodes stay put; Shift+click (Shift+L) lays them out too.",
    );
    framed(cell, 34.0, 34.0, radius::CONTROL, c.bg_panel, c.border_strong)
}

fn hidden_badge<'a>(c: Colors, count: usize, open: bool) -> Element<'a, Msg> {
    let label = if count > 99 { "99+".to_string() } else { count.to_string() };
    let number = container(text(label).size(9).font(widgets::sans(widgets::SEMIBOLD)).color(c.bg_panel))
        .padding(Padding::from([0.0, 4.0]))
        .height(13)
        .center_y(13)
        .style(move |_| container::Style {
            background: Some(c.bypass.into()),
            border: Border { radius: 6.5.into(), ..Border::default() },
            ..container::Style::default()
        });
    let number = container(number)
        .width(34)
        .height(34)
        .align_x(Horizontal::Right)
        .align_y(Vertical::Top)
        .padding(Padding { top: 2.0, right: 2.0, ..Padding::ZERO });
    let border = if open { c.bypass } else { c.border_strong };
    let sign = framed(widgets::icon("warning", 18.0, c.bypass), 34.0, 34.0, radius::CONTROL, c.bg_panel, border);
    opaque(stack![sign, number])
}

fn hidden_list<'a>(graph: &GraphView, c: Colors, cards: &[&NodeData]) -> Element<'a, Msg> {
    let mut rows = column![].spacing(2);
    for n in cards {
        let look = graph.node_category(n);
        let name = widgets::elide(&graph.node_title(n), SANS, size::BODY, HIDDEN_NAME_WIDTH);
        let name = text(name).size(size::BODY).font(SANS).color(c.text_primary).wrapping(text::Wrapping::None);
        let show = widgets::icon_button(c, "eyeOff")
            .flat()
            .height(26.0)
            .on_press(t(ToolMsg::Unhide(n.key().to_string())))
            .tooltip("Show this node again");
        rows = rows.push(
            row![widgets::icon(look.glyph, 14.0, look.color), container(name).width(HIDDEN_NAME_WIDTH), show]
                .spacing(8)
                .align_y(Vertical::Center),
        );
    }
    let heading = text("Hidden nodes").size(size::BODY).font(widgets::sans(widgets::SEMIBOLD)).color(c.text_primary);
    let room = (graph.height() - 130.0).clamp(60.0, 320.0);
    let panel = container(column![heading, container(widgets::scroll(c, rows)).max_height(room)].spacing(8))
        .padding(Padding { top: 10.0, right: 8.0, bottom: 8.0, left: 12.0 })
        .style(move |_| container::Style {
            background: Some(c.bg_panel.into()),
            border: Border { color: c.border_strong, width: 1.0, radius: radius::CONTROL.into() },
            ..container::Style::default()
        });
    opaque(mouse_area(panel).on_scroll(|_| t(ToolMsg::Swallow)))
}

fn hidden_nodes<'a>(state: &State, graph: &GraphView, c: Colors) -> Element<'a, Msg> {
    let cards = graph.hidden_cards();
    let open = state.hover.contains(&Hover::Hidden);
    let mut content = column![].align_x(Horizontal::Right);
    if !cards.is_empty() {
        content = content.push(hidden_badge(c, cards.len(), open));
        if open {
            content = content.push(space().height(6)).push(hidden_list(graph, c, &cards));
        }
    }
    hoverable(content, Hover::Hidden)
}

fn help_button<'a>(state: &State, c: Colors) -> Element<'a, Msg> {
    let hovered = state.hover.contains(&Hover::Help);
    let label = text("?")
        .size(13)
        .font(widgets::mono(widgets::MEDIUM))
        .color(if hovered { c.text_primary } else { c.text_muted });
    let cell = button(container(label).center(28))
        .padding(0)
        .width(28)
        .height(28)
        .style(cell_style(c, 14.0, None, Some(c.hover_overlay)))
        .on_press(t(ToolMsg::Help));
    let cell = widgets::with_tooltip(c, hoverable(cell, Hover::Help), "Keyboard shortcuts (? or F1)");
    framed(cell, 28.0, 28.0, 14.0, c.bg_panel, c.border_strong)
}

fn mixer_button<'a>(state: &State, graph: &GraphView, c: Colors) -> Element<'a, Msg> {
    let open = graph.mixer_open;
    let hovered = state.hover.contains(&Hover::Mixer);
    let color = if open {
        c.accent
    } else if hovered {
        c.text_primary
    } else {
        c.text_muted
    };
    let cell = button(container(widgets::icon("mixer", 14.0, color)).center(28))
        .padding(0)
        .width(28)
        .height(28)
        .style(cell_style(c, 14.0, None, if open { None } else { Some(c.hover_overlay) }))
        .on_press(t(ToolMsg::ToggleMixer));
    let cell = widgets::with_tooltip(
        c,
        hoverable(cell, Hover::Mixer),
        if open { "Hide volume mixer" } else { "Volume mixer" },
    );
    let (bg, border) = if open { (c.accent_faint, c.accent_ring) } else { (c.bg_panel, c.border_strong) };
    framed(cell, 28.0, 28.0, 14.0, bg, border)
}

fn breadcrumb<'a>(graph: &'a GraphView, c: Colors) -> Element<'a, Msg> {
    let path = &graph.subgraph_path;
    let home_tip = if path.len() > 1 { "Back to the main graph" } else { "Back to the main graph (Esc)" };
    let chevron = || widgets::icon("chevronRight", 10.0, c.text_muted);
    let mut crumbs = row![widgets::button(c, "Main").subtle().compact().on_press(t(ToolMsg::Crumb(String::new()))).tooltip(home_tip)]
        .spacing(4)
        .align_y(Vertical::Center);
    let levels = path.len().saturating_sub(1);
    for (i, level) in path.iter().take(levels).enumerate() {
        let esc = if i + 2 == path.len() { " (Esc)" } else { "" };
        crumbs = crumbs.push(chevron()).push(
            widgets::button(c, level.name.clone())
                .subtle()
                .compact()
                .on_press(t(ToolMsg::Crumb(level.id.clone())))
                .tooltip(format!("Back to \u{201c}{}\u{201d}{esc}", level.name)),
        );
    }
    crumbs = crumbs
        .push(chevron())
        .push(widgets::icon("subgraph", 14.0, c.cat_subgraph))
        .push(
            container(
                text(graph.current_subgraph_name.clone())
                    .size(size::BODY)
                    .font(widgets::sans(widgets::SEMIBOLD))
                    .color(c.text_primary)
                    .wrapping(text::Wrapping::None),
            )
            .padding(Padding { right: 6.0, ..Padding::ZERO }),
        );
    container(crumbs)
        .padding(Padding { left: 4.0, right: 8.0, ..Padding::ZERO })
        .height(34)
        .center_y(34)
        .style(move |_| container::Style {
            background: Some(c.bg_panel.into()),
            border: Border { color: c.border_strong, width: 1.0, radius: radius::CONTROL.into() },
            ..container::Style::default()
        })
        .into()
}

pub fn marker_width(name: &str) -> (String, f32) {
    let font = widgets::sans(widgets::MEDIUM);
    let label = widgets::elide(&format!("New: {name}"), font, 11.0, 180.0);
    let w = widgets::text_width(&label, font, 11.0).min(180.0).ceil();
    (label, 12.0 + 6.0 + w + 20.0)
}

pub fn clamp_marker(center: f32, extent: f32, size: f32) -> f32 {
    (center - size / 2.0).min(extent - size - 8.0).max(8.0)
}

fn edge_markers<'a>(graph: &'a GraphView, c: Colors) -> Option<Element<'a, Msg>> {
    if graph.edge_markers.is_empty() {
        return None;
    }
    let mut layers = stack![].width(Length::Fill).height(Length::Fill);
    for m in &graph.edge_markers {
        let (label, w) = marker_width(&m.name);
        let h = 26.0;
        let x = clamp_marker(m.x, graph.width(), w);
        let y = clamp_marker(m.y, graph.height(), h);
        let arrow: Element<'a, Msg> = match glyphs::turned_handle("arrow", m.angle.round() as i32) {
            Some(handle) => svg(handle)
                .width(12)
                .height(12)
                .style(move |_, _| svg::Style { color: Some(c.accent) })
                .into(),
            None => space().width(12).height(12).into(),
        };
        let content = row![
            arrow,
            text(label).size(11).font(widgets::sans(widgets::MEDIUM)).color(c.text_primary).wrapping(text::Wrapping::None),
        ]
        .spacing(6)
        .align_y(Vertical::Center);
        let chip = button(container(content).center_x(w).center_y(h))
            .padding(0)
            .width(w)
            .height(h)
            .style(move |_, status| {
                let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(blend(c.bg_panel, if hot { c.accent_ring } else { c.accent_faint }).into()),
                    border: Border { color: c.accent_ring, width: 1.0, radius: (h / 2.0).into() },
                    ..button::Style::default()
                }
            })
            .on_press(t(ToolMsg::Reveal(m.id)));
        let chip = mouse_area(chip).interaction(iced::mouse::Interaction::Pointer);
        layers = layers.push(pin(chip).x(x).y(y));
    }
    Some(layers.into())
}

fn hint_text<'a>(c: Colors, content: &str, on: bool) -> Element<'a, Msg> {
    text(content.to_string())
        .size(11)
        .font(if on { widgets::sans(widgets::SEMIBOLD) } else { SANS })
        .color(if on { c.accent } else { c.text_muted })
        .into()
}

fn hint_key<'a>(c: Colors, key: &str, on: bool) -> Element<'a, Msg> {
    let border = if on { c.accent } else { c.border_strong };
    container(text(key.to_string()).size(10).font(MONO).color(if on { c.accent } else { c.text_icon }))
        .padding(Padding { left: 6.0, right: 6.0, ..Padding::ZERO })
        .height(18)
        .center_y(18)
        .style(move |_| container::Style {
            border: Border { color: border, width: 1.0, radius: radius::TAG.into() },
            ..container::Style::default()
        })
        .into()
}

fn hint_dot<'a>(c: Colors) -> Element<'a, Msg> {
    container(text("\u{00b7}").size(11).font(SANS).color(c.text_disabled))
        .padding(Padding { left: 4.0, right: 4.0, ..Padding::ZERO })
        .into()
}

pub fn hint_parts(override_state: &str, drag_action: &str, wheel_mode: &str, space_held: bool) -> Vec<(&'static str, String, bool)> {
    let active = !override_state.is_empty();
    if active {
        let verb = if override_state == "pan" { "Panning \u{2014} release" } else { "Selecting \u{2014} release" };
        return vec![
            ("text", verb.into(), true),
            ("key", if space_held { "Space".into() } else { "Shift".into() }, true),
            ("text", "to stop".into(), true),
        ];
    }
    let drag_selects = drag_action == "select";
    vec![
        ("key", "Shift".into(), false),
        ("text", if drag_selects { "drag to pan".into() } else { "drag to select".into() }, false),
        ("dot", String::new(), false),
        ("key", "Space".into(), false),
        ("text", "pan".into(), false),
        ("dot", String::new(), false),
        ("key", "Ctrl".into(), false),
        ("text", if wheel_mode == "pan" { "scroll to zoom".into() } else { "scroll to pan".into() }, false),
    ]
}

fn override_hint<'a>(graph: &GraphView, c: Colors) -> Element<'a, Msg> {
    let state = graph.override_state();
    let active = !state.is_empty();
    let action = if active { state } else { "select" };
    let grab = action == "pan" || (!active && graph.drag_action == "select");
    let mut line = row![widgets::icon(if grab { "grab" } else { "select" }, 14.0, if active { c.accent } else { c.text_muted })]
        .spacing(6)
        .align_y(Vertical::Center);
    for (kind, content, on) in hint_parts(state, &graph.drag_action, &graph.wheel_mode, graph.space_held) {
        line = line.push(match kind {
            "key" => hint_key(c, &content, on),
            "dot" => hint_dot(c),
            _ => hint_text(c, &content, on),
        });
    }
    let bg = if active { blend(c.bg_panel, c.accent_faint) } else { c.bg_panel };
    let border = if active { c.accent_ring } else { c.border_strong };
    container(line)
        .padding(Padding { left: 11.0, right: 11.0, ..Padding::ZERO })
        .height(28)
        .center_y(28)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border { color: border, width: 1.0, radius: radius::CONTROL.into() },
            ..container::Style::default()
        })
        .into()
}

pub(super) fn view<'a>(state: &'a State, graph: &'a GraphView, vcx: &Vcx<'a>) -> Element<'a, Msg> {
    let c = vcx.colors;
    let hbar = graph.h_scroll.size < 1.0;
    let vbar = graph.v_scroll.size < 1.0;
    let bar_room = dim::SCROLL_BAR_WIDTH;
    let mut layers = stack![].width(Length::Fill).height(Length::Fill);
    layers = layers.push(
        container(row![hidden_nodes(state, graph, c), auto_layout_button(state, c)].spacing(8))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Right)
            .align_y(Vertical::Top)
            .padding(Padding { top: 12.0, right: 12.0 + bar_room, ..Padding::ZERO }),
    );
    let buttons = row![mixer_button(state, graph, c), help_button(state, c)].spacing(8).align_y(Vertical::Center);
    let mut corner = column![].align_x(Horizontal::Right);
    if graph.mixer_open {
        corner = corner.push(mixer::view(state, graph, c)).push(space().height(8));
    }
    corner = corner.push(buttons);
    layers = layers.push(
        container(corner)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Right)
            .align_y(Vertical::Bottom)
            .padding(Padding { bottom: 12.0 + bar_room, right: 12.0 + bar_room, ..Padding::ZERO }),
    );
    if !graph.current_subgraph.is_empty() {
        layers = layers.push(
            container(breadcrumb(graph, c))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Left)
                .align_y(Vertical::Top)
                .padding(Padding { top: 12.0, left: 12.0, ..Padding::ZERO }),
        );
    }
    if let Some(markers) = edge_markers(graph, c) {
        layers = layers.push(markers);
    }
    layers = layers.push(
        container(override_hint(graph, c))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Bottom)
            .padding(Padding { bottom: 18.0, ..Padding::ZERO }),
    );
    if hbar {
        let bar = scroll_bar(c, true, graph.h_scroll.size, graph.h_scroll.position, |p| t(ToolMsg::Scroll(true, p)))
            .on_press(|p| t(ToolMsg::ScrollPressed(true, p)));
        layers = layers.push(
            container(container(bar).width(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(Vertical::Bottom)
                .padding(Padding { right: bar_room, ..Padding::ZERO }),
        );
    }
    if vbar {
        let bar = scroll_bar(c, false, graph.v_scroll.size, graph.v_scroll.position, |p| t(ToolMsg::Scroll(false, p)))
            .on_press(|p| t(ToolMsg::ScrollPressed(false, p)));
        layers = layers.push(
            container(container(bar).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Right)
                .padding(Padding { bottom: bar_room, ..Padding::ZERO }),
        );
    }
    layers.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_stay_eight_pixels_inside() {
        assert_eq!(clamp_marker(0.0, 400.0, 100.0), 8.0);
        assert_eq!(clamp_marker(400.0, 400.0, 100.0), 292.0);
        assert_eq!(clamp_marker(200.0, 400.0, 100.0), 150.0);
    }

    #[test]
    fn hint_reflects_modes() {
        let idle = hint_parts("", "pan", "zoom", false);
        assert_eq!(idle[1].1, "drag to select");
        assert_eq!(idle[7].1, "scroll to pan");
        let idle = hint_parts("", "select", "pan", false);
        assert_eq!(idle[1].1, "drag to pan");
        assert_eq!(idle[7].1, "scroll to zoom");
        let active = hint_parts("pan", "pan", "zoom", true);
        assert_eq!(active[0].1, "Panning \u{2014} release");
        assert_eq!(active[1].1, "Space");
        assert!(active.iter().all(|p| p.2));
    }
}

use std::time::{Duration, Instant};

use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::graphics::mesh::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::keyboard::{self, key::Named, Key};
use crate::gui::Frame;
use iced::widget::{container, stack, text};
use iced::{Border, Color, Event, Length, Padding, Point, Rectangle, Size, Vector};
use crate::gui::Element;

use super::flow::FlowStyle;
use super::meters::{MeterClock, meter_every};
use super::paint::{fade, tip_size, GRID_DOT, TIP_SIZE};
use super::pen::{Ink, Pen};
use super::redraw::{Cause, Part};
use super::types::NodeData;
use super::{GraphEvent, GraphView, Tip};
use crate::gui::theme::{radius, size};
use crate::gui::widgets;

const EVERYWHERE: Rectangle = Rectangle { x: -100_000.0, y: -100_000.0, width: 200_000.0, height: 200_000.0 };
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const DOUBLE_CLICK_SLOP: f32 = 5.0;

#[derive(Default)]
struct State {
    bounds: Option<Rectangle>,
    software: Option<bool>,
    pressed: u8,
    inside: bool,
    last_click: Option<(Instant, Point, mouse::Button)>,
    last_pos: Option<Point>,
    flow_at: Option<Instant>,
    meters: MeterClock,
}

impl State {
    fn pointer(&self, bounds: Rectangle) -> Option<Point> {
        self.last_pos.map(|p| Point::new(p.x - bounds.x, p.y - bounds.y))
    }
}

pub struct Canvas<'a> {
    graph: &'a GraphView,
    now: Instant,
    frame_every: Duration,
    outdated: bool,
}

fn heat_color(heat: f32) -> Color {
    Color::from_rgb(1.0, 0.75 * (1.0 - heat), 0.1)
}

fn relative(cursor: mouse::Cursor, bounds: Rectangle) -> Option<Point> {
    cursor.position().map(|p| Point::new(p.x - bounds.x, p.y - bounds.y))
}

impl<Message: Clone + 'static> Widget<Message, iced::Theme, crate::gui::Renderer> for Canvas<'_>
where
    Message: From<GraphEvent>,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &crate::gui::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.width(Length::Fill).height(Length::Fill).max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &crate::gui::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        if state.bounds != Some(bounds) {
            state.bounds = Some(bounds);
            shell.publish(Message::from(GraphEvent::Bounds(bounds)));
        }
        let software = crate::renderer::is_software(renderer);
        if state.software.replace(software) != Some(software) {
            shell.publish(Message::from(GraphEvent::DrawnBy { software }));
        }
        self.outdated |= matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::ButtonReleased(_) | mouse::Event::WheelScrolled { .. })
                | Event::Keyboard(_)
                | Event::Window(iced::window::Event::Unfocused)
        );
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                let Some(now_at) = cursor.position_in(bounds) else {
                    return;
                };
                let pos = state.pointer(bounds).unwrap_or(now_at);
                state.pressed = state.pressed.saturating_add(1);
                let now = Instant::now();
                let double = state.last_click.is_some_and(|(t, p, b)| {
                    b == *button
                        && now.duration_since(t) <= DOUBLE_CLICK
                        && (p.x - pos.x).abs() <= DOUBLE_CLICK_SLOP
                        && (p.y - pos.y).abs() <= DOUBLE_CLICK_SLOP
                });
                if double {
                    state.last_click = None;
                    shell.publish(Message::from(GraphEvent::DoubleClicked(*button, pos)));
                } else {
                    state.last_click = Some((now, pos, *button));
                    shell.publish(Message::from(GraphEvent::Pressed(*button, pos)));
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(button)) => {
                if state.pressed == 0 {
                    return;
                }
                state.pressed -= 1;
                if let Some(pos) = state.pointer(bounds).or(relative(cursor, bounds)) {
                    shell.publish(Message::from(GraphEvent::Released(*button, pos)));
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let pos = Point::new(position.x - bounds.x, position.y - bounds.y);
                state.last_pos = Some(*position);
                let over = cursor.is_over(bounds);
                if over || state.pressed > 0 {
                    if self.outdated || state.pressed > 0 || !state.inside || self.graph.move_matters(pos) {
                        self.outdated = true;
                        shell.publish(Message::from(GraphEvent::Moved(pos)));
                    }
                } else if state.inside {
                    self.outdated = true;
                    shell.publish(Message::from(GraphEvent::Exited));
                }
                state.inside = over;
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                if state.inside && state.pressed == 0 {
                    shell.publish(Message::from(GraphEvent::Exited));
                }
                state.inside = false;
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if let Some(now_at) = cursor.position_in(bounds) {
                    let pos = state.pointer(bounds).unwrap_or(now_at);
                    shell.publish(Message::from(GraphEvent::Wheel(*delta, pos)));
                    shell.capture_event();
                }
            }
            Event::Window(iced::window::Event::RedrawRequested(at)) => {
                if state.flow_at.take_if(|due| *due <= *at).is_some() {
                    self.graph.redraws.asked(Cause::Flow, *at);
                }
                state.flow_at = self.graph.flow_runs_alone(*at).then(|| *at + self.frame_every);
                let live = &self.graph.meter_levels;
                if !self.graph.meters_in_view() {
                    state.meters.stop(live);
                } else if state.meters.look(live, *at, meter_every(&self.graph.meter_speed), self.frame_every) {
                    self.graph.redraws.asked(Cause::Meters, *at);
                }
                for next in [state.flow_at, state.meters.due()].into_iter().flatten() {
                    shell.request_redraw_at(next);
                }
            }
            Event::Window(iced::window::Event::Unfocused) => {
                state.pressed = 0;
                shell.publish(Message::from(GraphEvent::FocusLost));
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                shell.publish(Message::from(GraphEvent::Modifiers(*m)));
            }
            Event::Keyboard(keyboard::Event::KeyReleased { key, .. }) => {
                if matches!(key, Key::Named(Named::Space) | Key::Named(Named::Shift)) {
                    shell.publish(Message::from(GraphEvent::KeyReleased(key.clone())));
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &crate::gui::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if cursor.is_over(layout.bounds()) || state.pressed > 0 {
            self.graph.cursor
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut crate::gui::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width < 1.0 || bounds.height < 1.0 {
            return;
        }
        let g = self.graph;
        let origin = Vector::new(bounds.x, bounds.y);
        let size = bounds.size();
        let now = self.now;
        let scale = match renderer {
            crate::gui::Renderer::Secondary(cpu) => {
                cpu.slides(bounds, Point::new(g.pan_x, g.pan_y), g.zoom);
                Some(cpu.scale())
            }
            crate::gui::Renderer::Primary(_) => None,
        };
        let on_cpu = scale.is_some();
        g.cache_for(on_cpu, scale);
        let drawn_at = Instant::now();
        g.redraws.frame(on_cpu, drawn_at);
        let view = origin + Vector::new(g.pan_x, g.pan_y);
        let draw_ink = |r: &mut crate::gui::Renderer, ink: &Ink, node: &NodeData| {
            let place = g.node_place(node.id);
            let Some(area) = g.node_screen_bounds(node).map(|area| whole_pixels(area - place)) else {
                return;
            };
            let geometry = ink.shapes.draw_with_bounds(r, area, |f| {
                let mut words = ink.words.borrow_mut();
                words.clear();
                let words = on_cpu.then_some(&mut *words);
                let corner = g.node_positions.get(&node.id).copied().unwrap_or(Point::ORIGIN);
                g.redraws.changed(Part::Node(node.id), drawn_at);
                g.draw_node(&mut Pen { frame: f, words, corner, zoom: g.zoom }, node, now);
            });
            r.with_translation(origin + place, |r| {
                r.draw_geometry(geometry);
                ink.words.borrow().iter().for_each(|word| word.write(r));
            });
        };
        let draw_nodes = |r: &mut crate::gui::Renderer, nodes: &[&NodeData]| {
            for node in nodes {
                if g.node_pulsing(node.id, now) {
                    draw_ink(r, &Ink::default(), node);
                } else {
                    g.with_node_cache(node.id, |ink| draw_ink(r, ink, node));
                }
            }
        };
        let layers = g.node_layers();
        let (bottom, raised) = layers.split_first().map_or((&[][..], &[][..]), |(b, r)| (b.as_slice(), r));
        renderer.with_layer(bounds, |r| {
            r.fill_quad(renderer::Quad { bounds, ..renderer::Quad::default() }, g.colors.bg_canvas);
            let step = g.grid_step();
            if let crate::gui::Renderer::Secondary(cpu) = r {
                cpu.draw_dots(bounds, Point::ORIGIN + view, step, GRID_DOT, g.colors.grid_dot);
            } else {
                let phase = Vector::new(g.pan_x.rem_euclid(step) - step, g.pan_y.rem_euclid(step) - step);
                let room = Size::new(size.width + step, size.height + step);
                let dots = g.with_grid_cache(|cache| cache.draw(r, room, |f| g.draw_grid(f)));
                r.with_translation(origin + phase, |r| r.draw_geometry(dots));
            }
            let wires = g.with_base_cache(|cache| {
                cache.draw_with_bounds(r, EVERYWHERE, |f| {
                    g.redraws.changed(Part::Wires, drawn_at);
                    g.draw_base(f);
                })
            });
            r.with_translation(view, |r| r.draw_geometry(wires));
            if !g.flow_paths.is_empty() {
                g.redraws.changed(Part::Flow, drawn_at);
                r.with_translation(origin, |r| {
                    if g.flow_style == FlowStyle::Dots || on_cpu {
                        let mut f = Frame::new(r, size);
                        g.draw_flow_dots(&mut f, drawn_at);
                        r.draw_geometry(f.into_geometry());
                    } else if let Some(mesh) = g.flow_mesh(size, drawn_at) {
                        r.draw_mesh(mesh);
                    }
                });
            }
            draw_nodes(r, bottom);
        });
        for nodes in raised {
            renderer.with_layer(bounds, |r| draw_nodes(r, nodes));
        }
        if g.has_overlay() {
            renderer.with_layer(bounds, |r| {
                r.with_translation(origin, |r| {
                    let mut f = Frame::new(r, size);
                    g.draw_overlay(&mut f);
                    r.draw_geometry(f.into_geometry());
                });
            });
        }
        let bars = g.meter_bars();
        if !bars.is_empty() {
            g.redraws.changed(Part::Meters, drawn_at);
            renderer.with_layer(bounds, |r| {
                for bar in bars {
                    r.fill_quad(
                        renderer::Quad {
                            bounds: bar.bounds + origin,
                            border: Border { radius: bar.radius.into(), ..Border::default() },
                            snap: false,
                            ..renderer::Quad::default()
                        },
                        bar.color,
                    );
                }
            });
        }
        if g.redraws.on() {
            renderer.with_layer(bounds, |r| {
                for (part, area, heat) in g.hotspots(size, drawn_at) {
                    let color = heat_color(heat);
                    let fill = if part == Part::Wires { 0.9 } else { 0.08 + 0.3 * heat };
                    let outlined = matches!(part, Part::Node(_));
                    r.fill_quad(
                        renderer::Quad {
                            bounds: area + origin,
                            border: Border {
                                color,
                                width: if outlined { 2.0 } else { 0.0 },
                                radius: if outlined { radius::CONTROL } else { 2.0 }.into(),
                            },
                            ..renderer::Quad::default()
                        },
                        Color { a: fill, ..color },
                    );
                }
            });
        }
    }
}

fn whole_pixels(r: Rectangle) -> Rectangle {
    let (x, y) = (r.x.floor(), r.y.floor());
    Rectangle { x, y, width: (r.x + r.width).ceil() - x, height: (r.y + r.height).ceil() - y }
}

impl<'a, Message> From<Canvas<'a>> for Element<'a, Message>
where
    Message: Clone + From<GraphEvent> + 'static,
{
    fn from(canvas: Canvas<'a>) -> Self {
        Element::new(canvas)
    }
}

fn tooltip_box<'a, Message: 'a>(graph: &GraphView, content: &str, alpha: f32) -> Element<'a, Message> {
    let c = graph.colors;
    container(text(content.to_string()).size(TIP_SIZE).font(widgets::SANS).color(fade(c.text_primary, alpha)))
        .padding(Padding { top: 8.0, bottom: 8.0, left: 10.0, right: 10.0 })
        .style(move |_| container::Style {
            background: Some(fade(c.bg_tooltip, alpha).into()),
            border: Border { color: fade(c.border_strong, alpha), width: 1.0, radius: radius::CONTROL.into() },
            ..container::Style::default()
        })
        .into()
}

fn at<'a, Message: 'a>(content: Element<'a, Message>, x: f32, y: f32) -> Element<'a, Message> {
    container(content)
        .padding(Padding { top: y.max(0.0), left: x.max(0.0), right: 0.0, bottom: 0.0 })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn tip_layer<'a, Message: 'a>(graph: &GraphView, tip: &Tip, now: Instant) -> Option<Element<'a, Message>> {
    if tip.since > now || tip.text.is_empty() {
        return None;
    }
    Some(at(tooltip_box(graph, &tip.text, 1.0), tip.at.x, tip.at.y))
}

pub fn view<'a, Message>(graph: &'a GraphView, now: Instant, frame_every: Duration) -> Element<'a, Message>
where
    Message: Clone + From<GraphEvent> + 'static,
{
    let mut layers: Vec<Element<'a, Message>> = vec![Canvas { graph, now, frame_every, outdated: false }.into()];
    let toast_alpha = graph.toast_alpha(now);
    if let Some(toast) = &graph.toast
        && toast_alpha > 0.0
    {
        let c = graph.colors;
        let max_text = (graph.width() - 64.0).max(40.0);
        let body = text(toast.text.clone())
            .size(size::BODY)
            .font(widgets::SANS)
            .color(fade(c.text_primary, toast_alpha))
            .width(Length::Shrink);
        let text_w = widgets::text_width(&toast.text, widgets::SANS, size::BODY).min(max_text).ceil();
        let boxed = container(container(body).width(Length::Fixed(text_w + 1.0)))
            .padding(Padding { top: 8.0, bottom: 8.0, left: 16.0, right: 16.0 })
            .style(move |_| container::Style {
                background: Some(fade(c.bg_tooltip, toast_alpha).into()),
                border: Border { color: fade(c.border_strong, toast_alpha), width: 1.0, radius: radius::CONTROL.into() },
                ..container::Style::default()
            });
        layers.push(
            container(boxed)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Bottom)
                .padding(Padding { bottom: 56.0, top: 0.0, left: 16.0, right: 16.0 })
                .into(),
        );
    }
    if let Some(tip) = graph.pin_tip.as_ref().and_then(|t| tip_layer(graph, t, now)) {
        layers.push(tip);
    }
    if let Some(tip) = graph.name_tip.as_ref().and_then(|t| tip_layer(graph, t, now)) {
        layers.push(tip);
    }
    if graph.connect_from_port_id.is_some() && !graph.connect_blocking && graph.reach.sources.len() > 1 {
        let label = graph.connect_all_text();
        let (w, h) = tip_size(&label);
        let x = (graph.connect_mouse.x + 16.0).min(graph.width() - w - 8.0).max(8.0);
        let y = (graph.connect_mouse.y + 20.0).min(graph.height() - h - 8.0).max(8.0);
        layers.push(at(tooltip_box(graph, &label, 1.0), x, y));
    }
    stack(layers).width(Length::Fill).height(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use iced::advanced::clipboard;
    use iced::advanced::renderer::Headless;
    use iced_runtime::user_interface::{Cache, UserInterface};

    use super::*;
    use crate::gui::backend::landing::Landing;
    use crate::gui::screen::with_cx;
    use crate::gui::backend::desk::tests::{Bench, plugin};
    use crate::gui::backend::shown::Graph;
    use crate::gui::graph::types::{LinkData, PortData};
    use crate::gui::theme::Colors;

    const FLOW_EVERY: Duration = Duration::from_millis(33);
    const VIEW: Size = Size::new(860.0, 200.0);

    fn three_cards() -> GraphView {
        let mut g = GraphView::new(Colors::resolve("zest", true));
        g.bounds = Rectangle::with_size(VIEW);
        let mut graph = Graph::default();
        let names = ["A card with a name that is far too long to fit on it", "Middle", "Right"];
        for (i, name) in names.into_iter().enumerate() {
            let id = i as u32 + 1;
            graph.nodes.push(plugin(id, name, &format!("k{id}")));
            let port = |port: u32, direction: &str| PortData {
                id: id * 10 + port,
                name: format!("{direction} {port}"),
                direction: direction.into(),
                node_id: id,
                media_type: "Audio".into(),
                ..PortData::default()
            };
            graph.ports.insert(id, vec![port(0, "Input"), port(1, "Input"), port(5, "Output"), port(6, "Output")]);
        }
        for (id, from, to) in [(1, 1, 2), (2, 2, 3)] {
            let (output_port_id, input_port_id) = (from * 10 + 5, to * 10);
            graph.links.push(LinkData { id, output_node_id: from, output_port_id, input_node_id: to, input_port_id, active: Some(true) });
        }
        let mut backend = Bench::new();
        backend.show_graph(graph);
        backend.desk.node_positions.extend((0..3).map(|i| (i + 1, Point::new(20.0 + 290.0 * i as f32, 40.0))));
        backend.desk.pinned_nodes.clear();
        g.board = backend.desk.board;
        g.request_paint();
        g.prepare();
        g
    }

    fn picture(g: &GraphView, renderer: &mut crate::gui::Renderer, now: Instant) -> Vec<u8> {
        let mut ui = UserInterface::build(view::<GraphEvent>(g, now, FLOW_EVERY), VIEW, Cache::new(), renderer);
        let style = renderer::Style { text_color: Color::WHITE };
        ui.draw(renderer, &iced::Theme::Dark, &style, mouse::Cursor::Unavailable);
        drop(ui);
        renderer.screenshot(Size::new(VIEW.width as u32, VIEW.height as u32), 1.0, Color::BLACK)
    }

    #[test]
    fn hovering_redraws_only_what_it_touches_and_looks_like_a_full_redraw() {
        let mut g = three_cards();
        let mut renderer = software();
        let now = Instant::now();
        picture(&g, &mut renderer, now);
        let (mut cards, mut pins, mut buttons, mut wires) = (0, 0, 0, 0);
        let middle = |g: &GraphView, link: usize| {
            let (a, b) = (&g.port_positions[&g.links[link].output_port_id], &g.port_positions[&g.links[link].input_port_id]);
            g.to_screen((a.cx + b.cx) / 2.0, (a.cy + b.cy) / 2.0)
        };
        let spread = (0..VIEW.height as usize).step_by(31).flat_map(|y| (0..VIEW.width as usize).step_by(13).map(move |x| Point::new(x as f32, y as f32)));
        let points: Vec<Point> = [middle(&g, 0), middle(&g, 1)].into_iter().chain(spread).collect();
        for at in points {
            let wire = g.hovered_link_id;
            if !g.move_matters(at) {
                continue;
            }
            g.repaint_nodes([]);
            picture(&g, &mut renderer, now);
            g.update_hover(at.x, at.y);
            g.prepare();
            g.redraws.turn(true, Instant::now());
            picture(&g, &mut renderer, now);
            let redrawn = g.redraws.hot_parts(Instant::now());
            g.redraws.turn(false, now);
            let quick = picture(&g, &mut renderer, now);
            let drawn_cards = redrawn.iter().filter(|(part, _)| matches!(part, Part::Node(_))).count();
            let wire_changed = wire != g.hovered_link_id;
            assert!(drawn_cards <= 2 || wire_changed, "{drawn_cards} cards were redrawn at {at:?}");
            assert_eq!(redrawn.iter().any(|(part, _)| *part == Part::Wires), wire_changed, "at {at:?}");
            cards += usize::from(g.hovered_node_id.is_some());
            pins += usize::from(g.hovered_port_id.is_some());
            buttons += usize::from(g.hovered_button.is_some());
            wires += usize::from(g.hovered_link_id.is_some());
            let names = g.name_truncated.clone();
            g.request_paint();
            g.prepare();
            assert_eq!(names, g.name_truncated, "at {at:?}");
            assert!(quick == picture(&g, &mut renderer, now), "hovering at {at:?} left something stale");
        }
        assert!([cards, pins, buttons, wires].iter().all(|n| *n > 0), "{:?}", [cards, pins, buttons, wires]);
    }

    #[test]
    fn moving_the_view_draws_no_card_or_wire_again() {
        let mut g = three_cards();
        let mut renderer = software();
        let now = Instant::now();
        picture(&g, &mut renderer, now);
        g.redraws.turn(true, Instant::now());
        for step in 1..4 {
            g.pan_by(-7.0 * step as f32, 3.0);
            g.prepare();
            picture(&g, &mut renderer, now);
        }
        assert_eq!(g.redraws.hot_parts(Instant::now()), []);
        g.redraws.turn(false, now);
        let moved = picture(&g, &mut renderer, now);
        g.request_paint();
        g.prepare();
        assert!(moved == picture(&g, &mut renderer, now), "the moved view looks different from a fresh one");
    }

    #[test]
    fn dragging_a_card_draws_only_its_wires_again() {
        let mut g = three_cards();
        let mut renderer = software();
        let now = Instant::now();
        picture(&g, &mut renderer, now);
        g.redraws.turn(true, Instant::now());
        g.drag_node_id = Some(2);
        for step in 1..4 {
            let places = [(2, Point::new(9.0 * step as f32, 5.0))].into();
            with_cx(|cx| g.show_landing(Landing { places, ..Landing::default() }, cx));
            g.prepare();
            picture(&g, &mut renderer, now);
        }
        let redrawn: Vec<Part> = g.redraws.hot_parts(Instant::now()).into_iter().map(|(part, _)| part).collect();
        assert_eq!(redrawn, [Part::Wires]);
        g.redraws.turn(false, now);
        let moved = picture(&g, &mut renderer, now);
        g.request_paint();
        g.prepare();
        assert!(moved == picture(&g, &mut renderer, now), "the moved card looks different from a fresh one");
    }

    fn software() -> crate::gui::Renderer {
        let mut future = pin!(crate::gui::Renderer::new(widgets::SANS, 16.0.into(), Some("tiny-skia")));
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(Some(renderer)) => renderer,
            _ => panic!("the software renderer could not start"),
        }
    }

    #[test]
    fn mouse_moves_are_reported_only_while_the_canvas_may_have_changed() {
        let mut graph = GraphView::new(Colors::resolve("zest", true));
        graph.update_hover(100.0, 50.0);
        let mut renderer = software();
        let moved = |x, y| Event::Mouse(mouse::Event::CursorMoved { position: Point::new(x, y) });
        let mut cache = Cache::new();
        let mut reported = |events: &[Event]| {
            let mut messages: Vec<GraphEvent> = Vec::new();
            let mut ui =
                UserInterface::build(view(&graph, Instant::now(), FLOW_EVERY), Size::new(800.0, 600.0), std::mem::take(&mut cache), &mut renderer);
            let cursor = mouse::Cursor::Available(Point::new(300.0, 300.0));
            let _ = ui.update(events, cursor, &mut renderer, &mut clipboard::Null, &mut messages);
            cache = ui.into_cache();
            messages.iter().filter(|m| matches!(m, GraphEvent::Moved(_))).count()
        };
        assert_eq!(reported(&[moved(100.0, 50.0), moved(110.0, 50.0)]), 2);
        assert_eq!(reported(&[moved(120.0, 50.0), moved(130.0, 60.0)]), 0);
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        assert_eq!(reported(&[press, moved(140.0, 60.0)]), 1);
    }

    #[test]
    fn wheel_steps_handled_together_each_keep_their_own_mouse_position() {
        let graph = GraphView::new(Colors::resolve("zest", true));
        let mut renderer = software();
        let moved = |x, y| Event::Mouse(mouse::Event::CursorMoved { position: Point::new(x, y) });
        let step = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
        let wheel = Event::Mouse(mouse::Event::WheelScrolled { delta: step });
        let mut messages: Vec<GraphEvent> = Vec::new();
        let mut ui = UserInterface::build(view(&graph, Instant::now(), FLOW_EVERY), Size::new(800.0, 600.0), Cache::new(), &mut renderer);
        let _ = ui.update(
            &[moved(100.0, 50.0), wheel.clone(), moved(700.0, 400.0), wheel],
            mouse::Cursor::Available(Point::new(700.0, 400.0)),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        let at: Vec<Point> = messages
            .iter()
            .filter_map(|m| if let GraphEvent::Wheel(_, p) = m { Some(*p) } else { None })
            .collect();
        assert_eq!(at, [Point::new(100.0, 50.0), Point::new(700.0, 400.0)]);
    }
}

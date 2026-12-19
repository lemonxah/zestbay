use std::time::{Duration, Instant};

use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::graphics::mesh::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::keyboard::{self, key::Named, Key};
use iced::widget::canvas::Frame;
use iced::widget::{container, stack, text};
use iced::{Border, Element, Event, Length, Padding, Point, Rectangle, Size, Vector};

use super::flow::FlowStyle;
use super::paint::{fade, tip_size, TIP_SIZE};
use super::types::NodeData;
use super::{GraphEvent, GraphView, Tip};
use crate::gui::theme::{radius, size};
use crate::gui::widgets;

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const DOUBLE_CLICK_SLOP: f32 = 5.0;

#[derive(Default)]
struct State {
    bounds: Option<Rectangle>,
    pressed: u8,
    inside: bool,
    last_click: Option<(Instant, Point, mouse::Button)>,
    last_pos: Option<Point>,
}

impl State {
    fn pointer(&self, bounds: Rectangle) -> Option<Point> {
        self.last_pos.map(|p| Point::new(p.x - bounds.x, p.y - bounds.y))
    }
}

pub struct Canvas<'a> {
    graph: &'a GraphView,
    now: Instant,
    outdated: bool,
}

fn relative(cursor: mouse::Cursor, bounds: Rectangle) -> Option<Point> {
    cursor.position().map(|p| Point::new(p.x - bounds.x, p.y - bounds.y))
}

impl<Message: Clone + 'static> Widget<Message, iced::Theme, iced::Renderer> for Canvas<'_>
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

    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.width(Length::Fill).height(Length::Fill).max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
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
        _renderer: &iced::Renderer,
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
        renderer: &mut iced::Renderer,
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
        let on_cpu = matches!(renderer, iced::Renderer::Secondary(_));
        g.cache_for(on_cpu);
        let draw_nodes = |r: &mut iced::Renderer, nodes: &[&NodeData]| {
            for node in nodes {
                let geometry = if g.node_pulsing(node.id, now) {
                    let mut f = Frame::new(r, size);
                    g.draw_node(&mut f, node, now);
                    f.into_geometry()
                } else {
                    g.with_node_cache(node.id, |cache| cache.draw(r, size, |f| g.draw_node(f, node, now)))
                };
                r.draw_geometry(geometry);
            }
        };
        let layers = g.node_layers();
        let (bottom, raised) = layers.split_first().map_or((&[][..], &[][..]), |(b, r)| (b.as_slice(), r));
        renderer.with_layer(bounds, |r| {
            r.with_translation(origin, |r| {
                let geometry = g.with_base_cache(|cache| cache.draw(r, size, |f| g.draw_base(f)));
                r.draw_geometry(geometry);
                if !g.flow_paths.is_empty() {
                    if g.flow_style == FlowStyle::Dots || on_cpu {
                        let mut f = Frame::new(r, size);
                        g.draw_flow_dots(&mut f, now);
                        r.draw_geometry(f.into_geometry());
                    } else if let Some(mesh) = g.flow_mesh(size, now) {
                        r.draw_mesh(mesh);
                    }
                }
                draw_nodes(r, bottom);
            });
        });
        for nodes in raised {
            renderer.with_layer(bounds, |r| r.with_translation(origin, |r| draw_nodes(r, nodes)));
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
    }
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

pub fn view<'a, Message>(graph: &'a GraphView, now: Instant) -> Element<'a, Message>
where
    Message: Clone + From<GraphEvent> + 'static,
{
    let mut layers: Vec<Element<'a, Message>> = vec![Canvas { graph, now, outdated: false }.into()];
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
    if graph.connect_from_port_id.is_some() && !graph.connect_blocking && graph.connect_all_count > 1 {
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
    use crate::gui::theme::Colors;

    fn software() -> iced::Renderer {
        let mut future = pin!(iced::Renderer::new(widgets::SANS, 16.0.into(), Some("tiny-skia")));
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
                UserInterface::build(view(&graph, Instant::now()), Size::new(800.0, 600.0), std::mem::take(&mut cache), &mut renderer);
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
        let mut ui = UserInterface::build(view(&graph, Instant::now()), Size::new(800.0, 600.0), Cache::new(), &mut renderer);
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

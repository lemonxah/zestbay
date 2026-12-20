use iced::advanced::layout;
use iced::advanced::mouse;
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget};
use iced::time::Instant;
use iced::window::{self, RedrawRequest};
use iced::{Event, Length, Rectangle, Size, Vector};
use crate::gui::Element;

pub struct Paced<'a, M> {
    content: Element<'a, M>,
}

pub fn paced<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Paced { content: content.into() })
}

#[derive(Default)]
struct State {
    held: Option<Event>,
    frame_due: bool,
    delivered_in: Option<Instant>,
}

struct Outcome {
    redraw: RedrawRequest,
    layout_invalid: bool,
    widgets_invalid: bool,
}

impl Outcome {
    fn of<M>(shell: &Shell<'_, M>) -> Self {
        Self {
            redraw: shell.redraw_request(),
            layout_invalid: shell.is_layout_invalid(),
            widgets_invalid: shell.are_widgets_invalid(),
        }
    }

    fn needs_frame(&self) -> bool {
        self.redraw == RedrawRequest::NextFrame || self.layout_invalid || self.widgets_invalid
    }
}

impl<M> Widget<M, iced::Theme, crate::gui::Renderer> for Paced<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &crate::gui::Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut crate::gui::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &crate::gui::Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &crate::gui::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let child = &mut tree.children[0];
        let content = self.content.as_widget_mut();
        let mut messages = Vec::new();

        if matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. })) {
            if state.frame_due {
                state.held = Some(event.clone());
                shell.request_redraw();
                return;
            }
            let mut inner = Shell::new(&mut messages);
            content.update(child, event, layout, cursor, renderer, clipboard, &mut inner, viewport);
            state.frame_due = !inner.is_empty() || Outcome::of(&inner).needs_frame();
            shell.merge(inner, std::convert::identity);
            return;
        }

        let held = state.held.take();
        if let Event::Window(window::Event::RedrawRequested(at)) = event {
            if held.is_some() {
                state.delivered_in = Some(*at);
            } else if state.delivered_in != Some(*at) {
                state.frame_due = false;
            }
        }
        if let Some(moved) = held {
            let mut inner = Shell::new(&mut messages);
            content.update(child, &moved, layout, cursor, renderer, clipboard, &mut inner, viewport);
            let outcome = Outcome::of(&inner);
            state.frame_due = !inner.is_empty() || outcome.needs_frame();
            shell.request_redraw_at(outcome.redraw);
            if outcome.layout_invalid {
                shell.invalidate_layout();
            }
            if outcome.widgets_invalid {
                shell.invalidate_widgets();
            }
            messages.drain(..).for_each(|message| shell.publish(message));
        }
        content.update(child, event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &crate::gui::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &crate::gui::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, crate::gui::Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use iced::advanced::clipboard;
    use iced::advanced::renderer::Headless;
    use iced::widget::{mouse_area, space};
    use iced::{Length, Point};
    use iced_runtime::user_interface::{Cache, State as UiState, UserInterface};

    use super::*;

    const VIEW: Size = Size::new(400.0, 300.0);

    #[derive(Debug, Clone, PartialEq)]
    enum Said {
        Moved(Point),
        Pressed,
        Released,
    }

    struct Desk {
        renderer: crate::gui::Renderer,
        cache: Cache,
        pointer: Point,
        listens: bool,
    }

    impl Desk {
        fn new(listens: bool) -> Self {
            let mut future = pin!(crate::gui::Renderer::new(crate::gui::widgets::SANS, 16.0.into(), Some("tiny-skia")));
            let Poll::Ready(Some(renderer)) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
                panic!("the software renderer could not start");
            };
            Self { renderer, cache: Cache::new(), pointer: Point::ORIGIN, listens }
        }

        fn events(&mut self, events: &[Event]) -> (Vec<Said>, bool) {
            let mut area = mouse_area(space().width(Length::Fill).height(Length::Fill));
            if self.listens {
                area = area.on_move(Said::Moved).on_press(Said::Pressed).on_release(Said::Released);
            }
            for event in events {
                if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
                    self.pointer = *position;
                }
            }
            let cursor = mouse::Cursor::Available(self.pointer);
            let mut said = Vec::new();
            let mut ui = UserInterface::build(paced(area), VIEW, std::mem::take(&mut self.cache), &mut self.renderer);
            let (state, _) = ui.update(events, cursor, &mut self.renderer, &mut clipboard::Null, &mut said);
            self.cache = ui.into_cache();
            let redraws = matches!(state, UiState::Updated { redraw_request: RedrawRequest::NextFrame, .. });
            (said, redraws)
        }
    }

    fn moved(x: f32) -> Event {
        Event::Mouse(mouse::Event::CursorMoved { position: Point::new(x, 50.0) })
    }

    fn frame(at: Instant) -> Event {
        Event::Window(window::Event::RedrawRequested(at))
    }

    #[test]
    fn a_fast_mouse_sends_one_move_per_frame_and_the_last_place_arrives() {
        let mut desk = Desk::new(true);
        assert_eq!(desk.events(&[moved(1.0)]).0.len(), 1);
        for n in 1..=10 {
            for step in 0..16 {
                let (said, redraws) = desk.events(&[moved((n * 20 + step) as f32)]);
                assert_eq!(said, []);
                assert!(redraws, "nothing asks for the frame that delivers the move");
            }
            let at = Instant::now();
            assert_eq!(desk.events(&[frame(at)]).0, [Said::Moved(Point::new((n * 20 + 15) as f32, 50.0))]);
            assert_eq!(desk.events(&[frame(at)]).0, []);
        }
    }

    #[test]
    fn a_mouse_at_rest_is_heard_at_once_again() {
        let mut desk = Desk::new(true);
        desk.events(&[moved(1.0), moved(2.0)]);
        desk.events(&[frame(Instant::now())]);
        desk.events(&[frame(Instant::now() + std::time::Duration::from_millis(7))]);
        assert_eq!(desk.events(&[moved(30.0)]).0, [Said::Moved(Point::new(30.0, 50.0))]);
    }

    #[test]
    fn a_click_comes_after_the_move_before_it() {
        let mut desk = Desk::new(true);
        desk.events(&[moved(1.0), moved(9.0)]);
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let mut said = desk.events(&[moved(20.0)]).0;
        said.extend(desk.events(&[press]).0);
        said.extend(desk.events(&[moved(40.0)]).0);
        said.extend(desk.events(&[moved(60.0)]).0);
        said.extend(desk.events(&[release]).0);
        let at = |x| Said::Moved(Point::new(x, 50.0));
        assert_eq!(said, [at(20.0), Said::Pressed, at(60.0), Said::Released]);
    }

    #[test]
    fn moves_that_change_nothing_ask_for_no_frame() {
        let mut desk = Desk::new(false);
        for x in 1..200 {
            assert_eq!(desk.events(&[moved(x as f32)]), (Vec::new(), false));
        }
    }
}

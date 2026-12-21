use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::operation::{Focusable, Operation};
use iced::advanced::widget::{self, tree, Id, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::keyboard::{self, key::Named, Key, Location, Modifiers};
use iced::{Color, Event, Length, Rectangle, Size, Task, Theme, Vector};
use super::logic::blink_opacity;
use crate::gui::{Element, Renderer};

const BLINK_FRAME: Duration = Duration::from_millis(50);

struct AnyFocused(bool);

impl Operation for AnyFocused {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        if state.is_focused() {
            self.0 = true;
        }
    }
}

struct UnfocusIds(Vec<Id>);

impl<T> Operation<T> for UnfocusIds {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn focusable(&mut self, id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        if id.is_some_and(|id| self.0.contains(id)) {
            state.unfocus();
        }
    }
}

pub fn unfocus<M: Send + 'static>(ids: Vec<Id>) -> Task<M> {
    iced::advanced::widget::operate(UnfocusIds(ids))
}

#[derive(Default)]
struct WatchState {
    focused: bool,
}

pub struct FocusWatch<'a, M> {
    content: Element<'a, M>,
    on_focus: Box<dyn Fn(bool) -> M + 'a>,
    on_escape: Option<M>,
}

pub fn focus_watch<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    on_focus: impl Fn(bool) -> M + 'a,
    on_escape: Option<M>,
) -> FocusWatch<'a, M> {
    FocusWatch {
        content: content.into(),
        on_focus: Box::new(on_focus),
        on_escape,
    }
}

impl<M> FocusWatch<'_, M> {
    fn focused(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer) -> bool {
        let mut probe = AnyFocused(false);
        self.content.as_widget_mut().operate(tree, layout, renderer, &mut probe);
        probe.0
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for FocusWatch<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<WatchState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(WatchState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let escape = matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            })
        );
        let before = escape && self.focused(&mut tree.children[0], layout, renderer);
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let after = self.focused(&mut tree.children[0], layout, renderer);
        let state = tree.state.downcast_mut::<WatchState>();
        if escape && before && !after {
            state.focused = false;
            if let Some(message) = &self.on_escape {
                shell.publish(message.clone());
            }
            return;
        }
        if after != state.focused {
            state.focused = after;
            shell.publish((self.on_focus)(after));
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, M: Clone + 'a> From<FocusWatch<'a, M>> for Element<'a, M> {
    fn from(widget: FocusWatch<'a, M>) -> Self {
        Element::new(widget)
    }
}

type KeyFn<'a, M> = Box<dyn Fn(Key, Location, Modifiers) -> M + 'a>;

pub struct KeyCatcher<'a, M> {
    on_key: KeyFn<'a, M>,
    on_lost: M,
}

pub fn key_catcher<'a, M>(on_key: impl Fn(Key, Location, Modifiers) -> M + 'a, on_lost: M) -> KeyCatcher<'a, M> {
    KeyCatcher {
        on_key: Box::new(on_key),
        on_lost,
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for KeyCatcher<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(0.0), Length::Fixed(0.0))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, _limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                modified_key,
                location,
                modifiers,
                repeat,
                ..
            }) => {
                if !repeat {
                    shell.publish((self.on_key)(modified_key.clone(), *location, *modifiers));
                }
                shell.capture_event();
            }
            Event::Window(iced::window::Event::Unfocused) => shell.publish(self.on_lost.clone()),
            _ => {}
        }
    }
}

impl<'a, M: Clone + 'a> From<KeyCatcher<'a, M>> for Element<'a, M> {
    fn from(widget: KeyCatcher<'a, M>) -> Self {
        Element::new(widget)
    }
}

pub struct Blinking<'a, M> {
    label: Element<'a, M>,
    color: Color,
    since: Instant,
}

pub fn blinking<'a, M: 'a>(label: impl Into<Element<'a, M>>, color: Color, since: Instant) -> Element<'a, M> {
    Element::new(Blinking { label: label.into(), color, since })
}

impl<M> Widget<M, Theme, Renderer> for Blinking<'_, M> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.label)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.label));
    }

    fn size(&self) -> Size<Length> {
        self.label.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.label.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let text_color = self.color.scale_alpha(blink_opacity(self.since.elapsed().as_millis()));
        self.label.as_widget().draw(&tree.children[0], renderer, theme, &renderer::Style { text_color }, layout, cursor, viewport);
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        if let Event::Window(iced::window::Event::RedrawRequested(at)) = event {
            shell.request_redraw_at(*at + BLINK_FRAME);
        }
    }
}

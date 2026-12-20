use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::operation::{Focusable, Operation};
use iced::advanced::widget::{self, tree, Id, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::keyboard::{self, key::Named, Key};
use iced::{Event, Length, Rectangle, Size, Theme, Vector};
use crate::gui::{Element, Renderer};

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

#[derive(Default)]
struct WatchState {
    focused: bool,
}

type FocusFn<'a, M> = Box<dyn Fn(bool) -> M + 'a>;

pub struct FieldWatch<'a, M> {
    content: Element<'a, M>,
    on_focus: Option<FocusFn<'a, M>>,
    on_escape: Option<M>,
    on_up: Option<M>,
    on_down: Option<M>,
}

pub fn watch<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> FieldWatch<'a, M> {
    FieldWatch {
        content: content.into(),
        on_focus: None,
        on_escape: None,
        on_up: None,
        on_down: None,
    }
}

impl<'a, M> FieldWatch<'a, M> {
    pub fn on_focus(mut self, f: impl Fn(bool) -> M + 'a) -> Self {
        self.on_focus = Some(Box::new(f));
        self
    }

    pub fn on_escape(mut self, message: M) -> Self {
        self.on_escape = Some(message);
        self
    }

    pub fn on_arrows(mut self, up: M, down: M) -> Self {
        self.on_up = Some(up);
        self.on_down = Some(down);
        self
    }

    fn focused(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer) -> bool {
        let mut probe = AnyFocused(false);
        self.content.as_widget_mut().operate(tree, layout, renderer, &mut probe);
        probe.0
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for FieldWatch<'_, M> {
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
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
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

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn widget::Operation) {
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
        let pressed = match event {
            Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(named), .. }) => Some(*named),
            _ => None,
        };
        let before = pressed.is_some() && self.focused(&mut tree.children[0], layout, renderer);
        if before {
            let arrow = match pressed {
                Some(Named::ArrowUp) => self.on_up.clone(),
                Some(Named::ArrowDown) => self.on_down.clone(),
                _ => None,
            };
            if let Some(message) = arrow {
                shell.publish(message);
                shell.capture_event();
                return;
            }
        }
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
        if pressed == Some(Named::Escape) && before && !after {
            state.focused = false;
            if let Some(f) = &self.on_focus {
                shell.publish(f(false));
            }
            if let Some(message) = &self.on_escape {
                shell.publish(message.clone());
            }
            return;
        }
        if after != state.focused {
            state.focused = after;
            if let Some(f) = &self.on_focus {
                shell.publish(f(after));
            }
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

impl<'a, M: Clone + 'a> From<FieldWatch<'a, M>> for Element<'a, M> {
    fn from(widget: FieldWatch<'a, M>) -> Self {
        Element::new(widget)
    }
}

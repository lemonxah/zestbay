use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::widget::{self, tree, Tree, Widget};
use iced::advanced::{mouse, overlay, Clipboard, Shell};
use iced::mouse::ScrollDelta;
use iced::widget::canvas::{self, LineCap, Path, Stroke};
use crate::gui::{Frame, Geometry};
use iced::{Border, Color, Event, Length, Point, Rectangle, Size, Vector};
use crate::gui::Element;

use crate::gui::theme::{dim, Colors};
use crate::gui::widgets;

const MIN_SIZE: f32 = 0.08;
const BAR_PAD: f32 = 2.0;

fn logical_position(position: f32, size: f32) -> f32 {
    if MIN_SIZE > size {
        position * (1.0 - size) / (1.0 - MIN_SIZE)
    } else {
        position
    }
}

pub fn visual_area(position: f32, size: f32) -> (f32, f32) {
    let mut pos = position;
    if MIN_SIZE > size {
        pos = position / (1.0 - size) * (1.0 - MIN_SIZE);
    }
    let vsize = (size.max(MIN_SIZE) + pos.min(0.0)).clamp(0.0, (1.0 - pos).max(0.0));
    let vpos = pos.clamp(0.0, (1.0 - vsize).max(0.0));
    (vpos, vsize)
}

pub fn press_offset(at: f32, position: f32, size: f32) -> f32 {
    let offset = at - position;
    let sz = size.max(logical_position(MIN_SIZE, size));
    if offset < 0.0 || offset > sz { sz / 2.0 } else { offset }
}

pub fn drag_position(at: f32, offset: f32, size: f32) -> f32 {
    (at - offset).max(0.0).min(1.0 - size)
}

type OnF32<'a, M> = Box<dyn Fn(f32) -> M + 'a>;
type OnBool<'a, M> = Box<dyn Fn(bool) -> M + 'a>;

pub struct ScrollBar<'a, M> {
    c: Colors,
    horizontal: bool,
    size: f32,
    position: f32,
    on_move: OnF32<'a, M>,
    on_press: Option<OnBool<'a, M>>,
}

pub fn scroll_bar<'a, M>(
    c: Colors,
    horizontal: bool,
    size: f32,
    position: f32,
    on_move: impl Fn(f32) -> M + 'a,
) -> ScrollBar<'a, M> {
    ScrollBar { c, horizontal, size, position, on_move: Box::new(on_move), on_press: None }
}

impl<'a, M> ScrollBar<'a, M> {
    pub fn on_press(mut self, f: impl Fn(bool) -> M + 'a) -> Self {
        self.on_press = Some(Box::new(f));
        self
    }

    fn position_at(&self, bounds: Rectangle, p: Point) -> f32 {
        let raw = if self.horizontal {
            (p.x - bounds.x - BAR_PAD) / (bounds.width - 2.0 * BAR_PAD).max(1.0)
        } else {
            (p.y - bounds.y - BAR_PAD) / (bounds.height - 2.0 * BAR_PAD).max(1.0)
        };
        logical_position(raw, self.size)
    }
}

#[derive(Default)]
struct BarState {
    offset: Option<f32>,
    hovered: bool,
    last: Option<f32>,
}

impl<M: Clone> Widget<M, iced::Theme, crate::gui::Renderer> for ScrollBar<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<BarState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(BarState::default())
    }

    fn size(&self) -> Size<Length> {
        if self.horizontal {
            Size::new(Length::Fill, Length::Fixed(dim::SCROLL_BAR_WIDTH))
        } else {
            Size::new(Length::Fixed(dim::SCROLL_BAR_WIDTH), Length::Fill)
        }
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &crate::gui::Renderer, limits: &layout::Limits) -> layout::Node {
        let s = self.size();
        layout::Node::new(limits.resolve(s.width, s.height, Size::ZERO))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &crate::gui::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<BarState>();
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(p) = cursor.position_over(bounds) else {
                    return;
                };
                let at = self.position_at(bounds, p);
                state.offset = Some(press_offset(at, self.position, self.size));
                state.last = Some(self.position);
                if let Some(f) = &self.on_press {
                    shell.publish(f(true));
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let over = cursor.is_over(bounds);
                if over != state.hovered {
                    state.hovered = over;
                    shell.request_redraw();
                }
                if let (Some(offset), Some(p)) = (state.offset, cursor.land().position()) {
                    let pos = drag_position(self.position_at(bounds, p), offset, self.size);
                    if state.last != Some(pos) {
                        state.last = Some(pos);
                        shell.publish((self.on_move)(pos));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let Some(offset) = state.offset.take() else {
                    return;
                };
                if let Some(p) = cursor.land().position() {
                    let pos = drag_position(self.position_at(bounds, p), offset, self.size);
                    if state.last != Some(pos) {
                        shell.publish((self.on_move)(pos));
                    }
                }
                state.last = None;
                if let Some(f) = &self.on_press {
                    shell.publish(f(false));
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorLeft) if state.hovered => {
                state.hovered = false;
                shell.request_redraw();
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
        let state = tree.state.downcast_ref::<BarState>();
        if cursor.is_over(layout.bounds()) || state.offset.is_some() {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut crate::gui::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<BarState>();
        let b = layout.bounds();
        let c = self.c;
        let pressed = state.offset.is_some();
        if state.hovered || pressed {
            renderer.fill_quad(
                Quad {
                    bounds: b,
                    border: Border { radius: (b.width.min(b.height) / 2.0).into(), ..Border::default() },
                    ..Quad::default()
                },
                c.hover_overlay,
            );
        }
        let (vpos, vsize) = visual_area(self.position, self.size);
        let handle = if self.horizontal {
            let avail = b.width - 2.0 * BAR_PAD;
            Rectangle::new(
                Point::new(b.x + BAR_PAD + vpos * avail, b.y + BAR_PAD),
                Size::new(vsize * avail, b.height - 2.0 * BAR_PAD),
            )
        } else {
            let avail = b.height - 2.0 * BAR_PAD;
            Rectangle::new(
                Point::new(b.x + BAR_PAD, b.y + BAR_PAD + vpos * avail),
                Size::new(b.width - 2.0 * BAR_PAD, vsize * avail),
            )
        };
        let color = if pressed {
            c.text_secondary
        } else if state.hovered {
            c.text_muted
        } else {
            c.border_strong
        };
        renderer.fill_quad(
            Quad {
                bounds: handle,
                border: Border { radius: (handle.width.min(handle.height) / 2.0).into(), ..Border::default() },
                ..Quad::default()
            },
            color,
        );
    }
}

impl<'a, M: Clone + 'a> From<ScrollBar<'a, M>> for Element<'a, M> {
    fn from(bar: ScrollBar<'a, M>) -> Self {
        Element::new(bar)
    }
}

const FADER_PAD: f32 = 7.0;
const FADER_HANDLE: f32 = 14.0;

pub fn fader_value_at(top: f32, height: f32, y: f32) -> f32 {
    let extent = (height - 2.0 * FADER_PAD - FADER_HANDLE).max(1.0);
    let pos = (y - top - FADER_PAD - FADER_HANDLE / 2.0) / extent;
    (1.0 - pos).clamp(0.0, 1.0)
}

pub struct Fader<'a, M> {
    c: Colors,
    value: f32,
    tint: Color,
    on_move: OnF32<'a, M>,
    on_release: OnF32<'a, M>,
    on_wheel: Box<dyn Fn(ScrollDelta) -> M + 'a>,
}

pub fn fader<'a, M>(
    c: Colors,
    value: f32,
    tint: Color,
    on_move: impl Fn(f32) -> M + 'a,
    on_release: impl Fn(f32) -> M + 'a,
    on_wheel: impl Fn(ScrollDelta) -> M + 'a,
) -> Fader<'a, M> {
    Fader {
        c,
        value,
        tint,
        on_move: Box::new(on_move),
        on_release: Box::new(on_release),
        on_wheel: Box::new(on_wheel),
    }
}

#[derive(Default)]
struct FaderState {
    dragging: bool,
    hovered: bool,
    last: f32,
}

impl<M: Clone> Widget<M, iced::Theme, crate::gui::Renderer> for Fader<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<FaderState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(FaderState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(24.0), Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &crate::gui::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fixed(24.0), Length::Fill, Size::ZERO))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &crate::gui::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<FaderState>();
        let b = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(p) = cursor.position_over(b) else {
                    return;
                };
                state.dragging = true;
                let v = fader_value_at(b.y, b.height, p.y);
                state.last = v;
                shell.publish((self.on_move)(v));
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let over = cursor.is_over(b);
                if over != state.hovered {
                    state.hovered = over;
                    shell.request_redraw();
                }
                if state.dragging
                    && let Some(p) = cursor.land().position()
                {
                    let v = fader_value_at(b.y, b.height, p.y);
                    if v != state.last {
                        state.last = v;
                        shell.publish((self.on_move)(v));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if !state.dragging {
                    return;
                }
                state.dragging = false;
                let v = cursor.land().position().map(|p| fader_value_at(b.y, b.height, p.y)).unwrap_or(state.last);
                shell.publish((self.on_release)(v));
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if cursor.is_over(b) {
                    shell.publish((self.on_wheel)(*delta));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) if state.hovered => {
                state.hovered = false;
                shell.request_redraw();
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
        let state = tree.state.downcast_ref::<FaderState>();
        if cursor.is_over(layout.bounds()) || state.dragging {
            mouse::Interaction::Idle
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut crate::gui::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<FaderState>();
        let b = layout.bounds();
        let avail = (b.height - 2.0 * FADER_PAD).max(0.0);
        let cx = b.x + b.width / 2.0;
        let track = Rectangle::new(Point::new(cx - 2.0, b.y + FADER_PAD), Size::new(4.0, avail));
        let round = Border { radius: 2.0.into(), ..Border::default() };
        renderer.fill_quad(Quad { bounds: track, border: round, ..Quad::default() }, self.c.border_strong);
        let v = self.value.clamp(0.0, 1.0);
        let fill_h = v * avail;
        renderer.fill_quad(
            Quad {
                bounds: Rectangle::new(Point::new(track.x, track.y + avail - fill_h), Size::new(4.0, fill_h)),
                border: round,
                ..Quad::default()
            },
            self.tint,
        );
        let scale = if state.dragging {
            1.1
        } else if state.hovered {
            1.05
        } else {
            1.0
        };
        let cy = b.y + FADER_PAD + (1.0 - v) * (avail - FADER_HANDLE) + FADER_HANDLE / 2.0;
        let d = FADER_HANDLE * scale;
        renderer.fill_quad(
            Quad {
                bounds: Rectangle::new(Point::new(cx - d / 2.0, cy - d / 2.0), Size::new(d, d)),
                border: Border { color: self.c.bg_panel, width: 2.0 * scale, radius: (d / 2.0).into() },
                ..Quad::default()
            },
            self.tint,
        );
    }
}

impl<'a, M: Clone + 'a> From<Fader<'a, M>> for Element<'a, M> {
    fn from(f: Fader<'a, M>) -> Self {
        Element::new(f)
    }
}

pub struct HClip<'a, M> {
    content: Element<'a, M>,
    offset: f32,
    width: f32,
    height: f32,
}

pub fn hclip<'a, M>(content: impl Into<Element<'a, M>>, offset: f32, width: f32, height: f32) -> HClip<'a, M> {
    HClip { content: content.into(), offset, width, height }
}

impl<M> Widget<M, iced::Theme, crate::gui::Renderer> for HClip<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.width), Length::Fixed(self.height))
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &crate::gui::Renderer, limits: &layout::Limits) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(tree, renderer, &layout::Limits::new(Size::ZERO, Size::new(f32::INFINITY, self.height)))
            .move_to(Point::new(-self.offset, 0.0));
        let size = limits.resolve(Length::Fixed(self.width), Length::Fixed(self.height), Size::ZERO);
        layout::Node::with_children(size, vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &crate::gui::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget_mut().operate(tree, child, renderer, operation);
        }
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
        let bounds = layout.bounds();
        let cursor = if cursor.is_over(bounds) { cursor } else { cursor.levitate() };
        if let Some(child) = layout.children().next() {
            self.content.as_widget_mut().update(tree, event, child, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &crate::gui::Renderer,
    ) -> mouse::Interaction {
        let cursor = if cursor.is_over(layout.bounds()) { cursor } else { cursor.levitate() };
        match layout.children().next() {
            Some(child) => self.content.as_widget().mouse_interaction(tree, child, cursor, viewport, renderer),
            None => mouse::Interaction::None,
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut crate::gui::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let cursor = if cursor.is_over(bounds) { cursor } else { cursor.levitate() };
        let Some(child) = layout.children().next() else {
            return;
        };
        renderer.with_layer(bounds, |r| {
            self.content.as_widget().draw(tree, r, theme, style, child, cursor, &bounds);
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &crate::gui::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, crate::gui::Renderer>> {
        let child = layout.children().next()?;
        self.content.as_widget_mut().overlay(tree, child, renderer, viewport, translation)
    }
}

impl<'a, M: 'a> From<HClip<'a, M>> for Element<'a, M> {
    fn from(clip: HClip<'a, M>) -> Self {
        Element::new(clip)
    }
}

pub struct StripName {
    pub text: String,
    pub dot: Color,
    pub color: Color,
}

impl<M> canvas::Program<M, iced::Theme, crate::gui::Renderer> for StripName {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &crate::gui::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width / 2.0 + 1.0;
        frame.fill(&Path::circle(Point::new(cx, 13.0), 3.0), self.dot);
        let box_w = (bounds.height - 34.0).max(0.0);
        let bottom = bounds.height / 2.0 + 6.0 + box_w / 2.0;
        frame.with_save(|f| {
            f.translate(Vector::new(cx, bottom));
            f.rotate(-std::f32::consts::FRAC_PI_2);
            f.fill_text(canvas::Text {
                content: self.text.clone(),
                position: Point::ORIGIN,
                color: self.color,
                size: crate::gui::theme::size::CAPTION.into(),
                font: widgets::sans(widgets::MEDIUM),
                align_x: iced::advanced::text::Alignment::Left,
                align_y: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        });
        vec![frame.into_geometry()]
    }
}

pub struct MuteSlash {
    pub color: Color,
}

impl<M> canvas::Program<M, iced::Theme, crate::gui::Renderer> for MuteSlash {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &crate::gui::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let c = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let half = 9.0 * std::f32::consts::FRAC_1_SQRT_2;
        let line = Path::line(Point::new(c.x - half, c.y - half), Point::new(c.x + half, c.y + half));
        frame.stroke(
            &line,
            Stroke { line_cap: LineCap::Round, ..Stroke::default().with_color(self.color).with_width(1.6) },
        );
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_handles_keep_the_minimum_size() {
        let (pos, size) = visual_area(0.0, 0.02);
        assert_eq!(pos, 0.0);
        assert!((size - MIN_SIZE).abs() < 1e-6);
        let (pos, size) = visual_area(0.98, 0.02);
        assert!((pos + size - 1.0).abs() < 1e-5);
        assert_eq!(visual_area(0.25, 0.5), (0.25, 0.5));
    }

    #[test]
    fn pressing_outside_the_handle_centres_it() {
        assert_eq!(press_offset(0.9, 0.1, 0.2), 0.1);
        assert!((press_offset(0.2, 0.1, 0.2) - 0.1).abs() < 1e-6);
        assert_eq!(drag_position(0.95, 0.1, 0.2), 0.8);
        assert_eq!(drag_position(0.05, 0.1, 0.2), 0.0);
    }

    #[test]
    fn fader_maps_top_to_full_and_bottom_to_zero() {
        assert_eq!(fader_value_at(0.0, 114.0, 14.0), 1.0);
        assert_eq!(fader_value_at(0.0, 114.0, 100.0), 0.0);
        assert!((fader_value_at(0.0, 114.0, 57.0) - 0.5).abs() < 1e-6);
    }
}

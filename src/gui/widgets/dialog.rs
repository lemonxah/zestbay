use iced::alignment::Horizontal;
use iced::widget::{center, column, container, mouse_area, opaque, row, space, stack, text};
use iced::{Border, Element, Length, Padding};

use super::{button, sans, shadow_menu, SEMIBOLD};
use crate::gui::theme::{dim, radius, size, tint, Colors};

pub struct DialogSpec<'a, M> {
    pub title: String,
    pub body: Element<'a, M>,
    pub primary: Option<(String, Option<M>)>,
    pub secondary: Option<(String, M)>,
    pub width: f32,
}

impl<'a, M: Clone + 'a> DialogSpec<'a, M> {
    pub fn new(title: impl Into<String>, body: impl Into<Element<'a, M>>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            primary: None,
            secondary: None,
            width: 460.0,
        }
    }
    pub fn primary(mut self, label: impl Into<String>, on: Option<M>) -> Self {
        self.primary = Some((label.into(), on));
        self
    }
    pub fn secondary(mut self, label: impl Into<String>, on: M) -> Self {
        self.secondary = Some((label.into(), on));
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
}

pub fn dialog<'a, M: Clone + 'a>(c: Colors, spec: DialogSpec<'a, M>) -> Element<'a, M> {
    let mut content = column![].width(Length::Fill);
    if !spec.title.is_empty() {
        content = content.push(
            container(
                text(spec.title)
                    .size(size::TITLE)
                    .font(sans(SEMIBOLD))
                    .color(c.text_primary),
            )
            .padding(Padding {
                top: 20.0,
                bottom: 4.0,
                left: dim::DIALOG_PADDING,
                right: dim::DIALOG_PADDING,
            }),
        );
    }
    content = content.push(
        container(spec.body)
            .width(Length::Fill)
            .padding(Padding {
                top: 8.0,
                bottom: 0.0,
                left: dim::DIALOG_PADDING,
                right: dim::DIALOG_PADDING,
            }),
    );
    let mut buttons = row![space::horizontal()].spacing(8);
    if let Some((label, on)) = spec.secondary {
        buttons = buttons.push(button(c, label).on_press(on));
    }
    if let Some((label, on)) = spec.primary {
        buttons = buttons.push(button(c, label).primary().on_press_maybe(on));
    }
    content = content.push(container(buttons).width(Length::Fill).padding(Padding {
        top: 16.0,
        bottom: 20.0,
        left: dim::DIALOG_PADDING,
        right: dim::DIALOG_PADDING,
    }));
    container(content)
        .width(spec.width)
        .style(move |_| container::Style {
            background: Some(c.bg_panel.into()),
            border: Border {
                color: c.border_strong,
                width: 1.0,
                radius: radius::WINDOW.into(),
            },
            shadow: shadow_menu(c),
            text_color: Some(c.text_primary),
            ..container::Style::default()
        })
        .align_x(Horizontal::Left)
        .into()
}

pub fn layered<'a, M: 'a>(
    base: impl Into<Element<'a, M>>,
    over: impl IntoIterator<Item = Option<Element<'a, M>>>,
) -> Element<'a, M> {
    let mut layers = stack![base.into()].width(Length::Fill).height(Length::Fill);
    for layer in over {
        layers = layers.push(layer.unwrap_or_else(|| space().into()));
    }
    layers.into()
}

pub fn modal<'a, M: Clone + 'a>(
    c: Colors,
    layer: impl Into<Element<'a, M>>,
    on_backdrop: Option<M>,
) -> Element<'a, M> {
    let mut backdrop = mouse_area(
        container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(tint(c.bg_canvas, 0.6).into()),
                ..container::Style::default()
            }),
    );
    if let Some(m) = on_backdrop {
        backdrop = backdrop.on_press(m);
    }
    opaque(stack![backdrop, center(opaque(layer))])
}

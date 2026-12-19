use iced::widget::button;
use iced::{Border, Color, Shadow};

use crate::gui::theme::Colors;

pub fn ghost(c: Colors, primary: bool, radius: f32) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = match (primary, hot) {
            (true, true) => c.accent_hover,
            (true, false) => c.accent,
            (false, true) => c.control_hover,
            (false, false) => c.bg_raised,
        };
        button::Style {
            background: Some(background.into()),
            text_color: if primary { c.text_on_accent } else { c.text_primary },
            border: Border {
                color: if hot { c.border_hover } else { c.border_strong },
                width: if primary { 0.0 } else { 1.0 },
                radius: radius.into(),
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn chip(
    rest: Color,
    hover: Color,
    border: Option<(Color, Color)>,
    radius: f32,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(if hot { hover } else { rest }.into()),
            text_color: Color::BLACK,
            border: match border {
                Some((normal, hovered)) => Border {
                    color: if hot { hovered } else { normal },
                    width: 1.0,
                    radius: radius.into(),
                },
                None => Border {
                    radius: radius.into(),
                    ..Border::default()
                },
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

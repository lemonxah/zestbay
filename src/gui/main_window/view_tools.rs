use iced::alignment::Vertical;
use iced::widget::{button, container, row, space, text};
use iced::{Border, Color, Length, Padding};
use crate::gui::Element;

use super::Msg;
use crate::gui::graph::{card_name, density_name, GraphView};
use crate::gui::theme::{dim, radius, size, Colors};
use crate::gui::widgets::{self, MONO, SANS};

pub const CELL_HEIGHT: f32 = dim::CONTROL_HEIGHT - 2.0;
const SCROLL_TEXT_PAD: f32 = 16.0;
const ZOOM_GROUP: f32 = 32.0 + 1.0 + 44.0 + 1.0 + 32.0 + 32.0 + 2.0;
const GRID_GROUP: f32 = 32.0 + 1.0 + 60.0 + 2.0;
const DENSITY_GROUP: f32 = 78.0 + 1.0 + 78.0 + 2.0;
const FLOW_GROUP: f32 = 32.0 + 1.0 + 78.0 + 2.0;
const SPACING: f32 = 8.0;

pub const GRID_SIZES: [u32; 10] = [8, 12, 16, 20, 24, 32, 40, 48, 64, 96];
pub const DENSITY_VALUES: [u32; 8] = [4, 12, 16, 24, 32, 48, 64, 96];
pub const CARD_VALUES: [u32; 6] = [16, 20, 24, 28, 30, 32];

pub fn round_px(v: f32) -> i64 {
    (v as f64 + 0.5).floor() as i64
}

fn scroll_text_width() -> f32 {
    widgets::text_width("Scroll", SANS, 11.0) + SCROLL_TEXT_PAD
}

fn wheel_group() -> f32 {
    scroll_text_width() + 70.0 + 1.0 + 62.0 + 2.0
}

pub fn width() -> f32 {
    wheel_group() + ZOOM_GROUP + GRID_GROUP + DENSITY_GROUP + FLOW_GROUP + SPACING * 4.0
}

pub fn grid_size_cell_x() -> f32 {
    wheel_group() + SPACING + ZOOM_GROUP + SPACING + 1.0 + 32.0 + 1.0
}

pub fn density_cell_x() -> f32 {
    wheel_group() + SPACING + ZOOM_GROUP + SPACING + GRID_GROUP + SPACING + 1.0
}

pub fn card_cell_x() -> f32 {
    density_cell_x() + 78.0 + 1.0
}

pub fn flow_cell_x() -> f32 {
    density_cell_x() + DENSITY_GROUP - 1.0 + SPACING + 1.0 + 32.0 + 1.0
}

struct Cell {
    icon: &'static str,
    label: String,
    trailing: &'static str,
    tip: String,
    active: bool,
    width: f32,
}

impl Cell {
    fn new(icon: &'static str) -> Self {
        Self {
            icon,
            label: String::new(),
            trailing: "",
            tip: String::new(),
            active: false,
            width: dim::CONTROL_HEIGHT,
        }
    }
    fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
    fn trailing(mut self) -> Self {
        self.trailing = "chevronDown";
        self
    }
    fn tip(mut self, tip: impl Into<String>) -> Self {
        self.tip = tip.into();
        self
    }
    fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
    fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    fn view<'a>(self, c: Colors, on_press: Msg) -> Element<'a, Msg> {
        let fg = if self.active { c.accent } else { c.text_icon };
        let mut content = row![].spacing(5).align_y(Vertical::Center);
        if !self.icon.is_empty() {
            content = content.push(widgets::icon(self.icon, 14.0, fg));
        }
        if !self.label.is_empty() {
            content = content.push(
                text(self.label)
                    .size(size::MONO)
                    .font(MONO)
                    .color(if self.active { c.accent } else { c.text_primary })
                    .wrapping(text::Wrapping::None),
            );
        }
        if !self.trailing.is_empty() {
            content = content.push(widgets::icon(self.trailing, 8.0, c.text_muted));
        }
        let active = self.active;
        let cell = button(container(content).center_x(Length::Fill).center_y(CELL_HEIGHT))
            .padding(0)
            .width(self.width)
            .height(CELL_HEIGHT)
            .style(move |_, status| {
                let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(
                        if active {
                            c.accent_faint
                        } else if hot {
                            c.control_hover
                        } else {
                            Color::TRANSPARENT
                        }
                        .into(),
                    ),
                    text_color: fg,
                    border: Border {
                        radius: (radius::CONTROL - 1.0).into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                }
            })
            .on_press(on_press);
        widgets::with_tooltip(c, cell, self.tip)
    }
}

fn separator<'a>(c: Colors) -> Element<'a, Msg> {
    container(space())
        .width(1)
        .height(CELL_HEIGHT)
        .style(widgets::fill_style(c.border_hairline))
        .into()
}

fn group<'a>(c: Colors, items: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(row(items).align_y(Vertical::Center))
        .padding(Padding::from([0.0, 1.0]))
        .center_y(dim::CONTROL_HEIGHT)
        .style(move |_| container::Style {
            background: Some(c.bg_raised.into()),
            border: Border {
                color: c.border_strong,
                width: 1.0,
                radius: radius::CONTROL.into(),
            },
            ..container::Style::default()
        })
        .into()
}

pub fn view<'a>(c: Colors, g: &GraphView) -> Element<'a, Msg> {
    let wheel = group(
        c,
        vec![
            container(text("Scroll").size(11).font(SANS).color(c.text_muted))
                .padding(Padding {
                    left: 10.0,
                    right: 6.0,
                    ..Padding::ZERO
                })
                .into(),
            Cell::new("search")
                .label("Zoom")
                .width(70.0)
                .active(g.wheel_mode == "zoom")
                .tip("Scroll wheel zooms. Ctrl+scroll pans; touchpad and sideways scrolling always pan")
                .view(c, Msg::WheelMode("zoom")),
            separator(c),
            Cell::new("grab")
                .label("Pan")
                .width(62.0)
                .active(g.wheel_mode == "pan")
                .tip("Scroll wheel pans. Ctrl+scroll zooms")
                .view(c, Msg::WheelMode("pan")),
        ],
    );
    let zoom = group(
        c,
        vec![
            Cell::new("minus").tip("Zoom out").view(c, Msg::ZoomOut),
            separator(c),
            Cell::new("")
                .label(format!("{}%", round_px(g.zoom * 100.0)))
                .width(44.0)
                .tip("Reset zoom")
                .view(c, Msg::ZoomReset),
            separator(c),
            Cell::new("plus").tip("Zoom in").view(c, Msg::ZoomIn),
            Cell::new("fit").tip("Fit to view (Home)").view(c, Msg::Fit),
        ],
    );
    let grid = group(
        c,
        vec![
            Cell::new("grid")
                .active(g.snap_to_grid)
                .tip(if g.snap_to_grid { "Snap to grid: on" } else { "Snap to grid: off" })
                .view(c, Msg::ToggleSnap),
            separator(c),
            Cell::new("")
                .label(format!("{}px", round_px(g.grid_size)))
                .width(60.0)
                .trailing()
                .tip("Grid size")
                .view(c, Msg::OpenMenu(super::MenuKind::GridSize)),
        ],
    );
    let spacing = round_px(g.node_spacing);
    let card = round_px(g.card_row);
    let density = group(
        c,
        vec![
            Cell::new("density")
                .label(format!("{spacing}px"))
                .width(78.0)
                .trailing()
                .tip(format!(
                    "Graph density: {} ({spacing} px between nodes)",
                    density_name(g.node_spacing)
                ))
                .view(c, Msg::OpenMenu(super::MenuKind::Density)),
            separator(c),
            Cell::new("cards")
                .label(format!("{card}px"))
                .width(78.0)
                .trailing()
                .tip(format!("Card density: {} ({card} px port rows)", card_name(g.card_row)))
                .view(c, Msg::OpenMenu(super::MenuKind::Card)),
        ],
    );
    let flow = group(
        c,
        vec![
            Cell::new("wave")
                .active(g.flow)
                .tip(match (g.flow_allowed, g.flow) {
                    (false, _) => "Show sound moving through wires: only with the GPU renderer",
                    (true, true) => "Show sound moving through wires: on",
                    (true, false) => "Show sound moving through wires: off",
                })
                .view(c, Msg::ToggleFlow),
            separator(c),
            Cell::new("")
                .label(g.flow_style.label().to_string())
                .width(78.0)
                .trailing()
                .tip("How moving sound is drawn")
                .view(c, Msg::OpenMenu(super::MenuKind::Flow)),
        ],
    );
    row![wheel, zoom, grid, density, flow]
        .spacing(SPACING)
        .align_y(Vertical::Center)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_matches_math_round() {
        assert_eq!(round_px(19.5), 20);
        assert_eq!(round_px(20.4), 20);
        assert_eq!(round_px(99.99), 100);
    }

    #[test]
    fn cell_offsets_follow_the_groups() {
        let w = wheel_group();
        assert_eq!(grid_size_cell_x(), w + 8.0 + 144.0 + 8.0 + 34.0);
        assert_eq!(density_cell_x(), w + 8.0 + 144.0 + 8.0 + 95.0 + 8.0 + 1.0);
        assert_eq!(card_cell_x() - density_cell_x(), 79.0);
        assert_eq!(width(), w + 144.0 + 95.0 + 159.0 + 113.0 + 32.0);
        assert_eq!(flow_cell_x(), w + 144.0 + 95.0 + 159.0 + 32.0 + 34.0);
    }
}

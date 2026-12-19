use iced::alignment::Vertical;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, LineJoin, Path, Stroke};
use iced::widget::{button, column, container, row, space, stack, text};
use iced::{Border, Color, Element, Length, Padding, Point, Rectangle, Renderer, Theme};

use super::{style, Msg};
use crate::gui::screen::{Vcx, Window};
use crate::gui::theme::{dim, radius, size, Colors};
use crate::gui::widgets::{self, MONO};

const SPARK_W: f32 = 64.0;
const SPARK_H: f32 = 14.0;

pub fn scan_text(progress: f64) -> String {
    if progress < 0.0 {
        "Discovering plugins\u{2026}".to_string()
    } else {
        format!("Discovering plugins\u{2026} {}%", (progress * 100.0).floor() as i64)
    }
}

pub fn rules_text(enabled: bool, exclusive: bool) -> &'static str {
    match (enabled, exclusive) {
        (true, true) => "Rules active",
        (true, false) => "Rules active \u{b7} non-exclusive",
        (false, _) => "Rules off",
    }
}

pub fn spark_points(data: &[f64], width: f32, height: f32) -> Vec<Point> {
    if data.len() < 2 {
        return Vec::new();
    }
    let max = data.iter().copied().fold(1.0_f64, f64::max);
    let n = (data.len() - 1) as f32;
    data.iter()
        .enumerate()
        .map(|(j, v)| {
            let x = j as f32 * (width - 1.0) / n + 0.5;
            let y = height - 1.5 - (*v / max) as f32 * (height - 3.0);
            Point::new(x, y)
        })
        .collect()
}

struct Sparkline<'a> {
    data: &'a [f64],
    color: Color,
}

impl canvas::Program<Msg> for Sparkline<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let points = spark_points(self.data, bounds.width, bounds.height);
        if let Some(first) = points.first() {
            let path = Path::new(|b| {
                b.move_to(*first);
                for p in &points[1..] {
                    b.line_to(*p);
                }
            });
            frame.stroke(
                &path,
                Stroke::default()
                    .with_color(self.color)
                    .with_width(1.5)
                    .with_line_join(LineJoin::Round),
            );
        }
        vec![frame.into_geometry()]
    }
}

fn status_text<'a>(c: Colors, content: impl Into<String>) -> text::Text<'a> {
    text(content.into()).size(size::MONO).font(MONO).color(c.text_muted)
}

fn dot<'a>(fill: Color, border: Option<Color>, diameter: f32) -> Element<'a, Msg> {
    container(space())
        .width(diameter)
        .height(diameter)
        .style(move |_| container::Style {
            background: Some(if border.is_some() { Color::TRANSPARENT } else { fill }.into()),
            border: Border {
                color: border.unwrap_or(Color::TRANSPARENT),
                width: if border.is_some() { 1.5 } else { 0.0 },
                radius: (diameter / 2.0).into(),
            },
            ..container::Style::default()
        })
        .into()
}

pub fn view<'a>(vcx: &Vcx<'a>, cpu_history: &'a [f64]) -> Element<'a, Msg> {
    let c = vcx.colors;
    let ctl = vcx.controller;
    let scanning = *ctl.plugins_scanning();
    let progress = *ctl.plugin_scan_progress();
    let mut items = row![status_text(c, format!("{} nodes \u{b7} {} links", ctl.node_count(), ctl.link_count()))]
        .spacing(16)
        .align_y(Vertical::Center);
    if !scanning || vcx.size.width >= 1100.0 {
        let legend = [
            ("Audio", c.sig_audio, false),
            ("MIDI", c.sig_midi, false),
            ("Video", c.sig_video, false),
            ("Unconnected", c.text_muted, true),
        ];
        let mut keys = row![].spacing(14).align_y(Vertical::Center);
        for (name, color, hollow) in legend {
            keys = keys.push(
                row![dot(color, hollow.then_some(color), 8.0), status_text(c, name)]
                    .spacing(6)
                    .align_y(Vertical::Center),
            );
        }
        items = items.push(keys);
    }
    items = items.push(space::horizontal());
    if scanning {
        let mut scan = row![status_text(c, scan_text(progress))].spacing(8).align_y(Vertical::Center);
        if progress >= 0.0 {
            let fill = (72.0 * progress.max(0.0) as f32).min(72.0);
            scan = scan.push(
                container(
                    container(space())
                        .width(fill)
                        .height(4)
                        .style(widgets::rounded_style(c.accent, Color::TRANSPARENT, 2.0)),
                )
                .width(72)
                .height(4)
                .style(widgets::rounded_style(c.border_panel, Color::TRANSPARENT, 2.0)),
            );
        }
        items = items.push(scan);
    }
    let spark = canvas::Canvas::new(Sparkline {
        data: cpu_history,
        color: c.cat_hardware,
    })
    .width(SPARK_W)
    .height(SPARK_H);
    let cpu = button(
        container(
            row![spark, status_text(c, format!("CPU {}", ctl.cpu_usage()))]
                .spacing(8)
                .align_y(Vertical::Center),
        )
        .padding(Padding::from([0.0, 6.0]))
        .center_y(20),
    )
    .padding(0)
    .height(20)
    .style(style::chip(Color::TRANSPARENT, c.hover_overlay, None, radius::SMALL))
    .on_press(Msg::OpenWindow(Window::CpuOverlay));
    items = items.push(cpu);
    let enabled = *ctl.patchbay_enabled();
    let exclusive = *ctl.patchbay_exclusive();
    let accent_or_muted = if enabled { c.accent } else { c.text_muted };
    let rules = button(
        container(
            row![
                dot(accent_or_muted, None, 6.0),
                status_text(c, rules_text(enabled, exclusive)).color(accent_or_muted)
            ]
            .spacing(6)
            .align_y(Vertical::Center),
        )
        .padding(Padding::from([0.0, 8.0]))
        .center_y(20),
    )
    .padding(0)
    .height(20)
    .style(if enabled {
        style::chip(c.accent_faint, c.accent_ring, None, radius::SMALL)
    } else {
        style::chip(Color::TRANSPARENT, c.hover_overlay, Some((c.border_strong, c.border_hover)), radius::SMALL)
    })
    .on_press(Msg::OpenWindow(Window::Rules));
    items = items.push(rules);
    let bar = container(items)
        .padding(Padding::from([0.0, dim::TOOLBAR_PADDING]))
        .height(dim::STATUS_BAR_HEIGHT)
        .center_y(dim::STATUS_BAR_HEIGHT)
        .width(Length::Fill)
        .style(widgets::panel_style(c));
    let line = container(space())
        .width(Length::Fill)
        .height(1)
        .style(widgets::fill_style(c.border_panel));
    stack![bar, column![line]].width(Length::Fill).height(dim::STATUS_BAR_HEIGHT).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_text_shows_progress() {
        assert_eq!(scan_text(-1.0), "Discovering plugins\u{2026}");
        assert_eq!(scan_text(0.456), "Discovering plugins\u{2026} 45%");
    }

    #[test]
    fn rules_chip_text() {
        assert_eq!(rules_text(true, true), "Rules active");
        assert_eq!(rules_text(true, false), "Rules active \u{b7} non-exclusive");
        assert_eq!(rules_text(false, true), "Rules off");
    }

    #[test]
    fn sparkline_scales_to_at_least_one() {
        assert!(spark_points(&[0.5], 64.0, 14.0).is_empty());
        let p = spark_points(&[0.0, 0.5], 64.0, 14.0);
        assert_eq!(p[0], Point::new(0.5, 12.5));
        assert_eq!(p[1], Point::new(63.5, 12.5 - 0.5 * 11.0));
        let p = spark_points(&[2.0, 4.0], 64.0, 14.0);
        assert_eq!(p[0].y, 12.5 - 5.5);
        assert_eq!(p[1].y, 1.5);
    }
}

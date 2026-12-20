use iced::alignment::Vertical;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Tree, Widget};
use iced::mouse;
use iced::widget::{button, column, container, row, space, stack, text};
use iced::{Border, Color, Length, Padding, Point, Rectangle, Size, Theme, Vector};
use crate::gui::{Element, Renderer};

use super::{style, Msg};
use crate::gui::screen::{Vcx, Window};
use crate::gui::theme::{dim, radius, size, Colors};
use crate::gui::widgets::{self, MONO};

const SPARK_W: f32 = 64.0;
const SPARK_H: f32 = 14.0;
const SPARK_LINE: f32 = 1.5;
const LEGEND_FROM: f32 = 950.0;
const FALLBACK_NOTE_W: f32 = 130.0;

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

fn spark_columns(points: &[Point], width: f32) -> Vec<Rectangle> {
    let height_at = |x: f32| {
        let i = points.partition_point(|p| p.x < x);
        match (i.checked_sub(1).and_then(|i| points.get(i)), points.get(i)) {
            (Some(a), Some(b)) => a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x).max(1e-4),
            (Some(p), None) | (None, Some(p)) => p.y,
            (None, None) => 0.0,
        }
    };
    if points.is_empty() {
        return Vec::new();
    }
    (0..width as usize)
        .map(|column| {
            let (from, to) = (column as f32, column as f32 + 1.0);
            let inside = points.iter().filter(|p| p.x > from && p.x < to).map(|p| p.y);
            let (top, bottom) = inside
                .chain([height_at(from), height_at(to)])
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(top, bottom), y| (top.min(y), bottom.max(y)));
            Rectangle { x: from, y: top - SPARK_LINE / 2.0, width: 1.0, height: bottom - top + SPARK_LINE }
        })
        .collect()
}

struct Sparkline<'a> {
    data: &'a [f64],
    color: Color,
}

impl<Message> Widget<Message, Theme, Renderer> for Sparkline<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(SPARK_W), Length::Fixed(SPARK_H))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, SPARK_W, SPARK_H)
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let area = layout.bounds();
        let points = spark_points(self.data, area.width, area.height);
        for column in spark_columns(&points, area.width) {
            let bounds = column + Vector::new(area.x, area.y);
            renderer.fill_quad(renderer::Quad { bounds, snap: false, ..renderer::Quad::default() }, self.color);
        }
    }
}

fn status_text<'a>(c: Colors, content: impl Into<String>) -> text::Text<'a, iced::Theme, crate::gui::Renderer> {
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

fn renderer_text(on_cpu: bool, fell_back: bool, why: &str) -> (&'static str, String) {
    if fell_back {
        (
            "CPU renderer (GPU unavailable)",
            format!("GPU is chosen, but the CPU draws the windows. {why} Click to choose the CPU; the windows reopen.").replace("  ", " "),
        )
    } else if on_cpu {
        ("CPU renderer", "The windows are drawn by the CPU. Click to use the GPU; the windows reopen.".into())
    } else {
        ("GPU renderer", "The windows are drawn by the GPU. Click to use the CPU; the windows reopen.".into())
    }
}

fn renderer_switch<'a>(c: Colors) -> Element<'a, Msg> {
    let (label, tip) = renderer_text(crate::renderer::on_cpu(), crate::renderer::gpu_missing(), &crate::renderer::why_no_gpu().unwrap_or_default());
    let chip = button(container(status_text(c, label)).padding(Padding::from([0.0, 8.0])).center_y(20))
        .padding(0)
        .height(20)
        .style(style::chip(Color::TRANSPARENT, c.hover_overlay, Some((c.border_strong, c.border_hover)), radius::SMALL))
        .on_press(Msg::ToggleRenderer);
    widgets::with_tooltip(c, chip, tip)
}

pub fn view<'a>(vcx: &Vcx<'a>) -> Element<'a, Msg> {
    let c = vcx.colors;
    let status = &vcx.shown.status;
    let scanning = status.plugins_scanning;
    let progress = status.plugin_scan_progress;
    let mut items = row![status_text(c, format!("{} nodes \u{b7} {} links", status.node_count, status.link_count))]
        .spacing(16)
        .align_y(Vertical::Center);
    let note = if crate::renderer::gpu_missing() { FALLBACK_NOTE_W } else { 0.0 };
    if vcx.size.width >= note + if scanning { 1200.0 } else { LEGEND_FROM } {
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
    let spark: Element<'a, Msg> = Element::new(Sparkline { data: vcx.shown.cpu_history.as_slice(), color: c.cat_hardware });
    let cpu = button(
        container(
            row![spark, status_text(c, format!("CPU {}", status.cpu_usage))]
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
    items = items.push(row![cpu, renderer_switch(c)].spacing(8).align_y(Vertical::Center));
    let enabled = status.patchbay_enabled;
    let exclusive = status.patchbay_exclusive;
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
    fn renderer_chip_tells_a_choice_from_a_fallback() {
        assert_eq!(renderer_text(false, false, "").0, "GPU renderer");
        assert_eq!(renderer_text(true, false, "").0, "CPU renderer");
        assert_eq!(renderer_text(true, true, "").0, "CPU renderer (GPU unavailable)");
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
    #[test]
    fn sparkline_columns_join_up_and_keep_every_peak() {
        let mut data = vec![0.0; 120];
        data[61] = 4.0;
        let points = spark_points(&data, 64.0, 14.0);
        let columns = spark_columns(&points, 64.0);
        assert_eq!(columns.len(), 64);
        let top = columns.iter().map(|c| c.y).fold(f32::INFINITY, f32::min);
        assert!((top - (points[61].y - SPARK_LINE / 2.0)).abs() < 1e-3, "{top}");
        for pair in columns.windows(2) {
            assert!(pair[0].y <= pair[1].y + pair[1].height && pair[1].y <= pair[0].y + pair[0].height);
        }
        assert!(spark_columns(&[], 64.0).is_empty());
    }
}

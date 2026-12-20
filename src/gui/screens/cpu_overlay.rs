mod chart;
mod model;
mod table;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use iced::alignment::Vertical;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::{canvas, column, container, rich_text, row, space, span, text};
use iced::{window, Length, Padding, Point, Size, Subscription, Task};
use crate::gui::Element;

use crate::gui::screen::{window_settings, Action, Cx, Vcx, Window};
use crate::gui::theme::{dim, size, Colors};
use crate::gui::widgets::{self, MONO, SANS, SEMIBOLD};
use crate::ui::controller::{CPU_SAMPLE, UiSignal};

use chart::{Chart, ChartEvent};
use model::{CpuRow, History, Hover, Plot};

const CHART_FRAME: Duration = Duration::from_millis(66);
const CHART_CARD_HEIGHT: f32 = 220.0 + 12.0 + 8.0 + 2.0;
const LEGEND_SPACING: f32 = 14.0;
const LEGEND_ROW: f32 = 18.0;
const HERO_SPACING: f32 = 24.0;
const HERO_HEIGHT: f32 = 80.0;
const TITLE_HEIGHT: f32 = 28.0;
const SECTION_HEIGHT: f32 = 48.0;
const MIN_VISIBLE_ROWS: usize = 4;

#[derive(Debug, Clone)]
pub enum Msg {
    Refresh,
    Frame,
    Chart(ChartEvent),
    ToggleMeters,
}

#[derive(Default)]
pub struct State {
    history: History,
    plugin_data: Vec<CpuRow>,
    last_rows: Vec<CpuRow>,
    last_meters: Vec<CpuRow>,
    total_plugin_dsp: f64,
    meters_expanded: bool,
    view_t: f64,
    hover_mouse_x: Option<f32>,
    pointer: Option<Point>,
    hover: Hover,
    plot: Plot,
}

fn wrapped_lines(widths: &[f32], spacing: f32, available: f32) -> usize {
    let mut lines = 0;
    let mut used = 0.0;
    for width in widths {
        if lines == 0 || used + spacing + width > available {
            lines += 1;
            used = *width;
        } else {
            used += spacing + width;
        }
    }
    lines
}

fn table_fits(window_height: f32, legend_lines: usize, rows: usize) -> bool {
    let legend = legend_lines as f32 * (LEGEND_ROW + LEGEND_SPACING) - LEGEND_SPACING;
    let above = 20.0 + TITLE_HEIGHT + 24.0 + HERO_HEIGHT.max(legend) + CHART_CARD_HEIGHT + SECTION_HEIGHT;
    let table = table::natural_height(rows.min(MIN_VISIBLE_ROWS));
    window_height - above - dim::DIALOG_PADDING >= table
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

impl State {
    pub fn settings() -> window::Settings {
        window_settings(Size::new(680.0, 680.0), Size::new(560.0, 560.0))
    }

    pub fn title(&self) -> String {
        String::from("CPU usage")
    }

    pub fn on_open(&mut self, cx: &mut Cx) -> Task<Msg> {
        self.refresh(cx);
        Task::none()
    }

    pub fn on_close(&mut self, _cx: &mut Cx) {}

    pub fn update(&mut self, msg: Msg, cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::Refresh => self.refresh(cx),
            Msg::Frame => {
                self.view_t = now_ms() - model::REFRESH_MS;
                if let (true, Some(mx)) = (self.hover.active, self.hover_mouse_x) {
                    self.update_hover(mx);
                }
            }
            Msg::Chart(ChartEvent::Resized(plot)) => self.plot = plot,
            Msg::Chart(ChartEvent::Moved(p, plot)) => {
                self.plot = plot;
                self.pointer = Some(p);
                self.update_hover(p.x);
            }
            Msg::Chart(ChartEvent::Exited) => {
                self.pointer = None;
                self.hover_mouse_x = None;
                self.hover.active = false;
            }
            Msg::ToggleMeters => {
                self.meters_expanded = !self.meters_expanded;
                self.build_rows();
            }
        }
        Task::none()
    }

    pub fn signal(&mut self, _signal: &UiSignal, _cx: &mut Cx) {}

    pub fn key(&mut self, key: &Key, _modifiers: Modifiers, cx: &mut Cx) -> Task<Msg> {
        if matches!(key, Key::Named(Named::Escape)) {
            cx.act(Action::Close(Window::CpuOverlay));
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        let mut subs = vec![iced::time::every(Duration::from_millis(model::REFRESH_MS as u64)).map(|_| Msg::Refresh)];
        if self.history.last_poll_t > 0.0 {
            subs.push(iced::time::every(CHART_FRAME).map(|_| Msg::Frame));
        }
        Subscription::batch(subs)
    }

    fn build_rows(&mut self) {
        self.plugin_data = model::build_rows(&self.last_rows, &self.last_meters, self.meters_expanded);
    }

    fn refresh(&mut self, cx: &mut Cx) {
        let now = now_ms();
        let hist: Vec<f64> = Cx::json::<Vec<serde_json::Value>>(&cx.ctl().get_cpu_history())
            .iter()
            .map(|v| v.as_f64().unwrap_or(0.0))
            .collect();
        let all: Vec<CpuRow> = Cx::json::<Vec<serde_json::Value>>(&cx.ctl().get_plugin_cpu_json())
            .iter()
            .map(CpuRow::from_json)
            .collect();
        let out = self.history.refresh(now, &hist, all, CPU_SAMPLE.as_millis() as i32);
        self.last_rows = out.rows;
        self.last_meters = out.meters;
        self.build_rows();
        self.total_plugin_dsp = out.total;
        if let Some(p) = self.pointer {
            self.update_hover(p.x);
        }
    }

    fn update_hover(&mut self, mx: f32) {
        let plot = self.plot;
        if mx < plot.left() || mx > plot.right() || self.history.last_poll_t == 0.0 {
            self.hover.active = false;
            return;
        }
        self.hover_mouse_x = Some(mx);
        self.hover = self.history.hover_at(mx, plot, self.view_t);
    }

    fn legend<'a>(&'a self, c: Colors, available: f32) -> (Element<'a, Msg>, usize) {
        let items = self.history.chart_series();
        let mut widths = Vec::new();
        let mut chips = Vec::new();
        for s in items {
            let value = if s.live {
                model::format_value(&s.key, s.latest)
            } else {
                String::from("\u{2013}")
            };
            let width = 8.0
                + 6.0
                + widgets::text_width(&s.name, SANS, size::CAPTION)
                + 6.0
                + widgets::text_width(&value, MONO, size::MONO);
            widths.push(width);
            let color = chart::series_color(&c, s.slot);
            let chip: Element<'a, Msg> = row![
                container(space()).width(8).height(8).style(widgets::rounded_style(color, iced::Color::TRANSPARENT, 4.0)),
                text(s.name.clone())
                    .size(size::CAPTION)
                    .font(SANS)
                    .color(c.text_secondary)
                    .wrapping(text::Wrapping::None),
                text(value)
                    .size(size::MONO)
                    .font(MONO)
                    .color(c.text_muted)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(6)
            .height(LEGEND_ROW)
            .align_y(Vertical::Center)
            .into();
            chips.push(chip);
        }
        let measured = widths.iter().sum::<f32>() + LEGEND_SPACING * widths.len().saturating_sub(1) as f32;
        let width = measured.min(available.max(0.0)).ceil();
        let lines = wrapped_lines(&widths, LEGEND_SPACING, width);
        let legend = container(
            iced::widget::Row::with_children(chips)
                .spacing(LEGEND_SPACING)
                .wrap()
                .vertical_spacing(LEGEND_SPACING),
        )
        .width(width)
        .into();
        (legend, lines)
    }

    pub fn view<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let cpu = vcx.controller.cpu_usage().clone();
        let hero_font = widgets::sans(SEMIBOLD);
        let hero_w = widgets::text_width("Process CPU", SANS, size::CAPTION)
            .max(widgets::text_width(&cpu, hero_font, size::HERO))
            .max(widgets::text_width("last 60 s \u{b7} log scale", MONO, size::MONO));
        let row_w = vcx.size.width - 2.0 * dim::DIALOG_PADDING;
        let available = row_w - hero_w - 2.0 * HERO_SPACING;

        let (legend, legend_lines) = self.legend(c, available);
        let fits = table_fits(vcx.size.height, legend_lines, self.plugin_data.len());

        let hero_col = column![
            text("Process CPU").size(size::CAPTION).font(SANS).color(c.text_muted),
            text(cpu)
                .size(size::HERO)
                .font(hero_font)
                .color(c.text_primary)
                .wrapping(text::Wrapping::None),
            text("last 60 s \u{b7} log scale")
                .size(size::MONO)
                .font(MONO)
                .color(c.text_muted),
        ]
        .spacing(2);

        let hero_row = container(
            row![hero_col, space().width(Length::Fill), legend]
                .spacing(HERO_SPACING)
                .align_y(Vertical::Bottom),
        )
        .padding(Padding {
            top: 12.0,
            bottom: 12.0,
            ..Padding::ZERO
        });

        let chart = container(
            canvas(Chart {
                colors: c,
                history: &self.history,
                hover: &self.hover,
                view_t: self.view_t,
                mouse_y: self.pointer.map(|p| p.y).unwrap_or(0.0),
            })
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(CHART_CARD_HEIGHT)
        .style(widgets::card_style(c));
        let chart: Element<'a, Msg> = Element::from(chart).map(Msg::Chart);

        let section = container(
            row![
                container(widgets::section_label(c, "Plugin DSP load")).width(Length::Fill),
                rich_text(vec![
                    span::<(), iced::Font>("Total "),
                    span(model::format_pct(self.total_plugin_dsp)).color(c.text_primary),
                    span(" DSP"),
                ])
                .size(size::MONO)
                .font(MONO)
                .color(c.text_muted)
                .wrapping(text::Wrapping::None),
            ]
            .spacing(12)
            .align_y(Vertical::Center),
        )
        .padding(Padding {
            top: 20.0,
            bottom: 8.0,
            ..Padding::ZERO
        });

        let table = table::Table {
            colors: c,
            rows: &self.plugin_data,
            total: self.total_plugin_dsp,
            expanded: self.meters_expanded,
        }
        .view(!fits);

        let bar_room = if fits { 0.0 } else { dim::SCROLL_BAR_WIDTH + dim::SCROLL_GAP };
        let content = container(column![
            widgets::dialog_header(c, "CPU usage", "", None),
            hero_row,
            chart,
            section,
            table,
        ])
        .padding(Padding {
            top: 20.0,
            left: dim::DIALOG_PADDING,
            right: dim::DIALOG_PADDING - bar_room,
            bottom: dim::DIALOG_PADDING,
        })
        .width(Length::Fill);
        if fits {
            widgets::window_body(c, content.height(Length::Fill))
        } else {
            widgets::window_body(c, widgets::scroll(c, content).height(Length::Fill))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_legend_wraps_like_the_row_does() {
        assert_eq!(wrapped_lines(&[], 14.0, 100.0), 0);
        assert_eq!(wrapped_lines(&[40.0, 40.0], 14.0, 94.0), 1);
        assert_eq!(wrapped_lines(&[40.0, 40.0], 14.0, 93.0), 2);
        assert_eq!(wrapped_lines(&[200.0, 40.0], 14.0, 100.0), 2);
    }

    #[test]
    fn a_short_window_scrolls_as_a_whole() {
        assert!(table_fits(680.0, 2, 10));
        assert!(table_fits(560.0, 2, 1));
        assert!(!table_fits(560.0, 2, 10));
        assert!(!table_fits(400.0, 2, 1));
        assert!(!table_fits(680.0, 8, 10));
    }
}

mod chart;
mod model;
mod pipewire;
mod table;

use std::pin::Pin;
use std::time::{SystemTime, UNIX_EPOCH};

use iced::alignment::Vertical;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::{canvas, column, container, rich_text, row, space, span, text};
use iced::{window, Length, Padding, Size, Subscription, Task};
use crate::gui::Element;

use crate::gui::backend::shown::parse;
use crate::gui::screen::{window_settings, Action, Cx, Vcx, Window};
use crate::gui::theme::{dim, size, Colors};
use crate::gui::widgets::{self, MONO, SANS, SEMIBOLD};
use crate::pipewire::clock::NodeTiming;
use crate::ui::controller::{AppController, CPU_SAMPLE, UiSignal};

use chart::Chart;
use model::{CpuRow, History};

const CHART_CARD_HEIGHT: f32 = 220.0 + 12.0 + 8.0 + 2.0;
const LEGEND_SPACING: f32 = 14.0;
const LEGEND_ROW: f32 = 18.0;
const HERO_SPACING: f32 = 24.0;
const HERO_HEIGHT: f32 = 80.0;
const TITLE_HEIGHT: f32 = 28.0;
const SECTION_HEIGHT: f32 = 48.0;
const MIN_VISIBLE_ROWS: usize = 4;
const TABS: [&str; 2] = ["Plugins", "PipeWire"];

#[derive(Debug, Clone)]
pub enum Msg {
    ToggleMeters,
    Tab(usize),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Plugins,
    PipeWire,
}

#[derive(Default)]
pub struct State {
    tab: Tab,
    graph: Vec<NodeTiming>,
    history: History,
    plugin_data: Vec<CpuRow>,
    last_rows: Vec<CpuRow>,
    last_meters: Vec<CpuRow>,
    total_plugin_dsp: f64,
    meters_expanded: bool,
}

pub fn usage(ctl: Pin<&mut AppController>) -> Vec<CpuRow> {
    parse::<Vec<serde_json::Value>>(&ctl.get_plugin_cpu_json()).iter().map(CpuRow::from_json).collect()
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

    pub fn on_open(&mut self, _cx: &mut Cx) -> Task<Msg> {
        Task::none()
    }

    pub fn on_close(&mut self, _cx: &mut Cx) {}

    pub fn update(&mut self, msg: Msg, _cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::ToggleMeters => {
                self.meters_expanded = !self.meters_expanded;
                self.build_rows();
            }
            Msg::Tab(index) => self.tab = if index == 1 { Tab::PipeWire } else { Tab::Plugins },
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
        Subscription::none()
    }

    fn build_rows(&mut self) {
        self.plugin_data = model::build_rows(&self.last_rows, &self.last_meters, self.meters_expanded);
    }

    pub fn on_pipewire(&self) -> bool {
        self.tab == Tab::PipeWire
    }

    pub fn show_pipewire(&mut self) {
        self.tab = Tab::PipeWire;
    }

    pub fn show_graph(&mut self, rows: Vec<NodeTiming>, _cx: &mut Cx) {
        self.graph = rows;
    }

    fn tabs<'a>(&self, c: Colors) -> Element<'a, Msg> {
        widgets::segmented(c, &TABS, if self.on_pipewire() { 1 } else { 0 }, Msg::Tab)
    }

    fn pipewire_view<'a>(&'a self, c: Colors) -> Element<'a, Msg> {
        let section = container(
            row![
                container(widgets::section_label(c, "PipeWire graph")).width(Length::Fill),
                text(pipewire::summary(&self.graph))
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
        let content = container(column![
            widgets::dialog_header(c, "CPU usage", "", Some(self.tabs(c))),
            section,
            pipewire::Table { colors: c, rows: &self.graph }.view(),
        ])
        .padding(Padding {
            top: 20.0,
            left: dim::DIALOG_PADDING,
            right: dim::DIALOG_PADDING,
            bottom: dim::DIALOG_PADDING,
        })
        .width(Length::Fill)
        .height(Length::Fill);
        widgets::window_body(c, content)
    }

    pub fn show_usage(&mut self, all: Vec<CpuRow>, cx: &mut Cx) {
        let out = self.history.refresh(now_ms(), &cx.shown.cpu_history, all, CPU_SAMPLE.as_millis() as i32);
        self.last_rows = out.rows;
        self.last_meters = out.meters;
        self.build_rows();
        self.total_plugin_dsp = out.total;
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
        if self.on_pipewire() {
            return self.pipewire_view(c);
        }
        let cpu = vcx.shown.status.cpu_usage.clone();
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
            })
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(CHART_CARD_HEIGHT)
        .style(widgets::card_style(c));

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
            widgets::dialog_header(c, "CPU usage", "", Some(self.tabs(c))),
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

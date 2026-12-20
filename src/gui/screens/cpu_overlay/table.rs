
use iced::alignment::{Horizontal, Vertical};
use iced::font::Weight;
use iced::widget::{column, container, mouse_area, responsive, row, space, stack, svg, text, Column};
use iced::{Border, Color, Length, Padding, Size};
use crate::gui::Element;

use super::model::{self, CpuRow};
use super::Msg;
use crate::gui::glyphs;
use crate::gui::theme::{dim, size, Colors};
use crate::gui::widgets::{self, MONO, SANS};

const COL_DSP: f32 = 72.0;
const COL_TIME: f32 = 64.0;
const COL_SHARE: f32 = 150.0;
const COL_GAP: f32 = 12.0;
const PAD_X: f32 = dim::CARD_PADDING;
const SHARE_BAR: f32 = COL_SHARE - 10.0 - 8.0 - 32.0;

const MIN_NAME: f32 = 130.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Columns {
    share: bool,
    times: bool,
    name: f32,
}

impl Columns {
    fn for_width(row_w: f32) -> Self {
        let name = row_w - 2.0 * PAD_X - COL_GAP - COL_DSP;
        let times = 2.0 * (COL_GAP + COL_TIME);
        let share = COL_GAP + COL_SHARE;
        if name - times - share >= MIN_NAME {
            Self { share: true, times: true, name: name - times - share }
        } else if name - times >= MIN_NAME {
            Self { share: false, times: true, name: name - times }
        } else {
            Self { share: false, times: false, name }
        }
    }
}

pub fn natural_height(rows: usize) -> f32 {
    2.0 + dim::ROW_TABLE_HEADER + rows.max(1) as f32 * dim::ROW_TABLE
}

pub struct Table<'a> {
    pub colors: Colors,
    pub rows: &'a [CpuRow],
    pub total: f64,
    pub expanded: bool,
}

fn header_cell<'a>(c: Colors, label: &str, width: Length, align: Horizontal) -> Element<'a, Msg> {
    container(
        text(label.to_uppercase())
            .size(size::TABLE_HEADER)
            .font(MONO)
            .color(c.text_muted)
            .wrapping(text::Wrapping::None),
    )
    .width(width)
    .align_x(align)
    .center_y(Length::Fill)
    .into()
}

fn number_cell<'a>(content: String, width: f32, color: Color) -> Element<'a, Msg> {
    container(
        text(content)
            .size(size::CAPTION)
            .font(MONO)
            .color(color)
            .wrapping(text::Wrapping::None),
    )
    .width(width)
    .align_x(Horizontal::Right)
    .into()
}

fn sub_line<'a>(content: String, color: Color, width: f32) -> Element<'a, Msg> {
    text(widgets::elide(&content, MONO, size::BADGE, width.max(0.0)))
        .size(size::BADGE)
        .font(MONO)
        .color(color)
        .wrapping(text::Wrapping::None)
        .into()
}

impl<'a> Table<'a> {
    pub fn view(self, whole: bool) -> Element<'a, Msg> {
        let c = self.colors;
        let height = if whole { Length::Fixed(natural_height(self.rows.len())) } else { Length::Fill };
        container(responsive(move |size| self.body(size)))
            .width(Length::Fill)
            .height(height)
            .style(widgets::card_style(c))
            .into()
    }

    fn body(&self, card: Size) -> Element<'a, Msg> {
        let c = self.colors;
        let list_h = (card.height - 2.0 - dim::ROW_TABLE_HEADER).max(0.0);
        let list_w = (card.width - 2.0).max(0.0);
        let bar = self.rows.len() as f32 * dim::ROW_TABLE > list_h;
        let bar_room = if bar {
            dim::SCROLL_BAR_WIDTH + 2.0 * dim::SCROLL_GAP
        } else {
            0.0
        };

        let row_w = list_w - bar_room;
        let columns = Columns::for_width(row_w);
        let mut cells = row![
            header_cell(c, "Plugin", Length::Fill, Horizontal::Left),
            header_cell(c, "DSP %", Length::Fixed(COL_DSP), Horizontal::Right),
        ];
        if columns.times {
            cells = cells
                .push(header_cell(c, "Avg", Length::Fixed(COL_TIME), Horizontal::Right))
                .push(header_cell(c, "Last", Length::Fixed(COL_TIME), Horizontal::Right));
        }
        if columns.share {
            cells = cells.push(
                container(header_cell(c, "Share of total", Length::Fill, Horizontal::Left))
                    .padding(Padding {
                        left: 10.0,
                        ..Padding::ZERO
                    })
                    .width(COL_SHARE),
            );
        }
        let header = column![
            container(cells.spacing(COL_GAP).height(Length::Fill))
            .padding(Padding {
                left: PAD_X,
                right: PAD_X + bar_room,
                ..Padding::ZERO
            })
            .height(dim::ROW_TABLE_HEADER - 1.0),
            widgets::divider(c, false, false),
        ]
        .width(list_w);

        let count = self.rows.len();
        let mut items = Column::new().width(Length::Fill);
        for (index, plugin) in self.rows.iter().enumerate() {
            items = items.push(self.row(plugin, row_w, columns, index + 1 < count));
        }
        let list: Element<'a, Msg> = if bar {
            container(widgets::scroll(c, items).height(Length::Fill))
                .padding(Padding {
                    right: dim::SCROLL_GAP,
                    ..Padding::ZERO
                })
                .into()
        } else {
            widgets::scroll(c, items).height(Length::Fill).into()
        };
        let mut area = stack![list].width(list_w).height(list_h);
        if self.rows.is_empty() {
            area = area.push(
                container(
                    text("No active plugins")
                        .size(size::CAPTION)
                        .font(SANS)
                        .color(c.text_muted),
                )
                .center(Length::Fill),
            );
        }
        container(column![header, area])
            .padding(Padding {
                top: 1.0,
                left: 1.0,
                right: 1.0,
                bottom: 1.0,
            })
            .into()
    }

    fn row(&self, plugin: &CpuRow, row_w: f32, columns: Columns, divider: bool) -> Element<'a, Msg> {
        let c = self.colors;
        let dsp = plugin.dsp_percent;
        let share = if self.total > 0.0 { dsp / self.total } else { 0.0 };
        let series_colour = match plugin.slot {
            Some(slot) if slot >= 0 => c.chart_series.get(slot as usize).copied().unwrap_or(c.text_muted),
            _ => c.text_muted,
        };
        let has_worker = plugin.worker_percent > 0.0;

        let mut text_w = columns.name - 8.0 - 8.0;
        if plugin.child {
            text_w -= 22.0;
        }
        if plugin.is_group {
            text_w -= 12.0 + 8.0;
        }
        let text_w = text_w.max(0.0);

        let mut lead = row![].spacing(8).align_y(Vertical::Center);
        if plugin.child {
            lead = lead.push(space().width(22.0 - 8.0));
        }
        if plugin.is_group {
            let chevron: Element<'a, Msg> = match glyphs::turned_handle("chevronRight", if self.expanded { 90 } else { 0 }) {
                Some(handle) => {
                    let tint = c.text_icon;
                    svg(handle)
                        .width(12)
                        .height(12)
                        .style(move |_, _| svg::Style { color: Some(tint) })
                        .into()
                }
                None => space().width(12).height(12).into(),
            };
            lead = lead.push(chevron);
        }
        let child = plugin.child;
        lead = lead.push(
            container(space())
                .width(8)
                .height(8)
                .style(move |_| container::Style {
                    background: if child { None } else { Some(series_colour.into()) },
                    border: Border {
                        color: series_colour,
                        width: if child { 1.5 } else { 0.0 },
                        radius: 4.0.into(),
                    },
                    ..container::Style::default()
                }),
        );

        let weight = if child { Weight::Normal } else { Weight::Medium };
        let name_font = widgets::sans(weight);
        let mut lines = column![text(widgets::elide(&plugin.name, name_font, size::BODY, text_w))
            .size(size::BODY)
            .font(name_font)
            .color(if child { c.text_secondary } else { c.text_primary })
            .wrapping(text::Wrapping::None)];
        if has_worker {
            lines = lines.push(sub_line(model::worker_line(plugin), c.text_muted, text_w));
        }
        let timing = model::format_timing(plugin);
        if !timing.is_empty() {
            lines = lines.push(sub_line(timing, c.text_muted, text_w));
        }
        if plugin.overruns > 0.0 {
            lines = lines.push(sub_line(model::overrun_line(plugin), c.meter_hot, text_w));
        }
        lead = lead.push(container(lines).width(Length::Fill));

        let fill_w = if share > 0.0 {
            (share.min(1.0) as f32 * SHARE_BAR).max(6.0)
        } else {
            0.0
        };
        let track = c.bg_subtle;
        let share_bar = stack![
            container(space()).width(SHARE_BAR).height(6).style(move |_| container::Style {
                background: Some(track.into()),
                border: Border {
                    radius: 3.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }),
            container(space()).width(fill_w).height(6).style(move |_| container::Style {
                background: Some(series_colour.into()),
                border: Border {
                    radius: 3.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }),
        ];
        let share_cell = container(
            row![
                share_bar,
                container(
                    text(model::share_text(share))
                        .size(size::MONO)
                        .font(MONO)
                        .color(c.text_muted)
                        .wrapping(text::Wrapping::None),
                )
                .width(32)
                .align_x(Horizontal::Right),
            ]
            .spacing(8)
            .align_y(Vertical::Center),
        )
        .padding(Padding {
            left: 10.0,
            ..Padding::ZERO
        })
        .width(COL_SHARE);

        let mut content = row![
            container(lead).width(Length::Fill),
            number_cell(model::format_pct(dsp), COL_DSP, c.text_primary),
        ];
        if columns.times {
            content = content
                .push(number_cell(model::format_us(plugin.avg_us), COL_TIME, c.text_muted))
                .push(number_cell(model::format_us(plugin.last_us), COL_TIME, c.text_muted));
        }
        if columns.share {
            content = content.push(share_cell);
        }
        let content = content.spacing(COL_GAP).align_y(Vertical::Center);

        let body = container(content)
            .padding(Padding::from([0.0, PAD_X]))
            .center_y(Length::Fill)
            .width(row_w);
        let cell: Element<'a, Msg> = if divider {
            stack![
                body,
                column![space().height(Length::Fill), widgets::divider(c, false, false)]
            ]
            .width(row_w)
            .height(dim::ROW_TABLE)
            .into()
        } else {
            container(body).width(row_w).height(dim::ROW_TABLE).into()
        };
        if plugin.is_group {
            mouse_area(cell)
                .on_press(Msg::ToggleMeters)
                .interaction(iced::mouse::Interaction::Pointer)
                .into()
        } else {
            cell
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_tables_drop_columns_before_the_plugin_name() {
        let wide = Columns::for_width(630.0);
        assert!(wide.share && wide.times);
        let medium = Columns::for_width(440.0);
        assert!(!medium.share && medium.times && medium.name >= MIN_NAME);
        let narrow = Columns::for_width(300.0);
        assert!(!narrow.share && !narrow.times && narrow.name >= MIN_NAME);
    }
}

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, responsive, row, stack, text, Column};
use iced::{Color, Length, Padding, Size};
use crate::gui::Element;

use super::Msg;
use crate::gui::theme::{dim, size, Colors};
use crate::gui::widgets::{self, MONO, SANS};
use crate::pipewire::clock::NodeTiming;

const ROW: f32 = 28.0;
const PAD_X: f32 = dim::CARD_PADDING;
const COL_GAP: f32 = 10.0;
const COL_ID: f32 = 40.0;
const COL_QUANT: f32 = 48.0;
const COL_RATE: f32 = 52.0;
const COL_TIME: f32 = 60.0;
const COL_SHARE: f32 = 40.0;
const COL_XRUNS: f32 = 48.0;
const INDENT: f32 = 16.0;
const MIN_NAME: f32 = 130.0;
const HOT: f64 = 0.7;
const OVER: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Columns {
    pub ids: bool,
    pub times: bool,
    pub name: f32,
}

impl Columns {
    pub fn for_width(row_w: f32) -> Self {
        let base = row_w - 2.0 * PAD_X - 2.0 * (COL_GAP + COL_SHARE) - (COL_GAP + COL_QUANT) - (COL_GAP + COL_XRUNS);
        let ids = 2.0 * COL_GAP + COL_ID + COL_RATE;
        let times = 2.0 * (COL_GAP + COL_TIME);
        if base - ids - times >= MIN_NAME {
            Self { ids: true, times: true, name: base - ids - times }
        } else if base - ids >= MIN_NAME {
            Self { ids: true, times: false, name: base - ids }
        } else {
            Self { ids: false, times: false, name: base.max(0.0) }
        }
    }
}

pub fn time_text(ns: Option<u64>) -> String {
    match ns {
        None => "\u{2013}".to_string(),
        Some(ns) if ns < 1_000_000 => format!("{:.1} \u{b5}s", ns as f64 / 1_000.0),
        Some(ns) if ns < 1_000_000_000 => format!("{:.1} ms", ns as f64 / 1_000_000.0),
        Some(ns) => format!("{:.1} s", ns as f64 / 1_000_000_000.0),
    }
}

pub fn share_text(share: Option<f64>) -> String {
    share.map_or_else(|| "\u{2013}".to_string(), |share| format!("{share:.2}"))
}

pub fn summary(rows: &[NodeTiming]) -> String {
    let drivers = rows.iter().filter(|r| r.is_driver()).count();
    let nodes = rows.len();
    let xruns: u64 = rows.iter().map(|r| r.xruns).sum();
    format!(
        "{drivers} {} \u{b7} {nodes} {} \u{b7} {xruns} {}",
        if drivers == 1 { "driver" } else { "drivers" },
        if nodes == 1 { "node" } else { "nodes" },
        if xruns == 1 { "xrun" } else { "xruns" },
    )
}

fn share_color(c: Colors, share: Option<f64>) -> Color {
    match share {
        Some(s) if s >= OVER => c.meter_clip,
        Some(s) if s >= HOT => c.meter_hot,
        _ => c.text_secondary,
    }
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

fn cell<'a>(content: String, width: f32, color: Color) -> Element<'a, Msg> {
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

pub struct Table<'a> {
    pub colors: Colors,
    pub rows: &'a [NodeTiming],
}

impl<'a> Table<'a> {
    pub fn view(self) -> Element<'a, Msg> {
        let c = self.colors;
        container(responsive(move |size| self.body(size)))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(widgets::card_style(c))
            .into()
    }

    fn body(&self, card: Size) -> Element<'a, Msg> {
        let c = self.colors;
        let list_h = (card.height - 2.0 - dim::ROW_TABLE_HEADER).max(0.0);
        let list_w = (card.width - 2.0).max(0.0);
        let bar = self.rows.len() as f32 * ROW > list_h;
        let bar_room = if bar { dim::SCROLL_BAR_WIDTH + 2.0 * dim::SCROLL_GAP } else { 0.0 };
        let row_w = list_w - bar_room;
        let columns = Columns::for_width(row_w);

        let mut cells = row![header_cell(c, "Node", Length::Fill, Horizontal::Left)];
        if columns.ids {
            cells = cells.push(header_cell(c, "ID", Length::Fixed(COL_ID), Horizontal::Right));
        }
        cells = cells.push(header_cell(c, "Quant", Length::Fixed(COL_QUANT), Horizontal::Right));
        if columns.ids {
            cells = cells.push(header_cell(c, "Rate", Length::Fixed(COL_RATE), Horizontal::Right));
        }
        if columns.times {
            cells = cells
                .push(header_cell(c, "Wait", Length::Fixed(COL_TIME), Horizontal::Right))
                .push(header_cell(c, "Busy", Length::Fixed(COL_TIME), Horizontal::Right));
        }
        cells = cells
            .push(header_cell(c, "W/Q", Length::Fixed(COL_SHARE), Horizontal::Right))
            .push(header_cell(c, "B/Q", Length::Fixed(COL_SHARE), Horizontal::Right))
            .push(header_cell(c, "Xruns", Length::Fixed(COL_XRUNS), Horizontal::Right));
        let header = column![
            container(cells.spacing(COL_GAP).height(Length::Fill))
                .padding(Padding { left: PAD_X, right: PAD_X + bar_room, ..Padding::ZERO })
                .height(dim::ROW_TABLE_HEADER - 1.0),
            widgets::divider(c, false, false),
        ]
        .width(list_w);

        let mut items = Column::new().width(Length::Fill);
        for (index, node) in self.rows.iter().enumerate() {
            items = items.push(self.row(node, columns, index > 0));
        }
        let list: Element<'a, Msg> = if bar {
            container(widgets::scroll(c, items).height(Length::Fill))
                .padding(Padding { right: dim::SCROLL_GAP, ..Padding::ZERO })
                .into()
        } else {
            widgets::scroll(c, items).height(Length::Fill).into()
        };
        let mut area = stack![list].width(list_w).height(list_h);
        if self.rows.is_empty() {
            area = area.push(
                container(text("Nothing is playing").size(size::CAPTION).font(SANS).color(c.text_muted))
                    .center(Length::Fill),
            );
        }
        container(column![header, area]).padding(1).into()
    }

    fn row(&self, node: &NodeTiming, columns: Columns, divider: bool) -> Element<'a, Msg> {
        let c = self.colors;
        let driver = node.is_driver();
        let indent = if driver { 0.0 } else { INDENT };
        let name = widgets::elide(&node.name, SANS, size::CAPTION, (columns.name - indent).max(0.0));
        let name = container(
            text(name)
                .size(size::CAPTION)
                .font(SANS)
                .color(if driver { c.text_primary } else { c.text_secondary })
                .wrapping(text::Wrapping::None),
        )
        .padding(Padding { left: indent, ..Padding::ZERO })
        .width(Length::Fill);
        let muted = c.text_muted;
        let mut cells = row![name];
        if columns.ids {
            cells = cells.push(cell(node.id.to_string(), COL_ID, muted));
        }
        cells = cells.push(cell(node.quantum.to_string(), COL_QUANT, c.text_secondary));
        if columns.ids {
            cells = cells.push(cell(node.rate.to_string(), COL_RATE, muted));
        }
        if columns.times {
            cells = cells
                .push(cell(time_text(node.wait_ns), COL_TIME, c.text_secondary))
                .push(cell(time_text(node.busy_ns), COL_TIME, share_color(c, node.busy_share())));
        }
        let busy = node.busy_share();
        cells = cells
            .push(cell(share_text(node.wait_share()), COL_SHARE, c.text_secondary))
            .push(cell(share_text(busy), COL_SHARE, share_color(c, busy)))
            .push(cell(node.xruns.to_string(), COL_XRUNS, if node.xruns > 0 { c.meter_hot } else { muted }));
        let line = container(cells.spacing(COL_GAP).align_y(Vertical::Center))
            .padding(Padding::from([0.0, PAD_X]))
            .center_y(ROW)
            .width(Length::Fill);
        if driver && divider {
            column![widgets::divider(c, false, false), line].into()
        } else {
            line.into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u32, driver: u32, xruns: u64) -> NodeTiming {
        NodeTiming {
            id,
            name: format!("node {id}"),
            driver,
            quantum: 256,
            rate: 48000,
            wait_ns: Some(12_300),
            busy_ns: Some(1_500_000),
            period_ns: 5_333_333,
            xruns,
            detached: false,
        }
    }

    #[test]
    fn times_read_in_the_unit_that_fits() {
        assert_eq!(time_text(Some(12_345)), "12.3 \u{b5}s");
        assert_eq!(time_text(Some(1_500_000)), "1.5 ms");
        assert_eq!(time_text(Some(2_000_000_000)), "2.0 s");
        assert_eq!(time_text(None), "\u{2013}");
        assert_eq!(share_text(Some(0.281)), "0.28");
        assert_eq!(share_text(None), "\u{2013}");
    }

    #[test]
    fn the_summary_counts_drivers_nodes_and_xruns() {
        let rows = [node(1, 1, 0), node(2, 1, 2), node(3, 1, 1)];
        assert_eq!(summary(&rows), "1 driver \u{b7} 3 nodes \u{b7} 3 xruns");
        assert_eq!(summary(&[]), "0 drivers \u{b7} 0 nodes \u{b7} 0 xruns");
    }

    #[test]
    fn narrow_tables_drop_times_then_ids() {
        assert!(Columns::for_width(800.0).ids && Columns::for_width(800.0).times);
        assert!(Columns::for_width(630.0).times);
        assert!(!Columns::for_width(500.0).times && Columns::for_width(500.0).ids);
        assert!(!Columns::for_width(380.0).ids);
        assert!(Columns::for_width(800.0).name >= MIN_NAME);
    }

    #[test]
    fn busy_colour_warns_near_the_deadline() {
        let c = crate::gui::theme::Colors::resolve("zest", true);
        assert_eq!(share_color(c, Some(0.2)), c.text_secondary);
        assert_eq!(share_color(c, Some(0.8)), c.meter_hot);
        assert_eq!(share_color(c, Some(1.2)), c.meter_clip);
    }
}

use iced::alignment::Vertical;
use iced::widget::{column, container, row, text};
use iced::{Border, Length, Padding};
use crate::gui::Element;

use super::Msg;
use crate::gui::theme::{radius, size, Colors};
use crate::gui::widgets::{self, MONO, SANS};

pub struct Row {
    pub keys: &'static [&'static [&'static str]],
    pub text: &'static str,
}

pub struct Section {
    pub title: &'static str,
    pub rows: &'static [Row],
}

pub const SECTIONS: &[Section] = &[
    Section {
        title: "Move around",
        rows: &[
            Row { keys: &[&["Wheel"]], text: "Zoom around the cursor, or pan when the top bar's Scroll switch is on Pan. Touchpad scrolling always pans" },
            Row { keys: &[&["Ctrl", "Wheel"]], text: "Do the other one: pan up and down in Zoom mode, zoom in Pan mode" },
            Row { keys: &[&["Shift", "Wheel"]], text: "Pan sideways (a tilting wheel or a sideways touchpad swipe does too)" },
            Row { keys: &[&["Middle-drag"]], text: "Pan the canvas" },
            Row { keys: &[&["Left-drag"]], text: "On empty canvas: pan, or draw a selection box when Preferences \u{203a} Drag on empty canvas is Select" },
            Row { keys: &[&["Space"]], text: "Hold and move the mouse: pan from anywhere, even over a node or while dragging a node or a wire" },
            Row { keys: &[&["Shift"]], text: "Hold and drag on empty canvas: do the other one (select instead of pan, or pan instead of select)" },
            Row { keys: &[&["W"]], text: "Switch what a left-drag on empty canvas does: pan or select" },
            Row { keys: &[&["Home"]], text: "Fit the whole graph to the view" },
            Row { keys: &[&["F"]], text: "Frame the selected nodes (everything when none are selected)" },
            Row { keys: &[&["Ctrl", "="]], text: "Zoom in" },
            Row { keys: &[&["Ctrl", "-"]], text: "Zoom out" },
            Row { keys: &[&["Ctrl", "0"]], text: "Reset zoom to 100 %" },
        ],
    },
    Section {
        title: "Select",
        rows: &[
            Row { keys: &[&["Click"]], text: "Select a node, a wire or a do-not-connect line" },
            Row { keys: &[&["Ctrl", "Click"]], text: "Add to or remove from the selection" },
            Row { keys: &[&["Shift"], &["Ctrl"]], text: "Hold while drawing a selection box to add to the selection" },
            Row { keys: &[&["Ctrl", "A"]], text: "Select all nodes and wires (not do-not-connect rules)" },
            Row { keys: &[&["Esc"]], text: "Cancel placing or wiring, then clear the selection, then leave a subgraph" },
        ],
    },
    Section {
        title: "Connect and edit",
        rows: &[
            Row { keys: &[&["Drag"]], text: "From a pin to a pin: connect. Drag a node to move it" },
            Row { keys: &[&["Right-drag"]], text: "From a pin to a pin: never connect these (a red line)" },
            Row { keys: &[&["Shift"]], text: "Hold while dragging a wire: connect all of the node's ports, starting at the port you drop on" },
            Row { keys: &[&["Wheel"]], text: "Over a volume slider: change it in 5 % steps. Double-click the slider for 100 %" },
            Row { keys: &[&["Delete"], &["Backspace"]], text: "Disconnect the selected wires, remove the selected plugins, subgraphs and virtual devices, hide the other selected nodes (it asks before removing or hiding), and remove the selected do-not-connect rules" },
            Row { keys: &[&["\u{2190}", "\u{2191}", "\u{2192}", "\u{2193}"]], text: "Nudge the selected nodes one grid step (1 px, or 10 px with Shift, when snap to grid is off)" },
            Row { keys: &[&["Shift", "Drag"]], text: "Snap a node to nearby nodes (when snap to grid is off)" },
            Row { keys: &[&["Ctrl", "Z"]], text: "Undo a move, a wire, an Auto layout or a hidden node" },
            Row { keys: &[&["Ctrl", "Shift", "Z"], &["Ctrl", "Y"]], text: "Redo" },
            Row { keys: &[&["Double-click"]], text: "Open a subgraph" },
            Row { keys: &[&["Right-click"]], text: "Menus for nodes, wires, pins, do-not-connect lines and the canvas" },
        ],
    },
    Section {
        title: "Layout",
        rows: &[
            Row { keys: &[&["L"]], text: "Auto layout. Pinned nodes stay where they are" },
            Row { keys: &[&["Shift", "L"]], text: "Auto layout including pinned nodes" },
        ],
    },
    Section {
        title: "Application",
        rows: &[
            Row { keys: &[&["Ctrl", "F"]], text: "Search nodes and ports" },
            Row { keys: &[&["Ctrl", "S"]], text: "Save every modified plugin's settings into its selected preset" },
            Row { keys: &[&["F1"], &["?"]], text: "Show this list" },
            Row { keys: &[&["Ctrl", "Q"]], text: "Quit" },
        ],
    },
];

pub const WIDTH: f32 = 700.0;

pub fn max_height(window_height: f32) -> f32 {
    (window_height - 230.0).max(240.0)
}

fn cap<'a>(c: Colors, label: &'static str) -> Element<'a, Msg> {
    let w = (widgets::text_width(label, MONO, size::BADGE) + 12.0).max(20.0);
    container(text(label).size(size::BADGE).font(MONO).color(c.text_icon))
        .width(w)
        .center_y(20)
        .align_x(iced::alignment::Horizontal::Center)
        .style(move |_| container::Style {
            background: Some(c.bg_subtle.into()),
            border: Border {
                color: c.border_strong,
                width: 1.0,
                radius: radius::TAG.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn shortcut_row<'a>(c: Colors, r: &'static Row) -> Element<'a, Msg> {
    let mut keys = row![].spacing(4);
    for (i, alt) in r.keys.iter().enumerate() {
        if i > 0 {
            keys = keys.push(
                container(text("or").size(size::CAPTION).font(SANS).color(c.text_muted))
                    .padding(Padding {
                        right: 2.0,
                        ..Padding::ZERO
                    })
                    .center_y(20),
            );
        }
        for (j, key) in alt.iter().enumerate() {
            if j > 0 {
                keys = keys.push(
                    container(text("+").size(size::BADGE).font(MONO).color(c.text_muted)).center_y(20),
                );
            }
            keys = keys.push(cap(c, key));
        }
    }
    row![
        container(keys.wrap().vertical_spacing(4)).width(220),
        container(
            text(r.text)
                .size(size::BODY)
                .font(SANS)
                .color(c.text_primary)
                .width(Length::Fill)
        )
        .padding(Padding {
            top: 1.0,
            ..Padding::ZERO
        })
        .width(Length::Fill),
    ]
    .spacing(16)
    .align_y(Vertical::Top)
    .width(Length::Fill)
    .into()
}

pub fn body<'a>(c: Colors, window_height: f32) -> Element<'a, Msg> {
    let mut content = column![].spacing(4).width(Length::Fill);
    for (i, section) in SECTIONS.iter().enumerate() {
        let mut block = column![widgets::section_label(c, section.title)].spacing(8).width(Length::Fill);
        for r in section.rows {
            block = block.push(shortcut_row(c, r));
        }
        content = content.push(container(block).width(Length::Fill).padding(Padding {
            top: if i > 0 { 14.0 } else { 0.0 },
            bottom: 4.0,
            ..Padding::ZERO
        }));
    }
    container(widgets::scroll(c, content).width(Length::Fill).height(Length::Shrink))
        .max_height(max_height(window_height))
        .width(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_has_rows_with_keys() {
        assert_eq!(SECTIONS.len(), 5);
        assert_eq!(SECTIONS.iter().map(|s| s.rows.len()).sum::<usize>(), 35);
        assert!(SECTIONS.iter().all(|s| s.rows.iter().all(|r| !r.keys.is_empty() && !r.text.is_empty())));
    }

    #[test]
    fn height_is_capped_by_the_window() {
        assert_eq!(max_height(800.0), 570.0);
        assert_eq!(max_height(300.0), 240.0);
    }
}

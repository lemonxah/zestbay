use iced::alignment::Vertical;
use iced::widget::{button, column, container, pin, row, space, stack, text};
use iced::{Length, Padding, Point};
use crate::gui::Element;

use crate::gui::graph::flow::FlowStyle;
use super::field_watch::watch;
use super::{style, view_tools, MenuKind, Msg, State};
use crate::gui::glyphs::LOGO_MARK_BOX;
use crate::gui::graph::DENSITY_PRESETS;
use crate::gui::graph::CARD_PRESETS;
use crate::gui::screen::{Vcx, Window};
use crate::gui::theme::{dim, radius, size, Colors};
use crate::gui::widgets::{self, sans, MenuEntry, MenuItem, MEDIUM, MONO, SEMIBOLD};

pub const SEARCH_ID: &str = "main-toolbar-search";
const LOGO_SIZE: f32 = 26.0;
const SPACING: f32 = 8.0;
const DIVIDER: f32 = 4.0 + 1.0 + 4.0;
const ICON_BUTTON: f32 = dim::CONTROL_HEIGHT;
const SEARCH_MIN: f32 = 160.0;
const SEARCH_MAX: f32 = 280.0;
const MENU_GAP: f32 = 6.0;
const SESSION_MENU_WIDTH: f32 = 220.0;
const SESSION_ITEM_WIDTH: f32 = 208.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Widths {
    pub logo: f32,
    pub title: f32,
    pub session: f32,
    pub add: f32,
    pub rules: f32,
    pub tempo: f32,
    pub tools: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub two_rows: bool,
    pub height: f32,
    pub search_w: f32,
    pub session_x: f32,
    pub tempo_x: f32,
    pub tempo_w: f32,
    pub tools_x: f32,
    pub tools_y: f32,
    pub menu_x: f32,
}

pub fn one_row_width(w: &Widths) -> f32 {
    dim::TOOLBAR_PADDING * 2.0
        + 11.0 * SPACING
        + w.logo
        + w.title
        + 5.0
        + w.session
        + 12.0
        + SEARCH_MIN
        + w.add
        + w.rules
        + w.tempo
        + 8.0
        + 1.0
        + 8.0
        + w.tools
        + 1.0
        + 8.0
        + ICON_BUTTON
        + ICON_BUTTON
}

pub fn layout(window_w: f32, w: &Widths) -> Bar {
    let pad = dim::TOOLBAR_PADDING;
    let two_rows = window_w < one_row_width(w);
    let items: f32 = if two_rows { 11.0 } else { 13.0 };
    let tools_inline = if two_rows { 0.0 } else { DIVIDER + w.tools };
    let fixed = w.logo + w.title + 5.0 + w.session + 12.0 + w.add + w.rules + w.tempo + tools_inline + DIVIDER
        + ICON_BUTTON * 2.0;
    let free = window_w - pad * 2.0 - (items - 1.0) * SPACING - fixed;
    let search_w = free.clamp(SEARCH_MIN, SEARCH_MAX);
    let filler = (free - search_w).max(0.0);
    let session_x = pad + w.logo + SPACING + 4.0 + w.title + 1.0 + SPACING;
    let search_x = session_x + w.session + 12.0 + SPACING;
    let add_x = search_x + search_w + SPACING + filler + SPACING;
    let rules_x = add_x + w.add + SPACING;
    let tempo_x = rules_x + w.rules + SPACING;
    let mut x = tempo_x + w.tempo + SPACING;
    let (tools_x, tools_y) = if two_rows {
        (pad, dim::TOOLBAR_HEIGHT - 2.0)
    } else {
        x += DIVIDER + SPACING;
        let at = x;
        x += w.tools + SPACING;
        (at, (dim::TOOLBAR_HEIGHT - dim::CONTROL_HEIGHT) / 2.0)
    };
    let settings_x = x + DIVIDER + SPACING;
    let menu_x = settings_x + ICON_BUTTON + SPACING;
    Bar {
        two_rows,
        height: dim::TOOLBAR_HEIGHT + if two_rows { dim::CONTROL_HEIGHT + 8.0 } else { 0.0 },
        search_w,
        session_x,
        tempo_x,
        tempo_w: w.tempo,
        tools_x,
        tools_y,
        menu_x,
    }
}

fn button_width(label: &str, weight: iced::font::Weight, icons: f32) -> f32 {
    (widgets::text_width(label, sans(weight), size::BUTTON) + icons + 24.0).max(dim::CONTROL_HEIGHT)
}

fn pill_width(count: &str) -> f32 {
    (widgets::text_width(count, MONO, size::BADGE) + 10.0).max(20.0)
}

pub fn widths(state: &State, vcx: &Vcx) -> Widths {
    let enabled = vcx.shown.status.patchbay_enabled;
    let rules_row = if enabled { 7.0 + 8.0 } else { 0.0 }
        + widgets::text_width("Rules", sans(MEDIUM), size::BUTTON)
        + 8.0
        + pill_width(&state.rule_count.to_string());
    let tempo = super::tempo::label(&super::tempo::shown(&vcx.shown.status));
    Widths {
        logo: LOGO_SIZE * LOGO_MARK_BOX[2] / LOGO_MARK_BOX[3],
        title: widgets::text_width("Current Session", sans(SEMIBOLD), 14.0),
        session: button_width(&state.sessions.label(), MEDIUM, 6.0 + 8.0),
        add: button_width("Add plugin", SEMIBOLD, 14.0 + 6.0),
        rules: rules_row + 24.0,
        tempo: button_width(&tempo, MEDIUM, 6.0 + 8.0),
        tools: view_tools::width(),
    }
}

fn divider<'a>(c: Colors) -> Element<'a, Msg> {
    container(widgets::divider(c, true, true))
        .padding(Padding::from([0.0, 4.0]))
        .into()
}

fn rules_button<'a>(state: &State, vcx: &Vcx<'a>) -> Element<'a, Msg> {
    let c = vcx.colors;
    let mut content = row![].spacing(8).align_y(Vertical::Center);
    if vcx.shown.status.patchbay_enabled {
        content = content.push(
            container(space())
                .width(7)
                .height(7)
                .style(widgets::rounded_style(c.accent, iced::Color::TRANSPARENT, 3.5)),
        );
    }
    let count = state.rule_count.to_string();
    let pill = container(text(count.clone()).size(size::BADGE).font(MONO).color(c.text_muted))
        .width(pill_width(&count))
        .center_y(18)
        .align_x(iced::alignment::Horizontal::Center)
        .style(widgets::rounded_style(c.bg_subtle, iced::Color::TRANSPARENT, radius::SMALL));
    content = content
        .push(text("Rules").size(size::BUTTON).font(sans(MEDIUM)).color(c.text_primary))
        .push(pill);
    button(
        container(content)
            .padding(Padding::from([0.0, 12.0]))
            .center_y(dim::CONTROL_HEIGHT),
    )
    .padding(0)
    .height(dim::CONTROL_HEIGHT)
    .style(style::ghost(c, false, radius::CONTROL))
    .on_press(Msg::OpenWindow(Window::Rules))
    .into()
}

pub fn view<'a>(state: &'a State, vcx: &Vcx<'a>, bar: &Bar) -> Element<'a, Msg> {
    let c = vcx.colors;
    let label = state.sessions.label();
    let mut session = widgets::button(c, label)
        .trailing("chevronDown")
        .on_press(Msg::OpenMenu(MenuKind::Session));
    if state.menu != Some(MenuKind::Session) {
        session = session.tooltip(format!("Session: {}", state.sessions.path));
    }
    let search_input = widgets::search_input(c, "Search nodes and ports", &state.search, false)
        .id(SEARCH_ID)
        .width(bar.search_w)
        .on_input(Msg::Search);
    let search = watch(widgets::search_field(c, search_input, false))
        .on_focus(Msg::SearchFocus)
        .on_escape(Msg::SearchEscape);
    let mut primary = row![
        widgets::logo(c, LOGO_SIZE, false),
        container(
            text("Current Session")
                .size(14)
                .font(sans(SEMIBOLD))
                .color(c.text_strong)
                .wrapping(text::Wrapping::None)
        )
        .padding(Padding {
            left: 4.0,
            right: 1.0,
            ..Padding::ZERO
        }),
        container(session).padding(Padding {
            right: 12.0,
            ..Padding::ZERO
        }),
        search,
        space::horizontal(),
        widgets::button(c, "Add plugin")
            .primary()
            .icon("plus")
            .on_press(Msg::AddPlugin),
        rules_button(state, vcx),
        state.tempo.button(vcx),
    ]
    .spacing(SPACING)
    .align_y(Vertical::Center);
    if !bar.two_rows {
        primary = primary.push(divider(c)).push(view_tools::view(c, &state.graph));
    }
    primary = primary
        .push(divider(c))
        .push(
            widgets::icon_button(c, "settings")
                .icon_size(16.0)
                .text_color(c.text_icon)
                .tooltip("Preferences")
                .on_press(Msg::OpenWindow(Window::Preferences)),
        )
        .push(
            widgets::icon_button(c, "menu")
                .icon_size(16.0)
                .text_color(c.text_icon)
                .on_press(Msg::OpenMenu(MenuKind::App)),
        );
    let top = container(primary)
        .padding(Padding::from([0.0, dim::TOOLBAR_PADDING]))
        .center_y(dim::TOOLBAR_HEIGHT)
        .width(Length::Fill)
        .clip(true);
    let mut layers = stack![container(top).height(bar.height).width(Length::Fill).style(widgets::panel_style(c))];
    if bar.two_rows {
        layers = layers.push(pin(view_tools::view(c, &state.graph)).x(bar.tools_x).y(bar.tools_y));
    }
    let line = container(space())
        .width(Length::Fill)
        .height(1)
        .style(widgets::fill_style(c.border_panel));
    layers = layers.push(column![space::vertical(), line]);
    layers.width(Length::Fill).height(bar.height).into()
}

pub struct Menu {
    pub entries: Vec<MenuEntry<Msg>>,
    pub width: f32,
    pub position: Point,
}

fn px_item(px: u32, current: f32, on: Msg) -> MenuEntry<Msg> {
    MenuItem::new(format!("{px} px"))
        .selected(view_tools::round_px(current) == px as i64)
        .on(on)
        .entry()
}

pub fn menu(state: &State, vcx: &Vcx, bar: &Bar, kind: MenuKind) -> Menu {
    let status = &vcx.shown.status;
    let g = &state.graph;
    let cell_y = bar.tools_y + 1.0 + view_tools::CELL_HEIGHT + MENU_GAP;
    let button_y = (dim::TOOLBAR_HEIGHT - dim::CONTROL_HEIGHT) / 2.0 + dim::CONTROL_HEIGHT + MENU_GAP;
    match kind {
        MenuKind::Session => {
            let current = &state.sessions.current;
            let mut entries: Vec<MenuEntry<Msg>> = state
                .sessions
                .sessions
                .iter()
                .map(|name| {
                    let selected = name == current;
                    let room = SESSION_ITEM_WIDTH - 20.0 - if selected { 22.0 } else { 26.0 };
                    let item = MenuItem::new(widgets::elide(name, widgets::SANS, size::BODY, room))
                        .selected(selected)
                        .on(Msg::SessionPick(name.clone()));
                    if selected {
                        item.entry()
                    } else {
                        item.trash("Delete session", Msg::SessionDelete(name.clone())).entry()
                    }
                })
                .collect();
            let named = !current.is_empty();
            entries.push(MenuItem::new("New session\u{2026}").on(Msg::SessionNew).entry());
            entries.push(MenuItem::new("Rename this session\u{2026}").enabled(named).on(Msg::SessionRename).entry());
            entries.push(MenuItem::new("Duplicate this session\u{2026}").enabled(named).on(Msg::SessionDuplicate).entry());
            Menu {
                entries,
                width: SESSION_MENU_WIDTH,
                position: Point::new(bar.session_x, button_y),
            }
        }
        MenuKind::App => {
            let enabled = status.patchbay_enabled;
            let entries = vec![
                MenuItem::new("Enable rules").toggle(enabled).on(Msg::TogglePatchbay).entry(),
                MenuItem::new("Exclusive mode")
                    .toggle(status.patchbay_exclusive)
                    .enabled(enabled)
                    .on(Msg::TogglePatchbayExclusive)
                    .entry(),
                MenuItem::new("Apply rules now").on(Msg::ApplyRules).entry(),
                MenuItem::new("Snapshot connections\u{2026}").on(Msg::SnapshotRules).entry(),
                MenuEntry::Separator,
                MenuItem::new("Snap to grid").toggle(g.snap_to_grid).on(Msg::ToggleSnap).entry(),
                MenuEntry::Separator,
                MenuItem::new("Manage plugins\u{2026}").on(Msg::OpenWindow(Window::PluginManager)).entry(),
                MenuItem::new("Extensions\u{2026}").on(Msg::OpenWindow(Window::Extensions)).entry(),
                MenuItem::new("MIDI mappings\u{2026}").on(Msg::OpenWindow(Window::MidiMappings)).entry(),
                MenuItem::new("CPU usage\u{2026}").on(Msg::OpenWindow(Window::CpuOverlay)).entry(),
                MenuItem::new("Show redraws").toggle(g.redraws.on()).on(Msg::ToggleRedraws).entry(),
                MenuEntry::Separator,
                MenuItem::new("Restart PipeWire\u{2026}").on(Msg::OpenRestart).entry(),
                MenuEntry::Separator,
                MenuItem::new("Keyboard shortcuts\u{2026}").hint("F1").on(Msg::ShowShortcuts).entry(),
                MenuItem::new("About ZestBay").on(Msg::OpenWindow(Window::About)).entry(),
                MenuItem::new("Quit").hint("Ctrl+Q").on(Msg::Quit).entry(),
            ];
            Menu {
                entries,
                width: dim::MENU_WIDTH,
                position: Point::new(bar.menu_x + ICON_BUTTON - dim::MENU_WIDTH, button_y),
            }
        }
        MenuKind::GridSize => Menu {
            entries: view_tools::GRID_SIZES
                .iter()
                .map(|px| px_item(*px, g.grid_size, Msg::SetGridSize(*px)))
                .collect(),
            width: 140.0,
            position: Point::new(bar.tools_x + view_tools::grid_size_cell_x(), cell_y),
        },
        MenuKind::Density => {
            let mut entries = vec![MenuItem::new("Graph density").enabled(false).entry(), MenuEntry::Separator];
            for (name, px) in DENSITY_PRESETS {
                entries.push(
                    MenuItem::new(name)
                        .hint(format!("{px} px"))
                        .selected(view_tools::round_px(g.node_spacing) == px as i64)
                        .on(Msg::SetNodeSpacing(px as u32))
                        .entry(),
                );
            }
            entries.push(MenuEntry::Separator);
            for px in view_tools::DENSITY_VALUES {
                entries.push(px_item(px, g.node_spacing, Msg::SetNodeSpacing(px)));
            }
            entries.push(MenuEntry::Separator);
            entries.push(MenuItem::new("Re-space now (Auto layout)").on(Msg::Respace).entry());
            Menu {
                entries,
                width: 212.0,
                position: Point::new(bar.tools_x + view_tools::density_cell_x(), cell_y),
            }
        }
        MenuKind::Card => {
            let mut entries = vec![MenuItem::new("Card density").enabled(false).entry(), MenuEntry::Separator];
            for (name, px) in CARD_PRESETS {
                entries.push(
                    MenuItem::new(name)
                        .hint(format!("{px} px"))
                        .selected(view_tools::round_px(g.card_row) == px as i64)
                        .on(Msg::SetCardRow(px as u32))
                        .entry(),
                );
            }
            entries.push(MenuEntry::Separator);
            for px in view_tools::CARD_VALUES {
                entries.push(px_item(px, g.card_row, Msg::SetCardRow(px)));
            }
            entries.push(MenuEntry::Separator);
            entries.push(MenuItem::new("Re-space now (Auto layout)").on(Msg::Respace).entry());
            Menu {
                entries,
                width: 212.0,
                position: Point::new(bar.tools_x + view_tools::card_cell_x(), cell_y),
            }
        }
        MenuKind::Clock => super::status_bar::clock_menu(vcx),
        MenuKind::Flow => Menu {
            entries: FlowStyle::ALL
                .iter()
                .map(|s| MenuItem::new(s.label()).selected(g.flow_style == *s).on(Msg::SetFlowStyle(*s)).entry())
                .collect(),
            width: 120.0,
            position: Point::new(bar.tools_x + view_tools::flow_cell_x(), cell_y),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths() -> Widths {
        Widths {
            logo: 40.0,
            title: 100.0,
            session: 80.0,
            add: 100.0,
            rules: 90.0,
            tempo: 120.0,
            tools: 600.0,
        }
    }

    #[test]
    fn wide_windows_keep_one_row() {
        let w = widths();
        let one = one_row_width(&w);
        let bar = layout(one + 200.0, &w);
        assert!(!bar.two_rows);
        assert_eq!(bar.height, 52.0);
        assert_eq!(bar.search_w, 280.0);
        assert_eq!(bar.tools_y, 10.0);
        assert_eq!(bar.menu_x, one + 200.0 - 16.0 - 32.0);
        assert_eq!(bar.tools_x, one + 200.0 - 113.0 - w.tools);
        assert_eq!(bar.tempo_x + bar.tempo_w, one + 200.0 - 138.0 - w.tools);
    }

    #[test]
    fn the_search_field_shrinks_before_the_row_wraps() {
        let w = widths();
        let one = one_row_width(&w);
        let bar = layout(one + 40.0, &w);
        assert!(!bar.two_rows);
        assert_eq!(bar.search_w, 200.0);
        assert_eq!(layout(one, &w).search_w, 160.0);
    }

    #[test]
    fn narrow_windows_move_the_view_tools_down() {
        let w = widths();
        let one = one_row_width(&w);
        let bar = layout(one - 1.0, &w);
        assert!(bar.two_rows);
        assert_eq!(bar.height, 92.0);
        assert_eq!(bar.tools_x, 16.0);
        assert_eq!(bar.tools_y, 50.0);
        assert_eq!(bar.tempo_x + bar.tempo_w, one - 1.0 - 113.0);
    }
}

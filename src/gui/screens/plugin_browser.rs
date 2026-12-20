mod catalog;
pub(crate) mod list;

use std::pin::Pin;
use std::time::Duration;

use iced::alignment::{Horizontal, Vertical};
use iced::keyboard::{key, Key, Modifiers};
use iced::widget::operation::{self, AbsoluteOffset};
use iced::widget::scrollable::Viewport;
use iced::widget::{button, column, container, mouse_area, pin, row, space, stack, text, Id};
use iced::{window, Border, Color, Length, Padding, Size, Subscription, Task};
use crate::gui::Element;

use self::catalog::{Entry, FORMATS, TEMPLATES_FORMAT};
use crate::gui::screen::{window_settings, Action, Cx, GraphCommand, Vcx, Window};
use crate::gui::theme::{dim, radius, size, Colors};
use crate::gui::widgets::{self, Tone};
use crate::ui::controller::{AppController, UiSignal};

const WIDTH: f32 = 880.0;
const HEIGHT: f32 = 700.0;
const ROW: f32 = dim::ROW_PLUGIN;
const PAGE: isize = 8;
const CATEGORY_MAX_WIDTH: f32 = 220.0;
const MENU_PAD: f32 = 6.0;
const SEARCH_PLACEHOLDER: &str = "Search by name, author or category";

fn list_id() -> Id {
    Id::new("zb-plugin-browser-list")
}

fn search_id() -> Id {
    Id::new("zb-plugin-browser-search")
}

#[derive(Debug, Clone)]
pub enum Msg {
    Search(String),
    Format(usize),
    ToggleCategoryMenu,
    PickCategory(String),
    DismissMenu,
    Rescan,
    Hover(usize),
    Select(usize),
    Add(usize),
    Activate,
    Escape,
    DeleteTemplate(String),
    Scrolled(Viewport),
    Tick,
}

pub struct State {
    templates: Vec<Entry>,
    plugins: Vec<Entry>,
    filtered: Vec<usize>,
    categories: Vec<String>,
    category: String,
    format: String,
    search: String,
    current: Option<usize>,
    added: bool,
    offset: f32,
    viewport: Option<f32>,
    menu_open: bool,
    was_scanning: bool,
    was_rescanning: bool,
    pending_focus: u8,
}

impl Default for State {
    fn default() -> Self {
        Self {
            templates: Vec::new(),
            plugins: Vec::new(),
            filtered: Vec::new(),
            categories: vec!["All".into()],
            category: "All".into(),
            format: "All".into(),
            search: String::new(),
            current: None,
            added: false,
            offset: 0.0,
            viewport: None,
            menu_open: false,
            was_scanning: false,
            was_rescanning: false,
            pending_focus: 0,
        }
    }
}

fn header_height() -> f32 {
    widgets::measure("Add plugin", widgets::sans(widgets::SEMIBOLD), size::TITLE).height
}

fn search_height() -> f32 {
    widgets::measure("Ag", widgets::SANS, 14.0).height + 20.0
}

fn toolbar_bottom() -> f32 {
    dim::DIALOG_PADDING + header_height() + 16.0 + search_height() + 16.0 + dim::CONTROL_HEIGHT
}

fn estimated_viewport(window: Size) -> f32 {
    (window.height - toolbar_bottom() - 16.0 - dim::DIALOG_PADDING - 2.0 * dim::SCROLL_GAP).max(0.0)
}

fn button_width(label: &str, primary: bool) -> f32 {
    let weight = if primary { widgets::SEMIBOLD } else { widgets::MEDIUM };
    (24.0 + widgets::text_width(label, widgets::sans(weight), size::BUTTON)).max(dim::CONTROL_HEIGHT)
}

fn badge_width(content: &str) -> f32 {
    widgets::text_width(content, widgets::mono(widgets::MEDIUM), size::BADGE) + 12.0
}

struct Lists {
    plugins: Vec<Entry>,
    categories: Vec<String>,
    templates: Vec<Entry>,
}

impl Lists {
    fn read(mut ctl: Pin<&mut AppController>) -> Self {
        let plugins = catalog::parse_plugins(&ctl.as_mut().get_available_plugins_json());
        Self {
            categories: catalog::categories(&plugins),
            plugins,
            templates: catalog::parse_templates(&ctl.list_subgraph_templates_json()),
        }
    }
}

impl State {
    pub fn settings() -> window::Settings {
        window_settings(Size::new(WIDTH, HEIGHT), Size::new(560.0, 400.0))
    }

    pub fn title(&self) -> String {
        String::from("Add plugin")
    }

    fn showing_templates(&self) -> bool {
        self.format == TEMPLATES_FORMAT
    }

    fn source(&self) -> &[Entry] {
        if self.showing_templates() {
            &self.templates
        } else {
            &self.plugins
        }
    }

    fn entry(&self, index: usize) -> Option<&Entry> {
        self.filtered.get(index).and_then(|i| self.source().get(*i))
    }

    fn viewport_height(&self) -> f32 {
        self.viewport.unwrap_or_else(|| estimated_viewport(Size::new(WIDTH, HEIGHT)))
    }

    fn scroll_task(&self) -> Task<Msg> {
        operation::scroll_to(
            list_id(),
            AbsoluteOffset {
                x: None,
                y: Some(self.offset),
            },
        )
    }

    fn load_plugins(&mut self, keep_filters: bool, cx: &mut Cx) {
        cx.ctl().ask(Lists::read, move |state: &mut Self, lists, _| {
            if keep_filters {
                state.show_keeping_filters(lists);
            } else {
                state.show(lists);
            }
            state.scroll_task()
        });
    }

    fn show(&mut self, lists: Lists) {
        self.plugins = lists.plugins;
        self.categories = lists.categories;
        self.templates = lists.templates;
        self.category = "All".into();
        self.filter();
    }

    fn filter(&mut self) {
        self.filtered = if self.showing_templates() {
            catalog::filter_templates(&self.templates, &self.search)
        } else {
            catalog::filter_plugins(&self.plugins, &self.format, &self.category, &self.search)
        };
        self.current = if self.filtered.is_empty() { None } else { Some(0) };
        self.offset = 0.0;
    }

    fn show_keeping_filters(&mut self, lists: Lists) {
        let category = self.category.clone();
        let current = self.current.and_then(|i| self.entry(i)).cloned();
        self.show(lists);
        if self.categories.contains(&category) && category != self.category {
            self.category = category;
            self.filter();
        }
        let Some(current) = current else { return };
        if current.is_template {
            return;
        }
        let found = (0..self.filtered.len()).find(|i| {
            self.entry(*i)
                .is_some_and(|e| e.uri == current.uri && e.format == current.format)
        });
        if let Some(i) = found {
            self.current = Some(i);
            self.offset = list::contain(i, ROW, self.offset, self.viewport_height());
        }
    }

    fn move_highlight(&mut self, delta: isize) -> Task<Msg> {
        let n = self.filtered.len();
        if n == 0 {
            return Task::none();
        }
        let from = self.current.map(|i| i as isize).unwrap_or(-1);
        let i = (from + delta).clamp(0, n as isize - 1) as usize;
        self.current = Some(i);
        self.offset = list::contain(i, ROW, self.offset, self.viewport_height());
        self.scroll_task()
    }

    fn add(&mut self, index: usize, cx: &mut Cx) {
        let Some(entry) = self.entry(index).cloned() else { return };
        if entry.is_template {
            if entry.file.is_empty() {
                return;
            }
            self.added = true;
            cx.act(Action::Graph(GraphCommand::InsertTemplate(entry.file)));
            cx.act(Action::Close(Window::PluginBrowser));
            return;
        }
        if entry.uri.is_empty() {
            return;
        }
        self.added = true;
        cx.act(Action::Graph(GraphCommand::AddPlugin(entry.uri)));
        cx.act(Action::Close(Window::PluginBrowser));
    }

    pub fn on_open(&mut self, cx: &mut Cx) -> Task<Msg> {
        self.added = false;
        self.search.clear();
        self.menu_open = false;
        self.viewport = None;
        self.load_plugins(false, cx);
        cx.ctl().rescan_plugins_if_stale();
        self.was_scanning = cx.shown.status.plugins_scanning;
        self.was_rescanning = cx.shown.status.plugins_rescanning;
        self.pending_focus = 2;
        Task::batch([operation::focus(search_id()), self.scroll_task()])
    }

    pub fn on_close(&mut self, cx: &mut Cx) {
        self.menu_open = false;
        self.pending_focus = 0;
        if !self.added {
            cx.act(Action::Graph(GraphCommand::PluginBrowserCancelled));
        }
    }

    pub fn update(&mut self, msg: Msg, cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::Search(value) => {
                self.search = value;
                self.filter();
                self.scroll_task()
            }
            Msg::Format(index) => {
                self.menu_open = false;
                self.format = FORMATS.get(index).copied().unwrap_or("All").to_string();
                self.filter();
                self.scroll_task()
            }
            Msg::ToggleCategoryMenu => {
                self.menu_open = !self.menu_open;
                Task::none()
            }
            Msg::PickCategory(category) => {
                self.menu_open = false;
                self.category = category;
                self.filter();
                self.scroll_task()
            }
            Msg::DismissMenu => {
                self.menu_open = false;
                Task::none()
            }
            Msg::Rescan => {
                cx.ctl().rescan_plugins();
                Task::none()
            }
            Msg::Hover(index) | Msg::Select(index) => {
                if index < self.filtered.len() {
                    self.current = Some(index);
                }
                Task::none()
            }
            Msg::Add(index) => {
                self.add(index, cx);
                Task::none()
            }
            Msg::Activate => {
                if let Some(i) = self.current.filter(|i| *i < self.filtered.len()) {
                    self.add(i, cx);
                }
                Task::none()
            }
            Msg::Escape => {
                if self.menu_open {
                    self.menu_open = false;
                } else {
                    cx.act(Action::Close(Window::PluginBrowser));
                }
                Task::none()
            }
            Msg::DeleteTemplate(file) => {
                cx.ctl().delete_subgraph_template(file);
                cx.ctl().ask(
                    |ctl| catalog::parse_templates(&ctl.list_subgraph_templates_json()),
                    |state: &mut Self, templates, _| {
                        state.templates = templates;
                        state.filter();
                        state.scroll_task()
                    },
                );
                Task::none()
            }
            Msg::Scrolled(viewport) => {
                self.offset = viewport.absolute_offset().y;
                self.viewport = Some(viewport.bounds().height);
                Task::none()
            }
            Msg::Tick => {
                let mut tasks = Vec::new();
                let scanning = cx.shown.status.plugins_scanning;
                if self.was_scanning && !scanning {
                    self.load_plugins(false, cx);
                }
                self.was_scanning = scanning;
                let rescanning = cx.shown.status.plugins_rescanning;
                if self.was_rescanning && !rescanning {
                    self.load_plugins(true, cx);
                }
                self.was_rescanning = rescanning;
                if self.pending_focus > 0 {
                    self.pending_focus -= 1;
                    tasks.push(operation::focus(search_id()));
                }
                Task::batch(tasks)
            }
        }
    }

    pub fn signal(&mut self, _signal: &UiSignal, _cx: &mut Cx) {}

    pub fn key(&mut self, key: &Key, _modifiers: Modifiers, cx: &mut Cx) -> Task<Msg> {
        match key {
            Key::Named(key::Named::ArrowUp) => self.move_highlight(-1),
            Key::Named(key::Named::ArrowDown) => self.move_highlight(1),
            Key::Named(key::Named::PageUp) => self.move_highlight(-PAGE),
            Key::Named(key::Named::PageDown) => self.move_highlight(PAGE),
            Key::Named(key::Named::Enter) => self.update(Msg::Activate, cx),
            Key::Named(key::Named::Escape) => self.update(Msg::Escape, cx),
            _ => Task::none(),
        }
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        if self.pending_focus == 0 {
            return Subscription::none();
        }
        iced::time::every(Duration::from_millis(200)).map(|_| Msg::Tick)
    }

    fn category_label(&self) -> String {
        let label = if self.category == "All" {
            "All categories"
        } else {
            self.category.as_str()
        };
        widgets::elide(
            label,
            widgets::sans(widgets::MEDIUM),
            size::BUTTON,
            CATEGORY_MAX_WIDTH - 24.0 - 6.0 - 8.0,
        )
    }

    fn toolbar<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let status = &vcx.shown.status;
        let showing = self.showing_templates();
        let current = FORMATS.iter().position(|f| *f == self.format).unwrap_or(0);
        let total = if showing { self.templates.len() } else { self.plugins.len() };
        let mut bar = row![
            widgets::segmented(c, &FORMATS, current, Msg::Format),
            text(catalog::count_label(showing, self.filtered.len(), total))
                .font(widgets::MONO)
                .size(size::MONO)
                .color(c.text_muted)
                .wrapping(text::Wrapping::None),
            space::horizontal(),
        ]
        .spacing(12)
        .align_y(Vertical::Center)
        .height(dim::CONTROL_HEIGHT);
        if !showing {
            let busy = status.plugins_scanning || status.plugins_rescanning;
            let mut rescan = widgets::button(
                c,
                catalog::rescan_label(status.plugins_rescanning, status.plugin_rescan_progress),
            )
            .on_press_maybe((!busy).then_some(Msg::Rescan));
            if !busy {
                rescan = rescan.tooltip("Look for plugins installed or removed since the last scan");
            }
            bar = bar.push(rescan);
            bar = bar.push(
                widgets::button(c, self.category_label())
                    .trailing("chevronDown")
                    .on_press(Msg::ToggleCategoryMenu),
            );
        }
        bar.into()
    }

    fn row_view<'a>(&'a self, c: Colors, index: usize, entry: &'a Entry, list_width: f32) -> Element<'a, Msg> {
        let active = self.current == Some(index);
        let inner = list_width - 32.0;
        let add_label = if entry.is_template { "Insert" } else { "Add" };
        let ui_badge = entry.ui_badge();
        let mut right = button_width(add_label, active) + 14.0;
        if let Some(b) = &ui_badge {
            right += badge_width(b) + 14.0;
        }
        if entry.is_template {
            right += 28.0 + 14.0;
        }
        let left = (inner - right).max(0.0);
        let badge_text = entry.badge_text();
        let name = widgets::elide(
            &entry.name,
            widgets::sans(widgets::SEMIBOLD),
            size::LIST_PRIMARY,
            (left - 8.0 - badge_width(badge_text)).max(0.0),
        );
        let tone = if entry.is_template {
            Tone::Neutral
        } else {
            Tone::for_format(badge_text)
        };
        let title_row = row![
            text(name)
                .font(widgets::sans(widgets::SEMIBOLD))
                .size(size::LIST_PRIMARY)
                .color(c.text_primary)
                .wrapping(text::Wrapping::None),
            widgets::badge(c, badge_text, tone, false),
        ]
        .spacing(8)
        .align_y(Vertical::Center);
        let meta = entry.meta_text();
        let ports = entry.ports_text();
        let mut meta_row = row![].spacing(8).align_y(Vertical::Center);
        if !meta.is_empty() {
            let ports_w = widgets::text_width(&ports, widgets::MONO, size::MONO);
            let meta = widgets::elide(&meta, widgets::SANS, size::CAPTION, (left - ports_w - 17.0).max(0.0));
            meta_row = meta_row.push(
                text(meta)
                    .font(widgets::SANS)
                    .size(size::CAPTION)
                    .color(c.text_muted)
                    .wrapping(text::Wrapping::None),
            );
            meta_row = meta_row.push(
                container(space())
                    .width(1)
                    .height(10)
                    .style(widgets::fill_style(c.border_strong)),
            );
        }
        meta_row = meta_row.push(
            text(ports)
                .font(widgets::MONO)
                .size(size::MONO)
                .color(c.text_muted)
                .wrapping(text::Wrapping::None),
        );
        let mut line = row![container(column![title_row, meta_row].spacing(4))
            .width(Length::Fill)
            .clip(true)]
        .spacing(14)
        .align_y(Vertical::Center);
        if let Some(label) = ui_badge {
            let tone = if entry.ui_twin_format.is_empty() {
                Tone::Neutral
            } else {
                Tone::for_format(&entry.ui_twin_format)
            };
            let badge = widgets::badge(c, &label, tone, false);
            line = line.push(if entry.ui_twin_format.is_empty() {
                badge
            } else {
                widgets::with_tooltip(c, badge, entry.ui_tooltip())
            });
        }
        if entry.is_template {
            line = line.push(
                widgets::icon_button(c, "trash")
                    .compact()
                    .width(28)
                    .tooltip("Delete template")
                    .on_press(Msg::DeleteTemplate(entry.file.clone())),
            );
        }
        let add = widgets::button(c, add_label).on_press(Msg::Add(index));
        line = line.push(if active { add.primary() } else { add });
        let body = container(line)
            .padding(Padding::from([0.0, 16.0]))
            .center_y(ROW)
            .width(Length::Fill)
            .style(widgets::fill_style(if active { c.hover_overlay } else { Color::TRANSPARENT }));
        let content: Element<'a, Msg> = if index + 1 < self.filtered.len() {
            stack![
                body,
                column![space::vertical(), widgets::divider(c, false, false)].height(ROW)
            ]
            .into()
        } else {
            body.into()
        };
        mouse_area(content)
            .on_enter(Msg::Hover(index))
            .on_press(Msg::Select(index))
            .on_double_click(Msg::Add(index))
            .into()
    }

    fn list_view<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let n = self.filtered.len();
        if n == 0 {
            let showing = self.showing_templates();
            let message = catalog::empty_text(
                showing,
                self.templates.len(),
                vcx.shown.status.plugins_scanning,
                self.plugins.len(),
            );
            return container(
                text(message)
                    .font(widgets::SANS)
                    .size(size::BODY)
                    .color(c.text_muted)
                    .align_x(Horizontal::Center),
            )
            .center(Length::Fill)
            .into();
        }
        let estimate = estimated_viewport(vcx.size);
        let overflow = n as f32 * ROW > estimate;
        let right_pad = if overflow { dim::SCROLL_GAP } else { 1.0 };
        let scrollbar = if overflow { dim::SCROLL_BAR_WIDTH + dim::SCROLL_GAP } else { 0.0 };
        let list_width = vcx.size.width - 2.0 * dim::DIALOG_PADDING - 1.0 - right_pad - scrollbar;
        let viewport = self.viewport.unwrap_or(estimate).max(estimate);
        let offset = list::clamp_offset(self.offset, n, ROW, viewport);
        let window = list::visible(n, ROW, offset, viewport);
        let mut rows = column![space().height(window.above)].width(Length::Fill);
        for i in window.first..window.last {
            if let Some(entry) = self.entry(i) {
                rows = rows.push(self.row_view(c, i, entry, list_width));
            }
        }
        rows = rows.push(space().height(window.below));
        container(
            widgets::scroll(c, rows)
                .id(list_id())
                .on_scroll(Msg::Scrolled)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .padding(Padding {
            top: dim::SCROLL_GAP,
            bottom: dim::SCROLL_GAP,
            left: 1.0,
            right: right_pad,
        })
        .into()
    }

    fn category_menu<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let mut items = column![].width(Length::Fill);
        for category in &self.categories {
            let selected = *category == self.category;
            let label = if category == "All" {
                "All categories".to_string()
            } else {
                category.clone()
            };
            let mut line = row![text(label)
                .size(size::BODY)
                .font(widgets::SANS)
                .color(c.text_primary)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill)]
            .spacing(8)
            .align_y(Vertical::Center);
            if selected {
                line = line.push(widgets::icon("check", 14.0, c.text_primary));
            }
            items = items.push(
                button(
                    container(line)
                        .padding(Padding::from([0.0, 10.0]))
                        .center_y(dim::MENU_ITEM_HEIGHT)
                        .width(Length::Fill)
                        .clip(true),
                )
                .padding(0)
                .width(Length::Fill)
                .style(move |_, status| button::Style {
                    background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                        .then(|| c.menu_hover.into()),
                    text_color: c.text_primary,
                    border: Border {
                        radius: radius::SMALL.into(),
                        ..Border::default()
                    },
                    ..button::Style::default()
                })
                .on_press(Msg::PickCategory(category.clone())),
            );
        }
        let window = vcx.size;
        let content = 2.0 * MENU_PAD + self.categories.len() as f32 * dim::MENU_ITEM_HEIGHT;
        let height = content.min(window.height);
        let label = self.category_label();
        let button_w = 24.0 + widgets::text_width(&label, widgets::sans(widgets::MEDIUM), size::BUTTON) + 6.0 + 8.0;
        let button_left = window.width - dim::DIALOG_PADDING - button_w;
        let x = button_left.min(window.width - dim::MENU_WIDTH).max(0.0);
        let below = toolbar_bottom() + 4.0;
        let y = if below + height > window.height {
            (window.height - height).max(0.0)
        } else {
            below
        };
        let panel = container(widgets::scroll(c, items).height(Length::Fill))
            .padding(MENU_PAD)
            .width(dim::MENU_WIDTH)
            .height(height)
            .style(move |_| container::Style {
                background: Some(c.bg_menu.into()),
                border: Border {
                    color: c.border_strong,
                    width: 1.0,
                    radius: radius::CARD.into(),
                },
                text_color: Some(c.text_primary),
                ..container::Style::default()
            });
        stack![
            mouse_area(space().width(Length::Fill).height(Length::Fill))
                .on_press(Msg::DismissMenu)
                .on_right_press(Msg::DismissMenu),
            pin(panel).x(x).y(y)
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    pub fn view<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let search = widgets::search_field(
            c,
            widgets::search_input(c, SEARCH_PLACEHOLDER, &self.search, true)
                .id(search_id())
                .on_input(Msg::Search)
                .on_submit(Msg::Activate),
            true,
        );
        let card = container(self.list_view(vcx))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(widgets::card_style(c));
        let body = container(
            column![
                widgets::dialog_header(c, "Add plugin", "", None),
                search,
                self.toolbar(vcx),
                card
            ]
            .spacing(16),
        )
        .padding(dim::DIALOG_PADDING)
        .width(Length::Fill)
        .height(Length::Fill);
        let menu = (self.menu_open && !self.showing_templates()).then(|| self.category_menu(vcx));
        let content = widgets::layered(body, [menu]);
        widgets::escape_catcher(widgets::window_body(c, content), Msg::Escape)
    }
}

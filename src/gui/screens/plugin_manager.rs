mod model;

use std::time::{Duration, Instant};

use iced::alignment::{Horizontal, Vertical};
use iced::keyboard::{key, Key, Modifiers};
use iced::widget::operation::{self, AbsoluteOffset};
use iced::widget::scrollable::Viewport;
use iced::widget::{button, column, container, row, space, stack, text, Id};
use iced::{window, Border, Color, Font, Length, Padding, Size, Subscription, Task};
use crate::gui::Element;

use self::model::{format_value, plural, ActivePlugin, Param};
use super::plugin_browser::list;
use crate::gui::screen::{window_settings, Action, Cx, Vcx, Window};
use crate::gui::theme::{dim, size, Colors};
use crate::gui::widgets::{self, Tone};
use crate::ui::controller::UiSignal;

const LIST_WIDTH: f32 = 280.0;
const PARAM_ROW: f32 = 99.0;
const CONFIRM_FOR: Duration = Duration::from_millis(3000);

fn params_id() -> Id {
    Id::new("zb-plugin-manager-params")
}

fn plugins_id() -> Id {
    Id::new("zb-plugin-manager-list")
}

#[derive(Debug, Clone)]
pub enum Msg {
    Select(String),
    Start,
    ResetParams,
    Remove,
    ResetParam(usize),
    ParamMoved(usize, f32),
    Refresh,
    ConfirmTick,
    ParamsScrolled(Viewport),
}

#[derive(Default)]
pub struct State {
    plugins: Vec<ActivePlugin>,
    selected_stable_id: String,
    confirm_since: Option<Instant>,
    changes: u64,
    param_offset: f32,
    param_viewport: Option<f32>,
}

fn header_height() -> f32 {
    widgets::measure("Manage plugins", widgets::sans(widgets::SEMIBOLD), size::TITLE).height
        + 4.0
        + widgets::measure("0 active plugins", widgets::SANS, size::CAPTION).height
}

fn button_width(label: &str, with_icon: bool) -> f32 {
    let mut w = 24.0 + widgets::text_width(label, widgets::sans(widgets::MEDIUM), size::BUTTON);
    if with_icon {
        w += 14.0 + 6.0;
    }
    w.max(dim::CONTROL_HEIGHT)
}

fn badge_width(content: &str) -> f32 {
    widgets::text_width(content, widgets::mono(widgets::MEDIUM), size::BADGE) + 12.0
}

fn elide_middle(content: &str, font: Font, size: f32, max_width: f32) -> String {
    if widgets::text_width(content, font, size) <= max_width {
        return content.to_string();
    }
    let chars: Vec<char> = content.chars().collect();
    let build = |keep: usize| -> String {
        let head = keep.div_ceil(2);
        let tail = keep / 2;
        let mut s: String = chars[..head].iter().collect();
        s.push('\u{2026}');
        s.extend(chars[chars.len() - tail..].iter());
        s
    };
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if widgets::text_width(&build(mid), font, size) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    build(lo)
}

fn muted_mono<'a>(c: Colors, content: String, px: f32) -> text::Text<'a, iced::Theme, crate::gui::Renderer> {
    text(content)
        .font(widgets::MONO)
        .size(px)
        .color(c.text_muted)
        .wrapping(text::Wrapping::None)
}

fn centered_note<'a>(c: Colors, content: &'a str) -> Element<'a, Msg> {
    container(
        text(content)
            .font(widgets::SANS)
            .size(size::BODY)
            .color(c.text_muted)
            .align_x(Horizontal::Center),
    )
    .center(Length::Fill)
    .into()
}

fn slider_range(param: &Param) -> (f32, f32) {
    let (lo, hi) = param.range();
    let (lo, hi) = (lo as f32, hi as f32);
    if hi > lo { (lo, hi) } else { (lo, lo + 1.0) }
}

impl State {
    pub fn settings() -> window::Settings {
        window_settings(Size::new(820.0, 640.0), Size::new(600.0, 420.0))
    }

    pub fn title(&self) -> String {
        String::from("Manage plugins")
    }

    fn selected_index(&self) -> Option<usize> {
        model::index_of(&self.plugins, &self.selected_stable_id)
    }

    fn selected(&self) -> Option<&ActivePlugin> {
        self.selected_index().and_then(|i| self.plugins.get(i))
    }

    fn set_selected(&mut self, stable_id: String) -> Task<Msg> {
        if stable_id == self.selected_stable_id {
            return Task::none();
        }
        self.selected_stable_id = stable_id;
        self.confirm_since = None;
        self.param_offset = 0.0;
        operation::scroll_to(params_id(), AbsoluteOffset { x: None, y: Some(0.0) })
    }

    fn load_plugins(&mut self, cx: &mut Cx) {
        let changes = self.changes;
        cx.ctl().ask(
            |ctl| model::parse(&ctl.get_active_plugins_json()),
            move |state: &mut Self, plugins, _| {
                if state.changes == changes { state.show_plugins(plugins) } else { Task::none() }
            },
        );
    }

    fn show_plugins(&mut self, plugins: Vec<ActivePlugin>) -> Task<Msg> {
        self.plugins = plugins;
        if !self.selected_stable_id.is_empty() && self.selected_index().is_none() {
            return self.set_selected(String::new());
        }
        Task::none()
    }

    pub fn on_open(&mut self, cx: &mut Cx) -> Task<Msg> {
        let reset = self.set_selected(String::new());
        self.load_plugins(cx);
        Task::batch([
            reset,
            operation::scroll_to(plugins_id(), AbsoluteOffset { x: None, y: Some(0.0) }),
        ])
    }

    pub fn on_close(&mut self, _cx: &mut Cx) {
        self.confirm_since = None;
    }

    pub fn update(&mut self, msg: Msg, cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::Select(stable_id) => self.set_selected(stable_id),
            Msg::Start => {
                let Some(sid) = self.selected().map(|p| p.stable_id.clone()) else {
                    return Task::none();
                };
                cx.ctl().start_plugin(sid);
                self.load_plugins(cx);
                Task::none()
            }
            Msg::ResetParams => {
                if let Some(sid) = self.selected().map(|p| p.stable_id.clone()) {
                    cx.ctl().reset_plugin_params_by_stable_id(sid);
                }
                Task::none()
            }
            Msg::Remove => {
                let Some(sid) = self.selected().map(|p| p.stable_id.clone()) else {
                    return Task::none();
                };
                if self.confirm_since.is_none() {
                    self.confirm_since = Some(Instant::now());
                    return Task::none();
                }
                self.confirm_since = None;
                cx.ctl().remove_plugin_by_stable_id(sid);
                self.load_plugins(cx);
                self.set_selected(String::new())
            }
            Msg::ResetParam(index) => {
                let Some(i) = self.selected_index() else {
                    return Task::none();
                };
                let sid = self.plugins[i].stable_id.clone();
                if let Some(param) = self.plugins[i].params.get_mut(index)
                    && let (Some(port), Some(default)) = (param.port_index, param.default)
                {
                    cx.ctl().set_plugin_param_by_stable_id(sid, port, default as f32);
                    param.value = Some(default);
                    self.changes += 1;
                }
                Task::none()
            }
            Msg::ParamMoved(index, value) => {
                let Some(i) = self.selected_index() else {
                    return Task::none();
                };
                let sid = self.plugins[i].stable_id.clone();
                if let Some(param) = self.plugins[i].params.get_mut(index)
                    && let Some(port) = param.port_index
                {
                    cx.ctl().set_plugin_param_by_stable_id(sid, port, value);
                    param.value = Some(value as f64);
                    self.changes += 1;
                }
                Task::none()
            }
            Msg::Refresh => {
                self.load_plugins(cx);
                Task::none()
            }
            Msg::ConfirmTick => {
                if self.confirm_since.is_some_and(|t| t.elapsed() >= CONFIRM_FOR) {
                    self.confirm_since = None;
                }
                Task::none()
            }
            Msg::ParamsScrolled(viewport) => {
                self.param_offset = viewport.absolute_offset().y;
                self.param_viewport = Some(viewport.bounds().height);
                Task::none()
            }
        }
    }

    pub fn signal(&mut self, _signal: &UiSignal, _cx: &mut Cx) {}

    pub fn key(&mut self, key: &Key, _modifiers: Modifiers, cx: &mut Cx) -> Task<Msg> {
        if let Key::Named(key::Named::Escape) = key {
            cx.act(Action::Close(Window::PluginManager));
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        let refresh = iced::time::every(Duration::from_millis(500)).map(|_| Msg::Refresh);
        if self.confirm_since.is_some() {
            Subscription::batch([
                refresh,
                iced::time::every(Duration::from_millis(100)).map(|_| Msg::ConfirmTick),
            ])
        } else {
            refresh
        }
    }

    fn plugin_row<'a>(&'a self, c: Colors, index: usize, plugin: &'a ActivePlugin, width: f32) -> Element<'a, Msg> {
        let selected = self.selected_index() == Some(index);
        let text_w = (width - 2.0 * dim::CARD_PADDING).max(0.0);
        let name = widgets::elide(
            &plugin.display_name,
            widgets::sans(widgets::MEDIUM),
            size::BODY,
            text_w,
        );
        let status = widgets::elide(&plugin.status_line(), widgets::MONO, size::MONO, text_w);
        let texts = container(
            column![
                text(name)
                    .font(widgets::sans(widgets::MEDIUM))
                    .size(size::BODY)
                    .color(c.text_primary)
                    .wrapping(text::Wrapping::None),
                muted_mono(c, status, size::MONO),
            ]
            .spacing(4),
        )
        .padding(Padding::from([0.0, dim::CARD_PADDING]))
        .center_y(dim::ROW_RULE)
        .width(Length::Fill)
        .clip(true);
        let mut layers = stack![texts].width(Length::Fill).height(dim::ROW_RULE);
        if selected {
            layers = layers.push(
                container(
                    container(space())
                        .width(2)
                        .height(dim::ROW_RULE - 16.0)
                        .style(widgets::rounded_style(c.accent, Color::TRANSPARENT, 1.0)),
                )
                .center_y(dim::ROW_RULE),
            );
        }
        if index + 1 < self.plugins.len() {
            layers = layers.push(column![space::vertical(), widgets::divider(c, false, false)].height(dim::ROW_RULE));
        }
        button(layers)
            .padding(0)
            .width(Length::Fill)
            .height(dim::ROW_RULE)
            .style(move |_, status| {
                let background = if selected {
                    c.accent_faint
                } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    c.hover_overlay
                } else {
                    Color::TRANSPARENT
                };
                button::Style {
                    background: Some(background.into()),
                    text_color: c.text_primary,
                    border: Border::default(),
                    ..button::Style::default()
                }
            })
            .on_press(Msg::Select(plugin.stable_id.clone()))
            .into()
    }

    fn plugin_list<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let content: Element<'a, Msg> = if self.plugins.is_empty() {
            centered_note(c, "No active plugins")
        } else {
            let viewport =
                vcx.size.height - 2.0 * dim::DIALOG_PADDING - header_height() - 16.0 - 2.0 * dim::SCROLL_GAP;
            let overflow = self.plugins.len() as f32 * dim::ROW_RULE > viewport;
            let right_pad = if overflow { dim::SCROLL_GAP } else { 1.0 };
            let scrollbar = if overflow { dim::SCROLL_BAR_WIDTH + dim::SCROLL_GAP } else { 0.0 };
            let width = LIST_WIDTH - 1.0 - right_pad - scrollbar;
            let mut rows = column![].width(Length::Fill);
            for (i, plugin) in self.plugins.iter().enumerate() {
                rows = rows.push(self.plugin_row(c, i, plugin, width));
            }
            container(
                widgets::scroll(c, rows)
                    .id(plugins_id())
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
        };
        container(content)
            .width(LIST_WIDTH)
            .height(Length::Fill)
            .style(widgets::card_style(c))
            .into()
    }

    fn detail_header<'a>(&'a self, c: Colors, plugin: &'a ActivePlugin, width: f32) -> Element<'a, Msg> {
        let confirming = self.confirm_since.is_some();
        let remove_label = if confirming { "Confirm remove" } else { "Remove plugin" };
        let start = plugin.start_label();
        let mut buttons_w = button_width("Reset params", true) + 8.0 + button_width(remove_label, true) + 8.0;
        if let Some(label) = start {
            buttons_w += button_width(label, false) + 8.0;
        }
        let left_w = (width - buttons_w).max(0.0);
        let mut badges: Vec<(String, Tone)> = Vec::new();
        if !plugin.format.is_empty() {
            badges.push((plugin.format.clone(), Tone::for_format(&plugin.format)));
        }
        if plugin.off {
            badges.push(("off".into(), Tone::Neutral));
        }
        if plugin.bypassed {
            badges.push(("bypassed".into(), Tone::Neutral));
        }
        if let Some(state) = plugin.run_state_badge() {
            badges.push((state.to_string(), Tone::Neutral));
        }
        let badges_w: f32 = badges.iter().map(|(t, _)| badge_width(t) + 8.0).sum();
        let name = widgets::elide(
            &plugin.display_name,
            widgets::sans(widgets::SEMIBOLD),
            size::LIST_PRIMARY,
            (left_w - badges_w).max(0.0),
        );
        let mut title_row = row![text(name)
            .font(widgets::sans(widgets::SEMIBOLD))
            .size(size::LIST_PRIMARY)
            .color(c.text_primary)
            .wrapping(text::Wrapping::None)]
        .spacing(8)
        .align_y(Vertical::Center);
        for (label, tone) in &badges {
            title_row = title_row.push(widgets::badge(c, label, *tone, false));
        }
        let uri = elide_middle(&plugin.plugin_uri, widgets::MONO, size::MONO, left_w);
        let mut bar = row![container(column![title_row, muted_mono(c, uri, size::MONO)].spacing(4))
            .width(Length::Fill)
            .clip(true)]
        .spacing(8)
        .align_y(Vertical::Center);
        if let Some(label) = start {
            bar = bar.push(widgets::button(c, label).on_press(Msg::Start));
        }
        bar = bar.push(
            widgets::button(c, "Reset params")
                .icon("reset")
                .on_press_maybe((!plugin.params.is_empty()).then_some(Msg::ResetParams)),
        );
        bar = bar.push(
            widgets::button(c, remove_label)
                .icon("trash")
                .destructive()
                .on_press(Msg::Remove),
        );
        bar.into()
    }

    fn param_row<'a>(&'a self, c: Colors, index: usize, count: usize, param: &'a Param, width: f32) -> Element<'a, Msg> {
        let name_w = (width - 2.0 * dim::CARD_PADDING - 8.0 - 64.0 - 8.0 - dim::COMPACT_BUTTON_HEIGHT).max(0.0);
        let name = widgets::elide(&param.label, widgets::sans(widgets::MEDIUM), size::BODY, name_w);
        let (lo, hi) = slider_range(param);
        let value = param.value.unwrap_or(0.0) as f32;
        let head = row![
            text(name)
                .font(widgets::sans(widgets::MEDIUM))
                .size(size::BODY)
                .color(c.text_primary)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill),
            text(format_value(param.value))
                .font(widgets::MONO)
                .size(size::MONO)
                .color(c.text_primary)
                .wrapping(text::Wrapping::None)
                .align_x(Horizontal::Right)
                .width(64),
            widgets::icon_button(c, "reset")
                .compact()
                .tooltip(format!("Reset to default ({})", format_value(param.default)))
                .on_press(Msg::ResetParam(index)),
        ]
        .spacing(8)
        .align_y(Vertical::Center);
        let slider = widgets::slider(c, lo..=hi, value.clamp(lo, hi), move |v| Msg::ParamMoved(index, v))
            .step((hi - lo) / 10000.0)
            .width(Length::Fill);
        let (min, max) = param.range();
        let bounds = row![
            muted_mono(c, format_value(Some(min)), size::BADGE),
            space::horizontal(),
            muted_mono(c, format_value(Some(max)), size::BADGE),
        ];
        let body = container(column![head, slider, bounds].spacing(8))
            .padding(Padding::from([0.0, dim::CARD_PADDING]))
            .center_y(PARAM_ROW)
            .width(Length::Fill)
            .clip(true);
        if index + 1 < count {
            stack![
                body,
                column![space::vertical(), widgets::divider(c, false, false)].height(PARAM_ROW)
            ]
            .into()
        } else {
            body.into()
        }
    }

    fn param_list<'a>(&'a self, vcx: &Vcx<'a>, plugin: &'a ActivePlugin, width: f32, viewport: f32) -> Element<'a, Msg> {
        let c = vcx.colors;
        let n = plugin.params.len();
        let content: Element<'a, Msg> = if n == 0 {
            centered_note(c, "No control parameters")
        } else {
            let overflow = n as f32 * PARAM_ROW > viewport;
            let right_pad = if overflow { dim::SCROLL_GAP } else { 1.0 };
            let scrollbar = if overflow { dim::SCROLL_BAR_WIDTH + dim::SCROLL_GAP } else { 0.0 };
            let list_w = width - 1.0 - right_pad - scrollbar;
            let seen = self.param_viewport.unwrap_or(viewport).max(viewport);
            let offset = list::clamp_offset(self.param_offset, n, PARAM_ROW, seen);
            let window = list::visible(n, PARAM_ROW, offset, seen);
            let mut rows = column![space().height(window.above)].width(Length::Fill);
            for (i, param) in plugin.params.iter().enumerate().take(window.last).skip(window.first) {
                rows = rows.push(self.param_row(c, i, n, param, list_w));
            }
            rows = rows.push(space().height(window.below));
            container(
                widgets::scroll(c, rows)
                    .id(params_id())
                    .on_scroll(Msg::ParamsScrolled)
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
        };
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(widgets::card_style(c))
            .into()
    }

    fn detail<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let Some(plugin) = self.selected() else {
            return centered_note(c, "Select a plugin from the list");
        };
        let width = (vcx.size.width - 2.0 * dim::DIALOG_PADDING - LIST_WIDTH - 16.0).max(0.0);
        let title_h = widgets::measure("Ag", widgets::sans(widgets::SEMIBOLD), size::LIST_PRIMARY).height
            + 4.0
            + widgets::measure("Ag", widgets::MONO, size::MONO).height;
        let section_h = widgets::measure("PARAMETERS", widgets::sans(widgets::SEMIBOLD), size::SECTION).height;
        let viewport = vcx.size.height
            - 2.0 * dim::DIALOG_PADDING
            - header_height()
            - 16.0
            - title_h.max(dim::CONTROL_HEIGHT)
            - 16.0
            - section_h
            - 16.0
            - 2.0 * dim::SCROLL_GAP;
        column![
            self.detail_header(c, plugin, width),
            row![
                widgets::section_label(c, "Parameters"),
                space::horizontal(),
                muted_mono(c, plural(plugin.params.len(), " parameter", " parameters"), size::MONO),
            ]
            .spacing(8)
            .align_y(Vertical::Center),
            self.param_list(vcx, plugin, width, viewport),
        ]
        .spacing(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    pub fn view<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let subtitle = plural(self.plugins.len(), " active plugin", " active plugins");
        widgets::window_body(
            c,
            container(
                column![
                    widgets::dialog_header(c, "Manage plugins", &subtitle, None),
                    row![
                        self.plugin_list(vcx),
                        container(self.detail(vcx)).width(Length::Fill).height(Length::Fill)
                    ]
                    .spacing(16)
                    .height(Length::Fill),
                ]
                .spacing(16),
            )
            .padding(dim::DIALOG_PADDING)
            .width(Length::Fill)
            .height(Length::Fill),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_range_never_collapses() {
        let p = Param {
            min: Some(2.0),
            max: Some(2.0),
            ..Param::default()
        };
        assert_eq!(slider_range(&p), (2.0, 3.0));
        assert_eq!(slider_range(&Param::default()), (0.0, 1.0));
    }
}

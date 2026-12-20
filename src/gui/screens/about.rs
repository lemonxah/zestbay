mod links;

use iced::alignment::Horizontal;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::{column, container, mouse_area, rich_text, row, span, text, Column};
use iced::{window, Font, Length, Padding, Size, Subscription, Task};
use crate::gui::Element;

use crate::gui::screen::{window_settings, Action, Cx, Vcx, Window};
use crate::gui::theme::{dim, size, Colors};
use crate::gui::widgets::{self, MONO, SANS};
use crate::ui::controller::UiSignal;

const LABEL_COLUMN_WIDTH: f32 = 96.0;
const GRID: f32 = dim::GRID;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Website,
    Source,
    Issues,
}

impl Link {
    fn url(self) -> String {
        match self {
            Link::Website => links::WEBSITE_URL.to_string(),
            Link::Source => links::SOURCE_URL.to_string(),
            Link::Issues => links::issues_url(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    Open(Link),
    Hover(Link, bool),
    ReportIssue,
    RequestFeature,
}

#[derive(Default)]
pub struct State {
    version: String,
    toolkit: String,
    hovered: Option<Link>,
}

enum Value {
    Text(String, bool),
    Link(Link, &'static str),
}

impl State {
    pub fn settings() -> window::Settings {
        window_settings(Size::new(420.0, 570.0), Size::new(360.0, 550.0))
    }

    pub fn title(&self) -> String {
        String::from("About ZestBay")
    }

    pub fn on_open(&mut self, cx: &mut Cx) -> Task<Msg> {
        self.version = cx.ctl().get_app_version();
        self.toolkit = cx.ctl().get_toolkit_version();
        Task::none()
    }

    pub fn on_close(&mut self, _cx: &mut Cx) {
        self.hovered = None;
    }

    pub fn update(&mut self, msg: Msg, cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::Open(link) => links::open_external(&link.url()),
            Msg::Hover(link, true) => self.hovered = Some(link),
            Msg::Hover(link, false) => {
                if self.hovered == Some(link) {
                    self.hovered = None;
                }
            }
            Msg::ReportIssue => {
                let version = cx.ctl().get_app_version();
                let toolkit = cx.ctl().get_toolkit_version();
                links::open_external(&links::bug_report_url(&version, &toolkit));
            }
            Msg::RequestFeature => links::open_external(&links::feature_request_url()),
        }
        Task::none()
    }

    pub fn signal(&mut self, _signal: &UiSignal, _cx: &mut Cx) {}

    pub fn key(&mut self, key: &Key, _modifiers: Modifiers, cx: &mut Cx) -> Task<Msg> {
        if matches!(key, Key::Named(Named::Escape)) {
            cx.act(Action::Close(Window::About));
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        Subscription::none()
    }

    fn link_text<'a>(&self, c: Colors, link: Link, label: &str, max_width: Option<f32>) -> Element<'a, Msg> {
        let hot = self.hovered == Some(link);
        let content = match max_width {
            Some(w) => widgets::elide(label, SANS, size::CAPTION, w),
            None => label.to_string(),
        };
        let body = rich_text(vec![span::<(), Font>(content)
            .underline(hot)
            .color(if hot { c.accent_hover } else { c.accent })])
        .size(size::CAPTION)
        .font(SANS)
        .wrapping(text::Wrapping::None);
        mouse_area(body)
            .on_press(Msg::Open(link))
            .on_enter(Msg::Hover(link, true))
            .on_exit(Msg::Hover(link, false))
            .interaction(iced::mouse::Interaction::Pointer)
            .into()
    }

    fn info_row<'a>(&self, c: Colors, label: &str, value: Value, last: bool, value_width: f32) -> Element<'a, Msg> {
        let value_el: Element<'a, Msg> = match value {
            Value::Text(v, mono) => {
                let font = if mono { MONO } else { SANS };
                text(widgets::elide(&v, font, size::CAPTION, value_width))
                    .size(size::CAPTION)
                    .font(font)
                    .color(c.text_primary)
                    .wrapping(text::Wrapping::None)
                    .width(Length::Fill)
                    .into()
            }
            Value::Link(link, shown) => container(self.link_text(c, link, shown, Some(value_width)))
                .width(Length::Fill)
                .into(),
        };
        let line = container(
            row![
                text(widgets::elide(label, SANS, size::CAPTION, LABEL_COLUMN_WIDTH))
                    .size(size::CAPTION)
                    .font(SANS)
                    .color(c.text_muted)
                    .wrapping(text::Wrapping::None)
                    .width(LABEL_COLUMN_WIDTH),
                value_el,
            ]
            .spacing(GRID * 3.0),
        )
        .padding(Padding::from([GRID * 2.0, 0.0]));
        let mut col = column![line].width(Length::Fill);
        if !last {
            col = col.push(
                row![
                    container(widgets::divider(c, false, false)).width(LABEL_COLUMN_WIDTH),
                    widgets::divider(c, false, false),
                ]
                .spacing(GRID * 3.0),
            );
        }
        col.into()
    }

    pub fn view<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let content_w = vcx.size.width - 2.0 * dim::DIALOG_PADDING;
        let value_w = (content_w - 2.0 * GRID * 4.0 - LABEL_COLUMN_WIDTH - GRID * 3.0).max(0.0);

        let rows: Vec<Element<'a, Msg>> = vec![
            self.info_row(c, "Version", Value::Text(self.version.clone(), true), false, value_w),
            self.info_row(c, "Toolkit", Value::Text(self.toolkit.clone(), true), false, value_w),
            self.info_row(c, "Author", Value::Text(String::from("lemonxah"), false), false, value_w),
            self.info_row(c, "Website", Value::Link(Link::Website, "zestworx.com/zestbay"), false, value_w),
            self.info_row(c, "Source", Value::Link(Link::Source, "github.com/lemonxah/zestbay"), false, value_w),
            self.info_row(c, "License", Value::Text(String::from("MIT"), false), true, value_w),
        ];
        let card = container(Column::with_children(rows))
            .padding(Padding {
                top: GRID + 1.0,
                bottom: GRID + 1.0,
                left: GRID * 4.0,
                right: GRID * 4.0,
            })
            .width(Length::Fill)
            .style(widgets::card_style(c));

        let buttons = row![
            widgets::button(c, "Report an issue")
                .width(Length::Fill)
                .tooltip("Open a new issue on GitHub, with your version filled in")
                .on_press(Msg::ReportIssue),
            widgets::button(c, "Request a feature")
                .width(Length::Fill)
                .tooltip("Suggest a feature on GitHub")
                .on_press(Msg::RequestFeature),
        ]
        .spacing(GRID * 2.0);

        let body = column![
            container(widgets::logo(c, 132.0, true))
                .width(Length::Fill)
                .align_x(Horizontal::Center),
            container(
                text("A PipeWire patchbay and plugin host")
                    .size(size::BODY)
                    .font(SANS)
                    .color(c.text_muted)
                    .width(Length::Fill)
                    .align_x(Horizontal::Center),
            )
            .padding(Padding {
                top: GRID * 2.0,
                ..Padding::ZERO
            }),
            container(card).padding(Padding {
                top: GRID * 5.0,
                ..Padding::ZERO
            }),
            container(buttons).padding(Padding {
                top: GRID * 4.0,
                ..Padding::ZERO
            }),
            container(self.link_text(c, Link::Issues, "Browse open issues", None))
                .width(Length::Fill)
                .align_x(Horizontal::Center)
                .padding(Padding {
                    top: GRID * 2.0,
                    ..Padding::ZERO
                }),
        ]
        .width(Length::Fill);

        widgets::window_body(
            c,
            container(body)
                .padding(Padding::from([0.0, dim::DIALOG_PADDING]))
                .width(Length::Fill)
                .center_y(Length::Fill),
        )
    }
}

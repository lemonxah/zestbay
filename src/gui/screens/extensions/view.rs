use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, text, Column, Row};
use iced::{Color, Length};
use crate::gui::Element;

use super::model::{self, Ext};
use super::{Msg, State};
use crate::gui::screen::Vcx;
use crate::gui::theme::{dim, size, Colors};
use crate::gui::widgets::{self, Tone};

pub fn view<'a>(state: &'a State, vcx: &Vcx<'a>) -> Element<'a, Msg> {
    let c = vcx.colors;
    let working = state.catalog.working();
    let card_width = vcx.size.width - 2.0 * dim::DIALOG_PADDING;

    let header = widgets::dialog_header(
        c,
        "Extensions",
        &model::subtitle(state.installed.len(), model::update_count(&state.installed)),
        Some(widgets::segmented(c, &["Installed", "Browse"], state.page, Msg::Page)),
    );

    let (status, destructive) = model::status(state.page, &state.action_error, &state.catalog);
    let mut body = column![
        header,
        widgets::caption(c, status)
            .color(if destructive { c.text_destructive } else { c.text_muted })
            .width(Length::Fill),
    ]
    .spacing(16)
    .padding(dim::DIALOG_PADDING)
    .width(Length::Fill)
    .height(Length::Fill);

    if state.page == 1 {
        body = body.push(
            row![
                container(widgets::search_field(
                    c,
                    widgets::search_input(c, "Search by name, author or tag", &state.query, false)
                        .on_input(Msg::Search),
                    false,
                ))
                .width(Length::Fill),
                widgets::icon_button(c, "switch")
                    .tooltip("Download the list again")
                    .on_press_maybe((!working).then_some(Msg::Reload)),
            ]
            .spacing(dim::GRID * 2.0)
            .align_y(Vertical::Center),
        );
    }

    let list = if state.page == 0 {
        installed_list(state, c, card_width)
    } else {
        browse_list(state, c)
    };
    body = body.push(
        container(list)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(widgets::card_style(c)),
    );

    let button_width = widgets::text_width("Open folder", widgets::sans(widgets::MEDIUM), size::BUTTON) + 24.0;
    let folder_width = (card_width - dim::GRID * 2.0 - button_width).max(0.0);
    let folder = model::elide_middle(&state.folder, folder_width, |s| {
        widgets::text_width(s, widgets::MONO, size::CAPTION)
    });
    body = body.push(
        row![
            text(folder)
                .font(widgets::MONO)
                .size(size::CAPTION)
                .color(c.text_muted)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill),
            widgets::button(c, "Open folder").on_press(Msg::OpenFolder),
        ]
        .spacing(dim::GRID * 2.0)
        .align_y(Vertical::Center),
    );

    widgets::window_body(c, body)
}

fn empty<'a>(c: Colors, message: &'a str, width: Option<f32>) -> Element<'a, Msg> {
    let mut label = text(message)
        .size(size::BODY)
        .font(widgets::SANS)
        .color(c.text_muted)
        .align_x(Horizontal::Center);
    if let Some(w) = width {
        label = label.width(w.max(0.0));
    }
    container(label).center(Length::Fill).into()
}

fn list_view<'a>(c: Colors, rows: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    let mut items: Vec<Element<'a, Msg>> = Vec::with_capacity(rows.len() * 2);
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            items.push(widgets::divider(c, false, false));
        }
        items.push(r);
    }
    container(
        widgets::scroll(c, Column::with_children(items).width(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .padding(1)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn installed_list<'a>(state: &'a State, c: Colors, card_width: f32) -> Element<'a, Msg> {
    if state.installed.is_empty() {
        return empty(
            c,
            "No extensions installed yet. Find some under Browse.",
            Some(card_width - dim::CARD_PADDING * 4.0),
        );
    }
    let working = state.catalog.working();
    let rows = state
        .installed
        .iter()
        .map(|ext| {
            let mut info = column![title_row(c, ext, false)].spacing(dim::GRID).width(Length::Fill);
            info = push_caption(info, c, ext.description.clone(), c.text_secondary);
            info = push_caption(info, c, ext.missing_line(), c.text_destructive);
            info = push_caption(info, c, ext.held_line(), c.text_muted);
            info = push_caption(
                info,
                c,
                ext.state_line(),
                if ext.failed() { c.text_destructive } else { c.text_muted },
            );
            let mut line = row![info].spacing(dim::GRID * 4.0).align_y(Vertical::Center);
            if !ext.homepage.is_empty() {
                line = line.push(widgets::button(c, "Code").on_press(Msg::OpenUrl(ext.homepage.clone())));
            }
            if ext.enabled {
                line = line.push(
                    widgets::icon_button(c, "switch")
                        .tooltip("Restart")
                        .on_press(Msg::Restart(ext.id.clone())),
                );
            }
            if ext.has_update() {
                line = line.push(
                    widgets::button(
                        c,
                        if state.catalog.busy_with(&ext.id) { "Updating\u{2026}" } else { "Update" },
                    )
                    .primary()
                    .on_press_maybe((!working).then(|| Msg::Install(ext.id.clone()))),
                );
            }
            if ext.installed {
                line = line.push(
                    widgets::button(c, "Uninstall")
                        .destructive()
                        .on_press_maybe((!working).then(|| Msg::Uninstall(ext.id.clone()))),
                );
                let id = ext.id.clone();
                line = line.push(widgets::switch(
                    c,
                    ext.enabled,
                    None,
                    Some(move |on| Msg::SetEnabled(id.clone(), on)),
                    false,
                ));
            }
            container(line).padding(dim::CARD_PADDING).width(Length::Fill).into()
        })
        .collect();
    list_view(c, rows)
}

fn browse_list<'a>(state: &'a State, c: Colors) -> Element<'a, Msg> {
    let catalog = &state.catalog;
    if catalog.entries.is_empty() {
        if catalog.state == "ready" {
            return empty(c, model::browse_empty_text(&state.query), None);
        }
        return container(iced::widget::space()).width(Length::Fill).height(Length::Fill).into();
    }
    let working = catalog.working();
    let rows = catalog
        .entries
        .iter()
        .map(|ext| {
            let mut info = column![title_row(c, ext, true)].spacing(dim::GRID).width(Length::Fill);
            info = push_caption(info, c, ext.description.clone(), c.text_secondary);
            info = push_caption(info, c, ext.meta_line(), c.text_muted);
            info = push_caption(info, c, ext.compat_line(), c.text_destructive);
            let mut line = row![info].spacing(dim::GRID * 4.0).align_y(Vertical::Center);
            if !ext.homepage.is_empty() {
                line = line.push(widgets::button(c, "Code").on_press(Msg::OpenUrl(ext.homepage.clone())));
            }
            if ext.installed {
                line = line.push(
                    widgets::button(c, "Uninstall")
                        .destructive()
                        .on_press_maybe((!working).then(|| Msg::Uninstall(ext.id.clone()))),
                );
            }
            if model::shows_install(ext) {
                line = line.push(
                    widgets::button(c, model::install_label(ext, catalog))
                        .primary()
                        .on_press_maybe((!working && ext.compatible).then(|| Msg::Install(ext.id.clone()))),
                );
            }
            container(line).padding(dim::CARD_PADDING).width(Length::Fill).into()
        })
        .collect();
    list_view(c, rows)
}

fn push_caption<'a>(info: Column<'a, Msg, iced::Theme, crate::gui::Renderer>, c: Colors, content: String, color: Color) -> Column<'a, Msg, iced::Theme, crate::gui::Renderer> {
    if content.is_empty() {
        info
    } else {
        info.push(widgets::caption(c, content).color(color).width(Length::Fill))
    }
}

fn title_row<'a>(c: Colors, ext: &Ext, show_installed: bool) -> Row<'a, Msg, iced::Theme, crate::gui::Renderer> {
    let mut line = row![
        text(ext.title())
            .size(size::BODY)
            .font(widgets::sans(widgets::SEMIBOLD))
            .color(c.text_primary)
            .wrapping(text::Wrapping::None),
        if ext.control {
            widgets::badge(c, "can change your setup", Tone::Orange, true)
        } else {
            widgets::badge(c, "read only", Tone::Neutral, true)
        },
    ]
    .spacing(dim::GRID * 2.0)
    .align_y(Vertical::Center);
    if show_installed && ext.installed && !ext.has_update() {
        line = line.push(widgets::badge(c, "installed", Tone::Neutral, true));
    }
    if ext.has_update() {
        line = line.push(widgets::badge(c, &ext.update_label(), Tone::Teal, true));
    }
    line
}

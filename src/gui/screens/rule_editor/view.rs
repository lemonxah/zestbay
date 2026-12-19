use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, responsive, row, space, text, Column};
use iced::{Border, Element, Length, Padding, Size};

use super::model::{self, Backup, Rule, NODE_TYPES};
use super::{Dialog, Msg, State, BACKUP_NAME_FIELD, SOURCE_FIELD, TARGET_FIELD};
use crate::gui::screen::Vcx;
use crate::gui::theme::{dim, radius, size, Colors};
use crate::gui::widgets::{self, Tone};

const SWITCH_WIDTH: f32 = 36.0;
const TRASH_SIZE: f32 = 28.0;
const ARROW_SIZE: f32 = 14.0;

pub fn view<'a>(state: &'a State, vcx: &Vcx<'a>) -> Element<'a, Msg> {
    let c = vcx.colors;
    let filtered = model::filter_indices(&state.rules, &state.filter);
    let enabled = *vcx.controller.patchbay_enabled();

    let header = widgets::dialog_header(
        c,
        "Auto-connect rules",
        "Learned automatically when you connect ports by hand. Block a connection by right-clicking a wire, or right-dragging between ports. Disabled rules are kept but not applied.",
        Some(labelled_switch(c, "Rules", enabled)),
    );

    let filter_row = row![
        container(widgets::search_field(
            c,
            widgets::search_input(c, "Filter rules", &state.filter, false).on_input(Msg::Filter),
            false,
        ))
        .width(Length::Fill),
        text(model::count_label(
            state.rules.len(),
            filtered.len(),
            &state.filter,
            model::enabled_count(&state.rules),
        ))
        .font(widgets::MONO)
        .size(size::MONO)
        .color(c.text_muted)
        .wrapping(text::Wrapping::None),
    ]
    .spacing(12)
    .align_y(Vertical::Center);

    let card = container(responsive(move |area| rule_list(state, c, &filtered, area)))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(widgets::card_style(c));

    let footer = row![
        widgets::button(c, "Add rule")
            .icon("plus")
            .on_press(Msg::Open(Dialog::AddRule)),
        widgets::button(c, "Backups\u{2026}").on_press(Msg::Open(Dialog::Backups)),
        widgets::button(c, "Save backup")
            .tooltip("Save current rules as a backup")
            .on_press(Msg::Open(Dialog::BackupName)),
        space::horizontal(),
        widgets::button(c, "Snapshot connections")
            .tooltip("Replace all rules with current connections")
            .on_press(Msg::Open(Dialog::Snapshot)),
        widgets::button(c, "Apply rules now").primary().on_press(Msg::ApplyRules),
    ]
    .spacing(8)
    .align_y(Vertical::Center);

    let body = column![header, filter_row, card, footer]
        .spacing(16)
        .padding(dim::DIALOG_PADDING)
        .width(Length::Fill)
        .height(Length::Fill);

    let dialogs: Vec<_> = state
        .dialogs
        .iter()
        .map(|dialog| Some(widgets::modal(c, dialog_view(state, *dialog, c, vcx.size), Some(Msg::Backdrop))))
        .collect();
    widgets::layered(widgets::window_body(c, body), dialogs)
}

fn labelled_switch<'a>(c: Colors, label: &str, checked: bool) -> Element<'a, Msg> {
    row![
        widgets::clickable(
            text(label.to_string())
                .size(size::BODY)
                .font(widgets::sans(widgets::MEDIUM))
                .color(c.text_primary),
            Msg::TogglePatchbay(!checked),
        ),
        widgets::switch(c, checked, None, Some(Msg::TogglePatchbay), false),
    ]
    .spacing(8)
    .align_y(Vertical::Center)
    .into()
}

fn list_padding(bar: bool) -> Padding {
    Padding {
        top: 1.0,
        bottom: 1.0,
        left: 1.0,
        right: if bar { dim::SCROLL_GAP } else { 1.0 },
    }
}

fn content_width(card_width: f32, bar: bool) -> f32 {
    if bar {
        card_width - 1.0 - dim::SCROLL_GAP - dim::SCROLL_BAR_WIDTH - dim::SCROLL_GAP
    } else {
        card_width - 2.0
    }
}

fn rule_list<'a>(state: &'a State, c: Colors, filtered: &[usize], area: Size) -> Element<'a, Msg> {
    if filtered.is_empty() {
        return container(
            text(model::empty_text(state.rules.len(), &state.filter))
                .size(size::BODY)
                .font(widgets::SANS)
                .color(c.text_muted)
                .align_x(Horizontal::Center)
                .width((area.width - 2.0 * dim::DIALOG_PADDING).max(0.0)),
        )
        .center(Length::Fill)
        .into();
    }
    let bar = filtered.len() as f32 * dim::ROW_RULE > area.height - 2.0;
    let width = content_width(area.width, bar);
    let last = filtered.len() - 1;
    let rows = Column::with_children(filtered.iter().enumerate().filter_map(|(i, &idx)| {
        state.rules.get(idx).map(|r| rule_row(c, r, width, i == last))
    }))
    .width(Length::Fill);
    container(widgets::scroll(c, rows).width(Length::Fill).height(Length::Fill))
        .padding(list_padding(bar))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn badge_width(label: &str) -> f32 {
    widgets::text_width(label, widgets::mono(widgets::MEDIUM), size::BADGE) + 12.0
}

fn row_frame<'a>(c: Colors, content: Element<'a, Msg>, last: bool) -> Element<'a, Msg> {
    let height = if last { dim::ROW_RULE } else { dim::ROW_RULE - 1.0 };
    let framed = container(content)
        .padding(Padding::from([0.0, dim::CARD_PADDING]))
        .width(Length::Fill)
        .center_y(height);
    if last {
        framed.into()
    } else {
        column![framed, widgets::divider(c, false, false)].into()
    }
}

fn rule_row<'a>(c: Colors, rule: &'a Rule, width: f32, last: bool) -> Element<'a, Msg> {
    let name_font = widgets::sans(widgets::MEDIUM);
    let line_width = width - 2.0 * dim::CARD_PADDING - 2.0 * 12.0 - SWITCH_WIDTH - TRASH_SIZE;
    let src_badge = model::shows_type(&rule.source_type);
    let tgt_badge = model::shows_type(&rule.target_type);
    let parts = 3 + usize::from(src_badge) + usize::from(tgt_badge);
    let fixed = if src_badge { badge_width(&rule.source_type) } else { 0.0 }
        + ARROW_SIZE
        + if tgt_badge { badge_width(&rule.target_type) } else { 0.0 }
        + (parts - 1) as f32 * 8.0;
    let name_space = (line_width - fixed).max(0.0);
    let src = rule.source_name();
    let tgt = rule.target_name();
    let (src_w, tgt_w) = model::name_widths(
        name_space,
        widgets::text_width(src, name_font, size::BODY),
        widgets::text_width(tgt, name_font, size::BODY),
    );
    let name = |content: &str, w: f32| {
        text(widgets::elide(content, name_font, size::BODY, w))
            .size(size::BODY)
            .font(name_font)
            .color(c.text_primary)
            .wrapping(text::Wrapping::None)
            .width(w)
    };
    let block = rule.is_block();
    let mut line1 = row![name(src, src_w)].spacing(8).align_y(Vertical::Center);
    if src_badge {
        line1 = line1.push(widgets::badge(c, &rule.source_type, model::type_tone(&rule.source_type), false));
    }
    line1 = line1.push(widgets::icon(
        if block { "block" } else { "arrow" },
        ARROW_SIZE,
        if block { c.text_destructive } else { c.text_muted },
    ));
    line1 = line1.push(name(tgt, tgt_w));
    if tgt_badge {
        line1 = line1.push(widgets::badge(c, &rule.target_type, model::type_tone(&rule.target_type), false));
    }

    let mut line2 = row![].spacing(6).align_y(Vertical::Center);
    if block {
        line2 = line2.push(widgets::badge(c, "Blocked", Tone::Danger, false));
    }
    line2 = line2.push(
        text(rule.mapping_label())
            .font(widgets::MONO)
            .size(size::MONO)
            .color(c.text_muted)
            .wrapping(text::Wrapping::None),
    );

    let id = rule.id.clone();
    let toggle = widgets::with_tooltip(
        c,
        widgets::switch(c, rule.enabled, None, Some(move |_| Msg::ToggleRule(id.clone())), true),
        if rule.enabled { "Enabled" } else { "Disabled" },
    );
    let trash = widgets::icon_button(c, "trash")
        .compact()
        .height(TRASH_SIZE)
        .tooltip("Delete rule")
        .on_press(Msg::RemoveRule(rule.id.clone()));

    let content = row![
        column![container(line1).width(Length::Fill).clip(true), line2]
            .spacing(3)
            .width(Length::Fill),
        toggle,
        trash,
    ]
    .spacing(12)
    .align_y(Vertical::Center);
    row_frame(c, content.into(), last)
}

fn dialog_width(window: Size, max: f32) -> f32 {
    (window.width - 2.0 * dim::DIALOG_PADDING).min(max)
}

fn body_text<'a>(c: Colors, content: String) -> Element<'a, Msg> {
    widgets::body(c, content).width(Length::Fill).into()
}

fn dialog_view<'a>(state: &'a State, dialog: Dialog, c: Colors, window: Size) -> Element<'a, Msg> {
    match dialog {
        Dialog::Snapshot => widgets::dialog(
            c,
            widgets::DialogSpec::new(
                "Replace all rules?",
                body_text(c, model::snapshot_body(model::connect_rule_count(&state.rules))),
            )
            .primary("Snapshot connections", Some(Msg::Accept(Dialog::Snapshot)))
            .secondary("Cancel", Msg::Reject(Dialog::Snapshot))
            .width(dialog_width(window, 440.0)),
        ),
        Dialog::Restore => widgets::dialog(
            c,
            widgets::DialogSpec::new("Restore this backup?", body_text(c, model::restore_body(state.rules.len())))
                .primary("Restore", Some(Msg::Accept(Dialog::Restore)))
                .secondary("Cancel", Msg::Reject(Dialog::Restore))
                .width(dialog_width(window, 440.0)),
        ),
        Dialog::BackupName => widgets::dialog(
            c,
            widgets::DialogSpec::new(
                "Save backup",
                column![
                    widgets::caption(c, "Enter a name for this backup (optional).").width(Length::Fill),
                    widgets::text_field(c, "e.g. Before mixer changes", &state.backup_name)
                        .id(BACKUP_NAME_FIELD)
                        .on_input(Msg::BackupName)
                        .on_submit(Msg::Accept(Dialog::BackupName)),
                ]
                .spacing(12)
                .width(Length::Fill),
            )
            .primary("Save backup", Some(Msg::Accept(Dialog::BackupName)))
            .secondary("Cancel", Msg::Reject(Dialog::BackupName))
            .width(dialog_width(window, 400.0)),
        ),
        Dialog::AddRule => widgets::dialog(
            c,
            widgets::DialogSpec::new("Add rule", add_rule_body(state, c))
                .primary(
                    "Create rule",
                    state.add.accept_enabled().then_some(Msg::Accept(Dialog::AddRule)),
                )
                .secondary("Cancel", Msg::Reject(Dialog::AddRule))
                .width(dialog_width(window, 560.0)),
        ),
        Dialog::Backups => backups_dialog(state, c, window),
    }
}

fn add_rule_body<'a>(state: &'a State, c: Colors) -> Element<'a, Msg> {
    let add = &state.add;
    let mut body = column![
        widgets::segmented(c, &["Connect", "Block"], add.action, Msg::AddAction),
        widgets::caption(c, model::action_caption(add.action == 1)).width(Length::Fill),
        space().height(4),
        widgets::section_label(c, "Source"),
        widgets::text_field(c, "Pattern (e.g. Firefox*)", &add.source)
            .id(SOURCE_FIELD)
            .on_input(Msg::AddSource)
            .on_submit(Msg::SourceSubmitted),
        widgets::segmented(c, &NODE_TYPES, add.source_type, Msg::AddSourceType),
        space().height(8),
        widgets::section_label(c, "Target"),
        widgets::text_field(c, "Pattern (e.g. Built-in Audio*)", &add.target)
            .id(TARGET_FIELD)
            .on_input(Msg::AddTarget)
            .on_submit(Msg::TargetSubmitted),
        widgets::segmented(c, &NODE_TYPES, add.target_type, Msg::AddTargetType),
    ]
    .spacing(8)
    .width(Length::Fill);
    if !state.node_names.is_empty() {
        let chips = state.node_names.iter().take(20).enumerate().map(|(i, node)| {
            widgets::button(c, node.label())
                .subtle()
                .compact()
                .on_press(Msg::QuickFill(i))
                .into()
        });
        body = body
            .push(space().height(8))
            .push(widgets::section_label(c, "Quick-fill from current nodes"))
            .push(widgets::caption(c, "Fills the source first, then the target.").width(Length::Fill))
            .push(iced::widget::Row::with_children(chips).spacing(4).width(Length::Fill).wrap());
    }
    body.into()
}

fn backups_dialog<'a>(state: &'a State, c: Colors, window: Size) -> Element<'a, Msg> {
    let width = dialog_width(window, 600.0);
    let count = state.backups.len();
    let mut body = column![widgets::caption(c, model::backups_caption(count)).width(Length::Fill)]
        .spacing(12)
        .width(Length::Fill);
    if count > 0 {
        let card_height = model::backups_card_height(count, dim::ROW_RULE, window.height);
        let card_width = width - 2.0 * dim::DIALOG_PADDING;
        let bar = count as f32 * dim::ROW_RULE > card_height - 2.0;
        let row_width = content_width(card_width, bar);
        let rows = Column::with_children(
            state
                .backups
                .iter()
                .enumerate()
                .map(|(i, b)| backup_row(c, b, row_width, i + 1 == count)),
        )
        .width(Length::Fill);
        body = body.push(
            container(
                container(widgets::scroll(c, rows).width(Length::Fill).height(Length::Fill))
                    .padding(list_padding(bar))
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(card_height)
            .style(widgets::card_style(c)),
        );
    }
    let footer = row![
        widgets::button(c, "Save backup\u{2026}").on_press(Msg::Open(Dialog::BackupName)),
        space::horizontal(),
        widgets::button(c, "Close").on_press(Msg::Reject(Dialog::Backups)),
    ]
    .spacing(8)
    .align_y(Vertical::Center);
    dialog_frame(c, "Backups", body.into(), footer.into(), width)
}

fn backup_row<'a>(c: Colors, backup: &'a Backup, width: f32, last: bool) -> Element<'a, Msg> {
    let restore_width = widgets::text_width("Restore", widgets::sans(widgets::MEDIUM), 11.0) + 16.0;
    let text_width = (width - 2.0 * dim::CARD_PADDING - 2.0 * 12.0 - restore_width - TRASH_SIZE).max(0.0);
    let title_font = widgets::sans(widgets::MEDIUM);
    let texts = column![
        text(widgets::elide(backup.title(), title_font, size::BODY, text_width))
            .size(size::BODY)
            .font(title_font)
            .color(c.text_primary)
            .wrapping(text::Wrapping::None),
        text(widgets::elide(&backup.detail(), widgets::MONO, size::MONO, text_width))
            .size(size::MONO)
            .font(widgets::MONO)
            .color(c.text_muted)
            .wrapping(text::Wrapping::None),
    ]
    .spacing(3)
    .width(Length::Fill);
    let content = row![
        texts,
        widgets::button(c, "Restore")
            .subtle()
            .compact()
            .tooltip("Replace current rules with this backup")
            .on_press(Msg::RestoreBackup(backup.filename.clone())),
        widgets::icon_button(c, "trash")
            .compact()
            .height(TRASH_SIZE)
            .tooltip("Delete backup")
            .on_press(Msg::DeleteBackup(backup.filename.clone())),
    ]
    .spacing(12)
    .align_y(Vertical::Center);
    row_frame(c, content.into(), last)
}

fn dialog_frame<'a>(
    c: Colors,
    heading: &str,
    body: Element<'a, Msg>,
    footer: Element<'a, Msg>,
    width: f32,
) -> Element<'a, Msg> {
    let content = column![
        container(
            text(heading.to_string())
                .size(size::TITLE)
                .font(widgets::sans(widgets::SEMIBOLD))
                .color(c.text_primary),
        )
        .padding(Padding {
            top: 20.0,
            bottom: 4.0,
            left: dim::DIALOG_PADDING,
            right: dim::DIALOG_PADDING,
        }),
        container(body).width(Length::Fill).padding(Padding {
            top: 8.0,
            bottom: 0.0,
            left: dim::DIALOG_PADDING,
            right: dim::DIALOG_PADDING,
        }),
        container(footer).width(Length::Fill).padding(Padding {
            top: 16.0,
            bottom: 20.0,
            left: dim::DIALOG_PADDING,
            right: dim::DIALOG_PADDING,
        }),
    ]
    .width(Length::Fill);
    container(content)
        .width(width)
        .style(move |_| container::Style {
            background: Some(c.bg_panel.into()),
            border: Border {
                color: c.border_strong,
                width: 1.0,
                radius: radius::WINDOW.into(),
            },
            shadow: widgets::shadow_menu(c),
            text_color: Some(c.text_primary),
            ..container::Style::default()
        })
        .into()
}

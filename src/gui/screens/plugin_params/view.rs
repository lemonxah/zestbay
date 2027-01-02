use iced::alignment::{Horizontal, Vertical};
use iced::widget::button as iced_button;
use iced::widget::text::Span;
use iced::widget::{
    center, column, container, mouse_area, responsive, rich_text, row, space, stack, text, text_input,
};
use iced::{Border, Color, Font, Length, Padding};
use crate::gui::Element;

use super::hooks::{blinking, focus_watch, key_catcher};
use super::logic::{self, KeyBindingInfo, Param};
use super::{copy_id, value_id, Msg, OpenMenu, Rejected, State, FILTER_ID, TOP_ID};
use crate::gui::screen::Vcx;
use crate::gui::theme::{dim, radius, size, tint, Colors};
use crate::gui::widgets::{
    self, mono, sans, MenuEntry, MenuItem, MEDIUM, MONO, SANS, SEMIBOLD,
};

const CHIP_HEIGHT: f32 = 22.0;

fn elided<'a>(content: String, font: Font, px: f32, color: Color) -> Element<'a, Msg> {
    responsive(move |bounds| {
        text(widgets::elide(&content, font, px, bounds.width))
            .font(font)
            .size(px)
            .color(color)
            .wrapping(text::Wrapping::None)
            .into()
    })
    .height(Length::Shrink)
    .into()
}

fn labeled_switch<'a>(
    c: Colors,
    label: &str,
    checked: bool,
    on_toggle: impl Fn(bool) -> Msg + 'a,
    compact: bool,
) -> Element<'a, Msg> {
    row![
        text(label.to_string())
            .size(size::BODY)
            .font(sans(MEDIUM))
            .color(c.text_primary)
            .wrapping(text::Wrapping::None),
        widgets::switch(c, checked, None, Some(on_toggle), compact)
    ]
    .spacing(8)
    .align_y(Vertical::Center)
    .into()
}

fn tag_button<'a>(c: Colors, label: &'static str, color: Color, on_press: Msg) -> Element<'a, Msg> {
    tag_button_sized(c, label, color, dim::COMPACT_BUTTON_HEIGHT, on_press)
}

fn tag_button_sized<'a>(c: Colors, label: &'static str, color: Color, height: f32, on_press: Msg) -> Element<'a, Msg> {
    iced::widget::button(
        container(
            text(label)
                .font(mono(MEDIUM))
                .size(size::BADGE)
                .color(color)
                .wrapping(text::Wrapping::None),
        )
        .center_y(height)
        .align_x(Horizontal::Center)
        .padding(Padding::from([0.0, 12.0])),
    )
    .padding(0)
    .height(height)
    .style(move |_, status| {
        let hot = matches!(status, iced_button::Status::Hovered | iced_button::Status::Pressed);
        iced_button::Style {
            background: Some(if hot { c.control_hover } else { c.bg_raised }.into()),
            text_color: color,
            border: Border {
                color: if hot { c.border_hover } else { c.border_strong },
                width: 1.0,
                radius: radius::SMALL.into(),
            },
            ..iced_button::Style::default()
        }
    })
    .on_press(on_press)
    .into()
}

fn caption<'a>(content: impl Into<String>, color: Color) -> Element<'a, Msg> {
    text(content.into())
        .size(size::CAPTION)
        .font(SANS)
        .color(color)
        .wrapping(text::Wrapping::None)
        .into()
}

fn header<'a>(s: &'a State, c: Colors) -> Element<'a, Msg> {
    let chip = container(widgets::icon("plug", 16.0, c.cat_plugin))
        .center_x(28)
        .center_y(28)
        .style(widgets::rounded_style(
            tint(c.cat_plugin, c.chip_alpha),
            Color::TRANSPARENT,
            radius::SMALL,
        ));
    let name = if s.plugin_name.is_empty() {
        "Plugin".to_string()
    } else {
        s.plugin_name.clone()
    };
    let mut texts = column![elided(name, sans(SEMIBOLD), size::TITLE, c.text_primary)]
        .spacing(2)
        .width(Length::Fill);
    if !s.plugin_uri.is_empty() {
        let is_link = s.plugin_uri.starts_with("http://") || s.plugin_uri.starts_with("https://");
        let shown = s
            .plugin_uri
            .strip_prefix("https://")
            .or_else(|| s.plugin_uri.strip_prefix("http://"))
            .unwrap_or(&s.plugin_uri)
            .to_string();
        let hovered = is_link && s.chip_hover.as_deref() == Some("uri");
        let muted = c.text_muted;
        let uri: Element<'a, Msg> = responsive(move |bounds| {
            let t = widgets::elide(&shown, MONO, size::MONO, bounds.width);
            let spans: Vec<Span<'static, ()>> = vec![Span::new(t)
                .font(MONO)
                .size(size::MONO)
                .color(muted)
                .underline(hovered)];
            rich_text(spans).wrapping(text::Wrapping::None).into()
        })
        .height(Length::Shrink)
        .into();
        let uri = if is_link {
            widgets::with_tooltip(
                c,
                mouse_area(uri)
                    .on_press(Msg::OpenUri)
                    .on_enter(Msg::ChipHover(Some("uri".into())))
                    .on_exit(Msg::ChipHover(None))
                    .interaction(iced::mouse::Interaction::Pointer),
                s.plugin_uri.clone(),
            )
        } else {
            uri
        };
        texts = texts.push(uri);
    }
    let left = row![chip, texts]
        .spacing(10)
        .align_y(Vertical::Center)
        .width(Length::Fill);
    let top_pad = Padding {
        top: 5.0,
        ..Padding::ZERO
    };
    row![
        left,
        container(labeled_switch(c, "On", s.enabled, Msg::SetEnabled, false)).padding(top_pad),
        container(labeled_switch(c, "Bypass", s.bypassed, Msg::SetBypass, false)).padding(top_pad),
    ]
    .spacing(16)
    .align_y(Vertical::Top)
    .into()
}

fn filter_row<'a>(s: &'a State, c: Colors) -> Element<'a, Msg> {
    let input = widgets::search_input(c, "Filter parameters", &s.filter, false)
        .id(FILTER_ID)
        .on_input(Msg::FilterInput);
    let field = focus_watch(
        widgets::search_field(c, input, false),
        Msg::FilterFocus,
        Some(Msg::FilterEscape),
    );
    let total = s.params.len();
    let count = logic::count_text(&s.filter, s.match_count(), total);
    row![
        container(field).width(Length::Fill),
        text(count)
            .font(MONO)
            .size(size::MONO)
            .color(c.text_muted)
            .wrapping(text::Wrapping::None),
        widgets::button(c, "Reset all")
            .on_press_maybe((total > 0).then_some(Msg::ResetAll))
            .tooltip("Reset every parameter to its default"),
    ]
    .spacing(12)
    .align_y(Vertical::Center)
    .into()
}

fn volume_row<'a>(s: &'a State, c: Colors) -> Element<'a, Msg> {
    let has = s.volume.port.is_some();
    let label = if has {
        format!("Volume: {}", s.volume.param_name)
    } else {
        "No volume. Press VOL on a parameter to use it as this plugin's volume.".to_string()
    };
    let mut line = row![
        widgets::icon("speaker", 14.0, if has { c.accent } else { c.text_muted }),
        container(elided(label, SANS, size::CAPTION, if has { c.text_primary } else { c.text_muted }))
            .width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Vertical::Center);
    if has && s.tray_available {
        line = line.push(widgets::with_tooltip(
            c,
            labeled_switch(c, "Tray", s.volume.tray, Msg::TrayVolume, true),
            "Show a tray icon you can scroll to change this volume",
        ));
    }
    if has {
        line = line.push(widgets::with_tooltip(
            c,
            labeled_switch(c, "Master", s.volume.master, Msg::MasterVolume, true),
            "Make this the master volume: scrolling on the ZestBay tray icon, the global volume shortcuts and zbctl master change it",
        ));
    }
    line.into()
}

fn volume_settings_row<'a>(s: &'a State, c: Colors) -> Element<'a, Msg> {
    let v = &s.volume;
    let default_text = v.value_text(v.default_top);
    let field = widgets::text_field(c, &default_text, &s.top_text)
        .id(TOP_ID)
        .width(84)
        .align_x(Horizontal::Right)
        .on_input(Msg::TopInput)
        .on_submit(Msg::TopSubmit);
    let field = widgets::with_tooltip(
        c,
        focus_watch(field, Msg::TopFocus, Some(Msg::TopEscape)),
        format!(
            "The parameter value the volume reaches at 100%, in the parameter's own unit. Lower it to keep the volume from going too loud; clear it for the default ({default_text})."
        ),
    );
    let mut line = row![caption("100% is", c.text_secondary), field]
        .spacing(10)
        .align_y(Vertical::Center);
    if v.custom_top {
        line = line.push(widgets::button(c, "Reset").on_press(Msg::TopReset));
    }
    line = line.push(space::horizontal());
    line = line.push(caption("Mute", c.text_secondary));
    line = line.push(widgets::with_tooltip(
        c,
        widgets::segmented(c, &["Lower", "Off", "Both"], v.mute_index(), Msg::MuteMode),
        "Lower: mute sets the volume parameter to its lowest value\nOff: mute switches the plugin off, which makes it silent\nBoth: does both",
    ));
    if !v.switches.is_empty() {
        let label = if v.mute_switch.is_empty() {
            "Also flip\u{2026}".to_string()
        } else {
            format!("Also flip {}", v.switch_label(&v.mute_switch))
        };
        let mut button = widgets::button(c, label)
            .trailing("chevronDown")
            .on_press(Msg::MuteSwitchMenu);
        if s.menu.is_none() {
            button = button.tooltip(
                "Also flip one of the plugin's own on/off switches while muted, and flip it back when unmuted",
            );
        }
        line = line.push(mouse_area(button).on_move(Msg::Anchor));
    }
    line.into()
}

#[allow(clippy::too_many_arguments)]
fn binding<'a>(
    s: &'a State,
    c: Colors,
    chip_key: String,
    label: String,
    remove_hint: &'static str,
    dot: Color,
    is_switch: bool,
    momentary: bool,
    note: String,
    settings: bool,
    copy: Option<(iced::widget::Id, String)>,
    on_remove: Msg,
    on_momentary: impl Fn(bool) -> Msg + 'a,
) -> Element<'a, Msg> {
    let hovered = s.chip_hover.as_deref() == Some(chip_key.as_str());
    let chip = container(
        row![
            container(space())
                .width(6)
                .height(6)
                .style(widgets::rounded_style(dot, Color::TRANSPARENT, 3.0)),
            text(label)
                .font(mono(MEDIUM))
                .size(size::BADGE)
                .color(c.text_secondary)
                .wrapping(text::Wrapping::None),
            widgets::icon("close", 10.0, if hovered { c.text_primary } else { c.text_muted }),
        ]
        .spacing(6)
        .align_y(Vertical::Center),
    )
    .padding(Padding::from([0.0, 7.0]))
    .center_y(CHIP_HEIGHT)
    .style(widgets::rounded_style(
        if hovered { c.hover_overlay } else { Color::TRANSPARENT },
        if hovered { c.border_hover } else { c.border_strong },
        radius::SMALL,
    ));
    let chip = widgets::with_tooltip(
        c,
        mouse_area(chip)
            .on_press(on_remove)
            .on_enter(Msg::ChipHover(Some(chip_key)))
            .on_exit(Msg::ChipHover(None))
            .interaction(iced::mouse::Interaction::Pointer),
        remove_hint,
    );
    let mut line = row![chip].spacing(12).align_y(Vertical::Center);
    if is_switch {
        line = line.push(widgets::with_tooltip(
            c,
            labeled_switch(c, "Momentary", momentary, on_momentary, true),
            "On: the parameter is on only while the key or button is held.\nOff: each press switches it on or off.",
        ));
    }
    line = line.push(space::horizontal());
    if settings {
        line = line.push(widgets::with_tooltip(
            c,
            tag_button_sized(c, "CHOOSE KEY", c.accent, CHIP_HEIGHT, Msg::DesktopKeys),
            "Open your desktop's shortcut settings",
        ));
    }
    let mut body = column![line].spacing(4).width(Length::Fill);
    if !note.is_empty() {
        body = body.push(
            text(note)
                .size(size::CAPTION)
                .font(SANS)
                .color(c.text_muted)
                .width(Length::Fill),
        );
    }
    if let Some((id, copy_text)) = copy.filter(|(_, t)| !t.is_empty()) {
        let input = text_input("", &copy_text)
            .id(id)
            .on_input(|_| Msg::Noop)
            .font(MONO)
            .size(size::MONO)
            .padding(0)
            .width(Length::Fill)
            .style(move |_, _| text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: Border::default(),
                icon: c.text_muted,
                placeholder: c.text_placeholder,
                value: c.text_secondary,
                selection: c.accent,
            });
        body = body.push(focus_watch(input, Msg::CopyFocus, Some(Msg::CopyEscape)));
    }
    body.into()
}

fn key_binding<'a>(s: &'a State, c: Colors, p: &Param, b: &KeyBindingInfo) -> Element<'a, Msg> {
    let id = b.id.clone();
    let copy = s.keys.copy_text(b);
    binding(
        s,
        c,
        format!("key-{}", b.id),
        logic::key_text(b),
        "Remove key",
        c.accent,
        p.is_toggle,
        b.action == "momentary",
        logic::key_note(b, &s.keys),
        s.keys.needs_desktop_key(b),
        Some((copy_id(&b.id), copy)),
        Msg::RemoveKey(b.id.clone()),
        move |on| Msg::KeyMomentary(id.clone(), on),
    )
}

fn param_row<'a>(s: &'a State, c: Colors, index: usize, p: &'a Param) -> Element<'a, Msg> {
    let port = p.port_index;
    let learning = s.is_learning(port);
    let capturing = s.is_capturing(port);
    let midi = s.midi.get(&port).cloned().unwrap_or_default();
    let mut top = row![container(elided(p.name.clone(), sans(MEDIUM), size::BODY, c.text_primary)).width(Length::Fill)]
        .spacing(8)
        .align_y(Vertical::Center);
    if learning || capturing {
        let label = match s.key_rejected {
            _ if !capturing => "Listening\u{2026}",
            Some(Rejected::ForTyping) => "Add Ctrl, Alt or Super\u{2026}",
            Some(Rejected::Unknown) => "Try another key\u{2026}",
            None => "Press a key\u{2026}",
        };
        let base = if capturing { c.accent } else { c.sig_midi };
        let label = text(label).font(MONO).size(size::BADGE).wrapping(text::Wrapping::None);
        top = top.push(blinking(label, base, s.blink_start));
    }
    let shown = s
        .edits
        .get(&port)
        .cloned()
        .unwrap_or_else(|| logic::format_number(Some(p.current())));
    let field = widgets::value_field(c, &shown)
        .id(value_id(port))
        .on_input(move |t| Msg::ValueInput(port, t))
        .on_submit(Msg::ValueSubmit(port));
    top = top.push(focus_watch(
        field,
        move |focused| Msg::ValueFocus(port, focused),
        Some(Msg::ValueEscape(port)),
    ));
    if !p.is_toggle {
        let is_volume = s.volume.port == Some(port);
        top = top.push(widgets::with_tooltip(
            c,
            tag_button(
                c,
                "VOL",
                if is_volume { c.accent } else { c.text_secondary },
                Msg::ToggleVolume(port),
            ),
            if is_volume {
                "Stop using this parameter as the plugin's volume"
            } else {
                "Use this parameter as the plugin's volume (mixer, tray, master volume and zbctl volume)"
            },
        ));
    }
    let key_button = mouse_area(tag_button(
        c,
        "KEY",
        if capturing { c.accent } else { c.text_secondary },
        Msg::KeyButton(port),
    ))
    .on_move(Msg::Anchor);
    let key_tip = if s.menu.is_some() {
        ""
    } else if capturing {
        "Cancel (Esc)"
    } else {
        "Keyboard key: press one to control this parameter from any window.\nKeys for typing need Ctrl, Alt or Super."
    };
    top = top.push(widgets::with_tooltip(c, key_button, key_tip));
    top = top.push(widgets::with_tooltip(
        c,
        tag_button(
            c,
            "MIDI",
            if learning { c.sig_midi } else { c.text_secondary },
            Msg::MidiButton(port),
        ),
        if learning {
            "Cancel MIDI learn"
        } else if !midi.text.is_empty() {
            "Re-learn MIDI control"
        } else {
            "MIDI learn: move a control to map it"
        },
    ));
    top = top.push(
        widgets::button(c, "")
            .icon("reset")
            .icon_size(13.0)
            .compact()
            .on_press(Msg::ResetParam(port))
            .tooltip(format!("Reset to default ({})", logic::format_number(p.default))),
    );

    let control: Element<'a, Msg> = if p.is_toggle {
        let on = p.value.is_some_and(|v| v > 0.5);
        row![
            widgets::switch(c, on, None, Some(move |b| Msg::Toggle(port, b)), true),
            caption(if on { "On" } else { "Off" }, c.text_secondary),
            space::horizontal(),
        ]
        .spacing(10)
        .align_y(Vertical::Center)
        .into()
    } else {
        let lo = p.min_value();
        let hi = if p.max_value() > lo { p.max_value() } else { lo + 1.0 };
        let step = ((hi - lo) / 100_000.0).max(1e-9);
        let bipolar = p.bipolar();
        let min_label = format!("{}{}", if bipolar { "L " } else { "" }, logic::format_number(Some(p.min_value())));
        let max_label = format!("{}{}", if bipolar { "R " } else { "" }, logic::format_number(Some(p.max_value())));
        column![
            widgets::slider(c, lo..=hi, p.current().clamp(lo, hi), move |v| Msg::Slide(port, v))
                .step(step)
                .width(Length::Fill),
            row![
                text(min_label).font(MONO).size(size::BADGE).color(c.text_muted),
                space::horizontal(),
                text(max_label).font(MONO).size(size::BADGE).color(c.text_muted),
            ],
        ]
        .spacing(4)
        .into()
    };

    let mut content = column![top, control].spacing(8).width(Length::Fill);
    if !midi.text.is_empty() && !learning {
        content = content.push(binding(
            s,
            c,
            format!("midi-{port}"),
            midi.text.clone(),
            "Remove MIDI mapping",
            c.sig_midi,
            p.is_toggle,
            midi.momentary(),
            String::new(),
            false,
            None,
            Msg::RemoveMidi(port),
            move |on| Msg::MidiMomentary(port, on),
        ));
    }
    for b in s.keys.for_port(port) {
        content = content.push(key_binding(s, c, p, b));
    }
    let padded = container(content).padding(Padding {
        top: 12.0,
        bottom: 12.0,
        left: dim::CARD_PADDING,
        right: dim::CARD_PADDING,
    });
    let mut cell = column![padded].width(Length::Fill);
    if index + 1 < s.params.len() {
        cell = cell.push(widgets::divider(c, false, false));
    }
    cell.into()
}

fn param_card<'a>(s: &'a State, c: Colors) -> Element<'a, Msg> {
    let empty = s.params.is_empty() || s.match_count() == 0;
    let inner: Element<'a, Msg> = if empty {
        center(
            text(if s.params.is_empty() {
                "No control parameters"
            } else {
                "No matching parameters"
            })
            .size(size::CAPTION)
            .font(SANS)
            .color(c.text_muted),
        )
        .into()
    } else {
        let mut list = column![].width(Length::Fill);
        for (i, p) in s.params.iter().enumerate() {
            if logic::matches_filter(&p.name, &p.symbol, &s.filter) {
                list = list.push(param_row(s, c, i, p));
            }
        }
        widgets::scroll(c, list)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };
    container(inner)
        .padding(1)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(widgets::card_style(c))
        .into()
}

fn conflict_layer<'a>(s: &'a State, vcx: &Vcx<'a>) -> Element<'a, Msg> {
    let c = vcx.colors;
    let Some(conflict) = &s.conflict else {
        return space().into();
    };
    let width = (vcx.size.width * 0.8).min(400.0);
    let message = logic::conflict_text(&conflict.source_json, &conflict.existing_label);
    let dialog = container(column![
        container(
            text("MIDI mapping conflict")
                .size(size::LIST_PRIMARY)
                .font(sans(SEMIBOLD))
                .color(c.text_primary)
                .wrapping(text::Wrapping::None),
        )
        .padding(Padding {
            top: 20.0,
            bottom: 0.0,
            left: 20.0,
            right: 20.0,
        }),
        container(
            column![
                text(message)
                    .size(size::BODY)
                    .font(SANS)
                    .color(c.text_primary)
                    .width(Length::Fill),
                row![
                    space::horizontal(),
                    widgets::button(c, "Cancel").on_press(Msg::ConflictCancel),
                    widgets::button(c, "Reassign").primary().on_press(Msg::ConflictReassign),
                ]
                .spacing(8),
            ]
            .spacing(16),
        )
        .padding(Padding {
            top: 12.0,
            bottom: 20.0,
            left: 20.0,
            right: 20.0,
        }),
    ])
    .width(width)
    .style(move |_| container::Style {
        background: Some(c.bg_panel.into()),
        border: Border {
            color: c.border_strong,
            width: 1.0,
            radius: radius::CARD.into(),
        },
        text_color: Some(c.text_primary),
        ..container::Style::default()
    });
    widgets::modal(c, dialog, Some(Msg::ConflictCancel))
}

pub(super) fn menu_entries(s: &State, which: &OpenMenu) -> (Vec<MenuEntry<Msg>>, f32) {
    match which {
        OpenMenu::Key { port, value } => {
            let shown = logic::format_number(*value);
            (
                vec![
                    MenuItem::new("Step up").on(Msg::StartCapture(*port, "up")).entry(),
                    MenuItem::new("Step down").on(Msg::StartCapture(*port, "down")).entry(),
                    MenuItem::new(format!("Set to {shown}"))
                        .on(Msg::StartCapture(*port, "set"))
                        .entry(),
                    MenuItem::new(format!("Set to {shown} while held"))
                        .on(Msg::StartCapture(*port, "hold-set"))
                        .entry(),
                ],
                260.0,
            )
        }
        OpenMenu::MuteSwitch => {
            let mut entries = vec![MenuItem::new("No switch")
                .selected(s.volume.mute_switch.is_empty())
                .on(Msg::SetMuteSwitch(String::new()))
                .entry()];
            for (symbol, name) in &s.volume.switches {
                entries.push(
                    MenuItem::new(name.clone())
                        .selected(*symbol == s.volume.mute_switch)
                        .on(Msg::SetMuteSwitch(symbol.clone()))
                        .entry(),
                );
            }
            (entries, dim::MENU_WIDTH)
        }
    }
}

fn menu_layer<'a>(s: &'a State, vcx: &Vcx<'a>) -> Element<'a, Msg> {
    let c = vcx.colors;
    let Some((which, state)) = &s.menu else {
        return space().into();
    };
    let (entries, width) = menu_entries(s, which);
    widgets::menu_overlay(
        c,
        &entries,
        state,
        vcx.size,
        width,
        Msg::MenuPath,
        Msg::MenuDismiss,
        |m| Msg::MenuPick(Box::new(m)),
    )
}

pub(super) fn view<'a>(s: &'a State, vcx: &Vcx<'a>) -> Element<'a, Msg> {
    let c = vcx.colors;
    let mut content = column![header(s, c), filter_row(s, c)]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill);
    if !s.params.is_empty() {
        content = content.push(volume_row(s, c));
        if s.volume.port.is_some() {
            content = content.push(volume_settings_row(s, c));
        }
    }
    content = content.push(param_card(s, c));
    let body = container(content).padding(Padding {
        top: 20.0,
        bottom: dim::DIALOG_PADDING,
        left: dim::DIALOG_PADDING,
        right: dim::DIALOG_PADDING,
    });
    let base = mouse_area(widgets::window_body(c, body)).on_move(Msg::Pointer);
    let catcher: Element<'a, Msg> = if s.capture.is_some() {
        key_catcher(Msg::Captured, Msg::CaptureLost).into()
    } else {
        space().into()
    };
    stack![base, menu_layer(s, vcx), conflict_layer(s, vcx), catcher]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, mouse_area, row, space, stack, text, Column};
use iced::{Length, Padding, Point};
use crate::gui::Element;

use super::model::{self, PluginFormat};
use super::{
    Msg, NumberSpec, SliderSpec, State, CARD_PRESETS, DENSITY_PRESETS, DRAG_ACTIONS, RECOVERY_MODES, RENDERERS, SCROLL_ID,
    SEARCH_ID, THEME_MODES, WHEEL_MODES, WIRE_STYLES,
};
use crate::gui::graph::flow::FlowStyle;
use crate::gui::graph::meters::METER_SPEEDS;
use crate::gui::screen::Vcx;
use crate::gui::theme::{dim, radius, size, Colors};
use crate::gui::widgets::{
    self, button, icon, icon_button, sans, DialogSpec, MenuItem, MenuState, MEDIUM, MONO, SANS, SEMIBOLD,
};

const MARGIN: f32 = dim::GRID * 4.0;
const ROW_PAD: f32 = dim::GRID * 3.0;

struct Row<'a> {
    search: String,
    element: Element<'a, Msg>,
}

impl<'a> Row<'a> {
    fn new(search: impl Into<String>, element: impl Into<Element<'a, Msg>>) -> Self {
        Self {
            search: search.into(),
            element: element.into(),
        }
    }

    fn blank(element: impl Into<Element<'a, Msg>>) -> Self {
        Self::new(String::new(), element)
    }
}

struct Section<'a> {
    label: &'static str,
    hint: &'static str,
    filter_rows: bool,
    rows: Vec<Row<'a>>,
}

struct Layout {
    card_width: f32,
    inner_width: f32,
}

fn margins<'a>(content: impl Into<Element<'a, Msg>>, top: f32, bottom: f32) -> Element<'a, Msg> {
    container(content)
        .width(Length::Fill)
        .padding(Padding {
            top,
            bottom,
            left: MARGIN,
            right: MARGIN,
        })
        .into()
}

fn row_text<'a>(c: Colors, title: impl Into<String>, description: impl Into<String>) -> Element<'a, Msg> {
    let mut texts = column![text(title.into())
        .size(size::BODY)
        .font(sans(MEDIUM))
        .color(c.text_primary)
        .width(Length::Fill)]
    .spacing(dim::GRID)
    .width(Length::Fill);
    let description = description.into();
    if !description.is_empty() {
        texts = texts.push(
            text(description)
                .size(size::CAPTION)
                .font(SANS)
                .color(c.text_muted)
                .width(Length::Fill),
        );
    }
    texts.into()
}

fn control_row<'a>(
    c: Colors,
    title: &str,
    description: &str,
    control: impl Into<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    margins(
        row![row_text(c, title, description), control.into()]
            .spacing(dim::GRID * 4.0)
            .align_y(Vertical::Center),
        ROW_PAD,
        ROW_PAD,
    )
}

fn divider<'a>(c: Colors) -> Row<'a> {
    Row::blank(widgets::divider(c, false, false))
}

fn caption_text<'a>(content: String, font: iced::Font, color: iced::Color, wrapping: text::Wrapping) -> Element<'a, Msg> {
    text(content)
        .size(size::CAPTION)
        .font(font)
        .color(color)
        .wrapping(wrapping)
        .width(Length::Fill)
        .into()
}

fn search_of(parts: &[&str]) -> String {
    parts.join(" ")
}

impl State {
    fn toggle_row<'a>(&self, c: Colors, title: &str, description: &str, key: &'static str, fallback: bool) -> Row<'a> {
        let checked = self.pref_bool(key, fallback);
        Row::new(
            search_of(&[title, description]),
            control_row(
                c,
                title,
                description,
                widgets::switch(c, checked, None, Some(move |on| Msg::Toggle(key, on)), false),
            ),
        )
    }

    fn number_row<'a>(&'a self, c: Colors, title: &str, description: &str, spec: NumberSpec) -> Row<'a> {
        let value = match self.number_edits.get(spec.key) {
            Some((_, text)) => text.clone(),
            None => self.pref_text(spec.key, spec.fallback),
        };
        let field = widgets::text_field(c, "", &value)
            .id(super::field_id(spec.key))
            .width(90)
            .align_x(Horizontal::Right)
            .on_input(move |s| Msg::NumberInput(spec, s))
            .on_submit(Msg::NumberCommit(spec));
        Row::new(search_of(&[title, description]), control_row(c, title, description, field))
    }

    fn slider_row<'a>(
        &self,
        c: Colors,
        title: &str,
        description: &str,
        spec: SliderSpec,
        unit: &'static str,
        zero_text: &'static str,
    ) -> Row<'a> {
        let value = match self.slider_live {
            Some((key, v)) if key == spec.key => v,
            _ => self.pref_f64(spec.key, spec.fallback),
        };
        let rounded = value.round() as i64;
        let zero = !zero_text.is_empty() && rounded == 0;
        let mut readout = row![text(if zero { zero_text.to_string() } else { rounded.to_string() })
            .size(size::CAPTION)
            .font(MONO)
            .color(c.text_primary)]
        .spacing(dim::GRID);
        if !zero {
            readout = readout.push(text(unit).size(size::CAPTION).font(MONO).color(c.text_muted));
        }
        let readout = container(readout)
            .padding(Padding::from([0.0, dim::GRID * 2.5]))
            .center_y(dim::COMPACT_BUTTON_HEIGHT)
            .style(widgets::rounded_style(c.bg_inset, c.border_strong, radius::SMALL));
        let slider = widgets::slider(c, spec.from..=spec.to, value.clamp(spec.from, spec.to), move |v| {
            Msg::SliderMoved(spec, v)
        })
        .step(spec.step)
        .on_release(Msg::SliderReleased(spec))
        .width(Length::Fill);
        let bound = |n: f64| {
            text(format!("{} {}", model::format_number(n), unit))
                .size(size::BADGE)
                .font(MONO)
                .color(c.text_muted)
        };
        let body = column![
            row![row_text(c, title, description), readout]
                .spacing(dim::GRID * 4.0)
                .align_y(Vertical::Center),
            slider,
            row![bound(spec.from), space::horizontal(), bound(spec.to)].spacing(dim::GRID * 2.0),
        ]
        .spacing(dim::GRID * 2.0);
        Row::new(search_of(&[title, description]), margins(body, dim::CARD_PADDING, ROW_PAD))
    }

    fn segmented_row<'a>(
        &self,
        c: Colors,
        title: &str,
        description: &str,
        items: &[&str],
        current: Option<usize>,
        on_select: fn(usize) -> Msg,
    ) -> Row<'a> {
        let control = widgets::segmented(c, items, current.unwrap_or(usize::MAX), on_select);
        let mut search = vec![title, description];
        search.extend_from_slice(items);
        Row::new(search_of(&search), control_row(c, title, description, control))
    }

    fn session_section<'a>(&'a self, c: Colors, layout: &Layout) -> Section<'a> {
        let info = &self.sessions;
        let title = if info.current.is_empty() {
            "Current: opened from a folder".to_string()
        } else {
            format!("Current: {}", info.current)
        };
        let mut rows = vec![Row::new(
            search_of(&[&title, &info.path]),
            margins(row_text(c, title.clone(), info.path.clone()), ROW_PAD, ROW_PAD),
        )];
        for name in &info.sessions {
            let current = *name == info.current;
            let trailing = if current { 16.0 + 14.0 } else { 16.0 + 32.0 + 16.0 + 32.0 };
            let shown = widgets::elide(name, SANS, size::BODY, (layout.inner_width - trailing).max(0.0));
            let mut line = row![text(shown)
                .size(size::BODY)
                .font(SANS)
                .color(c.text_primary)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill)]
            .spacing(dim::GRID * 4.0)
            .align_y(Vertical::Center);
            if current {
                line = line.push(icon("check", 14.0, c.accent));
            } else {
                line = line.push(
                    icon_button(c, "switch")
                        .icon_size(14.0)
                        .text_color(c.text_icon)
                        .tooltip("Switch to session")
                        .on_press(Msg::SwitchSession(name.clone())),
                );
                line = line.push(
                    icon_button(c, "trash")
                        .icon_size(14.0)
                        .destructive()
                        .tooltip("Delete session")
                        .on_press(Msg::AskDeleteSession(name.clone())),
                );
            }
            rows.push(Row::new(
                name.clone(),
                column![
                    widgets::divider(c, false, false),
                    margins(line, dim::GRID * 2.0, dim::GRID * 2.0)
                ],
            ));
        }
        rows.push(divider(c));
        let can_create = !self.new_session.trim().is_empty();
        rows.push(Row::blank(margins(
            row![
                widgets::text_field(c, "New session name", &self.new_session)
                    .on_input(Msg::NewSessionInput)
                    .on_submit(Msg::CreateSession)
                    .width(Length::Fill),
                button(c, "Create").on_press_maybe(can_create.then_some(Msg::CreateSession)),
            ]
            .spacing(dim::GRID * 3.0)
            .align_y(Vertical::Center),
            ROW_PAD,
            ROW_PAD,
        )));
        if !self.session_error.is_empty() {
            rows.push(Row::blank(margins(
                caption_text(
                    self.session_error.clone(),
                    SANS,
                    c.text_destructive,
                    text::Wrapping::WordOrGlyph,
                ),
                0.0,
                ROW_PAD,
            )));
        }
        Section {
            label: "Session",
            hint: "Switching saves this session and loads the other.",
            filter_rows: false,
            rows,
        }
    }

    fn general_section<'a>(&'a self, c: Colors) -> Section<'a> {
        let recovery = self.pref_str("plugin_recovery", "silent");
        let recovery_index = RECOVERY_MODES.iter().position(|m| *m == recovery).unwrap_or(0);
        Section {
            label: "General",
            hint: "",
            filter_rows: true,
            rows: vec![
                self.toggle_row(
                    c,
                    "Start minimized to tray",
                    "Launch with the window hidden; show it from the tray icon.",
                    "start_minimized",
                    false,
                ),
                divider(c),
                self.toggle_row(
                    c,
                    "Close to tray",
                    "The window close button hides ZestBay instead of quitting.",
                    "close_to_tray",
                    false,
                ),
                divider(c),
                self.toggle_row(
                    c,
                    "Auto-learn patchbay rules",
                    "Create or update a rule whenever you connect or disconnect ports by hand.",
                    "auto_learn_rules",
                    true,
                ),
                divider(c),
                self.segmented_row(
                    c,
                    "When a plugin keeps crashing",
                    "What happens to audio routed into a plugin that crashed twice within 30 seconds and is no longer restarted. Stay silent mutes it until the plugin runs again. Bypass starts the plugin once more with its processing switched off, so audio passes through its node unchanged. Direct leaves it stopped and connects whatever fed it straight to where its output went, following your patchbay rules. Bypass and Direct let unprocessed audio through, which matters for limiters, gates, noise suppression and gain plugins.",
                    &["Stay silent", "Bypass", "Direct"],
                    Some(recovery_index),
                    Msg::Recovery,
                ),
            ],
        }
    }

    fn plugin_folders_section<'a>(&'a self, c: Colors, vcx: &Vcx<'a>, layout: &Layout) -> Section<'a> {
        let intro = if vcx.shown.status.plugins_rescanning {
            format!(
                "Rescanning plugins\u{2026} {}%",
                (vcx.shown.status.plugin_rescan_progress * 100.0).floor() as i64
            )
        } else {
            "Folders are searched in this order: command line, your folders, the format's environment variable, then the standard locations. Subfolders are included.".to_string()
        };
        let mut rows = vec![Row::blank(margins(
            caption_text(intro, SANS, c.text_muted, text::Wrapping::Word),
            ROW_PAD,
            ROW_PAD,
        ))];
        for format in &self.plugin_paths {
            rows.push(self.format_block(c, format, layout));
        }
        Section {
            label: "Plugin folders",
            hint: "LV2, CLAP, VST3, VST2 and LADSPA search paths. Changes rescan right away.",
            filter_rows: false,
            rows,
        }
    }

    fn format_block<'a>(&'a self, c: Colors, format: &'a PluginFormat, layout: &Layout) -> Row<'a> {
        let key = format.key.clone();
        let description = format.description();
        let toggle_key = key.clone();
        let mut block = column![
            widgets::divider(c, false, false),
            margins(
                row![
                    row_text(c, format.label.clone(), description.clone()),
                    widgets::switch(
                        c,
                        format.standard,
                        None,
                        Some(move |on| Msg::StandardPaths(toggle_key.clone(), on)),
                        false
                    ),
                ]
                .spacing(dim::GRID * 4.0)
                .align_y(Vertical::Center),
                ROW_PAD,
                dim::GRID * 2.0,
            ),
        ]
        .width(Length::Fill);
        let mono_block = |content: String| {
            margins(
                caption_text(content, MONO, c.text_muted, text::Wrapping::Glyph),
                0.0,
                dim::GRID * 2.0,
            )
        };
        if format.shows_standard_dirs() {
            block = block.push(mono_block(model::dir_lines(&format.standard_dirs)));
        }
        if !format.env_dirs.is_empty() {
            block = block.push(mono_block(format!(
                "From ${}:\n{}",
                format.env_var,
                model::dir_lines(&format.env_dirs)
            )));
        }
        if !format.cli_dirs.is_empty() {
            block = block.push(mono_block(format!(
                "From the command line (this run only):\n{}",
                model::dir_lines(&format.cli_dirs)
            )));
        }
        for extra in &format.extra {
            let missing_width = if extra.exists {
                0.0
            } else {
                widgets::text_width("missing", SANS, size::CAPTION) + dim::GRID * 3.0
            };
            let available = (layout.inner_width - missing_width - dim::GRID * 3.0 - dim::CONTROL_HEIGHT).max(0.0);
            let mut line = row![text(model::elide_middle(&extra.path, MONO, size::CAPTION, available))
                .size(size::CAPTION)
                .font(MONO)
                .color(c.text_primary)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill)]
            .spacing(dim::GRID * 3.0)
            .align_y(Vertical::Center);
            if !extra.exists {
                line = line.push(
                    text("missing")
                        .size(size::CAPTION)
                        .font(SANS)
                        .color(c.text_destructive),
                );
            }
            line = line.push(
                icon_button(c, "trash")
                    .icon_size(14.0)
                    .destructive()
                    .tooltip("Remove folder")
                    .on_press(Msg::RemovePath(key.clone(), extra.path.clone())),
            );
            block = block.push(margins(line, 0.0, dim::GRID));
        }
        let input = self.path_inputs.get(&key).cloned().unwrap_or_default();
        let can_add = !input.trim().is_empty();
        let input_key = key.clone();
        block = block.push(margins(
            row![
                widgets::text_field(c, &format!("Add a folder, e.g. ~/plugins/{key}"), &input)
                    .on_input(move |s| Msg::PathInput(input_key.clone(), s))
                    .on_submit(Msg::AddPath(key.clone()))
                    .width(Length::Fill),
                button(c, "Browse\u{2026}").on_press(Msg::Browse(key.clone())),
                button(c, "Add").on_press_maybe(can_add.then(|| Msg::AddPath(key.clone()))),
            ]
            .spacing(dim::GRID * 3.0)
            .align_y(Vertical::Center),
            dim::GRID,
            ROW_PAD,
        ));
        if let Some(message) = self.path_errors.get(&key).filter(|m| !m.is_empty()) {
            block = block.push(margins(
                caption_text(message.clone(), SANS, c.text_destructive, text::Wrapping::WordOrGlyph),
                0.0,
                ROW_PAD,
            ));
        }
        Row::new(search_of(&[&format.label, &description]), block)
    }

    fn volume_section<'a>(&'a self, c: Colors) -> Section<'a> {
        let mut rows = vec![self.toggle_row(
            c,
            "Global volume shortcuts",
            "Ask the desktop for system-wide Master volume up, down and mute shortcuts. Your desktop may already use the volume keys: assign them to ZestBay in its shortcut settings.",
            "volume_shortcuts",
            false,
        )];
        if let Some((status, destructive)) = model::shortcut_status(&self.shortcut_status) {
            rows.push(Row::blank(margins(
                caption_text(
                    status,
                    SANS,
                    if destructive { c.text_destructive } else { c.text_muted },
                    text::Wrapping::WordOrGlyph,
                ),
                0.0,
                dim::GRID * 2.0,
            )));
        }
        rows.extend([
            divider(c),
            self.toggle_row(
                c,
                "Show volumes in dB",
                "Show volume levels in decibels instead of percent on nodes, in the mixer, in the tray and in the volume pop-up. 100% is 0 dB. Plugin volumes that aren't a gain stay in percent.",
                "volume_in_db",
                false,
            ),
            divider(c),
            self.toggle_row(
                c,
                "Remember hardware volume",
                "Put each device's hardware volume (the HW bar) back to the level it last had when the device reconnects or ZestBay starts. Useful for headsets and dongles that come back quiet. Turning this on starts from the levels the devices have right now.",
                "remember_hw_volume",
                false,
            ),
            divider(c),
            self.toggle_row(
                c,
                "Volume pop-up",
                "Show the new level on screen when the tray icons, the volume shortcuts or zbctl master change a volume. Plasma shows it like its own volume display, other desktops as a notification.",
                "volume_osd",
                true,
            ),
            divider(c),
            self.toggle_row(
                c,
                "Reverse tray scroll",
                "Swap which way scrolling on the tray icons changes the volume. Trays disagree on the direction; ZestBay guesses from your desktop.",
                "tray_scroll_reverse",
                false,
            ),
            divider(c),
            self.number_row(
                c,
                "Volume step (%)",
                "How much one scroll notch, shortcut press or tray step changes the volume in percent. 1\u{2013}25.",
                NumberSpec {
                    key: "volume_step_percent",
                    fallback: 5,
                    min: 1,
                    max: 25,
                },
            ),
            divider(c),
            self.number_row(
                c,
                "Volume step (dB)",
                "The step used instead while volumes show in dB. Stepping below -60 dB goes silent. 1\u{2013}12.",
                NumberSpec {
                    key: "volume_step_db",
                    fallback: 2,
                    min: 1,
                    max: 12,
                },
            ),
        ]);
        Section {
            label: "Master volume",
            hint: "Mark a node as the master volume from its right-click menu. Without one, the default node is used.",
            filter_rows: true,
            rows,
        }
    }

    fn osc_section<'a>(&'a self, c: Colors) -> Section<'a> {
        let addresses = "/zestbay/plugins\n\
/zestbay/plugin/<name>/enable <1|0>\n\
/zestbay/plugin/<name>/bypass <1|0>\n\
/zestbay/plugin/<name>/toggle\n\
/zestbay/plugin/<name>/param/<param> <value>\n\
/zestbay/plugin/<name>/param/<param>/normalized <0..1>\n\
/zestbay/plugin/<name>/preset <preset name>\n\
/zestbay/plugin/<name>/params\n\
/zestbay/subgraph/<subgraph>/enable <1|0>\n\
/zestbay/subgraph/<subgraph>/bypass <1|0>\n\
/zestbay/ext/<extension>/<action>\n\
/zestbay/nodes\n\
/zestbay/node/<node>/volume <0..1>\n\
/zestbay/node/<node>/mute [1|0]\n\
/zestbay/master/volume <0..1>\n\
/zestbay/master/step <n>\n\
/zestbay/master/up, /zestbay/master/down\n\
/zestbay/master/mute [1|0]\n\n\
<name>: the plugin's name in lowercase, _ for spaces.\n\
<subgraph>: a subgraph's name the same way.\n\
<extension>: an extension's id; <action>: one of its actions.\n\
<node>: a node's name the same way, or its id.\n\
<param>: parameter symbol, name or port index.";
        Section {
            label: "Remote control (OSC)",
            hint: "Control plugins and volumes over UDP. Links can't be controlled.",
            filter_rows: true,
            rows: vec![
                self.toggle_row(
                    c,
                    "Enable OSC",
                    "Listen for OSC messages. Changes apply immediately.",
                    "osc_enabled",
                    false,
                ),
                divider(c),
                self.number_row(
                    c,
                    "UDP port",
                    "1024\u{2013}65535.",
                    NumberSpec {
                        key: "osc_port",
                        fallback: 9000,
                        min: 1024,
                        max: 65535,
                    },
                ),
                divider(c),
                self.toggle_row(
                    c,
                    "Accept from other devices",
                    "Listen on the network instead of only on this computer. There is no password, so anyone who can reach the port can control your plugins.",
                    "osc_listen_all",
                    false,
                ),
                divider(c),
                Row::blank(margins(
                    caption_text(addresses.to_string(), MONO, c.text_muted, text::Wrapping::WordOrGlyph),
                    ROW_PAD,
                    ROW_PAD,
                )),
            ],
        }
    }

    fn appearance_section<'a>(&'a self, c: Colors, layout: &Layout) -> Section<'a> {
        let mode = self.pref_str("theme", "system");
        let theme_index = THEME_MODES.iter().position(|m| *m == mode).unwrap_or(0);
        let palette_description = "Colours for the whole app. Each palette has a dark and a light version, picked by Theme. Your own themes are .css files in the themes folder; they show up here and reload as soon as the file changes.";
        let open_label = "Open themes folder";
        let open_width = widgets::text_width(open_label, sans(MEDIUM), size::BUTTON) + 24.0;
        let folder = model::elide_middle(
            &self.themes_folder,
            MONO,
            size::CAPTION,
            (layout.inner_width - open_width - dim::GRID * 2.0).max(0.0),
        );
        let palette = column![
            row![
                row_text(c, "Palette", palette_description),
                button(c, self.palette_label())
                    .trailing("chevronDown")
                    .on_press(Msg::PaletteMenu),
            ]
            .spacing(dim::GRID * 4.0)
            .align_y(Vertical::Center),
            row![
                text(folder)
                    .size(size::CAPTION)
                    .font(MONO)
                    .color(c.text_muted)
                    .wrapping(text::Wrapping::None)
                    .width(Length::Fill),
                button(c, open_label).on_press(Msg::OpenThemesFolder),
            ]
            .spacing(dim::GRID * 2.0)
            .align_y(Vertical::Center),
        ]
        .spacing(dim::GRID * 2.0);
        Section {
            label: "Appearance",
            hint: "",
            filter_rows: true,
            rows: vec![
                self.segmented_row(
                    c,
                    "Theme",
                    "System follows the desktop's colour scheme.",
                    &["System", "Dark", "Light"],
                    Some(theme_index),
                    Msg::Theme,
                ),
                divider(c),
                Row::new(
                    search_of(&["Palette", palette_description]),
                    margins(palette, ROW_PAD, ROW_PAD),
                ),
            ],
        }
    }

    fn palette_label(&self) -> String {
        let palette = self.pref_str("palette", "zest");
        let index = self.palette_ids().iter().position(|id| *id == palette).unwrap_or(0);
        self.palette_names()
            .get(index)
            .filter(|n| !n.is_empty())
            .cloned()
            .unwrap_or_else(|| "Zest".to_string())
    }

    fn graph_section<'a>(&'a self, c: Colors) -> Section<'a> {
        let density = DENSITY_PRESETS
            .iter()
            .position(|p| *p as f64 == self.pref_f64("node_spacing_px", 20.0));
        let card = CARD_PRESETS
            .iter()
            .position(|p| *p as f64 == self.pref_f64("card_row_px", 22.0));
        let wire = self.pref_str("wire_style", "bezier");
        let wire_index = WIRE_STYLES.iter().position(|w| *w == wire).unwrap_or(0);
        let flow = FlowStyle::from_key(&self.pref_str("flow_style", "plasma"));
        let speed = self.pref_str("meter_speed", "slow");
        let speed_index = METER_SPEEDS.iter().position(|s| *s == speed).unwrap_or(0);
        let on_cpu = crate::renderer::on_cpu();
        let flow_items: &[&str] = if on_cpu { &["Off"] } else { &["Off", "Plasma", "Comets", "Pulse", "Dots"] };
        let flow_index = if self.pref_bool("flow", false) && !on_cpu {
            FlowStyle::ALL.iter().position(|s| *s == flow).map_or(0, |i| i + 1)
        } else {
            0
        };
        let mut renderer_text = String::from("What draws the windows. GPU uses the graphics card and stays smooth on large screens. CPU repaints only what changed and leaves the graphics card alone, but zooming a large window is slower and moving sound is never shown. Switching reopens the windows; sound keeps playing.");
        if crate::renderer::fell_back() {
            renderer_text.push_str(" The GPU could not start, so the CPU is in use now. ");
            renderer_text.push_str(&crate::renderer::why_no_gpu().unwrap_or_default());
        }
        let renderer = self.pref_str("renderer", "gpu");
        let renderer_index = RENDERERS.iter().position(|r| *r == renderer).unwrap_or(0);
        let wheel = self.pref_str("wheel_mode", "zoom");
        let wheel_index = WHEEL_MODES.iter().position(|w| *w == wheel).unwrap_or(0);
        let drag = self.pref_str("drag_action", "pan");
        let drag_index = DRAG_ACTIONS.iter().position(|d| *d == drag).unwrap_or(0);
        Section {
            label: "Graph",
            hint: "",
            filter_rows: true,
            rows: vec![
                self.segmented_row(
                    c,
                    "Graph density",
                    "How far apart nodes are. Auto layout and newly placed nodes leave this much room between nodes. None is highlighted when Node spacing is set to a value of its own.",
                    &["Compact", "Normal", "Spacious"],
                    density,
                    Msg::Density,
                ),
                divider(c),
                self.slider_row(
                    c,
                    "Node spacing",
                    "Graph density in pixels: the gap between stacked nodes (at 100 % zoom); columns are 2.5\u{00d7} as far apart. With snap to grid on, gaps round up to the grid. Run Auto layout to re-space the nodes already on the canvas.",
                    SliderSpec {
                        key: "node_spacing_px",
                        from: 4.0,
                        to: 96.0,
                        step: 1.0,
                        fallback: 20.0,
                    },
                    "px",
                    "",
                ),
                divider(c),
                self.slider_row(
                    c,
                    "Wrap tall columns",
                    "Auto layout splits a column with more nodes than this into a grid of side-by-side columns, so long stacks of apps or devices take less height. Off keeps every column in one stack.",
                    SliderSpec {
                        key: "column_wrap",
                        from: 0.0,
                        to: 20.0,
                        step: 1.0,
                        fallback: 0.0,
                    },
                    "nodes",
                    "Off",
                ),
                divider(c),
                self.segmented_row(
                    c,
                    "Card density",
                    "How big the node cards are. Compact packs more nodes on screen; Spacious makes ports easier to hit. Text sizes stay the same. None is highlighted when Card row height is set to a value of its own.",
                    &["Compact", "Normal", "Spacious"],
                    card,
                    Msg::CardDensity,
                ),
                divider(c),
                self.slider_row(
                    c,
                    "Card row height",
                    "Card density in pixels: the height of one port row; the header, footer, padding, pins and width of a card follow it. Cards that end up overlapping are pushed apart.",
                    SliderSpec {
                        key: "card_row_px",
                        from: 16.0,
                        to: 32.0,
                        step: 1.0,
                        fallback: 22.0,
                    },
                    "px",
                    "",
                ),
                divider(c),
                self.segmented_row(
                    c,
                    "Wire style",
                    "How wires are drawn. Circuit uses right angles with rounded corners and gives side-by-side wires their own lanes, which keeps dense graphs readable.",
                    &["Curved", "Straight", "Stepped", "Circuit"],
                    Some(wire_index),
                    Msg::WireStyle,
                ),
                divider(c),
                self.segmented_row(
                    c,
                    "Moving sound",
                    "How sound moving through a wire is drawn. Silent wires stay still. A wire that touches no plugin cannot be listened to, so it moves while both of its ends are running. The same switch is in the top bar. Always off with the CPU renderer.",
                    flow_items,
                    Some(flow_index),
                    Msg::FlowStyle,
                ),
                divider(c),
                self.segmented_row(
                    c,
                    "Level meters",
                    "How often the level meters move: Slow 5, Medium 15 and Smooth 30 times a second, and at most 15 while another window is in front. Faster looks smoother but uses more of the graphics card. They rest while the level is steady.",
                    &["Slow", "Medium", "Smooth"],
                    Some(speed_index),
                    Msg::MeterSpeed,
                ),
                divider(c),
                self.segmented_row(
                    c,
                    "Scroll wheel",
                    "What the scroll wheel does on the canvas. Hold Ctrl to do the other one. Sideways scrolling (Shift+scroll, a tilting wheel or a touchpad swipe) always pans, and touchpad scrolling pans in both modes: use Ctrl+scroll to zoom. The same switch is in the top bar.",
                    &["Zoom", "Pan"],
                    Some(wheel_index),
                    Msg::WheelMode,
                ),
                divider(c),
                self.segmented_row(
                    c,
                    "Drag on empty canvas",
                    "What a left-drag on empty canvas does. Hold Shift to do the other one, or press W on the canvas to switch. Holding Space always pans, and middle-drag always pans.",
                    &["Pan", "Select"],
                    Some(drag_index),
                    Msg::DragAction,
                ),
                divider(c),
                self.toggle_row(
                    c,
                    "Gradient wires",
                    "Audio wires fade from the source node's colour to the destination's (set a node's colour from its right-click menu). MIDI and video wires keep their signal colours.",
                    "gradient_wires",
                    false,
                ),
                divider(c),
                self.segmented_row(
                    c,
                    "Renderer",
                    &renderer_text,
                    &["GPU", "CPU"],
                    Some(renderer_index),
                    Msg::Renderer,
                ),
                divider(c),
                self.toggle_row(
                    c,
                    "Smooth edges",
                    "Antialias wires and nodes. Turn off on a slow or integrated graphics card to lower GPU use. Only for the GPU renderer. Requires restart.",
                    "smooth_edges",
                    true,
                ),
                divider(c),
                self.toggle_row(
                    c,
                    "Show media names",
                    "Show what a playing stream is, such as the Firefox tab title, next to the app name on stream nodes.",
                    "media_names",
                    false,
                ),
                divider(c),
                self.slider_row(
                    c,
                    "Maximum node width",
                    "Nodes widen to fit their names and port names, up to this width (at 100 % zoom). Names that still don't fit end in \u{2026} and show in full when you hover the title. At the lowest setting nodes keep a fixed width.",
                    SliderSpec {
                        key: "node_max_width_px",
                        from: 184.0,
                        to: 640.0,
                        step: 8.0,
                        fallback: 320.0,
                    },
                    "px",
                    "",
                ),
                divider(c),
                self.toggle_row(
                    c,
                    "Snap to grid",
                    "Keep every node on the grid when dragging, placing and running Auto layout.",
                    "snap_to_grid",
                    true,
                ),
                divider(c),
                self.slider_row(
                    c,
                    "Grid size",
                    "Spacing of the grid and its dots (at 100 % zoom).",
                    SliderSpec {
                        key: "grid_size_px",
                        from: 8.0,
                        to: 96.0,
                        step: 4.0,
                        fallback: 24.0,
                    },
                    "px",
                    "",
                ),
                divider(c),
                self.slider_row(
                    c,
                    "Snap gap",
                    "Space left between nodes when Shift-dragging snaps one above, below or beside another (at 100 % zoom). Not used while snap to grid is on.",
                    SliderSpec {
                        key: "snap_gap_px",
                        from: 0.0,
                        to: 48.0,
                        step: 1.0,
                        fallback: 10.0,
                    },
                    "px",
                    "",
                ),
            ],
        }
    }

    fn timing_section<'a>(&'a self, c: Colors) -> Section<'a> {
        Section {
            label: "Timing",
            hint: "Trade responsiveness against reliability.",
            filter_rows: true,
            rows: vec![
                self.slider_row(
                    c,
                    "Rule settle time",
                    "Wait this long after the graph stops changing before applying rules. Higher is safer on slow hardware.",
                    SliderSpec {
                        key: "rule_settle_ms",
                        from: 0.0,
                        to: 2000.0,
                        step: 50.0,
                        fallback: 500.0,
                    },
                    "ms",
                    "",
                ),
                divider(c),
                self.slider_row(
                    c,
                    "Poll interval",
                    "How often the UI checks for PipeWire events. Lower is smoother but uses more CPU.",
                    SliderSpec {
                        key: "poll_interval_ms",
                        from: 16.0,
                        to: 500.0,
                        step: 1.0,
                        fallback: 100.0,
                    },
                    "ms",
                    "",
                ),
                divider(c),
                self.slider_row(
                    c,
                    "Parameter save debounce",
                    "Wait this long after the last parameter change before writing to disk.",
                    SliderSpec {
                        key: "params_persist_ms",
                        from: 100.0,
                        to: 10000.0,
                        step: 100.0,
                        fallback: 1000.0,
                    },
                    "ms",
                    "",
                ),
            ],
        }
    }

    fn advanced_section<'a>(&'a self, c: Colors) -> Section<'a> {
        Section {
            label: "Advanced",
            hint: "Rarely needed; some take effect after a restart.",
            filter_rows: true,
            rows: vec![
                self.toggle_row(
                    c,
                    "Hide unnamed nodes",
                    "Leave out nodes that have no name of their own, such as the level-meter streams pavucontrol creates.",
                    "hide_unnamed_nodes",
                    true,
                ),
                divider(c),
                self.toggle_row(
                    c,
                    "Keep parallel plugins in time",
                    "Some plugins need a moment to work, which puts their sound slightly behind. When sound splits through plugins and meets again, delay the quicker route so both arrive together. A single chain is never delayed.",
                    "align_latency",
                    true,
                ),
                divider(c),
                self.toggle_row(
                    c,
                    "Stop devices playing slow and deep",
                    "Some USB devices in Pro Audio mode slow down and drop in pitch when PipeWire's buffer is too large for them. When one is at risk, limit PipeWire's buffer for all audio, and undo it once the risk is gone.",
                    "guard_quantum",
                    true,
                ),
                divider(c),
                self.toggle_row(
                    c,
                    "Let idle devices sleep",
                    "Mark effect plugins as passive, so a mic or output linked only through plugins can suspend when nothing else uses it. Off keeps chains like mic \u{2192} effect \u{2192} headset running. Applies to plugins added or reloaded afterwards.",
                    "passive_plugins",
                    false,
                ),
                divider(c),
                self.slider_row(
                    c,
                    "Link save debounce",
                    "Wait this long after the last link change before saving plugin connections to disk.",
                    SliderSpec {
                        key: "links_persist_ms",
                        from: 100.0,
                        to: 10000.0,
                        step: 100.0,
                        fallback: 2000.0,
                    },
                    "ms",
                    "",
                ),
                divider(c),
                self.slider_row(
                    c,
                    "PipeWire tick interval",
                    "How often the PipeWire thread checks for pending operations. Lower reduces link latency. Requires restart.",
                    SliderSpec {
                        key: "pw_tick_interval_ms",
                        from: 1.0,
                        to: 200.0,
                        step: 1.0,
                        fallback: 10.0,
                    },
                    "ms",
                    "",
                ),
                divider(c),
                self.slider_row(
                    c,
                    "Plugin operation cooldown",
                    "Minimum gap between heavy operations (plugin add/remove). Connecting and disconnecting are always instant. Requires restart.",
                    SliderSpec {
                        key: "pw_operation_cooldown_ms",
                        from: 10.0,
                        to: 1000.0,
                        step: 10.0,
                        fallback: 50.0,
                    },
                    "ms",
                    "",
                ),
            ],
        }
    }

    fn render_section<'a>(
        c: Colors,
        section: Section<'a>,
        words: &[String],
        layout: &Layout,
    ) -> Option<Element<'a, Msg>> {
        let texts: Vec<String> = section.rows.iter().map(|r| r.search.clone()).collect();
        let (matched, shown) =
            model::filter_section(section.label, section.hint, section.filter_rows, &texts, words);
        if !matched {
            return None;
        }
        let mut header = row![widgets::section_label(c, section.label)]
            .spacing(dim::GRID * 2.0)
            .align_y(Vertical::Bottom);
        if !section.hint.is_empty() {
            let label_width = widgets::text_width(
                &section.label.to_uppercase(),
                sans(SEMIBOLD),
                size::SECTION,
            );
            let available = (layout.card_width - label_width - dim::GRID * 2.0).max(0.0);
            header = header.push(
                text(widgets::elide(section.hint, SANS, size::CAPTION, available))
                    .size(size::CAPTION)
                    .font(SANS)
                    .color(c.text_muted)
                    .wrapping(text::Wrapping::None)
                    .width(Length::Fill),
            );
        }
        let rows = Column::with_children(
            section
                .rows
                .into_iter()
                .zip(shown)
                .filter(|(_, visible)| *visible)
                .map(|(r, _)| r.element),
        )
        .width(Length::Fill);
        let card = container(rows)
            .padding(1)
            .width(Length::Fill)
            .style(widgets::card_style(c));
        Some(column![header, card].spacing(dim::GRID * 2.0).width(Length::Fill).into())
    }

    pub(super) fn render<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let width = vcx.size.width;
        let card_width = (width - dim::DIALOG_PADDING * 2.0).max(0.0);
        let layout = Layout {
            card_width,
            inner_width: (card_width - 2.0 - MARGIN * 2.0).max(0.0),
        };
        let words = model::search_words(&self.search);
        let sections = vec![
            self.session_section(c, &layout),
            self.general_section(c),
            self.plugin_folders_section(c, vcx, &layout),
            self.volume_section(c),
            self.osc_section(c),
            self.appearance_section(c, &layout),
            self.graph_section(c),
            self.timing_section(c),
            self.advanced_section(c),
        ];
        let mut list = column![].spacing(dim::DIALOG_PADDING).width(Length::Fill);
        let mut any = false;
        for section in sections {
            if let Some(element) = Self::render_section(c, section, &words, &layout) {
                list = list.push(element);
                any = true;
            }
        }
        let no_matches = !words.is_empty() && !any;
        let scroll = widgets::scroll(
            c,
            container(list).width(card_width).padding(Padding {
                bottom: dim::GRID * 4.0,
                ..Padding::ZERO
            }),
        )
        .id(SCROLL_ID)
        .on_scroll(|view| Msg::Scrolled(view.absolute_offset().y))
        .width(Length::Fill)
        .height(Length::Fill);
        let scroll_area = container(scroll).height(Length::Fill).padding(Padding {
            left: dim::DIALOG_PADDING,
            right: dim::DIALOG_PADDING - dim::SCROLL_BAR_WIDTH - dim::SCROLL_GAP,
            ..Padding::ZERO
        });
        let body: Element<'a, Msg> = if no_matches {
            stack![
                scroll_area,
                container(
                    text(format!(
                        "No settings match \u{201c}{}\u{201d}",
                        self.search.trim()
                    ))
                    .size(size::BODY)
                    .font(SANS)
                    .color(c.text_muted)
                    .align_x(Horizontal::Center)
                    .width(Length::Fill)
                )
                .width(Length::Fill)
                .padding(Padding {
                    top: dim::DIALOG_PADDING * 2.0,
                    bottom: 0.0,
                    left: dim::DIALOG_PADDING,
                    right: dim::DIALOG_PADDING,
                })
            ]
            .height(Length::Fill)
            .into()
        } else {
            scroll_area.into()
        };
        let header = container(widgets::dialog_header(c, "Preferences", "", None)).padding(Padding {
            top: dim::DIALOG_PADDING - dim::GRID,
            bottom: dim::GRID * 4.0,
            left: dim::DIALOG_PADDING,
            right: dim::DIALOG_PADDING,
        });
        let search = container(widgets::search_field(
            c,
            widgets::search_input(c, "Search settings (Ctrl+F)", &self.search, false)
                .id(SEARCH_ID)
                .on_input(Msg::Search),
            false,
        ))
        .padding(Padding {
            top: 0.0,
            bottom: dim::GRID * 4.0,
            left: dim::DIALOG_PADDING,
            right: dim::DIALOG_PADDING,
        });
        let note = if self.read_only {
            "Started with --no-save: changes apply but won't be saved."
        } else {
            "Changes apply immediately."
        };
        let footer = container(
            row![
                button(c, "Reset to defaults").on_press(Msg::Reset),
                space::horizontal(),
                text(note).size(size::CAPTION).font(SANS).color(c.text_muted),
            ]
            .spacing(dim::GRID * 2.0)
            .align_y(Vertical::Center),
        )
        .padding(Padding {
            top: dim::GRID * 4.0,
            bottom: dim::GRID * 5.0,
            left: dim::DIALOG_PADDING,
            right: dim::DIALOG_PADDING,
        });
        let content = column![
            header,
            search,
            body,
            widgets::divider(c, false, false),
            footer
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        let page = mouse_area(content).on_move(Msg::Pointer);
        let palette = self.menu.as_ref().map(|menu| self.palette_menu(c, menu, vcx, &layout));
        let delete = self.delete_open.then(|| {
            let body = text(format!(
                "The session \u{201c}{}\u{201d} and everything saved in it (plugins, links, rules, layout) is deleted. This can't be undone. Presets and settings are kept.",
                self.session_to_delete
            ))
            .size(size::BODY)
            .font(SANS)
            .color(c.text_primary)
            .width(Length::Fill);
            let dialog = widgets::dialog(
                c,
                DialogSpec::new("Delete session?", body)
                    .primary("Delete", Some(Msg::ConfirmDeleteSession))
                    .secondary("Cancel", Msg::CancelDeleteSession)
                    .width((width * 0.8).min(420.0)),
            );
            widgets::modal(c, dialog, Some(Msg::CancelDeleteSession))
        });
        widgets::window_body(c, widgets::layered(page, [palette, delete]))
    }

    pub(super) fn palette_entries(&self) -> Vec<widgets::MenuEntry<Msg>> {
        let current = self.pref_str("palette", "zest");
        let names = self.palette_names();
        self.palette_ids()
            .into_iter()
            .enumerate()
            .map(|(i, id)| {
                let name = names.get(i).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| id.clone());
                MenuItem::new(name)
                    .selected(current == id)
                    .on(Msg::SetPalette(id))
                    .entry()
            })
            .collect()
    }

    fn palette_menu<'a>(&self, c: Colors, menu: &MenuState, vcx: &Vcx<'a>, layout: &Layout) -> Element<'a, Msg> {
        let entries = self.palette_entries();
        let button_width = widgets::text_width(&self.palette_label(), sans(MEDIUM), size::BUTTON) + 6.0 + 8.0 + 24.0;
        let x = dim::DIALOG_PADDING + 1.0 + MARGIN + layout.inner_width - button_width;
        let placed = MenuState {
            position: Point::new(x.max(0.0), menu.position.y + dim::CONTROL_HEIGHT / 2.0 + 4.0),
            path: menu.path.clone(),
        };
        widgets::menu_overlay(
            c,
            &entries,
            &placed,
            vcx.size,
            dim::MENU_WIDTH,
            Msg::MenuPath,
            Msg::MenuDismiss,
            |m| Msg::MenuPick(Box::new(m)),
        )
    }
}

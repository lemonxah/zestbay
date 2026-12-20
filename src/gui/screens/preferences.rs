mod folder_picker;
mod model;
mod sections;

use std::collections::HashMap;

use iced::keyboard::{key, Key, Modifiers};
use iced::widget::operation;
use iced::{mouse, window, Event, Point, Size, Subscription, Task};
use crate::gui::Element;

use crate::gui::graph::flow::FlowStyle;
use crate::gui::screen::{window_settings, Action, Cx, Vcx, Window};
use crate::gui::theme::{CustomTheme, PALETTE_IDS, PALETTE_NAMES};
use crate::gui::widgets::{MenuKey, MenuState};
use crate::ui::controller::UiSignal;

use model::{PluginFormat, SessionInfo, Validity};

const SEARCH_ID: &str = "prefs-search";
const SCROLL_ID: &str = "prefs-scroll";

const THEME_MODES: [&str; 3] = ["system", "dark", "light"];
const RENDERERS: [&str; 2] = ["gpu", "cpu"];
const WIRE_STYLES: [&str; 4] = ["bezier", "straight", "stepped", "circuit"];
const RECOVERY_MODES: [&str; 3] = ["silent", "bypass", "direct"];
const WHEEL_MODES: [&str; 2] = ["zoom", "pan"];
const DRAG_ACTIONS: [&str; 2] = ["pan", "select"];
const DENSITY_PRESETS: [i64; 3] = [8, 20, 40];
const CARD_PRESETS: [i64; 3] = [18, 22, 26];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberSpec {
    pub key: &'static str,
    fallback: i64,
    pub min: i64,
    pub max: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliderSpec {
    pub key: &'static str,
    from: f64,
    to: f64,
    step: f64,
    fallback: f64,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Search(String),
    Toggle(&'static str, bool),
    NumberInput(NumberSpec, String),
    NumberCommit(NumberSpec),
    FocusChecked(&'static str, bool),
    SliderMoved(SliderSpec, f64),
    SliderReleased(SliderSpec),
    MouseButton(bool),
    Recovery(usize),
    Theme(usize),
    Density(usize),
    CardDensity(usize),
    WireStyle(usize),
    Renderer(usize),
    FlowStyle(usize),
    WheelMode(usize),
    DragAction(usize),
    PaletteMenu,
    SetPalette(String),
    MenuPath(Vec<usize>),
    MenuDismiss,
    MenuPick(Box<Msg>),
    Pointer(Point),
    Scrolled(f32),
    OpenThemesFolder,
    SwitchSession(String),
    AskDeleteSession(String),
    ConfirmDeleteSession,
    CancelDeleteSession,
    NewSessionInput(String),
    CreateSession,
    StandardPaths(String, bool),
    RemovePath(String, String),
    PathInput(String, String),
    AddPath(String),
    Browse(String),
    Picked(String, folder_picker::Picked),
    Reset,
    Tick,
}

#[derive(Default)]
pub struct State {
    prefs: serde_json::Value,
    plugin_paths: Vec<PluginFormat>,
    path_errors: HashMap<String, String>,
    path_inputs: HashMap<String, String>,
    read_only: bool,
    sessions: SessionInfo,
    session_error: String,
    session_to_delete: String,
    delete_open: bool,
    new_session: String,
    themes_folder: String,
    custom_themes: Vec<(String, String)>,
    themes_rev: i32,
    search: String,
    number_edits: HashMap<&'static str, (NumberSpec, String)>,
    slider_live: Option<(&'static str, f64)>,
    mouse_down: bool,
    shortcut_status: String,
    menu: Option<MenuState>,
    pointer: Point,
    scrolled: f32,
}

impl State {
    pub fn settings() -> window::Settings {
        window_settings(Size::new(720.0, 760.0), Size::new(480.0, 400.0))
    }

    pub fn title(&self) -> String {
        String::from("Preferences")
    }

    pub fn on_open(&mut self, cx: &mut Cx) -> Task<Msg> {
        self.themes_folder = cx.ctl().themes_folder();
        self.read_only = cx.ctl().read_only();
        self.load_prefs(cx);
        self.load_sessions(cx);
        self.load_plugin_paths(cx);
        self.load_custom_themes(cx);
        self.path_errors.clear();
        self.session_error.clear();
        self.search.clear();
        self.scrolled = 0.0;
        self.number_edits.clear();
        self.slider_live = None;
        self.menu = None;
        self.shortcut_status = cx.ctl().volume_shortcuts_status();
        Task::none()
    }

    pub fn restore_scroll(&self) -> Task<Msg> {
        operation::scroll_to(SCROLL_ID, operation::AbsoluteOffset { x: 0.0, y: self.scrolled })
    }

    pub fn on_close(&mut self, _cx: &mut Cx) {
        self.menu = None;
        self.number_edits.clear();
        self.slider_live = None;
        self.mouse_down = false;
    }

    pub fn update(&mut self, msg: Msg, cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::Search(text) => {
                self.search = text;
                return operation::snap_to(SCROLL_ID, operation::RelativeOffset::START);
            }
            Msg::Toggle(key, on) => self.set_pref(key, on.to_string(), cx),
            Msg::NumberInput(spec, text) => {
                if model::int_validate(&text, spec.min, spec.max) != Validity::Invalid {
                    self.number_edits.insert(spec.key, (spec, text));
                }
            }
            Msg::NumberCommit(spec) => self.commit_number(spec, cx),
            Msg::FocusChecked(key, focused) => {
                if !focused
                    && let Some((spec, _)) = self.number_edits.get(key).cloned()
                {
                    self.commit_number(spec, cx);
                }
            }
            Msg::SliderMoved(spec, value) => {
                self.slider_live = Some((spec.key, value));
                if !self.mouse_down {
                    self.commit_slider(spec, cx);
                }
            }
            Msg::SliderReleased(spec) => self.commit_slider(spec, cx),
            Msg::MouseButton(down) => {
                self.mouse_down = down;
                if down && !self.number_edits.is_empty() {
                    let checks: Vec<Task<Msg>> = self
                        .number_edits
                        .keys()
                        .map(|key| {
                            let key: &'static str = key;
                            operation::is_focused(field_id(key)).map(move |f| Msg::FocusChecked(key, f))
                        })
                        .collect();
                    return Task::batch(checks);
                }
            }
            Msg::Recovery(i) => {
                if let Some(mode) = RECOVERY_MODES.get(i) {
                    self.set_pref("plugin_recovery", mode.to_string(), cx);
                }
            }
            Msg::Theme(i) => {
                if let Some(mode) = THEME_MODES.get(i) {
                    self.set_pref("theme", mode.to_string(), cx);
                }
            }
            Msg::Density(i) => {
                if let Some(px) = DENSITY_PRESETS.get(i) {
                    self.set_pref("node_spacing_px", px.to_string(), cx);
                }
            }
            Msg::CardDensity(i) => {
                if let Some(px) = CARD_PRESETS.get(i) {
                    self.set_pref("card_row_px", px.to_string(), cx);
                }
            }
            Msg::Renderer(i) => {
                if let Some(renderer) = RENDERERS.get(i) {
                    self.set_pref("renderer", renderer.to_string(), cx);
                }
            }
            Msg::WireStyle(i) => {
                if let Some(style) = WIRE_STYLES.get(i) {
                    self.set_pref("wire_style", style.to_string(), cx);
                }
            }
            Msg::FlowStyle(_) if crate::renderer::on_cpu() => {}
            Msg::FlowStyle(i) => {
                let style = i.checked_sub(1).and_then(|i| FlowStyle::ALL.get(i));
                if let Some(style) = style {
                    self.set_pref("flow_style", style.key().to_string(), cx);
                }
                self.set_pref("flow", style.is_some().to_string(), cx);
            }
            Msg::WheelMode(i) => {
                if let Some(mode) = WHEEL_MODES.get(i) {
                    self.set_wheel_mode(mode, cx);
                }
            }
            Msg::DragAction(i) => {
                if let Some(action) = DRAG_ACTIONS.get(i) {
                    cx.ctl().set_preference("drag_action".into(), action.to_string());
                    self.load_prefs(cx);
                    cx.act(Action::PreferencesChanged);
                }
            }
            Msg::PaletteMenu => {
                if self.menu.is_some() {
                    self.menu = None;
                } else {
                    self.load_custom_themes(cx);
                    self.menu = Some(MenuState::at(self.pointer));
                }
            }
            Msg::SetPalette(id) => {
                self.menu = None;
                self.set_pref("palette", id, cx);
            }
            Msg::MenuPath(path) => {
                if let Some(menu) = self.menu.as_mut() {
                    menu.path = path;
                }
            }
            Msg::MenuDismiss => self.menu = None,
            Msg::MenuPick(inner) => {
                self.menu = None;
                return self.update(*inner, cx);
            }
            Msg::Pointer(p) => self.pointer = p,
            Msg::Scrolled(y) => self.scrolled = y,
            Msg::OpenThemesFolder => open_externally(format!("file://{}", self.themes_folder)),
            Msg::SwitchSession(name) => {
                self.session_error = cx.ctl().switch_session(name);
                self.load_sessions(cx);
            }
            Msg::AskDeleteSession(name) => {
                self.session_to_delete = name;
                self.delete_open = true;
            }
            Msg::ConfirmDeleteSession => {
                self.delete_open = false;
                let name = std::mem::take(&mut self.session_to_delete);
                self.session_error = cx.ctl().delete_session(name);
                self.load_sessions(cx);
            }
            Msg::CancelDeleteSession => self.delete_open = false,
            Msg::NewSessionInput(text) => self.new_session = text,
            Msg::CreateSession => {
                let err = cx.ctl().create_session(self.new_session.trim().to_string());
                if err.is_empty() {
                    self.new_session.clear();
                    self.session_error = err;
                    self.load_sessions(cx);
                } else {
                    self.session_error = err;
                }
            }
            Msg::StandardPaths(format, on) => {
                cx.ctl().set_plugin_standard_paths(format, on);
                self.load_plugin_paths(cx);
            }
            Msg::RemovePath(format, path) => {
                cx.ctl().remove_plugin_path(format.clone(), path);
                self.path_errors.insert(format, String::new());
                self.load_plugin_paths(cx);
            }
            Msg::PathInput(format, text) => {
                self.path_inputs.insert(format, text);
            }
            Msg::AddPath(format) => {
                let path = self.path_inputs.get(&format).cloned().unwrap_or_default();
                if self.add_plugin_path(&format, path, cx) {
                    self.path_inputs.remove(&format);
                }
            }
            Msg::Browse(format) => {
                return folder_picker::pick("Choose a plugin folder", move |picked| {
                    Msg::Picked(format.clone(), picked)
                });
            }
            Msg::Picked(format, picked) => match picked {
                Ok(Some(uri)) => {
                    self.add_plugin_path(&format, uri, cx);
                }
                Ok(None) => {}
                Err(e) => {
                    log::warn!("Folder picker unavailable: {e}");
                    self.path_errors.insert(
                        format,
                        "The folder picker needs the desktop's file chooser portal. Type the folder's path instead."
                            .to_string(),
                    );
                }
            },
            Msg::Reset => self.reset_to_defaults(cx),
            Msg::Tick => {
                self.shortcut_status = cx.ctl().volume_shortcuts_status();
                let rev = *cx.controller.custom_themes_rev();
                if rev != self.themes_rev {
                    self.load_custom_themes(cx);
                }
            }
        }
        Task::none()
    }

    pub fn signal(&mut self, signal: &UiSignal, cx: &mut Cx) {
        if matches!(signal, UiSignal::SessionChanged) {
            self.load_sessions(cx);
        }
    }

    pub fn key(&mut self, key: &Key, modifiers: Modifiers, cx: &mut Cx) -> Task<Msg> {
        if !self.delete_open
            && let Some(mut menu) = self.menu.take()
        {
            let entries = self.palette_entries();
            return match menu.key(key, &entries) {
                MenuKey::Dismiss => Task::none(),
                MenuKey::Consumed => {
                    self.menu = Some(menu);
                    Task::none()
                }
                MenuKey::Pick(msg) => self.update(msg, cx),
            };
        }
        match key {
            Key::Named(key::Named::Escape) => {
                if self.delete_open {
                    self.delete_open = false;
                } else if !self.search.is_empty() {
                    self.search.clear();
                    return operation::snap_to(SCROLL_ID, operation::RelativeOffset::START);
                } else {
                    cx.act(Action::Close(Window::Preferences));
                }
                Task::none()
            }
            Key::Character(c) if modifiers.command() && c.as_str().eq_ignore_ascii_case("f") => {
                Task::batch([operation::focus(SEARCH_ID), operation::select_all(SEARCH_ID)])
            }
            _ => Task::none(),
        }
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        Subscription::batch([
            iced::time::every(std::time::Duration::from_secs(1)).map(|_| Msg::Tick),
            iced::event::listen_with(|event, _status, _window| match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => Some(Msg::MouseButton(true)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => Some(Msg::MouseButton(false)),
                _ => None,
            }),
        ])
    }

    pub fn view<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        self.render(vcx)
    }

    fn pref_value(&self, key: &str) -> Option<&serde_json::Value> {
        self.prefs.get(key).filter(|v| !v.is_null())
    }

    fn pref_f64(&self, key: &str, fallback: f64) -> f64 {
        self.pref_value(key).and_then(|v| v.as_f64()).unwrap_or(fallback)
    }

    fn pref_bool(&self, key: &str, fallback: bool) -> bool {
        self.pref_value(key).and_then(|v| v.as_bool()).unwrap_or(fallback)
    }

    fn pref_str(&self, key: &str, fallback: &str) -> String {
        self.pref_value(key)
            .and_then(|v| v.as_str())
            .unwrap_or(fallback)
            .to_string()
    }

    fn pref_text(&self, key: &str, fallback: i64) -> String {
        match self.pref_value(key) {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(v) => v.to_string(),
            None => fallback.to_string(),
        }
    }

    pub fn load_prefs(&mut self, cx: &mut Cx) {
        self.prefs = Cx::json(&cx.ctl().get_preferences_json());
        if !self.prefs.is_object() {
            self.prefs = serde_json::Value::Object(Default::default());
        }
    }

    fn load_plugin_paths(&mut self, cx: &mut Cx) {
        self.plugin_paths = Cx::json(&cx.ctl().get_plugin_paths_json());
    }

    fn load_sessions(&mut self, cx: &mut Cx) {
        self.sessions = Cx::json(&cx.ctl().get_sessions_json());
    }

    fn load_custom_themes(&mut self, cx: &mut Cx) {
        self.themes_rev = *cx.controller.custom_themes_rev();
        let themes: Vec<CustomTheme> = Cx::json(&cx.ctl().get_custom_themes_json());
        self.custom_themes = themes.into_iter().map(|t| (t.id, t.name)).collect();
    }

    fn palette_ids(&self) -> Vec<String> {
        PALETTE_IDS
            .iter()
            .map(|s| s.to_string())
            .chain(self.custom_themes.iter().map(|(id, _)| id.clone()))
            .collect()
    }

    fn palette_names(&self) -> Vec<String> {
        PALETTE_NAMES
            .iter()
            .map(|s| s.to_string())
            .chain(self.custom_themes.iter().map(|(_, name)| name.clone()))
            .collect()
    }

    fn set_pref(&mut self, key: &str, value: String, cx: &mut Cx) {
        cx.ctl().set_preference(key.to_string(), value.clone());
        self.load_prefs(cx);
        if key == "poll_interval_ms"
            && let Some(ms) = model::parse_int(&value)
        {
            cx.act(Action::PollIntervalChanged(ms as i32));
        }
        cx.act(Action::PreferencesChanged);
    }

    fn set_wheel_mode(&mut self, mode: &str, cx: &mut Cx) {
        if self.pref_str("wheel_mode", "zoom") == mode {
            return;
        }
        cx.ctl().set_preference("wheel_mode".into(), mode.to_string());
        self.load_prefs(cx);
        cx.act(Action::PreferencesChanged);
        cx.toast(wheel_toast(mode));
    }

    fn commit_number(&mut self, spec: NumberSpec, cx: &mut Cx) {
        let text = match self.number_edits.remove(spec.key) {
            Some((_, text)) => text,
            None => self.pref_text(spec.key, spec.fallback),
        };
        if model::int_validate(&text, spec.min, spec.max) == Validity::Acceptable
            && let Some(value) = model::parse_int(&text)
        {
            self.set_pref(spec.key, value.to_string(), cx);
        }
    }

    fn commit_slider(&mut self, spec: SliderSpec, cx: &mut Cx) {
        let value = match self.slider_live.take() {
            Some((key, value)) if key == spec.key => value,
            _ => self.pref_f64(spec.key, spec.fallback),
        };
        self.set_pref(spec.key, (value.round() as i64).to_string(), cx);
    }

    fn add_plugin_path(&mut self, format: &str, path: String, cx: &mut Cx) -> bool {
        let err = cx.ctl().add_plugin_path(format.to_string(), path);
        let ok = err.is_empty();
        self.path_errors.insert(format.to_string(), err);
        self.load_plugin_paths(cx);
        ok
    }

    fn reset_to_defaults(&mut self, cx: &mut Cx) {
        let old_wheel = self.pref_str("wheel_mode", "zoom");
        cx.ctl().reset_preferences();
        self.load_prefs(cx);
        self.load_plugin_paths(cx);
        self.path_errors.clear();
        self.number_edits.clear();
        self.slider_live = None;
        cx.act(Action::PollIntervalChanged(self.pref_f64("poll_interval_ms", 100.0) as i32));
        let wheel = self.pref_str("wheel_mode", "zoom");
        if wheel != old_wheel {
            cx.ctl().set_preference("wheel_mode".into(), wheel.clone());
            cx.toast(wheel_toast(&wheel));
        }
        let drag = self.pref_str("drag_action", "pan");
        cx.ctl().set_preference("drag_action".into(), drag);
        cx.act(Action::PreferencesChanged);
    }
}

fn field_id(key: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("prefs-number-{key}"))
}

fn wheel_toast(mode: &str) -> &'static str {
    if mode == "pan" {
        "Scroll wheel pans. Ctrl+scroll zooms."
    } else {
        "Scroll wheel zooms. Ctrl+scroll pans. Touchpad scrolling and sideways scrolling always pan."
    }
}

fn open_externally(url: String) {
    match std::process::Command::new("xdg-open").arg(&url).spawn() {
        Ok(mut child) => {
            let _ = std::thread::Builder::new()
                .name("xdg-open".into())
                .spawn(move || child.wait());
        }
        Err(e) => log::warn!("Could not open {url}: {e}"),
    }
}

pub(super) mod hooks;
mod key_trigger;
mod logic;
mod view;

use std::collections::HashMap;
use std::pin::Pin;
use std::time::{Duration, Instant};

use iced::keyboard::{key::Named, Key, Location, Modifiers};
use iced::widget::{operation, Id};
use iced::{window, Point, Size, Subscription, Task};
use crate::gui::Element;

use crate::gui::backend::shown::parse;
use crate::gui::screen::{window_settings, Action, Cx, Vcx, Window};
use crate::gui::widgets::{MenuKey, MenuState};
use crate::key_bindings::is_for_typing;
use crate::ui::controller::{AppController, UiSignal};
use logic::{KeyInfo, MidiInfo, Param, VolumeInfo, MUTE_MODES};

const FILTER_ID: &str = "plugin-params-filter";
const TOP_ID: &str = "plugin-params-volume-top";

fn value_id(port: u32) -> Id {
    Id::from(format!("plugin-params-value-{port}"))
}

fn copy_id(binding: &str) -> Id {
    Id::from(format!("plugin-params-copy-{binding}"))
}

#[derive(Debug, Clone)]
pub enum Msg {
    Tick,
    Pointer(Point),
    Anchor(Point),
    FilterInput(String),
    FilterFocus(bool),
    FilterEscape,
    ResetAll,
    SetEnabled(bool),
    SetBypass(bool),
    OpenUri,
    TrayVolume(bool),
    MasterVolume(bool),
    TopInput(String),
    TopSubmit,
    TopFocus(bool),
    TopEscape,
    TopReset,
    MuteMode(usize),
    MuteSwitchMenu,
    SetMuteSwitch(String),
    ValueInput(u32, String),
    ValueSubmit(u32),
    ValueFocus(u32, bool),
    ValueEscape(u32),
    ToggleVolume(u32),
    KeyButton(u32),
    MidiButton(u32),
    ResetParam(u32),
    Toggle(u32, bool),
    Slide(u32, f64),
    ChipHover(Option<String>),
    RemoveMidi(u32),
    MidiMomentary(u32, bool),
    RemoveKey(String),
    DesktopKeys,
    KeyMomentary(String, bool),
    StartCapture(u32, &'static str),
    Captured(Key, Location, Modifiers),
    CaptureLost,
    CopyFocus(bool),
    CopyEscape,
    ConflictCancel,
    ConflictReassign,
    MenuPath(Vec<usize>),
    MenuDismiss,
    MenuPick(Box<Msg>),
    Noop,
}

#[derive(Debug, Clone, PartialEq)]
enum OpenMenu {
    Key { port: u32, value: Option<f64> },
    MuteSwitch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rejected {
    Unknown,
    ForTyping,
}

struct Conflict {
    source_json: String,
    existing_label: String,
}

pub struct State {
    node_id: Option<u32>,
    plugin_name: String,
    plugin_uri: String,
    bypassed: bool,
    enabled: bool,
    instance_id: Option<u64>,
    changes: u64,
    params: Vec<Param>,
    ports: Vec<u32>,
    midi: HashMap<u32, MidiInfo>,
    midi_learn: Option<(u64, u32)>,
    keys: KeyInfo,
    capture: Option<(u32, String)>,
    key_rejected: Option<Rejected>,
    conflict: Option<Conflict>,
    filter: String,
    volume: VolumeInfo,
    tray_available: bool,
    top_text: String,
    top_basis: Option<(Option<f64>, String)>,
    edits: HashMap<u32, String>,
    menu: Option<(OpenMenu, MenuState)>,
    pointer: Point,
    anchor: Point,
    chip_hover: Option<String>,
    blink_start: Instant,
    open: bool,
}

struct Reading {
    node: u32,
    name: String,
    uri: String,
    bypassed: bool,
    enabled: bool,
    instance: Option<u64>,
    params: Vec<Param>,
    volume: VolumeInfo,
    keys: KeyInfo,
    midi: HashMap<u32, MidiInfo>,
}

impl Reading {
    fn take(mut ctl: Pin<&mut AppController>, node: u32, instance: Option<u64>) -> Option<Self> {
        let mut read = |node| parse::<serde_json::Value>(&ctl.as_mut().get_plugin_params_json(node));
        let has_params = |d: &serde_json::Value| d.get("parameters").is_some_and(logic::truthy_value);
        let id_of = |d: &serde_json::Value| d.get("instanceId").and_then(|v| v.as_u64());
        let (mut node, mut data) = (node, read(node));
        if let Some(instance) = instance.filter(|i| !has_params(&data) || id_of(&data) != Some(*i))
            && let Ok(moved) = u32::try_from(ctl.as_mut().plugin_node_for_instance(instance))
            && moved != node
        {
            node = moved;
            data = parse(&ctl.as_mut().get_plugin_params_json(node));
        }
        if !has_params(&data) {
            return None;
        }
        let instance = id_of(&data).filter(|id| *id != 0);
        let params: Vec<Param> = data
            .get("parameters")
            .and_then(|v| v.as_array())
            .map(|list| list.iter().filter_map(Param::from_json).collect())
            .unwrap_or_default();
        let mut midi = HashMap::new();
        let mut keys = KeyInfo::default();
        if let Some(instance) = instance {
            keys = KeyInfo::parse(&ctl.as_mut().get_key_bindings_json(instance));
            for param in &params {
                let mapping = ctl.as_mut().get_midi_mapping_for_param_json(instance, param.port_index);
                midi.insert(param.port_index, MidiInfo::parse(&mapping));
            }
        }
        Some(Self {
            node,
            name: logic::str_or_empty(data.get("displayName")),
            uri: logic::str_or_empty(data.get("pluginUri")),
            bypassed: logic::truthy(data.get("bypassed")),
            enabled: data.get("enabled") != Some(&serde_json::Value::Bool(false)),
            instance,
            params,
            volume: VolumeInfo::parse(&ctl.get_volume_info_json(node)),
            keys,
            midi,
        })
    }
}

impl Default for State {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            node_id: None,
            plugin_name: String::new(),
            plugin_uri: String::new(),
            bypassed: false,
            enabled: true,
            instance_id: None,
            changes: 0,
            params: Vec::new(),
            ports: Vec::new(),
            midi: HashMap::new(),
            midi_learn: None,
            keys: KeyInfo::default(),
            capture: None,
            key_rejected: None,
            conflict: None,
            filter: String::new(),
            volume: VolumeInfo::default(),
            tray_available: false,
            top_text: String::new(),
            top_basis: None,
            edits: HashMap::new(),
            menu: None,
            pointer: Point::ORIGIN,
            anchor: Point::ORIGIN,
            chip_hover: None,
            blink_start: now,
            open: false,
        }
    }
}

impl State {
    pub fn settings() -> window::Settings {
        window_settings(Size::new(600.0, 720.0), Size::new(460.0, 420.0))
    }

    pub fn title(&self) -> String {
        if self.plugin_name.is_empty() {
            String::from("Plugin Parameters")
        } else {
            format!("{} - Parameters", self.plugin_name)
        }
    }

    pub fn on_open(&mut self, cx: &mut Cx) -> Task<Msg> {
        self.open = true;
        self.load_params(cx);
        Task::none()
    }

    pub fn on_close(&mut self, cx: &mut Cx) {
        self.finish_top_edit(cx);
        self.open = false;
        self.menu = None;
        self.edits.clear();
        self.end_capture();
    }

    pub fn open_for_node(&mut self, node_id: u32, cx: &mut Cx) {
        if self.node_id != Some(node_id) {
            self.params.clear();
            self.ports.clear();
            self.filter.clear();
            self.instance_id = None;
            self.edits.clear();
            self.menu = None;
            self.end_capture();
        }
        self.node_id = Some(node_id);
        self.tray_available = cx.shown.facts.tray_available;
        self.load_params(cx);
    }

    pub fn midi_learn_state(&mut self, instance_id: u64, port_index: u32) {
        self.midi_learn = Some((instance_id, port_index));
        self.restart_blink();
    }

    pub fn clear_midi_learn_state(&mut self) {
        self.midi_learn = None;
    }

    pub fn show_conflict(&mut self, source_json: String, existing_label: String) {
        self.conflict = Some(Conflict {
            source_json,
            existing_label,
        });
    }

    fn restart_blink(&mut self) {
        self.blink_start = Instant::now();
    }

    fn row_for_port(&self, port: u32) -> Option<usize> {
        self.params.iter().position(|p| p.port_index == port)
    }

    fn param(&self, port: u32) -> Option<&Param> {
        self.row_for_port(port).map(|i| &self.params[i])
    }

    fn match_count(&self) -> usize {
        self.params
            .iter()
            .filter(|p| logic::matches_filter(&p.name, &p.symbol, &self.filter))
            .count()
    }

    fn is_learning(&self, port: u32) -> bool {
        self.instance_id.is_some() && self.midi_learn == self.instance_id.map(|i| (i, port))
    }

    fn is_capturing(&self, port: u32) -> bool {
        self.capture.as_ref().is_some_and(|(p, _)| *p == port)
    }

    fn load_params(&mut self, cx: &mut Cx) {
        let Some(node) = self.node_id else {
            return;
        };
        let (instance, changes) = (self.instance_id, self.changes);
        cx.ask(
            move |ctl| Reading::take(ctl, node, instance),
            move |state: &mut Self, reading, _| {
                if let Some(reading) = reading.filter(|_| state.node_id == Some(node)) {
                    state.show(reading, state.changes == changes);
                }
            },
        );
    }

    fn show(&mut self, reading: Reading, settled: bool) {
        self.node_id = Some(reading.node);
        self.plugin_name = reading.name;
        self.plugin_uri = reading.uri;
        self.bypassed = reading.bypassed;
        self.enabled = reading.enabled;
        self.instance_id = reading.instance;
        self.midi = reading.midi;
        if reading.keys != self.keys {
            self.keys = reading.keys;
        }
        self.show_volume(reading.volume);
        let ports: Vec<u32> = reading.params.iter().map(|p| p.port_index).collect();
        if ports != self.ports {
            self.params = reading.params;
            self.ports = ports;
        } else if settled {
            for (row, fresh) in self.params.iter_mut().zip(reading.params) {
                row.value = fresh.value;
            }
        }
    }

    fn show_volume(&mut self, volume: VolumeInfo) {
        self.volume = volume;
        let basis = (self.volume.top, self.volume.scale.clone());
        if self.top_basis.as_ref() != Some(&basis) {
            self.top_text = self.volume.value_text(self.volume.top);
            self.top_basis = Some(basis);
        }
    }

    fn set_volume_top(&mut self, text: String, cx: &mut Cx) {
        let Some(node) = self.node_id else {
            return;
        };
        if self.volume.port.is_none() {
            return;
        }
        cx.ctl().set_volume_ceiling(node, text);
        self.load_params(cx);
    }

    fn finish_top_edit(&mut self, cx: &mut Cx) {
        if self.volume.port.is_some() && self.top_text != self.volume.value_text(self.volume.top) {
            self.set_volume_top(self.top_text.clone(), cx);
        }
    }

    fn set_mute(&mut self, mode: String, switch_symbol: String, cx: &mut Cx) {
        let Some(node) = self.node_id else {
            return;
        };
        if self.volume.port.is_none() {
            return;
        }
        cx.ctl().set_volume_mute(node, mode, switch_symbol);
        self.load_params(cx);
    }

    fn toggle_volume_param(&mut self, port: u32, cx: &mut Cx) {
        let Some(node) = self.node_id else {
            return;
        };
        let target = if Some(port) == self.volume.port { -1 } else { port as i32 };
        cx.ctl().set_volume_param(node, target, String::new());
        self.load_params(cx);
    }

    fn set_param(&mut self, port: u32, value: Option<f64>, cx: &mut Cx) {
        let (Some(node), Some(value)) = (self.node_id, value) else {
            return;
        };
        self.changes += 1;
        cx.ctl().set_plugin_parameter(node, port, value as f32);
        if let Some(row) = self.row_for_port(port) {
            self.params[row].value = Some(value);
        }
    }

    fn reset_all(&mut self, cx: &mut Cx) {
        let targets: Vec<(u32, f64)> = self
            .params
            .iter()
            .filter_map(|p| p.default.filter(|d| p.value != Some(*d)).map(|d| (p.port_index, d)))
            .collect();
        for (port, value) in targets {
            self.set_param(port, Some(value), cx);
        }
    }

    fn commit_edit(&mut self, port: u32, cx: &mut Cx) {
        let Some(text) = self.edits.remove(&port) else {
            return;
        };
        let Some(p) = self.param(port).cloned() else {
            return;
        };
        if let Some(num) = logic::parse_float(&text) {
            let num = p.min_value().max(p.max_value().min(num));
            if (num - p.current()).abs() > 1e-9 {
                self.set_param(port, Some(num), cx);
            }
        }
    }

    fn my_inputs(&self) -> Vec<Id> {
        let mut ids = vec![Id::new(FILTER_ID), Id::new(TOP_ID)];
        ids.extend(self.params.iter().map(|p| value_id(p.port_index)));
        ids.extend(self.keys.bindings.iter().map(|b| copy_id(&b.id)));
        ids
    }

    fn start_capture(&mut self, port: u32, action: String, cx: &mut Cx) -> Task<Msg> {
        cx.ctl().cancel_midi_learn();
        self.clear_midi_learn_state();
        self.capture = Some((port, action));
        self.key_rejected = None;
        self.restart_blink();
        hooks::unfocus(self.my_inputs())
    }

    fn end_capture(&mut self) {
        self.capture = None;
        self.key_rejected = None;
    }

    fn focus_taken(&mut self) {
        if self.menu.is_none() {
            self.end_capture();
        }
    }

    fn capture_key(&mut self, key: Key, location: Location, modifiers: Modifiers, cx: &mut Cx) {
        if key_trigger::is_modifier(&key) {
            return;
        }
        if key == Key::Named(Named::Escape) {
            self.end_capture();
            return;
        }
        let trigger = key_trigger::from_key(&key, location, modifiers);
        self.key_rejected = match trigger.as_str() {
            "" => Some(Rejected::Unknown),
            trigger if is_for_typing(trigger) => Some(Rejected::ForTyping),
            _ => None,
        };
        if self.key_rejected.is_some() {
            return;
        }
        let (Some(instance), Some((port, action))) = (self.instance_id, self.capture.clone()) else {
            self.end_capture();
            return;
        };
        cx.ctl().set_key_binding(instance, port, action, trigger);
        self.end_capture();
        self.load_params(cx);
    }

    fn reject_conflict(&mut self, cx: &mut Cx) {
        if self.conflict.take().is_some() {
            cx.ctl().dismiss_midi_conflict();
            self.clear_midi_learn_state();
        }
    }

    fn escape(&mut self, cx: &mut Cx) {
        if self.conflict.is_some() {
            self.reject_conflict(cx);
            return;
        }
        self.finish_top_edit(cx);
        cx.act(Action::Close(Window::PluginParams));
    }

    fn menu_origin(&self, height: f32) -> Point {
        Point::new(
            self.pointer.x - self.anchor.x,
            self.pointer.y - self.anchor.y + height + 6.0,
        )
    }

    pub fn update(&mut self, msg: Msg, cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::Tick => self.load_params(cx),
            Msg::Pointer(p) => self.pointer = p,
            Msg::Anchor(p) => self.anchor = p,
            Msg::FilterInput(text) => self.filter = text,
            Msg::FilterFocus(true) | Msg::TopFocus(true) | Msg::CopyFocus(true) => self.focus_taken(),
            Msg::FilterFocus(false) | Msg::CopyFocus(false) | Msg::Noop => {}
            Msg::FilterEscape => {
                if self.conflict.is_some() {
                    self.reject_conflict(cx);
                    return operation::focus(FILTER_ID);
                }
                if !self.filter.is_empty() {
                    self.filter.clear();
                    return operation::focus(FILTER_ID);
                }
                self.escape(cx);
            }
            Msg::ResetAll => self.reset_all(cx),
            Msg::SetEnabled(on) => {
                if let Some(node) = self.node_id {
                    cx.ctl().set_plugin_enabled(node, on);
                    self.enabled = on;
                }
            }
            Msg::SetBypass(on) => {
                if let Some(node) = self.node_id {
                    cx.ctl().set_plugin_bypass(node, on);
                    self.bypassed = on;
                }
            }
            Msg::OpenUri => {
                if self.plugin_uri.starts_with("http://") || self.plugin_uri.starts_with("https://") {
                    cx.ctl().open_outside(self.plugin_uri.clone());
                }
            }
            Msg::TrayVolume(on) => {
                if let Some(node) = self.node_id {
                    cx.ctl().set_tray_volume(node, on);
                }
                self.load_params(cx);
            }
            Msg::MasterVolume(on) => {
                if let Some(node) = self.node_id {
                    cx.ctl().set_master_volume(node, on);
                }
                self.load_params(cx);
            }
            Msg::TopInput(text) => self.top_text = text,
            Msg::TopSubmit | Msg::TopFocus(false) => self.finish_top_edit(cx),
            Msg::TopEscape => {
                if self.conflict.is_some() {
                    self.reject_conflict(cx);
                    return operation::focus(TOP_ID);
                }
                self.escape(cx);
            }
            Msg::CopyEscape => self.escape(cx),
            Msg::TopReset => self.set_volume_top(String::new(), cx),
            Msg::MuteMode(index) => {
                let mode = MUTE_MODES[index.min(MUTE_MODES.len() - 1)].to_string();
                let switch = self.volume.mute_switch.clone();
                self.set_mute(mode, switch, cx);
            }
            Msg::MuteSwitchMenu => {
                let origin = self.menu_origin(crate::gui::theme::dim::CONTROL_HEIGHT);
                self.menu = Some((OpenMenu::MuteSwitch, MenuState::at(origin)));
            }
            Msg::SetMuteSwitch(symbol) => {
                let mode = self.volume.mute_mode.clone();
                self.set_mute(mode, symbol, cx);
            }
            Msg::ValueInput(port, text) => {
                self.edits.insert(port, text);
            }
            Msg::ValueSubmit(port) => {
                self.commit_edit(port, cx);
                return hooks::unfocus(vec![value_id(port)]);
            }
            Msg::ValueFocus(port, true) => {
                self.focus_taken();
                let text = logic::format_number(Some(self.param(port).map(Param::current).unwrap_or(0.0)));
                self.edits.entry(port).or_insert(text);
                return operation::select_all(value_id(port));
            }
            Msg::ValueFocus(port, false) => self.commit_edit(port, cx),
            Msg::ValueEscape(port) => {
                if self.conflict.is_some() {
                    self.reject_conflict(cx);
                    return operation::focus(value_id(port));
                }
                self.edits.remove(&port);
            }
            Msg::ToggleVolume(port) => self.toggle_volume_param(port, cx),
            Msg::KeyButton(port) => {
                if self.is_capturing(port) {
                    self.end_capture();
                } else if self.instance_id.is_some() {
                    let Some(p) = self.param(port).cloned() else {
                        return Task::none();
                    };
                    if p.is_toggle {
                        let action = self.keys.switch_action(port);
                        return self.start_capture(port, action, cx);
                    }
                    let origin = self.menu_origin(crate::gui::theme::dim::COMPACT_BUTTON_HEIGHT);
                    self.menu = Some((OpenMenu::Key { port, value: p.value }, MenuState::at(origin)));
                }
            }
            Msg::StartCapture(port, action) => return self.start_capture(port, action.to_string(), cx),
            Msg::MidiButton(port) => {
                if self.is_learning(port) {
                    cx.ctl().cancel_midi_learn();
                } else if let (Some(instance), Some(p)) = (self.instance_id, self.param(port).cloned()) {
                    let mode = self.midi.get(&port).cloned().unwrap_or_default().learn_mode(p.is_toggle);
                    let label = format!("{} > {}", self.plugin_name, p.name);
                    cx.ctl().start_midi_learn(instance, port, label, mode.to_string());
                }
            }
            Msg::ResetParam(port) => {
                let default = self.param(port).and_then(|p| p.default);
                self.set_param(port, default, cx);
            }
            Msg::Toggle(port, on) => self.set_param(port, Some(if on { 1.0 } else { 0.0 }), cx),
            Msg::Slide(port, value) => {
                self.focus_taken();
                self.set_param(port, Some(value), cx);
            }
            Msg::ChipHover(key) => self.chip_hover = key,
            Msg::RemoveMidi(port) => {
                if let Some(instance) = self.instance_id {
                    cx.ctl().remove_midi_mapping_for_param(instance, port);
                }
            }
            Msg::MidiMomentary(port, on) => {
                if let Some(instance) = self.instance_id {
                    let mode = if on { "momentary" } else { "toggle" };
                    cx.ctl().set_midi_mapping_mode(instance, port, mode.to_string());
                }
            }
            Msg::DesktopKeys => cx.ctl().open_shortcut_settings(),
            Msg::RemoveKey(id) => {
                cx.ctl().remove_key_binding(id);
                self.load_params(cx);
            }
            Msg::KeyMomentary(id, on) => {
                let mode = if on { "momentary" } else { "toggle" };
                cx.ctl().set_key_binding_mode(id, mode.to_string());
                self.load_params(cx);
            }
            Msg::Captured(key, location, modifiers) => {
                if self.capture.is_some() {
                    self.capture_key(key, location, modifiers, cx);
                }
            }
            Msg::CaptureLost => self.end_capture(),
            Msg::ConflictCancel => self.reject_conflict(cx),
            Msg::ConflictReassign => {
                if self.conflict.take().is_some() {
                    cx.ctl().reassign_midi_mapping();
                    self.clear_midi_learn_state();
                }
            }
            Msg::MenuPath(path) => {
                if let Some((_, state)) = &mut self.menu {
                    state.path = path;
                }
            }
            Msg::MenuDismiss => self.menu = None,
            Msg::MenuPick(inner) => {
                self.menu = None;
                return self.update(*inner, cx);
            }
        }
        Task::none()
    }

    pub fn signal(&mut self, signal: &UiSignal, cx: &mut Cx) {
        match signal {
            UiSignal::PluginParameterChanged {
                instance_id,
                port_index,
                value,
            } => {
                if !self.open || self.instance_id != Some(*instance_id) {
                    return;
                }
                if let Some(row) = self.row_for_port(*port_index) {
                    self.params[row].value = Some(f64::from(*value));
                }
            }
            UiSignal::MidiMappingAdded(_) | UiSignal::MidiMappingRemoved { .. } => self.load_params(cx),
            UiSignal::GraphChanged if self.open => self.load_params(cx),
            _ => {}
        }
    }

    pub fn key(&mut self, key: &Key, _modifiers: Modifiers, cx: &mut Cx) -> Task<Msg> {
        if self.capture.is_some() {
            return Task::none();
        }
        if let Some((which, mut state)) = self.menu.take() {
            let (entries, _) = view::menu_entries(self, &which);
            return match state.key(key, &entries) {
                MenuKey::Dismiss => Task::none(),
                MenuKey::Consumed => {
                    self.menu = Some((which, state));
                    Task::none()
                }
                MenuKey::Pick(msg) => self.update(msg, cx),
            };
        }
        if *key != Key::Named(Named::Escape) {
            return Task::none();
        }
        self.escape(cx);
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        iced::time::every(Duration::from_secs(1)).map(|_| Msg::Tick)
    }

    pub fn view<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        view::view(self, vcx)
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use iced::advanced::clipboard;
    use iced::advanced::renderer::Headless;
    use iced::keyboard::{self, key};
    use iced::{mouse, Event};
    use iced_runtime::user_interface::{Cache, UserInterface};

    use super::*;
    use crate::gui::backend::shown::Shown;
    use crate::gui::screen::with_cx;
    use crate::gui::theme::Colors;
    use crate::gui::widgets;

    const WINDOW: Size = Size::new(600.0, 720.0);
    const PORT: u32 = 3;

    fn renderer() -> crate::gui::Renderer {
        let mut future = pin!(crate::gui::Renderer::new(widgets::SANS, 16.0.into(), Some("tiny-skia")));
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(Some(renderer)) => renderer,
            _ => panic!("the software renderer could not start"),
        }
    }

    fn pressed(key: Key, modifiers: Modifiers) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    fn waiting_for_a_key() -> State {
        let mut state = State {
            open: true,
            node_id: Some(7),
            instance_id: Some(1),
            params: vec![Param { port_index: PORT, name: "Talk".into(), is_toggle: true, ..Param::default() }],
            ports: vec![PORT],
            ..State::default()
        };
        with_cx(|cx| drop(state.update(Msg::KeyButton(PORT), cx)));
        assert!(state.is_capturing(PORT));
        state
    }

    fn send(state: &mut State, event: Event) -> bool {
        let shown = Shown::default();
        let mut messages = Vec::new();
        let status = {
            let vcx = Vcx { colors: Colors::resolve("zest", true), shown: &shown, size: WINDOW, focused: true };
            let mut renderer = renderer();
            let mut ui = UserInterface::build(widgets::paced(state.view(&vcx)), WINDOW, Cache::new(), &mut renderer);
            let (_, statuses) =
                ui.update(&[event], mouse::Cursor::Unavailable, &mut renderer, &mut clipboard::Null, &mut messages);
            statuses[0]
        };
        with_cx(|cx| {
            for message in messages {
                drop(state.update(message, cx));
            }
        });
        status == iced::event::Status::Captured
    }

    #[test]
    fn a_pressed_key_ends_the_wait_for_a_key() {
        let mut state = waiting_for_a_key();
        assert!(send(&mut state, pressed(Key::Named(Named::Control), Modifiers::empty())));
        assert!(state.is_capturing(PORT));
        assert!(send(&mut state, pressed(Key::Named(Named::F9), Modifiers::CTRL)));
        assert!(!state.is_capturing(PORT));
    }

    #[test]
    fn escape_cancels_the_wait_for_a_key_and_keeps_the_window_open() {
        let mut state = waiting_for_a_key();
        assert!(send(&mut state, pressed(Key::Named(Named::Escape), Modifiers::empty())));
        assert!(!state.is_capturing(PORT));
        assert!(!send(&mut state, pressed(Key::Named(Named::Escape), Modifiers::empty())));
    }

    #[test]
    fn a_key_that_cannot_be_used_asks_for_another_one() {
        let mut state = waiting_for_a_key();
        assert!(send(&mut state, pressed(Key::Character("\u{20ac}".into()), Modifiers::empty())));
        assert!(state.is_capturing(PORT) && state.key_rejected == Some(Rejected::Unknown));
    }

    #[test]
    fn a_key_for_typing_is_refused_until_ctrl_alt_or_super_is_held() {
        let mut state = waiting_for_a_key();
        for (key, modifiers) in [("g", Modifiers::empty()), ("G", Modifiers::SHIFT)] {
            assert!(send(&mut state, pressed(Key::Character(key.into()), modifiers)));
            assert!(state.is_capturing(PORT) && state.key_rejected == Some(Rejected::ForTyping));
        }
        assert!(send(&mut state, pressed(Key::Character("G".into()), Modifiers::SHIFT | Modifiers::LOGO)));
        assert!(!state.is_capturing(PORT));
    }

    #[test]
    fn leaving_the_window_cancels_the_wait_for_a_key() {
        let mut state = waiting_for_a_key();
        send(&mut state, Event::Window(window::Event::Unfocused));
        assert!(!state.is_capturing(PORT));
    }
}

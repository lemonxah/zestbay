mod dialogs;
mod field_watch;
#[cfg(test)]
mod redraw_budget;
mod redraw_panel;
mod shortcuts;
mod status_bar;
mod style;
mod tempo;
mod toolbar;
mod view_tools;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use iced::keyboard::{key::Named, Key, Modifiers};
use iced::widget::{column, container, mouse_area, operation, row, space, text};
use iced::{Border, Length, Padding, Point, Size, Subscription, Task, time};
use crate::gui::Element;

use super::graph::flow::FlowStyle;
use super::graph::redraw::Cause;
use super::graph::{self, GraphEvent, GraphView};
use super::graph_ui;
use super::screen::{Action, Cx, GraphCommand, Vcx, Window};
use super::theme::{radius, size, tint, Colors};
use super::widgets::{self, MenuKey, MenuState, SANS};
use crate::ui::controller::UiSignal;
use dialogs::{Dialog, SessionInfo, StoppedPlugin};
use tempo::{Tempo, TempoMsg};

const SHORTEST_WAIT: Duration = Duration::from_millis(5);
const PULSE_FRAME: Duration = Duration::from_millis(33);
const METER_FRAME: Duration = Duration::from_millis(200);
const FLOW_FRAME: Duration = Duration::from_millis(33);
const BACKGROUND_FRAME: Duration = Duration::from_millis(66);
const FLOW_POLL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Hidden,
    Background,
    Focused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Session,
    App,
    GridSize,
    Density,
    Card,
    Flow,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Graph(GraphEvent),
    Beat(Instant),
    AutoLayoutAll,
    AutoLayoutCancel,
    Ui(graph_ui::Msg),
    OpenMenu(MenuKind),
    MenuPath(Vec<usize>),
    MenuDismiss,
    MenuPick(Box<Msg>),
    Search(String),
    SearchFocus(bool),
    SearchEscape,
    AddPlugin,
    OpenWindow(Window),
    SnapshotRules,
    Quit,
    TogglePatchbay,
    TogglePatchbayExclusive,
    ApplyRules,
    ToggleSnap,
    SetGridSize(u32),
    SetNodeSpacing(u32),
    SetCardRow(u32),
    Respace,
    WheelMode(&'static str),
    ZoomOut,
    ZoomReset,
    ZoomIn,
    Fit,
    ToggleFlow,
    ToggleRenderer,
    ToggleRedraws,
    CopyRedraws,
    SetFlowStyle(FlowStyle),
    ShowShortcuts,
    ShortcutsClose,
    OpenRestart,
    SessionPick(String),
    SessionNew,
    SessionDelete(String),
    NewSessionName(String),
    NewSessionSubmit,
    DialogAccept,
    DialogReject,
    ErrorClose,
    StoppedAccept,
    StoppedReject,
    Tempo(TempoMsg),
}

impl From<GraphEvent> for Msg {
    fn from(event: GraphEvent) -> Self {
        Msg::Graph(event)
    }
}

pub struct State {
    pub graph: GraphView,
    pub ui: graph_ui::State,
    rule_count: usize,
    sessions: SessionInfo,
    pending_session: String,
    dialog: Option<Dialog>,
    new_session_name: String,
    error_text: Option<String>,
    stopped_queue: VecDeque<StoppedPlugin>,
    stopped: Option<StoppedPlugin>,
    shortcuts_open: bool,
    menu: Option<MenuKind>,
    menu_path: Vec<usize>,
    search: String,
    search_focused: bool,
    tempo: Tempo,
    cpu_history: Vec<f64>,
    flow_polled: Option<Instant>,
}

fn pref_f32(prefs: &serde_json::Value, key: &str) -> Option<f32> {
    prefs.get(key).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).map(|v| v as f32)
}

fn pref_bool(prefs: &serde_json::Value, key: &str) -> Option<bool> {
    prefs.get(key).and_then(|v| match v {
        serde_json::Value::Bool(b) => Some(*b),
        serde_json::Value::String(s) => Some(s == "true"),
        serde_json::Value::Number(n) => Some(n.as_f64().unwrap_or(0.0) != 0.0),
        _ => None,
    })
}

fn pref_str(prefs: &serde_json::Value, key: &str) -> Option<String> {
    prefs.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string)
}

fn keeps_menu_open(msg: &Msg) -> bool {
    matches!(msg, Msg::TogglePatchbay | Msg::TogglePatchbayExclusive | Msg::ToggleSnap | Msg::ToggleRedraws)
}

impl State {
    pub fn new(colors: Colors) -> Self {
        Self {
            graph: GraphView::new(colors),
            ui: graph_ui::State::default(),
            rule_count: 0,
            sessions: SessionInfo::default(),
            pending_session: String::new(),
            dialog: None,
            new_session_name: String::new(),
            error_text: None,
            stopped_queue: VecDeque::new(),
            stopped: None,
            shortcuts_open: false,
            menu: None,
            menu_path: Vec::new(),
            search: String::new(),
            search_focused: false,
            tempo: Tempo::default(),
            cpu_history: Vec::new(),
            flow_polled: None,
        }
    }

    pub fn boot(&mut self, cx: &mut Cx) {
        self.load_sessions(cx);
        self.apply_preferences(cx);
        self.graph.refresh_data(cx);
        self.refresh_rule_count(cx);
        self.graph.prepare();
    }

    fn follow_renderer(&mut self, software: bool, cx: &mut Cx) {
        let moved = !software && crate::renderer::leave_software_driver();
        if moved {
            cx.act(Action::ReopenWindows);
        } else if !crate::renderer::found(software) {
            return;
        }
        self.graph.flow_allowed = !crate::renderer::on_cpu();
        self.apply_preferences(cx);
        if crate::renderer::fell_back() {
            let why = crate::renderer::why_no_gpu().unwrap_or_default();
            self.toast(format!("The CPU draws the windows. {why}").trim_end());
        }
    }

    pub fn apply_preferences(&mut self, cx: &mut Cx) {
        let prefs: serde_json::Value = Cx::json(&cx.ctl().get_preferences_json());
        let g = &mut self.graph;
        if let Some(v) = pref_f32(&prefs, "snap_gap_px") {
            g.snap_gap = v;
        }
        if let Some(v) = pref_f32(&prefs, "grid_size_px") {
            g.set_grid_size(v, cx);
        }
        if let Some(v) = pref_bool(&prefs, "snap_to_grid") {
            g.set_snap_to_grid(v, cx);
        }
        if let Some(v) = pref_str(&prefs, "wheel_mode") {
            g.wheel_mode = v;
        }
        if let Some(v) = pref_str(&prefs, "drag_action") {
            g.drag_action = v;
            g.update_cursor();
        }
        if let Some(v) = pref_f32(&prefs, "node_spacing_px") {
            g.node_spacing = v;
        }
        if let Some(v) = pref_f32(&prefs, "card_row_px") {
            g.set_card_row(v, cx);
        }
        if let Some(v) = pref_f32(&prefs, "node_max_width_px") {
            g.set_node_max_width(v, cx);
        }
        if let Some(v) = pref_str(&prefs, "wire_style") {
            g.set_wire_style(v);
        }
        if let Some(v) = pref_bool(&prefs, "flow") {
            g.set_flow(v);
        }
        if let Some(v) = pref_str(&prefs, "flow_style") {
            g.flow_style = FlowStyle::from_key(&v);
        }
        if let Some(v) = pref_bool(&prefs, "gradient_wires") {
            g.set_gradient_wires(v);
        }
        if let Some(v) = pref_bool(&prefs, "volume_in_db") {
            g.set_volume_db(v);
        }
        if let Some(v) = pref_f32(&prefs, "volume_step_percent") {
            g.volume_step_percent = v as i32;
        }
        if let Some(v) = pref_f32(&prefs, "volume_step_db") {
            g.volume_step_db = v as i32;
        }
        if let Some(v) = pref_f32(&prefs, "rule_settle_ms") {
            g.settle_window_ms = (v as i64 + 4000).max(8000) as u64;
        }
        g.prepare();
    }

    pub fn set_colors(&mut self, colors: Colors) {
        self.graph.set_colors(colors);
        self.graph.prepare();
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.graph.show_toast(text);
    }

    pub fn error(&mut self, text: impl Into<String>) {
        let message: String = text.into();
        self.error_text = Some(dialogs::accumulate_error(self.error_text.as_deref(), &message));
    }

    fn refresh_rule_count(&mut self, cx: &mut Cx) {
        let rules: Vec<serde_json::Value> = Cx::json(&cx.ctl().get_rules_json());
        self.rule_count = rules.len();
    }

    fn load_sessions(&mut self, cx: &mut Cx) {
        self.sessions = Cx::json(&cx.ctl().get_sessions_json());
    }

    fn show_next_stopped(&mut self) {
        self.stopped = self.stopped_queue.pop_front();
    }

    #[cfg(test)]
    pub(crate) fn app_menu_open(&self) -> bool {
        self.menu == Some(MenuKind::App)
    }

    fn close_menu(&mut self) {
        self.menu = None;
        self.menu_path.clear();
    }

    fn modal_open(&self) -> bool {
        self.error_text.is_some() || self.stopped.is_some() || self.dialog.is_some() || self.shortcuts_open
    }

    pub fn graph_command(&mut self, command: GraphCommand, cx: &mut Cx) {
        let g = &mut self.graph;
        match command {
            GraphCommand::PluginAdded { display_name } => g.expect_plugin(display_name),
            GraphCommand::PluginBrowserCancelled => g.pending_plugin_position = None,
            GraphCommand::InsertTemplate(file) => g.insert_template(&file, cx),
        }
        self.settle(cx);
    }

    pub fn action(&mut self, action: &Action, cx: &mut Cx) {
        if matches!(action, Action::RulesEdited) {
            self.graph.refresh_blocked(cx);
            self.refresh_rule_count(cx);
        }
        self.settle(cx);
    }

    pub fn signal(&mut self, signal: &UiSignal, cx: &mut Cx) {
        match signal {
            UiSignal::GraphChanged => {
                self.graph.refresh_data(cx);
                self.refresh_rule_count(cx);
            }
            UiSignal::RulesChanged => {
                self.graph.refresh_blocked(cx);
                self.refresh_rule_count(cx);
            }
            UiSignal::SubgraphsChanged => self.graph.subgraphs_changed(cx),
            UiSignal::SubgraphDuplicated(placed) => {
                self.graph.apply_inserted_layout(placed, cx);
            }
            UiSignal::SessionChanging => self.graph.session_changing(cx),
            UiSignal::SessionChanged => {
                self.graph.reload_session_data(cx);
                self.load_sessions(cx);
                let label = self.sessions.label();
                self.graph.show_toast(format!("Session \u{201c}{label}\u{201d} is open"));
            }
            UiSignal::Notice(message) => self.graph.show_toast(message.clone()),
            UiSignal::ShowWindowRequested => self.graph.refresh_data(cx),
            UiSignal::TrayActionRequested(action) if action == "add_plugin" => self.graph.add_plugin_at_center(cx),
            UiSignal::ErrorOccurred(message) => self.error(message.clone()),
            UiSignal::PluginDied {
                stable_id,
                name,
                reason,
                outcome,
            } => {
                if outcome == "restarting" {
                    self.graph.show_toast(format!("{name} {reason} \u{2014} restarting it"));
                } else {
                    self.stopped_queue.push_back(StoppedPlugin {
                        stable_id: stable_id.clone(),
                        name: name.clone(),
                        reason: reason.clone(),
                        outcome: outcome.clone(),
                    });
                    if self.stopped.is_none() {
                        self.show_next_stopped();
                    }
                }
            }
            _ => {}
        }
        self.settle(cx);
    }

    pub fn tick(&mut self, shown: Shown, cx: &mut Cx) {
        self.check(Instant::now(), shown, cx);
    }

    fn check(&mut self, now: Instant, shown: Shown, cx: &mut Cx) {
        self.cpu_history.clear();
        self.cpu_history.extend_from_slice(cx.controller.cpu_history());
        if shown != Shown::Hidden && self.graph.flow_wanted() {
            self.poll_flow(now, cx);
        }
        if shown != Shown::Hidden && self.graph.meters_active() {
            self.graph.poll_meter_levels(cx);
        }
        self.graph.tick(now, cx);
        self.settle(cx);
    }

    fn poll_flow(&mut self, now: Instant, cx: &mut Cx) {
        self.flow_polled = Some(now);
        self.graph.poll_flow(cx);
    }

    fn beat(&mut self, now: Instant, cx: &mut Cx) {
        if self.graph.meters_active() {
            self.graph.poll_meter_levels(cx);
        }
        let flow_due = self.flow_polled.is_none_or(|t| now.saturating_duration_since(t) >= FLOW_POLL);
        if flow_due && self.graph.flow_wanted() {
            self.poll_flow(now, cx);
        }
        self.graph.step_flow(now);
        self.graph.tick(now, cx);
    }

    fn frame_every(&self, shown: Shown, now: Instant) -> Option<Duration> {
        match shown {
            Shown::Hidden => None,
            _ if self.graph.animating(now) => Some(PULSE_FRAME),
            _ if !self.graph.flow_in_view() => None,
            Shown::Background => Some(BACKGROUND_FRAME),
            Shown::Focused => Some(FLOW_FRAME),
        }
    }

    pub fn cause(&self, msg: &Msg) -> Cause {
        match msg {
            Msg::Beat(now) if self.graph.animating(*now) => Cause::Pulse,
            Msg::Beat(_) if self.graph.flow_in_view() => Cause::Flow,
            Msg::Beat(now) if self.graph.next_deadline(*now).is_some_and(|at| at <= *now) => Cause::Timer,
            Msg::Beat(_) if self.graph.meters_active() => Cause::Meters,
            Msg::Beat(_) => Cause::Timer,
            Msg::Graph(GraphEvent::Bounds(_) | GraphEvent::FocusLost | GraphEvent::DrawnBy { .. }) => Cause::Window,
            Msg::Graph(GraphEvent::Modifiers(_) | GraphEvent::KeyReleased(_)) => Cause::Keyboard,
            Msg::Graph(_) => Cause::Mouse,
            _ => Cause::Control,
        }
    }

    fn drawn_by(&self) -> String {
        let software = self.graph.redraws.report(Instant::now()).software;
        redraw_panel::drawn_by(software, crate::renderer::fell_back(), crate::renderer::card().as_ref(), crate::renderer::why_no_gpu().as_deref())
    }

    fn next_beat(&self, shown: Shown, now: Instant) -> Option<Duration> {
        let deadline = || Some(self.graph.next_deadline(now)?.saturating_duration_since(now).max(SHORTEST_WAIT));
        self.frame_every(shown, now).or_else(deadline)
    }

    fn beats(&self, shown: Shown) -> Subscription<Msg> {
        let now = Instant::now();
        let beat = self.next_beat(shown, now).map(|wait| time::every(wait).map(Msg::Beat));
        if self.frame_every(shown, now).is_some() {
            return Subscription::batch(beat);
        }
        let meters = (shown != Shown::Hidden && self.graph.meters_active()).then(|| {
            time::every(METER_FRAME).filter_map(|now| graph::meters::levels_moved().then_some(Msg::Beat(now)))
        });
        Subscription::batch(beat.into_iter().chain(meters))
    }

    fn settle(&mut self, cx: &mut Cx) {
        while let Some(request) = self.graph.take_context_request() {
            self.ui.context(request, &mut self.graph, cx);
        }
        if self.graph.show_shortcuts {
            self.graph.show_shortcuts = false;
            self.shortcuts_open = true;
        }
        self.graph.prepare();
    }

    fn save_presets(&mut self, cx: &mut Cx) {
        let n = cx.ctl().save_modified_presets();
        self.graph.preset_changed(cx);
        self.graph.show_toast(match n {
            0 => "No modified presets to save".to_string(),
            1 => "Saved 1 preset".to_string(),
            n => format!("Saved {n} presets"),
        });
    }

    fn accept_dialog(&mut self, cx: &mut Cx) {
        let Some(which) = self.dialog.take() else { return };
        match which {
            Dialog::SwitchSession => {
                let err = cx.ctl().switch_session(self.pending_session.clone());
                if !err.is_empty() {
                    self.graph.show_toast(err);
                }
            }
            Dialog::DeleteSession => {
                let err = cx.ctl().delete_session(self.pending_session.clone());
                if !err.is_empty() {
                    self.graph.show_toast(err);
                }
                self.load_sessions(cx);
            }
            Dialog::NewSession => {
                let name = self.new_session_name.trim().to_string();
                let mut err = cx.ctl().create_session(name.clone());
                if err.is_empty() {
                    err = cx.ctl().switch_session(name);
                }
                self.load_sessions(cx);
                if !err.is_empty() {
                    self.graph.show_toast(err);
                }
            }
            Dialog::RestartPipewire => cx.ctl().restart_pipewire(),
        }
    }

    pub fn update(&mut self, msg: Msg, cx: &mut Cx) -> Task<Msg> {
        let task = self.apply(msg, cx);
        self.settle(cx);
        task
    }

    fn apply(&mut self, msg: Msg, cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::Graph(GraphEvent::DrawnBy { software }) => self.follow_renderer(software, cx),
            Msg::Graph(event) => self.graph.handle_event(event, cx),
            Msg::Beat(now) => self.beat(now, cx),
            Msg::AutoLayoutAll => {
                self.graph.auto_layout_all_dialog = false;
                self.graph.run_auto_layout(true, cx);
            }
            Msg::AutoLayoutCancel => self.graph.auto_layout_all_dialog = false,
            Msg::Ui(m) => return self.ui.update(m, &mut self.graph, cx).map(Msg::Ui),
            Msg::OpenMenu(kind) => {
                if kind == MenuKind::Session {
                    self.load_sessions(cx);
                }
                self.tempo.close();
                self.menu = Some(kind);
                self.menu_path.clear();
            }
            Msg::MenuPath(path) => self.menu_path = path,
            Msg::MenuDismiss => self.close_menu(),
            Msg::MenuPick(inner) => {
                if !keeps_menu_open(&inner) {
                    self.close_menu();
                }
                return self.apply(*inner, cx);
            }
            Msg::Search(t) => {
                self.search = t;
                self.graph.set_search_text(self.search.clone());
            }
            Msg::SearchFocus(on) => self.search_focused = on,
            Msg::SearchEscape => {
                self.search_focused = false;
                self.search.clear();
                self.graph.set_search_text("");
            }
            Msg::AddPlugin => self.graph.add_plugin_at_center(cx),
            Msg::OpenWindow(which) => cx.act(Action::Open(which)),
            Msg::SnapshotRules => cx.act(Action::ConfirmSnapshot),
            Msg::Quit => cx.act(Action::Quit),
            Msg::TogglePatchbay => {
                let on = *cx.controller.patchbay_enabled();
                cx.ctl().toggle_patchbay(!on);
            }
            Msg::TogglePatchbayExclusive => {
                let on = *cx.controller.patchbay_exclusive();
                cx.ctl().toggle_patchbay_exclusive(!on);
            }
            Msg::ApplyRules => cx.ctl().apply_rules(),
            Msg::ToggleRedraws => {
                let on = !self.graph.redraws.on();
                self.graph.redraws.turn(on, Instant::now());
            }
            Msg::CopyRedraws => {
                let text = redraw_panel::as_text(&self.graph.redraws.report(Instant::now()), &self.drawn_by(), crate::renderer::gpu_missing());
                self.toast("Copied the redraw numbers");
                return iced::clipboard::write(text);
            }
            Msg::ToggleSnap => {
                let on = !self.graph.snap_to_grid;
                self.graph.set_snap_to_grid_pref(on, cx);
            }
            Msg::SetGridSize(px) => self.graph.set_grid_size_pref(px as f32, cx),
            Msg::SetNodeSpacing(px) => self.graph.set_node_spacing_pref(px as f32, cx),
            Msg::SetCardRow(px) => self.graph.set_card_row_pref(px as f32, cx),
            Msg::Respace => self.graph.request_auto_layout(false, cx),
            Msg::WheelMode(mode) => self.graph.set_wheel_mode_pref(mode, cx),
            Msg::ZoomOut => self.graph.zoom_out(),
            Msg::ZoomReset => self.graph.reset_zoom(),
            Msg::ZoomIn => self.graph.zoom_in(),
            Msg::Fit => self.graph.fit_to_view(),
            Msg::ToggleRenderer if !crate::renderer::can_switch() => {
                self.toast(format!("The renderer is set by {}", zestbay_core::RENDERER_ENV));
            }
            Msg::ToggleRenderer => {
                let next = if crate::renderer::asked_for_cpu() { "gpu" } else { "cpu" };
                cx.ctl().set_preference("renderer".into(), next.into());
                cx.act(Action::PreferencesChanged);
            }
            Msg::ToggleFlow => {
                let on = !self.graph.flow;
                self.graph.set_flow_pref(on, cx);
            }
            Msg::SetFlowStyle(style) => self.graph.set_flow_style_pref(style, cx),
            Msg::ShowShortcuts => self.shortcuts_open = true,
            Msg::ShortcutsClose => self.shortcuts_open = false,
            Msg::OpenRestart => self.dialog = Some(Dialog::RestartPipewire),
            Msg::SessionPick(name) => {
                if name != self.sessions.current {
                    self.pending_session = name;
                    self.dialog = Some(Dialog::SwitchSession);
                }
            }
            Msg::SessionNew => {
                self.new_session_name.clear();
                self.dialog = Some(Dialog::NewSession);
                return operation::focus(dialogs::NEW_SESSION_ID);
            }
            Msg::SessionDelete(name) => {
                self.pending_session = name;
                self.close_menu();
                self.dialog = Some(Dialog::DeleteSession);
            }
            Msg::NewSessionName(name) => self.new_session_name = name,
            Msg::NewSessionSubmit => {
                if self.sessions.can_create(&self.new_session_name) {
                    self.accept_dialog(cx);
                }
            }
            Msg::DialogAccept => self.accept_dialog(cx),
            Msg::DialogReject => self.dialog = None,
            Msg::ErrorClose => self.error_text = None,
            Msg::StoppedAccept => {
                if let Some(p) = self.stopped.take() {
                    cx.ctl().start_plugin(p.stable_id);
                }
                self.show_next_stopped();
            }
            Msg::StoppedReject => {
                if let Some(p) = self.stopped.take()
                    && !p.bypassed()
                {
                    cx.ctl().keep_plugin_off(p.stable_id);
                }
                self.show_next_stopped();
            }
            Msg::Tempo(m) => {
                if matches!(m, TempoMsg::Toggle) {
                    self.close_menu();
                }
                self.tempo.update(m, cx);
            }
        }
        Task::none()
    }

    pub fn key(&mut self, key: &Key, modifiers: Modifiers, cx: &mut Cx) -> Task<Msg> {
        let task = self.handle_key(key, modifiers, cx);
        self.settle(cx);
        task
    }

    fn handle_key(&mut self, key: &Key, modifiers: Modifiers, cx: &mut Cx) -> Task<Msg> {
        let escape = matches!(key, Key::Named(Named::Escape));
        if self.modal_open() {
            if escape && self.error_text.is_some() {
                self.error_text = None;
            } else if escape && self.stopped.is_none() {
                if self.dialog.is_some() {
                    self.dialog = None;
                } else {
                    self.shortcuts_open = false;
                }
            }
            return Task::none();
        }
        if let Some(kind) = self.menu {
            let mut state = MenuState {
                position: Point::ORIGIN,
                path: std::mem::take(&mut self.menu_path),
            };
            let entries = {
                let vcx = Vcx {
                    colors: cx.colors,
                    controller: &*cx.controller,
                    size: Size::new(1280.0, 800.0),
                };
                let bar = toolbar::layout(vcx.size.width, &toolbar::widths(self, &vcx));
                toolbar::menu(self, &vcx, &bar, kind).entries
            };
            let action = state.key(key, &entries);
            self.menu_path = state.path;
            return match action {
                MenuKey::Consumed => Task::none(),
                MenuKey::Dismiss => {
                    self.close_menu();
                    Task::none()
                }
                MenuKey::Pick(msg) => self.apply(Msg::MenuPick(Box::new(msg)), cx),
            };
        }
        if self.tempo.open && escape {
            self.tempo.close();
            return Task::none();
        }
        if self.ui.key(key, modifiers, &mut self.graph, cx) {
            return Task::none();
        }
        if self.graph.auto_layout_all_dialog {
            match key {
                Key::Named(Named::Escape) => self.graph.auto_layout_all_dialog = false,
                Key::Named(Named::Enter) => {
                    self.graph.auto_layout_all_dialog = false;
                    self.graph.run_auto_layout(true, cx);
                }
                _ => {}
            }
            return Task::none();
        }
        let ctrl_only = modifiers.command() && !modifiers.shift() && !modifiers.alt();
        if ctrl_only && *key == Key::Character("f".into()) {
            self.search_focused = true;
            return operation::focus(toolbar::SEARCH_ID);
        }
        if ctrl_only && *key == Key::Character("s".into()) {
            self.save_presets(cx);
            return Task::none();
        }
        if matches!(key, Key::Named(Named::F1)) {
            self.shortcuts_open = true;
            return Task::none();
        }
        if self.search_focused || self.tempo.focused() {
            return Task::none();
        }
        self.graph.key_pressed(key, modifiers, false, cx);
        Task::none()
    }

    pub fn on_close(&mut self, cx: &mut Cx) {
        self.graph.flush_viewport_save(cx);
        self.graph.focus_lost();
        self.close_menu();
        self.tempo.close();
    }

    pub fn subscription(&self, shown: Shown) -> Subscription<Msg> {
        let ui = self.ui.subscription(&self.graph).map(Msg::Ui);
        Subscription::batch([self.beats(shown), ui])
    }

    pub fn view<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let window_size = vcx.size;
        let bar = toolbar::layout(window_size.width, &toolbar::widths(self, vcx));
        let over_canvas = self.ui.over_canvas(&self.graph, vcx).map(|layer| layer.map(Msg::Ui));
        let auto_layout = self.graph.auto_layout_all_dialog.then(|| self.auto_layout_dialog(c));
        let canvas = graph::widget::view(&self.graph, Instant::now());
        let redraws = self
            .graph
            .redraws
            .on()
            .then(|| redraw_panel::view(c, &self.graph.redraws.report(Instant::now()), &self.drawn_by(), crate::renderer::gpu_missing()));
        let body = widgets::layered(canvas, [over_canvas, redraws, auto_layout]);
        let window = column![
            toolbar::view(self, vcx, &bar),
            body,
            status_bar::view(vcx, &self.cpu_history)
        ];
        let overlay = self.ui.overlay(&self.graph, vcx).map(|layer| layer.map(Msg::Ui));
        let menu = self.menu.map(|kind| {
            let menu = toolbar::menu(self, vcx, &bar, kind);
            let state = MenuState {
                position: menu.position,
                path: self.menu_path.clone(),
            };
            widgets::menu_overlay(
                c,
                &menu.entries,
                &state,
                window_size,
                menu.width,
                Msg::MenuPath,
                Msg::MenuDismiss,
                |m| Msg::MenuPick(Box::new(m)),
            )
        });
        let tempo = self.tempo.open.then(|| {
            let x = bar.tempo_x + (bar.tempo_w - tempo::POPUP_WIDTH).min(0.0);
            let y = (super::theme::dim::TOOLBAR_HEIGHT - super::theme::dim::CONTROL_HEIGHT) / 2.0
                + super::theme::dim::CONTROL_HEIGHT
                + 6.0;
            self.tempo.popup(vcx, x, y)
        });
        widgets::layered(
            window,
            [overlay, menu, tempo].into_iter().chain(self.modals(c, window_size)),
        )
    }

    fn modals<'a>(&'a self, c: Colors, window_size: Size) -> [Option<Element<'a, Msg>>; 4] {
        let width = window_size.width;
        let shortcuts = self.shortcuts_open.then(|| {
            widgets::modal(c, dialogs::shortcuts(c, window_size.height), Some(Msg::ShortcutsClose))
        });
        let dialog = self.dialog.map(|which| {
            let card = dialogs::view(
                c,
                which,
                &self.pending_session,
                &self.new_session_name,
                &self.sessions,
                width,
            );
            widgets::modal(c, card, Some(Msg::DialogReject))
        });
        let stopped = self
            .stopped
            .as_ref()
            .map(|p| widgets::modal(c, dialogs::stopped(c, p, width), None));
        let error = self
            .error_text
            .as_ref()
            .map(|message| widgets::modal(c, dialogs::error(c, message, width), Some(Msg::ErrorClose)));
        [shortcuts, dialog, stopped, error]
    }

    fn auto_layout_dialog<'a>(&'a self, c: Colors) -> Element<'a, Msg> {
        let body = text(self.graph.auto_layout_all_dialog_text())
            .size(size::BODY)
            .font(SANS)
            .color(c.text_primary)
            .width(Length::Fill);
        let title = text("Everything is pinned")
            .size(size::TITLE)
            .font(widgets::sans(widgets::SEMIBOLD))
            .color(c.text_primary);
        let buttons = row![
            space::horizontal(),
            widgets::button(c, "Cancel").on_press(Msg::AutoLayoutCancel),
            widgets::button(c, "Lay out all").primary().on_press(Msg::AutoLayoutAll),
        ]
        .spacing(8);
        let card = container(
            column![title, body, buttons]
                .spacing(12)
                .padding(Padding {
                    top: 20.0,
                    bottom: 20.0,
                    left: 24.0,
                    right: 24.0,
                }),
        )
        .width(Length::Fixed(420.0))
        .style(move |_| container::Style {
            background: Some(c.bg_panel.into()),
            border: Border {
                color: c.border_strong,
                width: 1.0,
                radius: radius::WINDOW.into(),
            },
            ..container::Style::default()
        });
        let scrim = container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .style(move |_| container::Style {
                background: Some(tint(c.bg_canvas, 0.6).into()),
                ..container::Style::default()
            });
        mouse_area(scrim).on_press(Msg::AutoLayoutCancel).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::mouse::{Button, ScrollDelta};

    use crate::ui::controller::AppController;

    fn with_canvas(steps: impl FnOnce(&mut State, &mut Cx)) -> State {
        let mut controller = AppController::default();
        let mut state = State::new(Colors::resolve("zest", true));
        let mut actions = Vec::new();
        let mut cx = Cx {
            controller: &mut controller,
            colors: Colors::resolve("zest", true),
            actions: &mut actions,
        };
        steps(&mut state, &mut cx);
        state
    }

    fn drag_empty_canvas(held: Modifiers, key: Named) -> State {
        with_canvas(|state, cx| {
            let from = Point::new(40.0, 40.0);
            let _ = state.update(Msg::Graph(GraphEvent::Modifiers(held)), cx);
            let _ = state.key(&Key::Named(key), Modifiers::empty(), cx);
            for event in [
                GraphEvent::Moved(from),
                GraphEvent::Pressed(Button::Left, from),
                GraphEvent::Moved(Point::new(140.0, 120.0)),
            ] {
                let _ = state.update(Msg::Graph(event), cx);
            }
        })
    }

    #[test]
    fn the_cpu_renderer_never_turns_the_flow_on() {
        let mut saved = Vec::new();
        let state = with_canvas(|state, cx| {
            state.graph.flow_allowed = false;
            let before = cx.ctl().get_preferences_json();
            state.graph.set_flow(true);
            assert!(!state.graph.flow);
            for msg in [Msg::ToggleFlow, Msg::SetFlowStyle(FlowStyle::Dots)] {
                let _ = state.update(msg, cx);
                assert!(!state.graph.flow);
            }
            saved = vec![before, cx.ctl().get_preferences_json()];
        });
        assert!(!state.graph.flow_wanted());
        assert_eq!(saved[0], saved[1]);
    }

    #[test]
    fn moving_the_mouse_over_nothing_new_is_not_worth_a_frame() {
        let (here, there) = (Point::new(40.0, 40.0), Point::new(90.0, 70.0));
        let state = with_canvas(|state, cx| {
            assert!(state.graph.move_matters(here));
            let _ = state.update(Msg::Graph(GraphEvent::Moved(here)), cx);
        });
        assert!(!state.graph.move_matters(there));
        let state = with_canvas(|state, cx| {
            for event in [GraphEvent::Moved(here), GraphEvent::Pressed(Button::Left, here)] {
                let _ = state.update(Msg::Graph(event), cx);
            }
        });
        assert!(state.graph.move_matters(there));
    }

    fn scroll(deltas: &[ScrollDelta], mouse: Point) -> State {
        with_canvas(|state, cx| {
            for delta in deltas {
                let _ = state.update(Msg::Graph(GraphEvent::Wheel(*delta, mouse)), cx);
            }
        })
    }

    #[test]
    fn a_high_resolution_wheel_zooms_around_the_mouse() {
        let mouse = Point::new(300.0, 200.0);
        let partial = ScrollDelta::Pixels { x: 0.0, y: -0.0 };
        let notch = ScrollDelta::Lines { x: 0.0, y: 1.0 };
        let state = scroll(&[partial, partial, notch, partial, notch], mouse);
        let under = state.graph.to_canvas(mouse.x, mouse.y);
        assert!((state.graph.zoom - 1.21).abs() < 0.001, "{}", state.graph.zoom);
        assert!((under.x - 300.0).abs() < 0.01 && (under.y - 200.0).abs() < 0.01, "{under:?}");
    }

    #[test]
    fn partial_wheel_steps_are_not_counted_on_top_of_the_notch() {
        let mouse = Point::new(300.0, 200.0);
        let partial = ScrollDelta::Pixels { x: 0.0, y: 2.0 };
        let notch = ScrollDelta::Lines { x: 0.0, y: 1.0 };
        let state = scroll(&[notch, partial, partial, notch], mouse);
        assert!((state.graph.zoom - 1.21).abs() < 0.001, "{}", state.graph.zoom);
        assert_eq!(state.graph.to_canvas(mouse.x, mouse.y).y.round(), 200.0);
    }

    #[test]
    fn a_wheel_that_also_tilts_only_zooms() {
        let mouse = Point::new(300.0, 200.0);
        let notch = ScrollDelta::Lines { x: 0.0, y: 1.0 };
        let tilt = ScrollDelta::Lines { x: 1.0, y: 0.0 };
        let both = ScrollDelta::Lines { x: 1.0, y: 1.0 };
        let state = scroll(&[notch, tilt, both, tilt], mouse);
        let under = state.graph.to_canvas(mouse.x, mouse.y);
        assert!((state.graph.zoom - 1.21).abs() < 0.001, "{}", state.graph.zoom);
        assert!((under.x - 300.0).abs() < 0.01 && (under.y - 200.0).abs() < 0.01, "{under:?}");
    }

    #[test]
    fn the_wheel_does_nothing_while_the_canvas_is_dragged() {
        for button in [Button::Left, Button::Middle] {
            let state = with_canvas(|state, cx| {
                let (from, to) = (Point::new(40.0, 40.0), Point::new(140.0, 120.0));
                for event in [
                    GraphEvent::Moved(from),
                    GraphEvent::Pressed(button, from),
                    GraphEvent::Moved(to),
                    GraphEvent::Wheel(ScrollDelta::Lines { x: 0.0, y: 1.0 }, to),
                    GraphEvent::Wheel(ScrollDelta::Pixels { x: 9.0, y: 9.0 }, to),
                ] {
                    let _ = state.update(Msg::Graph(event), cx);
                }
            });
            assert_eq!((state.graph.zoom, state.graph.pan_x, state.graph.pan_y), (1.0, 100.0, 80.0));
        }
    }

    #[test]
    fn a_touchpad_still_pans() {
        let state = scroll(&[ScrollDelta::Pixels { x: 5.0, y: 12.0 }; 2], Point::new(300.0, 200.0));
        assert_eq!((state.graph.zoom, state.graph.pan_x, state.graph.pan_y), (1.0, 10.0, 24.0));
    }

    #[test]
    fn holding_shift_and_dragging_selects_even_when_the_key_message_arrives_late() {
        let state = drag_empty_canvas(Modifiers::SHIFT, Named::Shift);
        assert!(state.graph.select_dragging);
        assert!(!state.graph.grab_panning);
        assert!(state.graph.modifiers.shift());
    }

    #[test]
    fn dragging_without_shift_pans() {
        let state = drag_empty_canvas(Modifiers::empty(), Named::Escape);
        assert!(!state.graph.select_dragging);
        assert!(state.graph.grab_panning);
    }

    fn press(state: &mut State, controller: &mut AppController, key: Key, modifiers: Modifiers) {
        let mut actions = Vec::new();
        let mut cx = Cx {
            controller,
            colors: Colors::resolve("zest", true),
            actions: &mut actions,
        };
        let _ = state.key(&key, modifiers, &mut cx);
    }

    #[test]
    fn keyboard_shortcuts_reach_the_window() {
        let mut state = State::new(Colors::resolve("zest", true));
        let mut controller = AppController::default();
        press(&mut state, &mut controller, Key::Character("z".into()), Modifiers::CTRL);
        assert_eq!(state.graph.toast.as_ref().map(|t| t.text.as_str()), Some("Nothing to undo"));
        press(
            &mut state,
            &mut controller,
            Key::Character("Z".into()),
            Modifiers::CTRL | Modifiers::SHIFT,
        );
        assert_eq!(state.graph.toast.as_ref().map(|t| t.text.as_str()), Some("Nothing to redo"));
        press(&mut state, &mut controller, Key::Character("f".into()), Modifiers::CTRL);
        assert!(state.search_focused);
        press(&mut state, &mut controller, Key::Named(Named::F1), Modifiers::empty());
        assert!(state.shortcuts_open);
        press(&mut state, &mut controller, Key::Named(Named::Escape), Modifiers::empty());
        assert!(!state.shortcuts_open);
    }

    #[test]
    fn the_app_menu_works_from_the_keyboard() {
        let mut state = State::new(Colors::resolve("zest", true));
        let mut controller = AppController::default();
        state.menu = Some(MenuKind::App);
        press(&mut state, &mut controller, Key::Named(Named::ArrowUp), Modifiers::empty());
        press(&mut state, &mut controller, Key::Named(Named::ArrowUp), Modifiers::empty());
        press(&mut state, &mut controller, Key::Named(Named::ArrowUp), Modifiers::empty());
        press(&mut state, &mut controller, Key::Named(Named::Enter), Modifiers::empty());
        assert!(state.menu.is_none());
        assert!(state.shortcuts_open);
    }

    #[test]
    fn toggles_keep_the_menu_open() {
        assert!(keeps_menu_open(&Msg::TogglePatchbay));
        assert!(keeps_menu_open(&Msg::ToggleSnap));
        assert!(!keeps_menu_open(&Msg::ApplyRules));
        assert!(!keeps_menu_open(&Msg::OpenWindow(Window::About)));
    }

    #[test]
    fn preference_values_parse_from_strings_and_numbers() {
        let prefs = serde_json::json!({"a": "24", "b": 8, "c": "true", "d": false, "e": ""});
        assert_eq!(pref_f32(&prefs, "a"), Some(24.0));
        assert_eq!(pref_f32(&prefs, "b"), Some(8.0));
        assert_eq!(pref_bool(&prefs, "c"), Some(true));
        assert_eq!(pref_bool(&prefs, "d"), Some(false));
        assert_eq!(pref_str(&prefs, "e"), None);
    }
}

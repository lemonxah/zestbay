use std::collections::{HashMap, VecDeque};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use iced::futures::Stream;
use iced::futures::channel::mpsc;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::space;
use iced::{Point, Size, Subscription, Task, Theme, window};
use crate::gui::Element;

use super::graph::redraw::Cause;
use super::main_window::{self, Shown};
use super::screen::{Action, Cx, Vcx, Window, window_icon};
use super::screens::{
    about, cpu_overlay, extensions, midi_mappings, plugin_browser, plugin_manager, plugin_params, preferences,
    rule_editor,
};
use super::theme::{Colors, CustomTheme};
use super::widgets;
use crate::ui::controller::{AppController, UiSignal};
use crate::wake;

const SAVE_AFTER: Duration = Duration::from_millis(500);

static WAKE: Mutex<Option<mpsc::Sender<Message>>> = Mutex::new(None);

fn wake() {
    if let Some(sender) = WAKE.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        let _ = sender.try_send(Message::Poll);
    }
}

fn wakes() -> impl Stream<Item = Message> {
    let (sender, receiver) = mpsc::channel(1);
    *WAKE.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
    receiver
}

macro_rules! screens {
    ($(($variant:ident, $field:ident, $module:ident)),* $(,)?) => {
        #[derive(Debug, Clone)]
        pub enum Message {
            Poll,
            WindowEvent(window::Id, window::Event),
            Key(window::Id, Key, Modifiers),
            Main(main_window::Msg),
            $($variant($module::Msg),)*
        }

        #[derive(Default)]
        pub struct Screens {
            $(pub $field: $module::State,)*
        }

        impl App {
            fn screen_settings(which: Window) -> window::Settings {
                match which {
                    $(Window::$variant => $module::State::settings(),)*
                }
            }

            fn screen_title(&self, which: Window) -> String {
                match which {
                    $(Window::$variant => self.screens.$field.title(),)*
                }
            }

            fn screen_open(&mut self, which: Window) -> Task<Message> {
                let (task, actions) = self.with_cx(|screens, cx| match which {
                    $(Window::$variant => screens.$field.on_open(cx).map(Message::$variant),)*
                });
                Task::batch([task, self.run_actions(actions)])
            }

            fn screen_close(&mut self, which: Window) -> Task<Message> {
                let ((), actions) = self.with_cx(|screens, cx| match which {
                    $(Window::$variant => screens.$field.on_close(cx),)*
                });
                self.run_actions(actions)
            }

            fn screen_key(&mut self, which: Window, key: &Key, modifiers: Modifiers) -> Task<Message> {
                let (task, actions) = self.with_cx(|screens, cx| match which {
                    $(Window::$variant => screens.$field.key(key, modifiers, cx).map(Message::$variant),)*
                });
                Task::batch([task, self.run_actions(actions)])
            }

            fn screens_signal(&mut self, signal: &UiSignal) -> Task<Message> {
                let ((), actions) = self.with_cx(|screens, cx| {
                    $(screens.$field.signal(signal, cx);)*
                });
                self.run_actions(actions)
            }

            fn screen_update(&mut self, message: Message) -> Task<Message> {
                let (task, actions) = self.with_cx(|screens, cx| match message {
                    $(Message::$variant(m) => screens.$field.update(m, cx).map(Message::$variant),)*
                    _ => Task::none(),
                });
                Task::batch([task, self.run_actions(actions)])
            }

            fn screen_subscriptions(&self) -> Vec<Subscription<Message>> {
                let mut subs = Vec::new();
                $(
                    if self.is_open(Window::$variant) {
                        subs.push(self.screens.$field.subscription().map(Message::$variant));
                    }
                )*
                subs
            }

            fn screen_view<'a>(&'a self, which: Window, vcx: &Vcx<'a>) -> Element<'a, Message> {
                match which {
                    $(Window::$variant => self.screens.$field.view(vcx).map(Message::$variant),)*
                }
            }
        }
    };
}

screens! {
    (PluginBrowser, plugin_browser, plugin_browser),
    (PluginParams, plugin_params, plugin_params),
    (Preferences, preferences, preferences),
    (Rules, rule_editor, rule_editor),
    (PluginManager, plugin_manager, plugin_manager),
    (Extensions, extensions, extensions),
    (MidiMappings, midi_mappings, midi_mappings),
    (CpuOverlay, cpu_overlay, cpu_overlay),
    (About, about, about),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Main,
    Screen(Window),
}

#[derive(Default)]
struct Geometry {
    position: Option<Point>,
    size: Option<Size>,
    dirty_at: Option<Instant>,
}

pub struct App {
    controller: AppController,
    windows: HashMap<window::Id, Target>,
    sizes: HashMap<window::Id, Size>,
    main: main_window::State,
    screens: Screens,
    colors: Colors,
    palette: String,
    theme_mode: String,
    custom_themes: Vec<CustomTheme>,
    themes_rev: i32,
    colors_dark: Option<bool>,
    poll_every: Duration,
    focused: Option<window::Id>,
    geometry: Geometry,
}

impl App {
    fn with_controller(controller: AppController) -> Self {
        let colors = Colors::resolve("zest", true);
        Self {
            controller,
            windows: HashMap::new(),
            sizes: HashMap::new(),
            main: main_window::State::new(colors),
            screens: Screens::default(),
            colors,
            palette: "zest".into(),
            theme_mode: "system".into(),
            custom_themes: Vec::new(),
            themes_rev: 0,
            colors_dark: None,
            poll_every: Duration::from_millis(100),
            focused: None,
            geometry: Geometry::default(),
        }
    }

    fn start(&mut self) -> Task<Message> {
        let interval = self.ctl().get_poll_interval_ms().max(16) as u64;
        self.poll_every = Duration::from_millis(interval);
        self.load_custom_themes();
        self.load_look();
        let ((), actions) = self.with_main(|main, cx| main.boot(cx));
        self.run_actions(actions)
    }

    pub fn boot() -> (Self, Task<Message>) {
        let mut app = Self::with_controller(AppController::default());
        app.controller.set_waker(Arc::new(wake));
        app.ctl().init();
        let mut tasks = vec![app.start()];
        if app.ctl().start_hidden() {
            app.ctl().set_window_visible(false);
        } else {
            tasks.push(app.open_main_window());
        }
        (app, Task::batch(tasks))
    }

    fn ctl(&mut self) -> Pin<&mut AppController> {
        Pin::new(&mut self.controller)
    }

    fn with_cx<R>(&mut self, f: impl FnOnce(&mut Screens, &mut Cx) -> R) -> (R, Vec<Action>) {
        let mut actions = Vec::new();
        let mut cx = Cx {
            controller: &mut self.controller,
            colors: self.colors,
            actions: &mut actions,
        };
        let result = f(&mut self.screens, &mut cx);
        (result, actions)
    }

    fn with_main<R>(&mut self, f: impl FnOnce(&mut main_window::State, &mut Cx) -> R) -> (R, Vec<Action>) {
        let mut actions = Vec::new();
        let mut cx = Cx {
            controller: &mut self.controller,
            colors: self.colors,
            actions: &mut actions,
        };
        let result = f(&mut self.main, &mut cx);
        (result, actions)
    }

    fn load_custom_themes(&mut self) {
        self.themes_rev = *self.controller.custom_themes_rev();
        let json = self.ctl().get_custom_themes_json();
        self.custom_themes = serde_json::from_str(&json).unwrap_or_default();
    }

    fn load_look(&mut self) {
        let prefs: serde_json::Value = serde_json::from_str(&self.ctl().get_preferences_json()).unwrap_or_default();
        let get = |k: &str, d: &str| prefs.get(k).and_then(|v| v.as_str()).unwrap_or(d).to_string();
        self.palette = get("palette", "zest");
        self.theme_mode = get("theme", "system");
        self.refresh_colors();
    }

    fn dark(&self) -> bool {
        match self.theme_mode.as_str() {
            "dark" => true,
            "light" => false,
            _ => *self.controller.desktop_color_scheme() != 2,
        }
    }

    fn refresh_colors(&mut self) {
        let dark = self.dark();
        self.colors_dark = Some(dark);
        let colors = Colors::resolve_with(&self.palette, dark, &self.custom_themes);
        if colors != self.colors {
            self.colors = colors;
            self.main.set_colors(colors);
        }
    }

    fn main_window(&self) -> Option<window::Id> {
        self.windows
            .iter()
            .find(|(_, t)| **t == Target::Main)
            .map(|(id, _)| *id)
    }

    fn main_shown(&self) -> Shown {
        match self.main_window() {
            None => Shown::Hidden,
            Some(id) if self.focused == Some(id) => Shown::Focused,
            Some(_) => Shown::Background,
        }
    }

    fn needs_steady_polls(&self) -> bool {
        *self.controller.plugins_scanning()
            || *self.controller.plugins_rescanning()
            || self.is_open(Window::PluginParams)
    }

    fn window_of(&self, which: Window) -> Option<window::Id> {
        self.windows
            .iter()
            .find(|(_, t)| **t == Target::Screen(which))
            .map(|(id, _)| *id)
    }

    fn is_open(&self, which: Window) -> bool {
        self.window_of(which).is_some()
    }

    fn follow_renderer_choice(&mut self) -> Task<Message> {
        let prefs: serde_json::Value = serde_json::from_str(&self.ctl().get_preferences_json()).unwrap_or_default();
        let cpu = prefs["renderer"] == "cpu";
        if !crate::renderer::switch(cpu) {
            return Task::none();
        }
        self.main.graph.flow_allowed = !cpu;
        let ((), _) = self.with_cx(|screens, cx| screens.preferences.load_prefs(cx));
        self.reopen_windows()
    }

    fn reopen_windows(&mut self) -> Task<Message> {
        self.save_geometry();
        self.focused = None;
        let mut open: Vec<(window::Id, Target)> = self.windows.drain().collect();
        open.sort_by_key(|(id, _)| *id);
        let mut sizes = std::mem::take(&mut self.sizes);
        let mut tasks: Vec<Task<Message>> = open.iter().map(|(id, _)| window::close(*id)).collect();
        for (old, target) in open {
            tasks.push(match target {
                Target::Main => self.open_main_window(),
                Target::Screen(which) => {
                    let mut settings = Self::screen_settings(which);
                    settings.size = sizes.remove(&old).unwrap_or(settings.size);
                    self.show_screen(which, settings)
                }
            });
            if target == Target::Screen(Window::Preferences) {
                tasks.push(self.screens.preferences.restore_scroll().map(Message::Preferences));
            }
        }
        tasks.into_iter().fold(Task::none(), Task::chain)
    }

    fn open_main_window(&mut self) -> Task<Message> {
        if let Some(id) = self.main_window() {
            self.ctl().set_window_visible(true);
            return window::gain_focus(id);
        }
        let saved: serde_json::Value =
            serde_json::from_str(&self.ctl().get_window_geometry_json()).unwrap_or_default();
        let get = |k: &str| saved.get(k).and_then(|v| v.as_f64()).map(|v| v as f32);
        let size = match (get("width"), get("height")) {
            (Some(w), Some(h)) if w > 0.0 && h > 0.0 => Size::new(w, h),
            _ => Size::new(1280.0, 800.0),
        };
        let position = match (get("x"), get("y")) {
            (Some(x), Some(y)) => window::Position::Specific(Point::new(x, y)),
            _ => window::Position::Centered,
        };
        let settings = window::Settings {
            size,
            position,
            min_size: Some(Size::new(760.0, 480.0)),
            exit_on_close_request: false,
            icon: window_icon(),
            platform_specific: window::settings::PlatformSpecific {
                application_id: "zestbay".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let (id, open) = window::open(settings);
        self.windows.insert(id, Target::Main);
        self.sizes.insert(id, size);
        self.geometry.size = Some(size);
        self.ctl().set_window_visible(true);
        open.discard()
    }

    fn close_main_window(&mut self) -> Task<Message> {
        self.ctl().set_window_visible(false);
        match self.main_window() {
            Some(id) => {
                self.windows.remove(&id);
                window::close(id)
            }
            None => Task::none(),
        }
    }

    fn open_screen(&mut self, which: Window) -> Task<Message> {
        if let Some(id) = self.window_of(which) {
            let open = self.screen_open(which);
            return Task::batch([window::gain_focus(id), open]);
        }
        let shown = self.show_screen(which, Self::screen_settings(which));
        Task::batch([shown, self.screen_open(which)])
    }

    fn show_screen(&mut self, which: Window, settings: window::Settings) -> Task<Message> {
        let size = settings.size;
        let (id, open) = window::open(settings);
        self.windows.insert(id, Target::Screen(which));
        self.sizes.insert(id, size);
        open.discard()
    }

    fn close_screen(&mut self, which: Window) -> Task<Message> {
        let Some(id) = self.window_of(which) else {
            return Task::none();
        };
        self.windows.remove(&id);
        self.sizes.remove(&id);
        Task::batch([window::close(id), self.screen_close(which)])
    }

    fn run_actions(&mut self, actions: Vec<Action>) -> Task<Message> {
        let mut tasks = Vec::new();
        let mut queue: VecDeque<Action> = actions.into();
        while let Some(action) = queue.pop_front() {
            match action {
                Action::Open(which) => tasks.push(self.open_screen(which)),
                Action::OpenPluginParams(node) => {
                    let ((), more) = self.with_cx(|screens, cx| screens.plugin_params.open_for_node(node, cx));
                    queue.extend(more);
                    tasks.push(self.open_screen(Window::PluginParams));
                }
                Action::Close(which) => tasks.push(self.close_screen(which)),
                Action::Toast(text) => self.main.toast(text),
                Action::PreferencesChanged => {
                    self.load_look();
                    tasks.push(self.follow_renderer_choice());
                    let ((), more) = self.with_main(|main, cx| main.apply_preferences(cx));
                    queue.extend(more);
                }
                Action::ReopenWindows => tasks.push(self.reopen_windows()),
                Action::PollIntervalChanged(ms) => self.poll_every = Duration::from_millis(ms.max(16) as u64),
                Action::Graph(command) => {
                    let ((), more) = self.with_main(|main, cx| main.graph_command(command, cx));
                    queue.extend(more);
                }
                Action::ConfirmSnapshot => {
                    let ((), more) = self.with_cx(|screens, cx| screens.rule_editor.confirm_snapshot(cx));
                    queue.extend(more);
                }
                Action::Quit => {
                    self.ctl().request_quit();
                    tasks.push(iced::exit());
                }
                other @ Action::RulesEdited => {
                    let ((), more) = self.with_main(|main, cx| main.action(&other, cx));
                    queue.extend(more);
                }
            }
        }
        Task::batch(tasks)
    }

    fn handle_signals(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        for signal in self.controller.take_signals() {
            match &signal {
                UiSignal::ShowWindowRequested => tasks.push(self.open_main_window()),
                UiSignal::HideWindowRequested => tasks.push(self.close_main_window()),
                UiSignal::TrayActionRequested(action) => {
                    tasks.push(self.open_main_window());
                    match action.as_str() {
                        "rules" => tasks.push(self.open_screen(Window::Rules)),
                        "preferences" => tasks.push(self.open_screen(Window::Preferences)),
                        _ => {}
                    }
                }
                UiSignal::MidiLearnStarted {
                    instance_id,
                    port_index,
                } => self.screens.plugin_params.midi_learn_state(*instance_id, *port_index),
                UiSignal::MidiLearnCancelled | UiSignal::MidiMappingAdded(_) => {
                    self.screens.plugin_params.clear_midi_learn_state()
                }
                UiSignal::MidiMappingConflict {
                    source_json,
                    existing_label,
                } => self
                    .screens
                    .plugin_params
                    .show_conflict(source_json.clone(), existing_label.clone()),
                _ => {}
            }
            let ((), actions) = self.with_main(|main, cx| main.signal(&signal, cx));
            tasks.push(self.run_actions(actions));
            tasks.push(self.screens_signal(&signal));
        }
        if self.controller.take_properties_changed() {
            let new_themes = self.themes_rev != *self.controller.custom_themes_rev();
            if new_themes {
                self.load_custom_themes();
            }
            if new_themes || self.colors_dark != Some(self.dark()) {
                self.refresh_colors();
            }
        }
        Task::batch(tasks)
    }

    fn flush_geometry(&mut self) {
        if self.geometry.dirty_at.is_some_and(|t| t.elapsed() >= SAVE_AFTER) {
            self.save_geometry();
        }
    }

    fn save_geometry(&mut self) {
        if self.geometry.dirty_at.take().is_some() {
            let mut json = serde_json::Map::new();
            if let Some(p) = self.geometry.position {
                json.insert("x".into(), serde_json::json!(p.x));
                json.insert("y".into(), serde_json::json!(p.y));
            }
            if let Some(s) = self.geometry.size {
                json.insert("width".into(), serde_json::json!(s.width));
                json.insert("height".into(), serde_json::json!(s.height));
            }
            let text = serde_json::Value::Object(json).to_string();
            self.ctl().save_window_geometry(text);
        }
    }

    fn cause(&self, message: &Message) -> Cause {
        match message {
            Message::Poll => Cause::Check,
            Message::WindowEvent(..) => Cause::Window,
            Message::Key(..) => Cause::Keyboard,
            Message::Main(m) => self.main.cause(m),
            _ => Cause::OtherWindow,
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        if self.main.graph.redraws.on() {
            self.main.graph.redraws.asked(self.cause(&message), Instant::now());
        }
        match message {
            Message::Poll => {
                self.ctl().poll_events();
                if self.controller.has_signals() || self.needs_steady_polls() {
                    wake::linger();
                }
                let task = self.handle_signals();
                let shown = self.main_shown();
                let ((), actions) = self.with_main(|main, cx| main.tick(shown, cx));
                self.flush_geometry();
                let browser = if self.is_open(Window::PluginBrowser) {
                    self.screen_update(Message::PluginBrowser(plugin_browser::Msg::Tick))
                } else {
                    Task::none()
                };
                Task::batch([task, self.run_actions(actions), browser])
            }
            Message::WindowEvent(id, event) => self.window_event(id, event),
            Message::Key(id, key, modifiers) => match self.windows.get(&id).copied() {
                Some(Target::Main) => {
                    if modifiers.command() && key == Key::Character("q".into()) {
                        return self.run_actions(vec![Action::Quit]);
                    }
                    let (task, actions) = self.with_main(|main, cx| main.key(&key, modifiers, cx));
                    Task::batch([task.map(Message::Main), self.run_actions(actions)])
                }
                Some(Target::Screen(which)) => self.screen_key(which, &key, modifiers),
                None => Task::none(),
            },
            Message::Main(m) => {
                let (task, actions) = self.with_main(|main, cx| main.update(m, cx));
                Task::batch([task.map(Message::Main), self.run_actions(actions)])
            }
            other => self.screen_update(other),
        }
    }

    fn window_event(&mut self, id: window::Id, event: window::Event) -> Task<Message> {
        let Some(target) = self.windows.get(&id).copied() else {
            return Task::none();
        };
        match event {
            window::Event::Resized(s) => {
                self.sizes.insert(id, s);
            }
            window::Event::Focused => self.focused = Some(id),
            window::Event::Unfocused | window::Event::Closed if self.focused == Some(id) => self.focused = None,
            _ => {}
        }
        match (target, event) {
            (Target::Main, window::Event::CloseRequested) => {
                if self.ctl().close_to_tray() {
                    let ((), actions) = self.with_main(|main, cx| main.on_close(cx));
                    Task::batch([self.run_actions(actions), self.close_main_window()])
                } else {
                    self.run_actions(vec![Action::Quit])
                }
            }
            (Target::Main, window::Event::Moved(p)) => {
                self.geometry.position = Some(p);
                self.geometry.dirty_at = Some(Instant::now());
                Task::none()
            }
            (Target::Main, window::Event::Resized(s)) => {
                self.geometry.size = Some(s);
                self.geometry.dirty_at = Some(Instant::now());
                Task::none()
            }
            (Target::Screen(which), window::Event::CloseRequested) => self.close_screen(which),
            (_, window::Event::Closed) => {
                self.windows.remove(&id);
                self.sizes.remove(&id);
                Task::none()
            }
            _ => Task::none(),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::time::every(self.poll_every).filter_map(|_| wake::due().then_some(Message::Poll)),
            Subscription::run(wakes),
            window::events().map(|(id, e)| Message::WindowEvent(id, e)),
            iced::event::listen_with(|event, status, id| match (event, status) {
                (
                    iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }),
                    iced::event::Status::Ignored,
                ) => Some(Message::Key(id, key, modifiers)),
                _ => None,
            }),
            self.main
                .subscription(self.main_shown())
                .map(Message::Main),
        ];
        subs.extend(self.screen_subscriptions());
        Subscription::batch(subs)
    }

    pub fn title(&self, id: window::Id) -> String {
        match self.windows.get(&id) {
            Some(Target::Screen(which)) => self.screen_title(*which),
            _ => match crate::session::current_name() {
                Some(name) if !name.is_empty() => format!("ZestBay \u{2014} {name}"),
                _ => "ZestBay".into(),
            },
        }
    }

    pub fn theme(&self, _id: window::Id) -> Theme {
        self.colors.iced_theme()
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        let vcx = Vcx {
            colors: self.colors,
            controller: &self.controller,
            size: self.sizes.get(&id).copied().unwrap_or(Size::new(800.0, 600.0)),
        };
        let content = match self.windows.get(&id) {
            Some(Target::Main) => self.main.view(&vcx).map(Message::Main),
            Some(Target::Screen(which @ (Window::Preferences | Window::Rules | Window::Extensions))) => {
                widgets::escape_catcher(
                    self.screen_view(*which, &vcx),
                    Message::Key(id, Key::Named(keyboard::key::Named::Escape), Modifiers::empty()),
                )
            }
            Some(Target::Screen(which)) => self.screen_view(*which, &vcx),
            None => space().into(),
        };
        widgets::paced(content)
    }
}

#[cfg(test)]
mod monkey;

#[cfg(test)]
mod screenshots;

#[cfg(test)]
mod settings_test;

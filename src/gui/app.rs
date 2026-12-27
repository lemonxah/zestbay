use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use iced::futures::Stream;
use iced::futures::channel::mpsc;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::space;
use iced::{Point, Size, Subscription, Task, Theme, window};
use crate::gui::Element;

use super::graph::redraw::Cause;
use super::main_window::{self, Sight};
use super::backend::engine::Watch;
use super::backend::shown::Shown;
use super::backend::{Backend, Item};
use super::graph::GraphView;
use super::screen::{Action, Cx, Place, Vcx, Window, window_icon};
use super::screens::{
    about, cpu_overlay, extensions, midi_mappings, plugin_browser, plugin_manager, plugin_params, preferences,
    rule_editor,
};
use super::theme::Colors;
use super::widgets;
use crate::ui::controller::UiSignal;

const SAVE_AFTER: Duration = Duration::from_millis(500);

static WAKE: Mutex<Option<mpsc::Sender<Message>>> = Mutex::new(None);

fn wake() {
    if let Some(sender) = WAKE.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        let _ = sender.try_send(Message::News);
    }
}

fn wakes() -> impl Stream<Item = Message> {
    let (mut sender, receiver) = mpsc::channel(1);
    let _ = sender.try_send(Message::News);
    *WAKE.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
    receiver
}

macro_rules! screens {
    ($(($variant:ident, $field:ident, $module:ident)),* $(,)?) => {
        #[derive(Debug, Clone)]
        pub enum Message {
            News,
            SaveGeometry,
            WindowEvent(window::Id, window::Event),
            Key(window::Id, Key, Modifiers),
            Main(main_window::Msg),
            $($variant($module::Msg),)*
        }

        #[derive(Default)]
        pub struct Screens {
            $(pub $field: $module::State,)*
        }

        $(
            impl Place for $module::State {
                type Msg = $module::Msg;

                fn visit(app: &mut App, act: impl FnOnce(&mut Self, &mut Cx) -> Task<Self::Msg>) -> Task<Message> {
                    let (task, actions) = app.with_cx(|screens, cx| act(&mut screens.$field, cx));
                    Task::batch([task.map(Message::$variant), app.run_actions(actions)])
                }
            }
        )*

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

impl Place for main_window::State {
    type Msg = main_window::Msg;

    fn visit(app: &mut App, act: impl FnOnce(&mut Self, &mut Cx) -> Task<Self::Msg>) -> Task<Message> {
        let (task, actions) = app.with_main(|main, cx| {
            let task = act(main, cx);
            main.settle(cx);
            task
        });
        Task::batch([task.map(Message::Main), app.run_actions(actions)])
    }
}

impl Place for GraphView {
    type Msg = main_window::Msg;

    fn visit(app: &mut App, act: impl FnOnce(&mut Self, &mut Cx) -> Task<Self::Msg>) -> Task<Message> {
        main_window::State::visit(app, |main, cx| act(&mut main.graph, cx))
    }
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

impl Geometry {
    fn saved(saved: &serde_json::Value) -> Self {
        let get = |k: &str| saved.get(k).and_then(|v| v.as_f64()).map(|v| v as f32);
        let size = get("width").zip(get("height")).filter(|(w, h)| *w > 0.0 && *h > 0.0);
        Self {
            position: get("x").zip(get("y")).map(|(x, y)| Point::new(x, y)),
            size: size.map(|(w, h)| Size::new(w, h)),
            dirty_at: None,
        }
    }
}

pub struct App {
    backend: Backend,
    shown: Shown,
    started: bool,
    quitting: bool,
    watch: Watch,
    windows: HashMap<window::Id, Target>,
    opening: Option<window::Id>,
    hide_once_open: bool,
    sizes: HashMap<window::Id, Size>,
    main: main_window::State,
    screens: Screens,
    colors: Colors,
    palette: String,
    theme_mode: String,
    focused: Option<window::Id>,
    geometry: Geometry,
    #[cfg(test)]
    bench: Option<super::backend::Inline>,
}

impl App {
    fn new(backend: Backend) -> Self {
        let colors = Colors::resolve("zest", true);
        Self {
            backend,
            shown: Shown::default(),
            started: false,
            quitting: false,
            watch: Watch::default(),
            windows: HashMap::new(),
            opening: None,
            hide_once_open: false,
            sizes: HashMap::new(),
            main: main_window::State::new(colors),
            screens: Screens::default(),
            colors,
            palette: "zest".into(),
            theme_mode: "system".into(),
            focused: None,
            geometry: Geometry::default(),
            #[cfg(test)]
            bench: None,
        }
    }

    pub fn boot() -> (Self, Task<Message>) {
        (Self::new(Backend::start(wake)), Task::none())
    }

    fn start(&mut self) -> Task<Message> {
        self.started = true;
        self.geometry = Geometry::saved(&self.shown.facts.geometry);
        self.load_look();
        let ((), actions) = self.with_main(|main, cx| main.boot(cx));
        self.run_actions(actions)
    }

    pub fn begin(&mut self) -> Task<Message> {
        let started = self.start();
        if self.shown.facts.start_hidden {
            self.backend.set_window_visible(false);
            return started;
        }
        Task::batch([started, self.open_main_window()])
    }

    fn with_cx<R>(&mut self, f: impl FnOnce(&mut Screens, &mut Cx) -> R) -> (R, Vec<Action>) {
        let mut actions = Vec::new();
        let mut cx = Cx {
            backend: &self.backend,
            shown: &self.shown,
            colors: self.colors,
            actions: &mut actions,
        };
        let result = f(&mut self.screens, &mut cx);
        (result, actions)
    }

    fn with_main<R>(&mut self, f: impl FnOnce(&mut main_window::State, &mut Cx) -> R) -> (R, Vec<Action>) {
        let mut actions = Vec::new();
        let mut cx = Cx {
            backend: &self.backend,
            shown: &self.shown,
            colors: self.colors,
            actions: &mut actions,
        };
        let result = f(&mut self.main, &mut cx);
        (result, actions)
    }

    fn load_look(&mut self) {
        let get = |k: &str, d: &str| self.shown.prefs.get(k).and_then(|v| v.as_str()).unwrap_or(d).to_string();
        (self.palette, self.theme_mode) = (get("palette", "zest"), get("theme", "system"));
        self.refresh_colors();
    }

    fn preferences_changed(&mut self) -> Task<Message> {
        self.load_look();
        let reopened = self.follow_renderer_choice();
        let ((), actions) = self.with_main(|main, cx| main.apply_preferences(cx));
        let ((), _) = self.with_cx(|screens, cx| screens.preferences.follow(cx));
        Task::batch([reopened, self.run_actions(actions)])
    }

    fn dark(&self) -> bool {
        match self.theme_mode.as_str() {
            "dark" => true,
            "light" => false,
            _ => self.shown.status.desktop_color_scheme != 2,
        }
    }

    fn refresh_colors(&mut self) {
        let colors = Colors::resolve_with(&self.palette, self.dark(), &self.shown.themes);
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

    fn main_shown(&self) -> Sight {
        match self.main_window() {
            None => Sight::Hidden,
            Some(id) if self.focused == Some(id) => Sight::Focused,
            Some(_) => Sight::Background,
        }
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
        let cpu = self.shown.prefs["renderer"] == "cpu";
        if !crate::renderer::switch(cpu) {
            return Task::none();
        }
        self.main.graph.flow_allowed = !cpu;
        self.reopen_windows()
    }

    fn reopen_windows(&mut self) -> Task<Message> {
        self.save_geometry();
        self.focused = None;
        let hidden = std::mem::take(&mut self.hide_once_open);
        let mut open: Vec<(window::Id, Target)> = self.windows.drain().collect();
        open.retain(|(_, target)| !hidden || *target != Target::Main);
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
        self.hide_once_open = false;
        if let Some(id) = self.main_window() {
            self.backend.set_window_visible(true);
            return window::gain_focus(id);
        }
        let size = self.geometry.size.unwrap_or(Size::new(1280.0, 800.0));
        let position = self.geometry.position.map_or(window::Position::Centered, window::Position::Specific);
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
        self.opening = Some(id);
        self.sizes.insert(id, size);
        self.geometry.size = Some(size);
        self.backend.set_window_visible(true);
        open.discard()
    }

    fn close_main_window(&mut self) -> Task<Message> {
        self.backend.set_window_visible(false);
        match self.main_window() {
            Some(id) if self.opening == Some(id) => {
                self.hide_once_open = true;
                Task::none()
            }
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
                Action::OpenPipewireTiming => {
                    self.screens.cpu_overlay.show_pipewire();
                    tasks.push(self.open_screen(Window::CpuOverlay));
                }
                Action::Close(which) => tasks.push(self.close_screen(which)),
                Action::Toast(text) => self.main.toast(text),
                Action::ReopenWindows => tasks.push(self.reopen_windows()),
                Action::Graph(command) => {
                    let ((), more) = self.with_main(|main, cx| main.graph_command(command, cx));
                    queue.extend(more);
                }
                Action::ConfirmSnapshot => {
                    let ((), more) = self.with_cx(|screens, cx| screens.rule_editor.confirm_snapshot(cx));
                    queue.extend(more);
                }
                Action::Quit => tasks.push(self.quit()),
            }
        }
        Task::batch(tasks)
    }

    fn quit(&mut self) -> Task<Message> {
        if std::mem::replace(&mut self.quitting, true) {
            return Task::none();
        }
        self.save_geometry();
        let ((), _) = self.with_main(|main, cx| main.on_close(cx));
        self.backend.request_quit();
        Task::batch(self.windows.drain().map(|(id, _)| window::close(id)))
    }

    fn hear(&mut self) -> Task<Message> {
        let news = self.backend.news();
        let mut tasks = Vec::new();
        let before = news.shown.map(|shown| std::mem::replace(&mut self.shown, shown));
        let redraw = news.board.is_some() || news.landing.is_some() || news.routes.is_some();
        if let Some(board) = news.board {
            let ((), actions) = self.with_main(|main, cx| main.graph.adopt(*board, cx));
            tasks.push(self.run_actions(actions));
        }
        if let Some(landing) = news.landing {
            let ((), actions) = self.with_main(|main, cx| main.graph.show_landing(landing, cx));
            tasks.push(self.run_actions(actions));
        }
        if let Some(routes) = news.routes {
            self.main.graph.show_routes(routes);
        }
        if let Some(before) = before.filter(|_| self.started) {
            tasks.push(self.follow(&before));
        }
        for item in news.items {
            tasks.push(match item {
                Item::Reply(reply) => reply(self),
                Item::Signal(signal) => self.signal(&signal),
            });
        }
        if redraw {
            let ((), actions) = self.with_main(|main, cx| main.settle(cx));
            tasks.push(self.run_actions(actions));
        }
        Task::batch(tasks)
    }

    fn follow(&mut self, before: &Shown) -> Task<Message> {
        let mut tasks = Vec::new();
        let new_themes = !Arc::ptr_eq(&before.themes, &self.shown.themes);
        if !Arc::ptr_eq(&before.prefs, &self.shown.prefs) {
            tasks.push(self.preferences_changed());
        }
        if new_themes || before.status.desktop_color_scheme != self.shown.status.desktop_color_scheme {
            self.refresh_colors();
        }
        if new_themes || before.shortcuts_status != self.shown.shortcuts_status {
            let ((), _) = self.with_cx(|screens, cx| screens.preferences.follow(cx));
        }
        let ((), actions) = self.with_main(|main, cx| main.follow(before, cx));
        tasks.push(self.run_actions(actions));
        if self.is_open(Window::PluginBrowser) && before.status != self.shown.status {
            tasks.push(self.screen_update(Message::PluginBrowser(plugin_browser::Msg::Tick)));
        }
        Task::batch(tasks)
    }

    fn signal(&mut self, signal: &UiSignal) -> Task<Message> {
        let mut tasks = Vec::new();
        match signal {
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
            UiSignal::MidiLearnStarted { instance_id, port_index } => {
                self.screens.plugin_params.midi_learn_state(*instance_id, *port_index)
            }
            UiSignal::MidiLearnCancelled | UiSignal::MidiMappingAdded(_) => {
                self.screens.plugin_params.clear_midi_learn_state()
            }
            UiSignal::MidiMappingConflict { source_json, existing_label } => {
                self.screens.plugin_params.show_conflict(source_json.clone(), existing_label.clone())
            }
            _ => {}
        }
        let ((), actions) = self.with_main(|main, cx| main.signal(signal, cx));
        tasks.push(self.run_actions(actions));
        tasks.push(self.screens_signal(signal));
        if *signal == UiSignal::SessionChanging {
            self.backend.session_may_change();
        }
        Task::batch(tasks)
    }

    fn follow_watch(&mut self) {
        let visible = self.main_shown() != Sight::Hidden;
        let watch = Watch {
            flow: visible && self.main.graph.flow_wanted(),
            meters: visible && self.main.graph.meters_in_view(),
            parameters: self.is_open(Window::PluginParams),
            usage: self.is_open(Window::CpuOverlay),
            pipewire: self.is_open(Window::CpuOverlay) && self.screens.cpu_overlay.on_pipewire(),
            plugins: self.is_open(Window::PluginManager),
        };
        if watch != self.watch {
            self.watch = watch;
            self.backend.watch(watch);
        }
    }

    fn follow_plans(&mut self) {
        for ask in self.main.graph.take_asks() {
            self.backend.plan(ask);
        }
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
            self.backend.save_window_geometry(text);
        }
    }

    fn cause(&self, message: &Message) -> Cause {
        match message {
            Message::News if self.backend.news_is_live_only() => self.main.live_cause(),
            Message::News if self.backend.news_is_plan_only() => Cause::Mouse,
            Message::News => Cause::Check,
            Message::SaveGeometry => Cause::Timer,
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
        let task = self.handle(message);
        self.follow_watch();
        self.follow_plans();
        task
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::News => self.hear(),
            Message::SaveGeometry => {
                self.flush_geometry();
                Task::none()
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
            return match event {
                window::Event::Opened { .. } => window::close(id),
                _ => Task::none(),
            };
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
            (Target::Main, window::Event::Opened { .. }) => {
                self.opening = None;
                if std::mem::take(&mut self.hide_once_open) {
                    self.close_main_window()
                } else {
                    Task::none()
                }
            }
            (Target::Main, window::Event::CloseRequested) => {
                if self.shown.close_to_tray {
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
        if self.geometry.dirty_at.is_some() {
            subs.push(iced::time::every(SAVE_AFTER).map(|_| Message::SaveGeometry));
        }
        subs.extend(self.screen_subscriptions());
        Subscription::batch(subs)
    }

    pub fn title(&self, id: window::Id) -> String {
        match self.windows.get(&id) {
            Some(Target::Screen(which)) => self.screen_title(*which),
            _ if self.shown.session_name.is_empty() => "ZestBay".into(),
            _ => format!("ZestBay \u{2014} {}", self.shown.session_name),
        }
    }

    pub fn theme(&self, _id: window::Id) -> Theme {
        self.colors.iced_theme()
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        let vcx = Vcx {
            colors: self.colors,
            shown: &self.shown,
            size: self.sizes.get(&id).copied().unwrap_or(Size::new(800.0, 600.0)),
            focused: self.focused == Some(id),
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
pub mod bench;

#[cfg(test)]
mod monkey;

#[cfg(test)]
mod screenshots;

#[cfg(test)]
mod settings_test;

#[cfg(test)]
mod window_test;

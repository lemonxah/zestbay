use std::pin::Pin;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use iced::Task;

use super::board::Board;
use super::desk::{Ctl, Desk};
use super::shown::{self, Facts, Graph, Layout, Rules, Shown, Status};
use super::{Inbox, Item, News, Order, Reply};
use crate::gui::graph::meters::meter_every;
use crate::gui::screen::{Cx, Place};
use crate::gui::screens::{cpu_overlay, plugin_manager};
use crate::ui::controller::{AppController, UiSignal};
use crate::wake;

const FLOW_EVERY: Duration = Duration::from_millis(250);
const USAGE_EVERY: Duration = Duration::from_millis(250);
const GRAPH_EVERY: Duration = Duration::from_millis(1000);
const PLUGINS_EVERY: Duration = Duration::from_millis(500);
const SAVE_TIME: Duration = Duration::from_millis(1000);
const SHORTEST_POLL: u64 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sections(u8);

impl Sections {
    const NONE: Self = Self(0);
    pub const GRAPH: Self = Self(1);
    const CARDS: Self = Self(2);
    pub const RULES: Self = Self(4);
    pub const PRESETS: Self = Self(16);
    const SESSION: Self = Self(32);
    const CANVAS: Self = Self(1 | 4 | 16);
    const ALL: Self = Self(u8::MAX);

    fn add(&mut self, other: Self) {
        self.0 |= other.0;
    }

    fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    fn touched_by(signal: &UiSignal) -> Self {
        match signal {
            UiSignal::GraphChanged | UiSignal::ShowWindowRequested => Self::CANVAS,
            UiSignal::SubgraphsChanged | UiSignal::SubgraphDuplicated(_) => Self::GRAPH,
            UiSignal::RulesChanged => Self::RULES,
            UiSignal::ExtensionsChanged => Self::CARDS,
            UiSignal::SessionChanged => Self::ALL,
            _ => Self::NONE,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Watch {
    pub flow: bool,
    pub meters: bool,
    pub parameters: bool,
    pub usage: bool,
    pub plugins: bool,
    pub pipewire: bool,
}

pub struct Engine {
    controller: AppController,
    inbox: Arc<Inbox>,
    shown: Shown,
    desk: Desk,
    sent: Board,
    stale: Sections,
    moved: bool,
    prefs_text: String,
    subgraphs_text: String,
    devices_text: String,
    items: Vec<Item>,
    watch: Watch,
    flow_at: Option<Instant>,
    levels_at: Option<Instant>,
    levels_every: Duration,
    usage_at: Option<Instant>,
    graph_at: Option<Instant>,
    plugins_at: Option<Instant>,
    plugins_text: String,
    check_now: bool,
    held_since: Option<Instant>,
}

fn put<T: PartialEq>(slot: &mut T, value: T) -> bool {
    let changed = *slot != value;
    if changed {
        *slot = value;
    }
    changed
}

fn put_shared<T: PartialEq>(slot: &mut Arc<T>, value: T) -> bool {
    let changed = **slot != value;
    if changed {
        *slot = Arc::new(value);
    }
    changed
}

fn due(slot: &mut Option<Instant>, wanted: bool, every: Duration, now: Instant) -> bool {
    if !wanted {
        *slot = None;
        return false;
    }
    let due = slot.is_none_or(|at| now >= at);
    if due {
        *slot = Some(now + every);
    }
    due
}

impl Engine {
    pub fn new(mut controller: AppController, inbox: Arc<Inbox>) -> Self {
        let facts = Arc::new(Facts::read(Pin::new(&mut controller)));
        Self {
            controller,
            inbox,
            shown: Shown { facts, ..Shown::default() },
            desk: Desk::default(),
            sent: Board::default(),
            stale: Sections::ALL,
            moved: true,
            prefs_text: String::new(),
            subgraphs_text: String::new(),
            devices_text: String::new(),
            items: Vec::new(),
            watch: Watch::default(),
            flow_at: None,
            levels_at: None,
            levels_every: meter_every(""),
            usage_at: None,
            graph_at: None,
            plugins_at: None,
            plugins_text: String::new(),
            check_now: false,
            held_since: None,
        }
    }

    pub fn ctl(&mut self) -> Pin<&mut AppController> {
        Pin::new(&mut self.controller)
    }

    pub fn desk<R>(&mut self, work: impl FnOnce(&mut Desk, &mut Ctl) -> R) -> R {
        work(&mut self.desk, &mut Pin::new(&mut self.controller))
    }

    pub fn reply(&mut self, reply: Reply) {
        self.items.push(Item::Reply(reply));
    }

    pub fn session(&self) -> u64 {
        self.shown.session
    }

    pub fn watch(&mut self, watch: Watch) {
        crate::pipewire::WATCH_GRAPH.store(watch.pipewire, std::sync::atomic::Ordering::Relaxed);
        self.watch = watch;
    }

    pub fn forget_plugins(&mut self) {
        self.plugins_text.clear();
    }

    pub fn release(&mut self) {
        self.held_since = None;
    }

    pub fn check_now(&mut self) {
        self.check_now = true;
    }

    pub fn reread(&mut self, sections: Sections) {
        self.stale.add(sections);
    }

    pub fn poll_every(&mut self) -> Duration {
        Duration::from_millis((self.ctl().get_poll_interval_ms().max(0) as u64).max(SHORTEST_POLL))
    }

    pub fn run(mut self, orders: &Receiver<Order>) {
        let mut next_check = Instant::now();
        loop {
            self.publish(Instant::now());
            let wait = [Some(next_check), self.flow_at, self.levels_at, self.usage_at, self.graph_at, self.plugins_at, self.desk.next_deadline()].into_iter().flatten().min().unwrap_or(next_check);
            match orders.recv_timeout(wait.saturating_duration_since(Instant::now())) {
                Ok(order) => {
                    self.serve(order);
                    while let Ok(order) = orders.try_recv() {
                        self.serve(order);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let now = Instant::now();
            if now >= next_check {
                next_check = now + self.poll_every();
                if wake::due() {
                    self.check_now = true;
                }
            }
            if std::mem::take(&mut self.check_now) {
                self.check();
            }
        }
    }

    pub fn serve(&mut self, order: Order) {
        order(self);
        self.desk(Desk::save);
        self.moved = true;
    }

    pub fn check(&mut self) {
        if self.held_since.is_some_and(|since| since.elapsed() < SAVE_TIME) {
            self.check_now = true;
            return;
        }
        self.held_since = None;
        self.ctl().poll_events();
        self.moved = true;
        let status = &self.shown.status;
        if self.controller.has_signals() || status.plugins_scanning || status.plugins_rescanning || self.watch.parameters {
            wake::linger();
        }
    }

    pub fn publish(&mut self, now: Instant) {
        if self.desk.next_deadline().is_some_and(|at| now >= at) {
            self.desk(|desk, ctl| desk.tick(now, ctl));
            self.moved = true;
        }
        let live = self.look_at_live_values(now);
        self.look_at_screens(now);
        let mut board = None;
        let mut state = false;
        if std::mem::take(&mut self.moved) {
            let signals = self.controller.take_signals();
            for signal in &signals {
                self.stale.add(Sections::touched_by(signal));
                if let UiSignal::SubgraphDuplicated(placed) = signal {
                    self.desk.put_inserted_places(placed);
                }
            }
            state = self.look_at_state(signals.contains(&UiSignal::SessionChanged));
            if signals.contains(&UiSignal::SessionChanging) {
                self.held_since = Some(now);
            }
            self.items.extend(signals.into_iter().map(Item::Signal));
            let remarks = self.desk(Desk::finish);
            self.items.extend(remarks.into_iter().map(Item::remark));
            board = self.look_at_board();
        }
        let changed = live || state;
        if changed || board.is_some() || !self.items.is_empty() {
            self.inbox.post(News {
                shown: changed.then(|| self.shown.clone()),
                board,
                state,
                items: std::mem::take(&mut self.items),
                ..News::default()
            });
        }
    }

    fn look_at_board(&mut self) -> Option<Box<Board>> {
        if self.desk.board == self.sent {
            return None;
        }
        if !self.desk.board.looks_like(&self.sent) {
            self.desk.board.look += 1;
        }
        self.sent = self.desk.board.clone();
        Some(Box::new(self.sent.clone()))
    }

    fn look_at_live_values(&mut self, now: Instant) -> bool {
        let mut changed = false;
        if due(&mut self.flow_at, self.watch.flow, FLOW_EVERY, now) {
            let flowing = self.ctl().flowing_links();
            changed |= put_shared(&mut self.shown.flowing, flowing);
        }
        if due(&mut self.levels_at, self.watch.meters, self.levels_every, now) {
            changed |= self.shown.levels.put(self.controller.meter_levels(), self.levels_at);
        }
        changed
    }

    fn look_at_screens(&mut self, now: Instant) {
        if due(&mut self.usage_at, self.watch.usage, USAGE_EVERY, now) {
            let usage = cpu_overlay::usage(self.ctl());
            self.tell(move |screen: &mut cpu_overlay::State, cx| screen.show_usage(usage, cx));
        }
        if due(&mut self.graph_at, self.watch.pipewire, GRAPH_EVERY, now) {
            let rows = crate::pipewire::clock::graph_timing();
            self.tell(move |screen: &mut cpu_overlay::State, cx| screen.show_graph(rows, cx));
        }
        if due(&mut self.plugins_at, self.watch.plugins, PLUGINS_EVERY, now) {
            let text = self.ctl().get_active_plugins_json();
            if put(&mut self.plugins_text, text) {
                self.tell(plugin_manager::State::load_plugins);
            }
        }
    }

    fn tell<P: Place>(&mut self, news: impl FnOnce(&mut P, &mut Cx) + Send + 'static) {
        self.reply(Box::new(move |app| {
            P::visit(app, move |place, cx| {
                news(place, cx);
                Task::none()
            })
        }));
    }

    fn look_at_state(&mut self, new_session: bool) -> bool {
        let mut stale = std::mem::replace(&mut self.stale, Sections::NONE);
        let mut ctl = Pin::new(&mut self.controller);
        let shown = &mut self.shown;
        if *ctl.patchbay_enabled() != shown.status.patchbay_enabled {
            stale.add(Sections::RULES);
        }
        let mut changed = new_session;
        if new_session {
            shown.session += 1;
        }
        if put(&mut self.prefs_text, ctl.as_mut().get_preferences_json()) {
            shown.prefs = Arc::new(shown::parse(&self.prefs_text));
            self.desk.apply_prefs(&shown.prefs);
            self.levels_every = meter_every(shown.prefs["meter_speed"].as_str().unwrap_or_default());
            self.levels_at = None;
            changed = true;
        }
        if stale.has(Sections::SESSION) {
            shown.session_name = crate::session::current_name().unwrap_or_default();
            shown.sessions = Arc::new(shown::sessions(ctl.as_mut()));
            shown.viewport = Arc::new(shown::parse(&ctl.as_mut().get_viewport_json()));
            self.desk.open(Layout::read(ctl.as_mut()), shown.session);
            changed = true;
        }
        if put(&mut self.devices_text, ctl.as_mut().get_devices_json()) {
            self.desk.devices_changed(shown::parse(&self.devices_text));
        }
        if stale.has(Sections::CARDS) {
            self.desk.set_cards(ctl.extension_cards());
        }
        if stale.has(Sections::GRAPH) {
            self.desk.refresh(Graph::read(ctl.as_mut()), &mut ctl);
        }
        if stale.has(Sections::RULES) {
            changed |= put_shared(&mut shown.rules, Rules::read(ctl.as_mut()));
        }
        if stale.has(Sections::PRESETS) {
            changed |= put_shared(&mut shown.presets, shown::presets(ctl.as_mut()));
        }
        if put(&mut self.subgraphs_text, ctl.as_mut().get_subgraphs_json()) {
            shown.subgraphs = Arc::new(shown::subgraphs(&self.subgraphs_text));
            changed = true;
        }
        if shown.cpu_history.as_slice() != ctl.cpu_history() {
            shown.cpu_history = Arc::new(ctl.cpu_history().to_vec());
            changed = true;
        }
        changed |= put(&mut shown.close_to_tray, ctl.as_mut().close_to_tray());
        changed |= put(&mut shown.shortcuts_status, ctl.as_mut().volume_shortcuts_status());
        let status = Status::read(&ctl);
        if status.custom_themes_rev != shown.status.custom_themes_rev || stale == Sections::ALL {
            shown.themes = Arc::new(shown::parse(&ctl.get_custom_themes_json()));
            changed = true;
        }
        changed | put(&mut shown.status, status)
    }
}

#[cfg(test)]
impl Engine {
    pub fn controller(&mut self) -> &mut AppController {
        self.moved = true;
        &mut self.controller
    }
}

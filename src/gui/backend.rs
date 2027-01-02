pub mod board;
mod bundles;
pub mod desk;
pub mod engine;
pub mod landing;
pub mod planner;
pub mod routing;
pub mod shown;
mod spread;
#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::pin::Pin;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use iced::Task;

use super::app::{App, Message};
use super::graph::GraphView;
use super::screen::{Cx, Place};
use crate::ui::controller::{AppController, UiSignal};
use board::Board;
use desk::{Ctl, Desk, Remark};
use engine::{Engine, Sections, Watch};
use landing::Landing;
use planner::{Ask, Planner};
use routing::Routes;
use shown::Shown;

pub type Order = Box<dyn FnOnce(&mut Engine) + Send>;
pub type Reply = Box<dyn FnOnce(&mut App) -> Task<Message> + Send>;

pub enum Item {
    Reply(Reply),
    Signal(UiSignal),
}

impl Item {
    fn remark(remark: Remark) -> Self {
        Item::Reply(Box::new(move |app| {
            GraphView::visit(app, move |graph, cx| {
                remark(graph, cx);
                Task::none()
            })
        }))
    }

    fn is_graph_change(&self) -> bool {
        matches!(self, Item::Signal(UiSignal::GraphChanged))
    }
}

#[derive(Default)]
pub struct News {
    pub shown: Option<Shown>,
    pub board: Option<Box<Board>>,
    pub landing: Option<Landing>,
    pub routes: Option<Routes>,
    pub state: bool,
    pub items: Vec<Item>,
}

impl News {
    fn is_planned(&self) -> bool {
        self.landing.is_some() || self.routes.is_some()
    }

    fn is_plan_only(&self) -> bool {
        self.is_planned() && self.shown.is_none() && self.board.is_none() && self.items.is_empty()
    }

    fn is_live_only(&self) -> bool {
        self.shown.is_some() && self.board.is_none() && !self.is_planned() && !self.state && self.items.is_empty()
    }
}

pub struct Inbox {
    waiting: Mutex<News>,
    bell: fn(),
}

impl Inbox {
    fn new(bell: fn()) -> Arc<Self> {
        Arc::new(Self { waiting: Mutex::default(), bell })
    }

    fn post(&self, news: News) {
        {
            let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
            waiting.shown = news.shown.or(waiting.shown.take());
            waiting.board = news.board.or(waiting.board.take());
            waiting.landing = news.landing.or(waiting.landing.take());
            waiting.routes = news.routes.or(waiting.routes.take());
            waiting.state |= news.state;
            waiting.items.extend(news.items);
        }
        (self.bell)();
    }

    fn take(&self) -> News {
        std::mem::take(&mut *self.waiting.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn plan(asks: &Receiver<Ask>, inbox: &Inbox) {
    let mut planner = Planner::default();
    while let Ok(first) = asks.recv() {
        planner.answer(std::iter::once(first).chain(asks.try_iter()), |news| inbox.post(news));
    }
}

fn start_thread(name: &str, work: impl FnOnce() + Send + 'static) {
    let started = std::thread::Builder::new().name(name.into()).spawn(move || {
        let _end = EndWithThisThread;
        work();
    });
    started.unwrap_or_else(|e| panic!("the {name} thread could not start: {e}"));
}

#[cfg(test)]
pub struct Inline {
    pub engine: Engine,
    pub orders: Receiver<Order>,
    asks: Receiver<Ask>,
    planner: Planner,
}

#[cfg(test)]
impl Inline {
    pub fn plan(&mut self, backend: &Backend) {
        self.planner.answer(self.asks.try_iter(), |news| backend.inbox.post(news));
    }
}

pub struct Backend {
    orders: Sender<Order>,
    asks: Sender<Ask>,
    inbox: Arc<Inbox>,
    session: Cell<u64>,
}

struct EndWithThisThread;

impl Drop for EndWithThisThread {
    fn drop(&mut self) {
        if std::thread::panicking() {
            log::error!("The {} thread stopped unexpectedly", std::thread::current().name().unwrap_or("backend"));
            crate::exit_now(101);
        }
    }
}

impl Backend {
    pub fn start(bell: fn()) -> Self {
        let (orders, waiting) = channel::<Order>();
        let inbox = Inbox::new(bell);
        let (wake, news) = (orders.clone(), inbox.clone());
        start_thread("backend", move || {
            let mut controller = AppController::default();
            controller.set_waker(Arc::new(move || {
                let _ = wake.send(Box::new(Engine::check_now));
            }));
            Pin::new(&mut controller).init();
            let mut engine = Engine::new(controller, news);
            engine.reply(Box::new(App::begin));
            engine.run(&waiting);
        });
        let (asks, asked) = channel();
        let answers = inbox.clone();
        start_thread("planner", move || plan(&asked, &answers));
        Self { orders, asks, inbox, session: Cell::new(0) }
    }

    #[cfg(test)]
    pub fn nowhere() -> Self {
        Self { orders: channel().0, asks: channel().0, inbox: Inbox::new(|| {}), session: Cell::new(0) }
    }

    #[cfg(test)]
    pub fn inline(controller: AppController) -> (Self, Inline) {
        let (orders, waiting) = channel();
        let (asks, asked) = channel();
        let inbox = Inbox::new(|| {});
        let engine = Engine::new(controller, inbox.clone());
        let backend = Self { orders, asks, inbox, session: Cell::new(0) };
        (backend, Inline { engine, orders: waiting, asks: asked, planner: Planner::default() })
    }

    pub fn news(&self) -> News {
        let mut news = self.inbox.take();
        let last = news.items.iter().rposition(Item::is_graph_change);
        let mut at = 0;
        news.items.retain(|item| {
            at += 1;
            !item.is_graph_change() || Some(at - 1) == last
        });
        if let Some(shown) = &news.shown {
            self.session.set(shown.session);
        }
        news
    }

    pub fn news_is_plan_only(&self) -> bool {
        self.inbox.waiting.lock().unwrap_or_else(PoisonError::into_inner).is_plan_only()
    }

    pub fn news_is_live_only(&self) -> bool {
        self.inbox.waiting.lock().unwrap_or_else(PoisonError::into_inner).is_live_only()
    }

    #[cfg(test)]
    pub fn is_quiet(&self) -> bool {
        let news = self.inbox.waiting.lock().unwrap();
        news.shown.is_none() && news.board.is_none() && !news.is_planned() && news.items.is_empty()
    }

    pub fn order(&self, order: impl FnOnce(&mut Engine) + Send + 'static) {
        let _ = self.orders.send(Box::new(order));
    }

    pub fn ask<P: Place, R: Send + 'static>(
        &self,
        query: impl FnOnce(Pin<&mut AppController>) -> R + Send + 'static,
        then: impl FnOnce(&mut P, R, &mut Cx) -> Task<P::Msg> + Send + 'static,
    ) {
        self.order(move |engine| {
            let answer = query(engine.ctl());
            engine.reply(Box::new(move |app| P::visit(app, move |place, cx| then(place, answer, cx))));
        });
    }

    fn save(&self, save: impl FnOnce(Pin<&mut AppController>) + Send + 'static) {
        let session = self.session.get();
        self.order(move |engine| {
            if engine.session() == session {
                save(engine.ctl());
            }
        });
    }

    pub fn desk(&self, work: impl FnOnce(&mut Desk, &mut Ctl) + Send + 'static) {
        let session = self.session.get();
        self.order(move |engine| {
            if engine.session() == session {
                engine.desk(work);
            }
        });
    }

    pub fn ask_desk<R: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Desk, &mut Ctl) -> R + Send + 'static,
        then: impl FnOnce(&mut GraphView, R, &mut Cx) + Send + 'static,
    ) {
        self.desk(move |desk, ctl| {
            let answer = work(desk, ctl);
            desk.remark(move |graph, cx| then(graph, answer, cx));
        });
    }

    pub fn plan(&self, ask: Ask) {
        let _ = self.asks.send(ask);
    }

    pub fn show_subgraph(&self, id: String) {
        self.order(move |engine| {
            engine.ctl().set_subgraph_view(id);
            engine.reread(Sections::GRAPH);
        });
    }

    pub fn watch(&self, watch: Watch) {
        self.order(move |engine| engine.watch(watch));
    }

    pub fn plugins_edited(&self) {
        self.order(Engine::forget_plugins);
    }

    pub fn session_may_change(&self) {
        self.order(Engine::release);
    }

    pub fn presets_changed(&self) {
        self.order(|engine| engine.reread(Sections::PRESETS));
    }

    pub fn rules_edited(&self) {
        self.order(|engine| engine.reread(Sections::RULES));
    }

    pub fn open_outside(&self, target: String) {
        self.order(move |_| open_outside(&target));
    }
}

fn open_outside(target: &str) {
    use std::process::{Command, Stdio};
    let opened = Command::new("xdg-open")
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match opened {
        Ok(mut child) => {
            let _ = std::thread::Builder::new().name("xdg-open".into()).spawn(move || child.wait());
        }
        Err(e) => log::warn!("Could not open {target}: {e}"),
    }
}

macro_rules! orders {
    ($way:ident: $($name:ident($($arg:ident: $ty:ty),*);)*) => {
        impl Backend {
            $(
                pub fn $name(&self $(, $arg: $ty)*) {
                    self.$way(move |ctl| {
                        let _ = ctl.$name($($arg),*);
                    });
                }
            )*
        }
    };
}

impl Backend {
    fn tell(&self, order: impl FnOnce(Pin<&mut AppController>) + Send + 'static) {
        self.order(move |engine| order(engine.ctl()));
    }
}

orders! {
    save:
    save_subgraph_view_state(subgraph_id: String, json: String);
    save_viewport(json: String);
}

orders! {
    tell:
    add_rule(source_pattern: String, source_type: String, target_pattern: String, target_type: String, action: String);
    add_virtual_device(name: String, kind: String, channels: u32);
    force_quantum(frames: u32);
    force_rate(rate: u32);
    apply_plugin_preset(node_id: u32, name: String);
    apply_rules();
    backup_rules(name: String);
    cancel_midi_learn();
    change_tempo(bpm: f64, beats_per_bar: i32, beat_unit: i32);
    delete_plugin_preset(node_id: u32, name: String);
    delete_rule_backup(filename: String);
    delete_subgraph(subgraph_id: String);
    delete_subgraph_template(file: String);
    dismiss_midi_conflict();
    follow_graph_tempo(on: bool);
    keep_plugin_off(stable_id: String);
    open_plugin_ui(node_id: u32);
    open_shortcut_settings();
    reassign_midi_mapping();
    refresh_extension_catalog(force: bool);
    remove_key_binding(id: String);
    remove_midi_mapping_for_param(instance_id: u64, port_index: u32);
    remove_plugin_by_stable_id(stable_id: String);
    remove_plugin_path(format: String, path: String);
    remove_rule(rule_id: String);
    remove_virtual_device(id: String);
    rename_plugin(node_id: u32, new_name: String);
    rename_port(port_id: u32, new_name: String);
    request_quit();
    rescan_plugins();
    rescan_plugins_if_stale();
    reset_plugin_params_by_stable_id(stable_id: String);
    reset_xruns();
    restart_pipewire();
    restore_rule_backup(filename: String);
    run_extension_card_item(ext: String, item: String, node_json: String);
    run_extension_node_item(ext: String, item: String, node_json: String);
    save_plugin_preset(node_id: u32, name: String);
    save_subgraph_template(id: String, name: String);
    save_window_geometry(json: String);
    set_default_plugin_preset(node_id: u32, name: String);
    set_hw_volume_hidden(layout_key: String, hidden: bool);
    set_key_binding(instance_id: u64, port_index: u32, action: String, trigger: String);
    set_key_binding_mode(id: String, mode: String);
    set_master_volume(node_id: u32, on: bool);
    set_midi_mapping_mode(instance_id: u64, port_index: u32, mode: String);
    set_node_hw_mute(node_id: u32, mute: bool);
    set_node_hw_volume(node_id: u32, volume: f64);
    set_node_mute(node_id: u32, mute: bool);
    set_node_volume(node_id: u32, volume: f64);
    set_plugin_bypass(node_id: u32, bypassed: bool);
    set_plugin_enabled(node_id: u32, enabled: bool);
    set_plugin_param_by_stable_id(stable_id: String, port_index: u32, value: f32);
    set_plugin_parameter(node_id: u32, port_index: u32, value: f32);
    set_plugin_standard_paths(format: String, enabled: bool);
    set_preference(key: String, value: String);
    set_subgraph_bypass(subgraph_id: String, bypassed: bool);
    set_subgraph_off(subgraph_id: String, off: bool);
    set_tray_icon_color(node_id: u32, color: String);
    set_tray_icon_letter(node_id: u32, letter: String);
    set_tray_icon_style(node_id: u32, style: String);
    set_tray_volume(node_id: u32, on: bool);
    set_volume_ceiling(node_id: u32, value: String);
    set_volume_mute(node_id: u32, mode: String, switch_symbol: String);
    set_volume_param(node_id: u32, port_index: i32, scale: String);
    set_window_visible(visible: bool);
    snapshot_rules();
    start_midi_learn(instance_id: u64, port_index: u32, label: String, mode: String);
    start_new_plugin_preset(node_id: u32);
    start_plugin(stable_id: String);
    tap_tempo();
    toggle_patchbay(enabled: bool);
    toggle_patchbay_exclusive(exclusive: bool);
    toggle_rule(rule_id: String);
    ungroup_subgraph(subgraph_id: String);
    update_subgraph(subgraph_id: String, config_json: String);
    update_virtual_device(id: String, name: String, channels: u32);
}

mod controls;
mod dialogs;
pub mod menus;
mod mixer;
mod tools;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::{mouse_area, operation};
use iced::{Point, Subscription, Task};
use crate::gui::Element;

use super::backend::shown::parse;
use super::graph::types::VolKind;
use super::graph::{ContextRequest, GraphView};
use super::main_window;
use super::screen::{Cx, Vcx};
use super::theme::dim;
use super::widgets::{self, MenuState};

pub use self::dialogs::DialogMsg;
pub use self::menus::Act;
pub use self::mixer::MixerMsg;
pub use self::tools::ToolMsg;

const FIELD_ID: &str = "graph-ui-dialog-field";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hover {
    AutoLayout,
    Hidden,
    Help,
    Mixer,
    MixerClose,
    Strip(u32),
    Mute(u32, VolKind),
}

#[derive(Debug, Clone)]
pub enum Msg {
    Pointer(Point),
    MenuPath(Vec<usize>),
    MenuDismiss,
    MenuPick(Box<Msg>),
    Menu(Act),
    Dialog(DialogMsg),
    Tool(ToolMsg),
    Mixer(MixerMsg),
    Hover(Hover),
    Unhover(Hover),
    FocusPending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuKind {
    Node,
    Port,
    Link,
    Block,
    Canvas,
    Profile,
    Preset,
}

struct OpenMenu {
    kind: MenuKind,
    state: MenuState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Field,
    FieldSelectAll,
}

#[derive(Default)]
pub struct State {
    menu: Option<OpenMenu>,
    dialog: Option<dialogs::Dialog>,
    pointer: Point,
    focus: Option<Focus>,
    hover: HashSet<Hover>,
    extension_items: Vec<menus::ExtensionItem>,
    tray: menus::TrayOptions,
    tray_available: bool,
    mixer_scroll: f32,
    mixer_drag: Option<(u32, VolKind, f32)>,
    wheel_rest: HashMap<(u32, VolKind), f32>,
}

fn focus_task(focus: Focus) -> Task<Msg> {
    match focus {
        Focus::Field => operation::focus(FIELD_ID),
        Focus::FieldSelectAll => Task::batch([operation::focus(FIELD_ID), operation::select_all(FIELD_ID)]),
    }
}

impl State {
    fn clear_mixer_hover(&mut self) {
        self.hover.retain(|h| !matches!(h, Hover::MixerClose | Hover::Strip(_) | Hover::Mute(..)));
        self.mixer_drag = None;
    }

    fn open_menu(&mut self, kind: MenuKind, at: Point, graph: &mut GraphView) {
        self.close_menu(graph);
        self.dialog = None;
        self.pointer = at;
        self.menu = Some(OpenMenu { kind, state: MenuState::at(at) });
    }

    fn close_menu(&mut self, graph: &mut GraphView) {
        if let Some(menu) = self.menu.take()
            && menu.kind == MenuKind::Block
        {
            graph.context_block = None;
            graph.request_paint();
        }
    }

    fn open_dialog(&mut self, dialog: dialogs::Dialog, graph: &mut GraphView) {
        self.close_menu(graph);
        self.dialog = Some(dialog);
    }

    pub fn context(&mut self, request: ContextRequest, graph: &mut GraphView, cx: &mut Cx) {
        match request {
            ContextRequest::Node { at, .. } => {
                cx.ask(
                    |ctl| parse(&ctl.extension_node_menu_json()),
                    |main: &mut main_window::State, items, _| main.ui.extension_items = items,
                );
                self.tray = cx.shown.facts.tray_options.clone();
                self.tray_available = cx.shown.facts.tray_available;
                self.open_menu(MenuKind::Node, at, graph);
            }
            ContextRequest::Port { at, .. } => self.open_menu(MenuKind::Port, at, graph),
            ContextRequest::Link { at, .. } => self.open_menu(MenuKind::Link, at, graph),
            ContextRequest::Block { at } => {
                let block = graph.context_block.take();
                self.open_menu(MenuKind::Block, at, graph);
                graph.context_block = block;
            }
            ContextRequest::Canvas { at } => {
                self.open_menu(MenuKind::Canvas, at, graph);
            }
            ContextRequest::Profile { at, .. } => self.open_menu(MenuKind::Profile, at, graph),
            ContextRequest::Preset { at, .. } => self.open_menu(MenuKind::Preset, at, graph),
            ContextRequest::PresetSave { node_id, selected_name } => {
                self.open_dialog(dialogs::Dialog::preset_save(node_id, selected_name), graph);
                self.focus = Some(Focus::Field);
            }
            ContextRequest::DeleteSelection => self.open_dialog(dialogs::Dialog::DeleteSelection, graph),
            ContextRequest::SubgraphDialog(req) => {
                self.open_dialog(dialogs::Dialog::subgraph(req), graph);
                self.focus = Some(Focus::FieldSelectAll);
            }
            ContextRequest::VdevDialog { vdev_id, name, channels, kind_index } => {
                self.open_dialog(dialogs::Dialog::vdev(vdev_id, name, channels, kind_index), graph);
                self.focus = Some(Focus::FieldSelectAll);
            }
        }
    }

    pub fn update(&mut self, msg: Msg, graph: &mut GraphView, cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::Pointer(p) => self.pointer = p,
            Msg::MenuPath(path) => {
                if let Some(menu) = &mut self.menu {
                    menu.state.path = path;
                }
            }
            Msg::MenuDismiss => self.close_menu(graph),
            Msg::MenuPick(inner) => {
                if !matches!(&*inner, Msg::Menu(act) if act.is_toggle()) {
                    self.close_menu(graph);
                }
                return self.update(*inner, graph, cx);
            }
            Msg::Menu(act) => return menus::apply(self, act, graph, cx),
            Msg::Dialog(m) => return dialogs::update(self, m, graph, cx),
            Msg::Tool(m) => tools::update(self, m, graph, cx),
            Msg::Mixer(m) => mixer::update(self, m, graph, cx),
            Msg::Hover(h) => {
                self.hover.insert(h);
            }
            Msg::Unhover(h) => {
                self.hover.remove(&h);
            }
            Msg::FocusPending => {
                if let Some(f) = self.focus.take() {
                    return focus_task(f);
                }
            }
        }
        Task::none()
    }

    pub fn key(&mut self, key: &Key, _modifiers: Modifiers, graph: &mut GraphView, cx: &mut Cx) -> bool {
        if self.menu.is_some() {
            let action = match self.menu.take() {
                Some(mut menu) => {
                    let entries = menus::entries(self, menu.kind, graph);
                    let action = menu.state.key(key, &entries);
                    self.menu = Some(menu);
                    action
                }
                None => widgets::MenuKey::Consumed,
            };
            match action {
                widgets::MenuKey::Dismiss => self.close_menu(graph),
                widgets::MenuKey::Pick(msg) => {
                    let _ = self.update(Msg::MenuPick(Box::new(msg)), graph, cx);
                    if self.dialog.is_some() && self.focus.is_none() {
                        self.focus = Some(Focus::FieldSelectAll);
                    }
                }
                widgets::MenuKey::Consumed => {}
            }
            return true;
        }
        if self.dialog.is_some() {
            match key {
                Key::Named(Named::Escape) => dialogs::reject(self, graph),
                Key::Named(Named::Enter) => dialogs::enter(self, graph, cx),
                _ => {}
            }
            return true;
        }
        false
    }

    pub fn subscription(&self, _graph: &GraphView) -> Subscription<Msg> {
        if self.focus.is_some() && self.dialog.is_some() {
            iced::time::every(Duration::from_millis(16)).map(|_| Msg::FocusPending)
        } else {
            Subscription::none()
        }
    }

    pub fn over_canvas<'a>(&'a self, graph: &'a GraphView, vcx: &Vcx<'a>) -> Option<Element<'a, Msg>> {
        Some(tools::view(self, graph, vcx))
    }

    pub fn overlay<'a>(&'a self, graph: &'a GraphView, vcx: &Vcx<'a>) -> Option<Element<'a, Msg>> {
        let c = vcx.colors;
        if let Some(menu) = &self.menu {
            let entries = menus::entries(self, menu.kind, graph);
            let layer = widgets::menu_overlay(
                c,
                &entries,
                &menu.state,
                vcx.size,
                dim::MENU_WIDTH,
                Msg::MenuPath,
                Msg::MenuDismiss,
                |m| Msg::MenuPick(Box::new(m)),
            );
            return Some(mouse_area(layer).on_move(Msg::Pointer).into());
        }
        let dialog = self.dialog.as_ref()?;
        let card = dialogs::view(dialog, graph, vcx);
        Some(widgets::modal(c, card, Some(Msg::Dialog(DialogMsg::Reject))))
    }
}

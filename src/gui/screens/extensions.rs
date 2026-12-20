mod model;
mod view;

use std::pin::Pin;

use iced::keyboard::{key, Key, Modifiers};
use iced::{window, Size, Subscription, Task};
use crate::gui::Element;

use crate::gui::screen::{window_settings, Action, Cx, Vcx, Window};
use crate::ui::controller::{AppController, UiSignal};

use model::{Catalog, Ext};

#[derive(Debug, Clone)]
pub enum Msg {
    Page(usize),
    Search(String),
    Reload,
    Install(String),
    Uninstall(String),
    SetEnabled(String, bool),
    Restart(String),
    OpenUrl(String),
    OpenFolder,
}

#[derive(Default)]
pub struct State {
    visible: bool,
    page: usize,
    installed: Vec<Ext>,
    catalog: Catalog,
    action_error: String,
    folder: String,
    query: String,
}

impl State {
    pub fn settings() -> window::Settings {
        window_settings(Size::new(820.0, 640.0), Size::new(560.0, 420.0))
    }

    pub fn title(&self) -> String {
        String::from("Extensions")
    }

    pub fn on_open(&mut self, cx: &mut Cx) -> Task<Msg> {
        self.visible = true;
        self.action_error.clear();
        self.query.clear();
        self.folder = cx.shown.facts.extensions_folder.clone();
        cx.ctl().refresh_extension_catalog(false);
        self.reload(cx);
        cx.ask(|_| (), |state: &mut Self, (), _| state.page = usize::from(state.installed.is_empty()));
        Task::none()
    }

    pub fn on_close(&mut self, _cx: &mut Cx) {
        self.visible = false;
    }

    pub fn update(&mut self, msg: Msg, cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::Page(page) => self.page = page,
            Msg::Search(text) => {
                self.query = text;
                self.load_catalog(cx);
            }
            Msg::Reload => {
                cx.ctl().refresh_extension_catalog(true);
                self.load_catalog(cx);
            }
            Msg::Install(id) => {
                self.act(move |ctl| ctl.install_extension(id), cx);
            }
            Msg::Uninstall(id) => {
                self.act(move |ctl| ctl.uninstall_extension(id), cx);
            }
            Msg::SetEnabled(id, on) => {
                self.act(move |ctl| ctl.set_extension_enabled(id, on), cx);
            }
            Msg::Restart(id) => {
                self.act(move |ctl| ctl.restart_extension(id), cx);
            }
            Msg::OpenUrl(url) => cx.ctl().open_outside(url),
            Msg::OpenFolder => {
                cx.ctl().open_outside(format!("file://{}", self.folder));
            }
        }
        Task::none()
    }

    pub fn signal(&mut self, signal: &UiSignal, cx: &mut Cx) {
        if matches!(signal, UiSignal::ExtensionsChanged) && self.visible {
            self.reload(cx);
        }
    }

    pub fn key(&mut self, key: &Key, _modifiers: Modifiers, cx: &mut Cx) -> Task<Msg> {
        if *key == Key::Named(key::Named::Escape) {
            cx.act(Action::Close(Window::Extensions));
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        Subscription::none()
    }

    pub fn view<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        view::view(self, vcx)
    }

    fn act(&mut self, action: impl FnOnce(Pin<&mut AppController>) -> String + Send + 'static, cx: &mut Cx) {
        cx.ask(action, |state: &mut Self, error, _| state.action_error = error);
        self.reload(cx);
    }

    fn load_installed(&mut self, cx: &mut Cx) {
        cx.ask(
            |ctl| model::parse_installed(&ctl.get_extensions_json()),
            |state: &mut Self, installed, _| state.installed = installed,
        );
    }

    fn load_catalog(&mut self, cx: &mut Cx) {
        let query = self.query.clone();
        cx.ask(
            move |ctl| Catalog::parse(&ctl.extension_catalog_json(query)),
            |state: &mut Self, catalog, _| state.catalog = catalog,
        );
    }

    fn reload(&mut self, cx: &mut Cx) {
        self.load_installed(cx);
        self.load_catalog(cx);
    }
}

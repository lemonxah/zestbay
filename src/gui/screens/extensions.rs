mod model;
mod view;

use std::process::{Command, Stdio};

use iced::keyboard::{key, Key, Modifiers};
use iced::{window, Size, Subscription, Task};
use crate::gui::Element;

use crate::gui::screen::{window_settings, Action, Cx, Vcx, Window};
use crate::ui::controller::UiSignal;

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
        self.folder = cx.ctl().extensions_folder();
        cx.ctl().refresh_extension_catalog(false);
        self.reload(cx);
        self.page = if self.installed.is_empty() { 1 } else { 0 };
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
                self.action_error = cx.ctl().install_extension(id);
                self.reload(cx);
            }
            Msg::Uninstall(id) => {
                self.action_error = cx.ctl().uninstall_extension(id);
                self.reload(cx);
            }
            Msg::SetEnabled(id, on) => {
                self.action_error = cx.ctl().set_extension_enabled(id, on);
                self.reload(cx);
            }
            Msg::Restart(id) => {
                self.action_error = cx.ctl().restart_extension(id);
                self.reload(cx);
            }
            Msg::OpenUrl(url) => open_external(&url),
            Msg::OpenFolder => {
                let folder = cx.ctl().extensions_folder();
                open_external(&format!("file://{folder}"));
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

    fn load_installed(&mut self, cx: &mut Cx) {
        let json = cx.ctl().get_extensions_json();
        self.installed = model::parse_installed(&json);
    }

    fn load_catalog(&mut self, cx: &mut Cx) {
        let json = cx.ctl().extension_catalog_json(self.query.clone());
        self.catalog = Catalog::parse(&json);
    }

    fn reload(&mut self, cx: &mut Cx) {
        self.load_installed(cx);
        self.load_catalog(cx);
    }
}

fn open_external(url: &str) {
    match Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => log::warn!("Could not open {url}: {e}"),
    }
}

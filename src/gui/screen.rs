use std::pin::Pin;
use std::sync::OnceLock;

use iced::{Size, Task, window};

use super::app::{App, Message};
use super::backend::Backend;
use super::backend::shown::Shown;
use super::theme::Colors;
use crate::ui::controller::AppController;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Window {
    PluginBrowser,
    PluginParams,
    Preferences,
    Rules,
    PluginManager,
    Extensions,
    MidiMappings,
    CpuOverlay,
    About,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GraphCommand {
    PluginBrowserCancelled,
    AddPlugin(String),
    InsertTemplate(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Open(Window),
    OpenPluginParams(u32),
    OpenPipewireTiming,
    Close(Window),
    Toast(String),
    ReopenWindows,
    ConfirmSnapshot,
    Graph(GraphCommand),
    Quit,
}

pub struct Cx<'a> {
    pub backend: &'a Backend,
    pub shown: &'a Shown,
    pub colors: Colors,
    pub actions: &'a mut Vec<Action>,
}

impl Cx<'_> {
    pub fn ctl(&self) -> &Backend {
        self.backend
    }

    pub fn ask<P: Place, R: Send + 'static>(
        &self,
        query: impl FnOnce(Pin<&mut AppController>) -> R + Send + 'static,
        then: impl FnOnce(&mut P, R, &mut Cx) + Send + 'static,
    ) {
        self.backend.ask(query, move |place: &mut P, answer, cx| {
            then(place, answer, cx);
            Task::none()
        });
    }

    pub fn act(&mut self, action: Action) {
        self.actions.push(action);
    }

    pub fn toast(&mut self, message: impl Into<String>) {
        self.actions.push(Action::Toast(message.into()));
    }
}

pub trait Place: Sized + 'static {
    type Msg: 'static;

    fn visit(app: &mut App, act: impl FnOnce(&mut Self, &mut Cx) -> Task<Self::Msg>) -> Task<Message>;
}

pub struct Vcx<'a> {
    pub colors: Colors,
    pub shown: &'a Shown,
    pub size: Size,
    pub focused: bool,
}

pub fn window_icon() -> Option<window::Icon> {
    static ICON: OnceLock<Option<window::Icon>> = OnceLock::new();
    ICON.get_or_init(|| window::icon::from_file_data(include_bytes!("../../images/zesticon.png"), None).ok())
        .clone()
}

pub fn window_settings(size: Size, min_size: Size) -> window::Settings {
    window::Settings {
        size,
        min_size: Some(min_size),
        exit_on_close_request: false,
        icon: window_icon(),
        platform_specific: window::settings::PlatformSpecific {
            application_id: "zestbay".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[cfg(test)]
pub fn with_cx<R>(f: impl FnOnce(&mut Cx) -> R) -> R {
    let mut actions = Vec::new();
    f(&mut Cx {
        backend: &Backend::nowhere(),
        shown: &Shown::default(),
        colors: Colors::resolve("zest", true),
        actions: &mut actions,
    })
}

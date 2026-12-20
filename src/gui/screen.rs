use std::pin::Pin;
use std::sync::OnceLock;

use iced::{Size, window};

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
    PluginAdded { display_name: String },
    PluginBrowserCancelled,
    InsertTemplate(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Open(Window),
    OpenPluginParams(u32),
    Close(Window),
    Toast(String),
    PreferencesChanged,
    ReopenWindows,
    PollIntervalChanged(i32),
    RulesEdited,
    ConfirmSnapshot,
    Graph(GraphCommand),
    Quit,
}

pub struct Cx<'a> {
    pub controller: &'a mut AppController,
    pub colors: Colors,
    pub actions: &'a mut Vec<Action>,
}

impl Cx<'_> {
    pub fn ctl(&mut self) -> Pin<&mut AppController> {
        Pin::new(&mut *self.controller)
    }

    pub fn act(&mut self, action: Action) {
        self.actions.push(action);
    }

    pub fn toast(&mut self, message: impl Into<String>) {
        self.actions.push(Action::Toast(message.into()));
    }

    pub fn json<T: serde::de::DeserializeOwned + Default>(text: &str) -> T {
        serde_json::from_str(text).unwrap_or_default()
    }
}

pub struct Vcx<'a> {
    pub colors: Colors,
    pub controller: &'a AppController,
    pub size: Size,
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

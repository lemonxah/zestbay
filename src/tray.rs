use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use ksni::blocking::TrayMethods;

use crate::tray_icon::{COLORS, IconStyle, Look};

mod app_menu;
mod app_tray;
mod ext_menu;
mod scroll;
mod volume_icon;
mod volume_menu;

pub use app_tray::spawn_tray;
pub use scroll::set_reverse_scroll;

use app_tray::*;
use scroll::*;
use volume_icon::*;

#[derive(Clone, PartialEq)]
pub struct PluginEntry {
    pub name: String,
    pub node_id: u32,
    pub has_ui: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TrayAction {
    AddPlugin,
    Rules,
    Preferences,
    ToggleRules,
    ToggleExclusive,
    MasterStep(i32),
    MasterMute,
    NodeStep(String, i32),
    NodeMute(String),
    RemoveFromTray(String),
    IconStyle(String, IconStyle),
    IconColor(String, String),
    IconLetter(String, bool),
    Extension { ext: String, item: String, checked: Option<bool> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct VolumeEntry {
    pub key: String,
    pub name: String,
    pub level: f64,
    pub muted: bool,
    pub db: bool,
    pub db_offset: f64,
    pub look: Look,
}

impl VolumeEntry {
    pub fn level_text(&self) -> String {
        if self.db {
            crate::volume::db_text(self.level, self.db_offset)
        } else {
            format!("{:.0}%", self.level * 100.0)
        }
    }

    fn summary(&self) -> String {
        if self.muted {
            format!("{} \u{2014} muted ({})", self.name, self.level_text())
        } else {
            format!("{} \u{2014} {}", self.name, self.level_text())
        }
    }

    fn pixmaps(&self) -> Vec<ksni::Icon> {
        crate::tray_icon::SIZES
            .iter()
            .map(|&size| ksni::Icon {
                width: size as i32,
                height: size as i32,
                data: crate::tray_icon::argb(&self.look, self.level, self.muted, size),
            })
            .collect()
    }

    pub fn png(&self, size: usize) -> Vec<u8> {
        crate::tray_icon::png(&self.look, self.level, self.muted, size)
    }

    fn preview(&self, look: Look) -> Vec<u8> {
        crate::tray_icon::png(&look, self.level.max(0.75), false, 22)
    }
}

#[derive(Clone)]
pub struct TrayState {
    pub show_requested: Arc<AtomicBool>,
    pub hide_requested: Arc<AtomicBool>,
    pub quit_requested: Arc<AtomicBool>,
    pub window_visible: Arc<AtomicBool>,
    pub plugins: Arc<Mutex<Vec<PluginEntry>>>,
    pub open_plugin_ui: Arc<Mutex<Option<u32>>>,
    pub rules_enabled: Arc<AtomicBool>,
    pub exclusive: Arc<AtomicBool>,
    pub actions: Arc<Mutex<Vec<TrayAction>>>,
    pub master: Arc<Mutex<Option<VolumeEntry>>>,
    extension_menus: Arc<Mutex<Vec<crate::extensions::TrayMenu>>>,
    volume_icons: Arc<Mutex<Option<Sender<Vec<VolumeEntry>>>>>,
    sent_icons: Arc<Mutex<Option<Vec<VolumeEntry>>>>,
    refresher: Arc<Mutex<Option<std::thread::Thread>>>,
}

impl TrayState {
    pub fn new() -> Self {
        Self {
            show_requested: Arc::new(AtomicBool::new(false)),
            hide_requested: Arc::new(AtomicBool::new(false)),
            quit_requested: Arc::new(AtomicBool::new(false)),
            window_visible: Arc::new(AtomicBool::new(true)),
            plugins: Arc::new(Mutex::new(Vec::new())),
            open_plugin_ui: Arc::new(Mutex::new(None)),
            rules_enabled: Arc::new(AtomicBool::new(true)),
            exclusive: Arc::new(AtomicBool::new(true)),
            actions: Arc::new(Mutex::new(Vec::new())),
            master: Arc::new(Mutex::new(None)),
            extension_menus: Arc::new(Mutex::new(Vec::new())),
            volume_icons: Arc::new(Mutex::new(None)),
            sent_icons: Arc::new(Mutex::new(None)),
            refresher: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_master(&self, entry: Option<VolumeEntry>) {
        let changed = {
            let mut master = self.master.lock().unwrap_or_else(|e| e.into_inner());
            if *master != entry {
                *master = entry;
                true
            } else {
                false
            }
        };
        if changed {
            self.refresh();
        }
    }

    pub fn set_extension_menus(&self, menus: Vec<crate::extensions::TrayMenu>) {
        let changed = {
            let mut current = self.extension_menus.lock().unwrap_or_else(|e| e.into_inner());
            if *current != menus {
                *current = menus;
                true
            } else {
                false
            }
        };
        if changed {
            self.refresh();
        }
    }

    pub fn set_volume_icons(&self, entries: Vec<VolumeEntry>) {
        let mut sent = self.sent_icons.lock().unwrap_or_else(|e| e.into_inner());
        if sent.as_ref() == Some(&entries) {
            return;
        }
        let mut slot = self.volume_icons.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            if entries.is_empty() {
                *sent = Some(entries);
                return;
            }
            *slot = spawn_volume_icons(self.clone());
        }
        if let Some(tx) = slot.as_ref() {
            if tx.send(entries.clone()).is_ok() {
                *sent = Some(entries);
            } else {
                *slot = None;
            }
        }
    }

    pub fn refresh(&self) {
        let refresher = self.refresher.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(thread) = refresher.as_ref() {
            thread.unpark();
        }
    }

    pub fn take_actions(&self) -> Vec<TrayAction> {
        std::mem::take(&mut *self.actions.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn push_action(&self, action: TrayAction) {
        log::info!("Tray: {:?}", action);
        self.actions.lock().unwrap_or_else(|e| e.into_inner()).push(action);
        crate::wake::request();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_follow_level() {
        let mut e = VolumeEntry { key: "k".into(), name: "n".into(), level: 0.9, muted: false, db: false, db_offset: 0.0, look: Look::default() };
        let loud = e.pixmaps();
        assert_eq!(loud.len(), 3);
        assert!(loud.iter().all(|i| i.data.len() == (i.width * i.height * 4) as usize));
        e.muted = true;
        assert_ne!(e.pixmaps()[0].data, loud[0].data);
        assert!(e.png(64).starts_with(b"\x89PNG"));
        assert_eq!(tray_id("LV2:My Plugin"), "zestbay_volume_lv2_my_plugin");
    }
}

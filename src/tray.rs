use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use ksni::blocking::TrayMethods;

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
}

#[derive(Clone, Debug, PartialEq)]
pub struct VolumeEntry {
    pub key: String,
    pub name: String,
    pub level: f64,
    pub muted: bool,
    pub db: bool,
    pub db_offset: f64,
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

    pub fn state(&self) -> usize {
        if self.muted || self.level <= 0.0 {
            0
        } else if self.level < 0.34 {
            1
        } else if self.level < 0.67 {
            2
        } else {
            3
        }
    }

    fn pixmaps(&self) -> Vec<ksni::Icon> {
        VOLUME_PIXMAPS[self.state()]
            .iter()
            .map(|&(size, data)| ksni::Icon {
                width: size,
                height: size,
                data: data.to_vec(),
            })
            .collect()
    }

    fn png(&self) -> Vec<u8> {
        VOLUME_PNGS[self.state()].to_vec()
    }
}

macro_rules! volume_pixmaps {
    ($state:literal) => {
        [
            (22, include_bytes!(concat!("../images/zestvol-", $state, "-22.argb")) as &[u8]),
            (32, include_bytes!(concat!("../images/zestvol-", $state, "-32.argb")) as &[u8]),
            (64, include_bytes!(concat!("../images/zestvol-", $state, "-64.argb")) as &[u8]),
        ]
    };
}

const VOLUME_PIXMAPS: [[(i32, &[u8]); 3]; 4] = [
    volume_pixmaps!("muted"),
    volume_pixmaps!("low"),
    volume_pixmaps!("medium"),
    volume_pixmaps!("high"),
];

pub fn volume_png(state: usize) -> &'static [u8] {
    VOLUME_PNGS[state.min(VOLUME_PNGS.len() - 1)]
}

const VOLUME_PNGS: [&[u8]; 4] = [
    include_bytes!("../images/zestvol-muted.png"),
    include_bytes!("../images/zestvol-low.png"),
    include_bytes!("../images/zestvol-medium.png"),
    include_bytes!("../images/zestvol-high.png"),
];

const _: () = {
    let mut s = 0;
    while s < VOLUME_PIXMAPS.len() {
        let mut i = 0;
        while i < VOLUME_PIXMAPS[s].len() {
            let (size, data) = VOLUME_PIXMAPS[s][i];
            assert!(data.len() == (size * size * 4) as usize);
            i += 1;
        }
        s += 1;
    }
};

static REVERSE_SCROLL: AtomicBool = AtomicBool::new(false);

pub fn set_reverse_scroll(reverse: bool) {
    REVERSE_SCROLL.store(reverse, Ordering::Relaxed);
}

fn host_counts_up_as_positive(desktop: &str) -> bool {
    desktop
        .split(':')
        .any(|d| d.eq_ignore_ascii_case("KDE") || d.eq_ignore_ascii_case("LXQt"))
}

fn up_steps(steps: i32) -> i32 {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let up_positive = host_counts_up_as_positive(&desktop) != REVERSE_SCROLL.load(Ordering::Relaxed);
    if up_positive { steps } else { -steps }
}

#[derive(Default)]
struct ScrollSteps {
    rest: i32,
}

impl ScrollSteps {
    fn add(&mut self, delta: i32) -> i32 {
        const NOTCH: i32 = 120;
        const UNIT_LIMIT: i32 = 10;
        if delta == 0 {
            return 0;
        }
        if delta.abs() <= UNIT_LIMIT {
            self.rest = 0;
            return delta.signum();
        }
        if self.rest.signum() * delta.signum() < 0 {
            self.rest = 0;
        }
        self.rest += delta;
        let steps = self.rest / NOTCH;
        self.rest -= steps * NOTCH;
        steps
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
    volume_icons: Arc<Mutex<Option<Sender<Vec<VolumeEntry>>>>>,
    sent_icons: Arc<Mutex<Option<Vec<VolumeEntry>>>>,
    handle: Arc<Mutex<Option<ksni::blocking::Handle<ZestBayTray>>>>,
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
            volume_icons: Arc::new(Mutex::new(None)),
            sent_icons: Arc::new(Mutex::new(None)),
            handle: Arc::new(Mutex::new(None)),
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
        let handle = self.handle.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = handle.as_ref() {
            h.update(|_| {});
        }
    }

    pub fn take_actions(&self) -> Vec<TrayAction> {
        std::mem::take(&mut *self.actions.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn push_action(&self, action: TrayAction) {
        log::info!("Tray: {:?}", action);
        self.actions.lock().unwrap_or_else(|e| e.into_inner()).push(action);
    }
}

const TRAY_PIXMAPS: [(i32, &[u8]); 3] = [
    (22, include_bytes!("../images/zesttray-22.argb")),
    (32, include_bytes!("../images/zesttray-32.argb")),
    (64, include_bytes!("../images/zesttray-64.argb")),
];
const _: () = {
    let mut i = 0;
    while i < TRAY_PIXMAPS.len() {
        let (size, data) = TRAY_PIXMAPS[i];
        assert!(data.len() == (size * size * 4) as usize);
        i += 1;
    }
};

struct ZestBayTray {
    state: TrayState,
    icon_theme_path: String,
    scroll: ScrollSteps,
}

impl ksni::Tray for ZestBayTray {
    fn id(&self) -> String {
        "zestbay".into()
    }

    fn icon_theme_path(&self) -> String {
        self.icon_theme_path.clone()
    }

    fn icon_name(&self) -> String {
        String::new()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        TRAY_PIXMAPS
            .iter()
            .map(|&(size, data)| ksni::Icon {
                width: size,
                height: size,
                data: data.to_vec(),
            })
            .collect()
    }

    fn title(&self) -> String {
        "ZestBay".into()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let master = self.state.master.lock().unwrap_or_else(|e| e.into_inner()).clone();
        ksni::ToolTip {
            title: "ZestBay".into(),
            description: match master {
                Some(m) => format!("Master volume: {}\nScroll to change it, middle-click to mute", m.summary()),
                None => String::new(),
            },
            ..Default::default()
        }
    }

    fn scroll(&mut self, delta: i32, _orientation: ksni::Orientation) {
        let steps = up_steps(self.scroll.add(delta));
        if steps != 0 {
            self.state.push_action(TrayAction::MasterStep(steps));
        }
    }

    fn secondary_activate(&mut self, _x: i32, _y: i32) {
        self.state.push_action(TrayAction::MasterMute);
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let currently_visible = self.state.window_visible.load(Ordering::Acquire);
        log::info!("Tray: activate (left-click), currently_visible={currently_visible}");
        if currently_visible {
            self.state.window_visible.store(false, Ordering::Release);
            self.state.hide_requested.store(true, Ordering::Release);
        } else {
            self.state.window_visible.store(true, Ordering::Release);
            self.state.show_requested.store(true, Ordering::Release);
        }
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;

        fn action(label: &str, icon: &str, a: TrayAction) -> ksni::MenuItem<ZestBayTray> {
            StandardItem {
                label: label.into(),
                icon_name: icon.into(),
                activate: Box::new(move |tray: &mut ZestBayTray| tray.state.push_action(a.clone())),
                ..Default::default()
            }
            .into()
        }

        let visible = self.state.window_visible.load(Ordering::Acquire);
        let rules_on = self.state.rules_enabled.load(Ordering::Acquire);
        let exclusive = self.state.exclusive.load(Ordering::Acquire);
        let mut items: Vec<ksni::MenuItem<Self>> = Vec::new();

        items.push(
            StandardItem {
                label: if visible { "Hide ZestBay" } else { "Show ZestBay" }.into(),
                icon_name: if visible { "window-minimize" } else { "window-restore" }.into(),
                activate: Box::new(|tray: &mut Self| tray.activate(0, 0)),
                ..Default::default()
            }
            .into(),
        );

        let plugins = self
            .state
            .plugins
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let mut plugin_items: Vec<ksni::MenuItem<Self>> = plugins
            .iter()
            .map(|plugin| {
                let node_id = plugin.node_id;
                StandardItem {
                    label: if plugin.has_ui {
                        plugin.name.clone()
                    } else {
                        format!("{} (no UI)", plugin.name)
                    },
                    enabled: plugin.has_ui,
                    activate: Box::new(move |tray: &mut ZestBayTray| {
                        log::info!("Tray: open plugin UI for node_id={}", node_id);
                        if let Ok(mut req) = tray.state.open_plugin_ui.lock() {
                            *req = Some(node_id);
                        }
                    }),
                    ..Default::default()
                }
                .into()
            })
            .collect();
        if plugin_items.is_empty() {
            plugin_items.push(
                StandardItem {
                    label: "No active plugins".into(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        }
        items.push(
            SubMenu {
                label: "Plugin UIs".into(),
                icon_name: "plugins".into(),
                submenu: plugin_items,
                ..Default::default()
            }
            .into(),
        );

        let master = self.state.master.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(m) = master {
            items.push(ksni::MenuItem::Separator);
            items.push(
                StandardItem {
                    label: format!("Master: {}", m.summary()),
                    icon_data: m.png(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
            items.push(
                CheckmarkItem {
                    label: "Mute master volume".into(),
                    checked: m.muted,
                    activate: Box::new(|tray: &mut Self| tray.state.push_action(TrayAction::MasterMute)),
                    ..Default::default()
                }
                .into(),
            );
        }

        items.push(ksni::MenuItem::Separator);
        items.push(action("Add plugin\u{2026}", "list-add", TrayAction::AddPlugin));
        items.push(action("Patchbay rules\u{2026}", "view-filter", TrayAction::Rules));
        items.push(
            CheckmarkItem {
                label: "Rules enabled".into(),
                checked: rules_on,
                activate: Box::new(|tray: &mut Self| tray.state.push_action(TrayAction::ToggleRules)),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            CheckmarkItem {
                label: "Exclusive mode".into(),
                checked: exclusive,
                enabled: rules_on,
                activate: Box::new(|tray: &mut Self| tray.state.push_action(TrayAction::ToggleExclusive)),
                ..Default::default()
            }
            .into(),
        );

        items.push(ksni::MenuItem::Separator);
        items.push(action("Preferences\u{2026}", "configure", TrayAction::Preferences));
        items.push(
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|tray: &mut Self| {
                    log::info!("Tray: Quit menu item clicked");
                    tray.state.quit_requested.store(true, Ordering::Release);
                }),
                ..Default::default()
            }
            .into(),
        );

        items
    }
}

pub fn spawn_tray() -> TrayState {
    let state = TrayState::new();
    let tray_state = state.clone();

    let icon_theme_path = {
        let mut path = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("icons")))
            .unwrap_or_default();
        if !path.exists() {
            path = std::path::PathBuf::from("icons");
        }
        if path.exists() {
            path.to_string_lossy().into_owned()
        } else {
            String::new()
        }
    };

    std::thread::Builder::new()
        .name("zestbay-tray".into())
        .spawn(move || {
            let handle_slot = tray_state.handle.clone();
            let tray = ZestBayTray {
                state: tray_state,
                icon_theme_path,
                scroll: ScrollSteps::default(),
            };
            match tray.spawn() {
                Ok(handle) => {
                    *handle_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
                    loop {
                        std::thread::park();
                    }
                }
                Err(e) => {
                    log::warn!("Failed to create system tray icon: {}", e);
                    log::warn!("The application will still run but won't have a tray icon.");
                }
            }
        })
        .expect("Failed to spawn tray thread");

    state
}

fn tray_id(key: &str) -> String {
    let slug: String = key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    format!("zestbay_volume_{slug}")
}

struct VolumeIcon {
    state: TrayState,
    entry: VolumeEntry,
    scroll: ScrollSteps,
}

impl ksni::Tray for VolumeIcon {
    fn id(&self) -> String {
        tray_id(&self.entry.key)
    }

    fn title(&self) -> String {
        self.entry.name.clone()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::Hardware
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.entry.pixmaps()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.entry.summary(),
            description: "Scroll to change the volume, middle-click to mute".into(),
            icon_pixmap: self.entry.pixmaps(),
            ..Default::default()
        }
    }

    fn scroll(&mut self, delta: i32, _orientation: ksni::Orientation) {
        let steps = up_steps(self.scroll.add(delta));
        if steps != 0 {
            self.state.push_action(TrayAction::NodeStep(self.entry.key.clone(), steps));
        }
    }

    fn secondary_activate(&mut self, _x: i32, _y: i32) {
        self.state.push_action(TrayAction::NodeMute(self.entry.key.clone()));
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.state.push_action(TrayAction::NodeMute(self.entry.key.clone()));
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        vec![
            StandardItem {
                label: self.entry.summary(),
                icon_data: self.entry.png(),
                enabled: false,
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Mute".into(),
                checked: self.entry.muted,
                activate: Box::new(|icon: &mut Self| {
                    icon.state.push_action(TrayAction::NodeMute(icon.entry.key.clone()))
                }),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
            StandardItem {
                label: "Show ZestBay".into(),
                icon_name: "window-restore".into(),
                activate: Box::new(|icon: &mut Self| {
                    icon.state.window_visible.store(true, Ordering::Release);
                    icon.state.show_requested.store(true, Ordering::Release);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Remove from tray".into(),
                icon_name: "list-remove".into(),
                activate: Box::new(|icon: &mut Self| {
                    icon.state.push_action(TrayAction::RemoveFromTray(icon.entry.key.clone()))
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

fn spawn_volume_icons(state: TrayState) -> Option<Sender<Vec<VolumeEntry>>> {
    let (tx, rx) = std::sync::mpsc::channel::<Vec<VolumeEntry>>();
    let spawned = std::thread::Builder::new()
        .name("zestbay-volume-tray".into())
        .spawn(move || run_volume_icons(state, rx));
    match spawned {
        Ok(_) => Some(tx),
        Err(e) => {
            log::warn!("Could not start the volume tray icons: {e}");
            None
        }
    }
}

fn run_volume_icons(state: TrayState, rx: Receiver<Vec<VolumeEntry>>) {
    let mut icons: HashMap<String, ksni::blocking::Handle<VolumeIcon>> = HashMap::new();
    while let Ok(mut entries) = rx.recv() {
        while let Ok(newer) = rx.try_recv() {
            entries = newer;
        }
        icons.retain(|key, handle| {
            let keep = entries.iter().any(|e| &e.key == key) && !handle.is_closed();
            if !keep {
                handle.shutdown().wait();
            }
            keep
        });
        for entry in entries {
            if let Some(handle) = icons.get(&entry.key) {
                handle.update(|icon| {
                    if icon.entry != entry {
                        icon.entry = entry.clone();
                    }
                });
                continue;
            }
            let key = entry.key.clone();
            let icon = VolumeIcon {
                state: state.clone(),
                entry,
                scroll: ScrollSteps::default(),
            };
            match icon.spawn() {
                Ok(handle) => {
                    icons.insert(key, handle);
                }
                Err(e) => log::warn!("Could not add a volume tray icon for {key}: {e}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_steps() {
        let mut s = ScrollSteps::default();
        assert_eq!(s.add(120), 1);
        assert_eq!(s.add(-240), -2);
        assert_eq!(s.add(60), 0);
        assert_eq!(s.add(60), 1);
        assert_eq!(s.add(90), 0);
        assert_eq!(s.add(-30), 0);
        assert_eq!(s.add(-90), -1);
        let mut t = ScrollSteps::default();
        assert_eq!(t.add(1), 1);
        assert_eq!(t.add(-1), -1);
        assert_eq!(t.add(2), 1);
        assert_eq!(t.add(-2), -1);
        assert_eq!(t.add(0), 0);
        assert_eq!(t.add(15), 0);
    }

    #[test]
    fn scroll_direction_follows_the_tray_host() {
        assert!(host_counts_up_as_positive("KDE"));
        assert!(host_counts_up_as_positive("lxqt"));
        assert!(host_counts_up_as_positive("ubuntu:KDE"));
        assert!(!host_counts_up_as_positive("Hyprland"));
        assert!(!host_counts_up_as_positive("ubuntu:GNOME"));
        assert!(!host_counts_up_as_positive(""));
    }

    #[test]
    fn icons_follow_level() {
        let mut e = VolumeEntry { key: "k".into(), name: "n".into(), level: 0.9, muted: false, db: false, db_offset: 0.0 };
        assert_eq!(e.state(), 3);
        e.level = 0.5;
        assert_eq!(e.state(), 2);
        e.level = 0.1;
        assert_eq!(e.state(), 1);
        e.level = 0.0;
        assert_eq!(e.state(), 0);
        e.level = 0.9;
        e.muted = true;
        assert_eq!(e.state(), 0);
        assert_eq!(e.pixmaps().len(), 3);
        assert!(e.png().starts_with(b"\x89PNG"));
        assert_eq!(tray_id("LV2:My Plugin"), "zestbay_volume_lv2_my_plugin");
    }
}

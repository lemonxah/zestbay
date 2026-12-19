use ksni::Tray;
use ksni::menu::*;

use super::*;

fn action(label: &str, icon: &str, a: TrayAction) -> ksni::MenuItem<ZestBayTray> {
    StandardItem {
        label: label.into(),
        icon_name: icon.into(),
        activate: Box::new(move |tray: &mut ZestBayTray| tray.state.push_action(a.clone())),
        ..Default::default()
    }
    .into()
}

impl ZestBayTray {
    pub(super) fn menu_items(&self) -> Vec<ksni::MenuItem<Self>> {
        let visible = self.state.window_visible.load(Ordering::Acquire);
        let rules_on = self.state.rules_enabled.load(Ordering::Acquire);
        let exclusive = self.state.exclusive.load(Ordering::Acquire);
        let mut items: Vec<ksni::MenuItem<Self>> = Vec::new();

        Self::add_window_item(&mut items, visible);
        self.add_plugin_uis(&mut items);
        self.add_master_volume(&mut items);
        Self::add_patchbay_section(&mut items, rules_on, exclusive);
        self.add_extension_section(&mut items);
        Self::add_application_section(&mut items);

        items
    }

    fn add_window_item(items: &mut Vec<ksni::MenuItem<Self>>, visible: bool) {
        items.push(
            StandardItem {
                label: if visible { "Hide ZestBay" } else { "Show ZestBay" }.into(),
                icon_name: if visible { "window-minimize" } else { "window-restore" }.into(),
                activate: Box::new(|tray: &mut Self| tray.activate(0, 0)),
                ..Default::default()
            }
            .into(),
        );
    }

    fn add_plugin_uis(&self, items: &mut Vec<ksni::MenuItem<Self>>) {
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
                        crate::wake::request();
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
    }

    fn add_master_volume(&self, items: &mut Vec<ksni::MenuItem<Self>>) {
        let master = self.state.master.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(m) = master {
            items.push(ksni::MenuItem::Separator);
            items.push(
                StandardItem {
                    label: format!("Master: {}", m.summary()),
                    icon_data: m.png(22),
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
    }

    fn add_patchbay_section(items: &mut Vec<ksni::MenuItem<Self>>, rules_on: bool, exclusive: bool) {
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
    }

    fn add_application_section(items: &mut Vec<ksni::MenuItem<Self>>) {
        items.push(ksni::MenuItem::Separator);
        items.push(action("Preferences\u{2026}", "configure", TrayAction::Preferences));
        items.push(
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|tray: &mut Self| {
                    log::info!("Tray: Quit menu item clicked");
                    tray.state.quit_requested.store(true, Ordering::Release);
                    crate::wake::request();
                }),
                ..Default::default()
            }
            .into(),
        );
    }
}

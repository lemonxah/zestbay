use super::*;

const UI_PREFERENCE: [&str; 4] = [
    LV2_UI_GTK3,
    LV2_UI_X11,
    LV2_UI_EXTERNAL,
    LV2_UI_EXTERNAL_OLD,
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum UiKind {
    Gtk3,
    X11,
    External,
}

pub(super) struct SelectedUi {
    pub(super) uri: String,
    pub(super) type_uri: &'static str,
    pub(super) bundle_path: String,
    pub(super) binary_path: String,
}

impl SelectedUi {
    pub(super) fn kind(&self) -> UiKind {
        match self.type_uri {
            LV2_UI_GTK3 => UiKind::Gtk3,
            LV2_UI_X11 => UiKind::X11,
            _ => UiKind::External,
        }
    }
}

#[derive(Default)]
pub(super) struct UiInstanceAccess {
    pub(super) required: bool,
    pub(super) optional: bool,
}

pub(super) fn ui_instance_access(world: &lilv::World, ui_uri: &str) -> UiInstanceAccess {
    let ui = world.new_uri(ui_uri);
    let _ = world.load_resource(&ui);
    let features = [
        world.new_uri("http://lv2plug.in/ns/ext/instance-access"),
        world.new_uri("http://lv2plug.in/ns/ext/data-access"),
    ];
    let asks = |predicate: &str| {
        let predicate = world.new_uri(predicate);
        features
            .iter()
            .any(|feature| world.ask(Some(&ui), Some(&predicate), Some(feature)))
    };
    UiInstanceAccess {
        required: asks("http://lv2plug.in/ns/lv2core#requiredFeature"),
        optional: asks("http://lv2plug.in/ns/lv2core#optionalFeature"),
    }
}

pub(super) fn bundle_mentions_instance_access(bundle: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(std::path::Path::new(bundle)) else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry.path().extension().is_some_and(|e| e == "ttl")
            && std::fs::read_to_string(entry.path()).is_ok_and(|content| {
                content.contains("instance-access") && content.contains("requiredFeature")
            })
    })
}

pub(super) fn select_ui(world: &lilv::World, plugin: &lilv::plugin::Plugin) -> Option<SelectedUi> {
    let uis = plugin.uis()?;
    let uis: Vec<_> = uis.iter().collect();
    for type_uri in UI_PREFERENCE {
        let class = world.new_uri(type_uri);
        for ui in &uis {
            if !ui.is_a(&class) {
                continue;
            }
            let Some(uri) = ui.uri().as_uri().map(String::from) else {
                continue;
            };
            let Some(bundle_path) = ui.bundle_uri().and_then(|n| n.path().map(|(_, p)| p)) else {
                continue;
            };
            let Some(binary_path) = ui.binary_uri().and_then(|n| n.path().map(|(_, p)| p)) else {
                continue;
            };
            let bundle_path = if bundle_path.ends_with('/') {
                bundle_path
            } else {
                format!("{bundle_path}/")
            };
            return Some(SelectedUi {
                uri,
                type_uri,
                bundle_path,
                binary_path,
            });
        }
    }
    None
}

pub(super) type UiInfo = (String, String, String, String);

pub(super) fn world_with_ui(plugin_uri: &str) -> std::rc::Rc<lilv::World> {
    let mut world = crate::lv2::thread_world();
    let has_ui = |world: &lilv::World| {
        let uri_node = world.new_uri(plugin_uri);
        world
            .plugins()
            .iter()
            .find(|p| p.uri().as_uri() == uri_node.as_uri())
            .is_some_and(|p| select_ui(world, &p).is_some())
    };
    if crate::lv2::world_is_partial() && !has_ui(&world) {
        log::info!("LV2 UI for {} is not in its own bundle; loading all LV2 bundles", plugin_uri);
        world = crate::lv2::reload_thread_world();
    }
    world
}

pub(super) fn find_ui_info(world: &lilv::World, plugin_uri: &str) -> (Option<UiInfo>, String) {
    let uri_node = world.new_uri(plugin_uri);
    let plugin = world.plugins().iter().find(|p| p.uri().as_uri() == uri_node.as_uri());

    let mut ui_info: Option<(String, String, String, String)> = None;
    let mut display_name = plugin_uri.rsplit('/').next().unwrap_or(plugin_uri).to_string();
    if let Some(plugin) = plugin {
        if let Some(name) = plugin.name().as_str() {
            display_name = name.to_string();
        }
        ui_info = select_ui(world, &plugin)
            .map(|ui| (ui.uri, ui.type_uri.to_string(), ui.bundle_path, ui.binary_path));
    }
    (ui_info, display_name)
}

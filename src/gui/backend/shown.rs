use std::collections::{BTreeMap, HashMap, HashSet};
use std::pin::Pin;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::gui::graph::meters::LiveLevels;
use crate::gui::graph::subgraphs::{self, SubgraphInfo};
use crate::gui::graph::types::{BlockedPair, LinkData, NodeData, PortData, PresetInfo};
use crate::gui::graph_ui::menus::TrayOptions;
use crate::gui::main_window::dialogs::SessionInfo;
use crate::gui::theme::CustomTheme;
use crate::ui::controller::AppController;

macro_rules! status {
    ($($name:ident: $ty:ty;)*) => {
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct Status {
            $(pub $name: $ty,)*
        }

        impl Status {
            pub fn read(ctl: &AppController) -> Self {
                Self { $($name: ctl.$name().clone(),)* }
            }
        }
    };
}

status! {
    patchbay_enabled: bool;
    patchbay_exclusive: bool;
    active_plugin_count: i32;
    node_count: i32;
    link_count: i32;
    cpu_usage: String;
    desktop_color_scheme: i32;
    custom_themes_rev: i32;
    plugins_scanning: bool;
    plugin_scan_progress: f64;
    plugins_rescanning: bool;
    plugin_rescan_progress: f64;
    tempo_bpm: f64;
    tempo_beats_per_bar: i32;
    tempo_beat_unit: i32;
    tempo_follow_graph: bool;
    graph_tempo_bpm: f64;
    graph_tempo_beats_per_bar: i32;
    graph_tempo_beat_unit: i32;
    graph_transport: i32;
    clock: crate::pipewire::clock::ClockStatus;
}

#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub version: String,
    pub toolkit: String,
    pub tray_available: bool,
    pub tray_options: TrayOptions,
    pub read_only: bool,
    pub start_hidden: bool,
    pub themes_folder: String,
    pub extensions_folder: String,
    pub geometry: Value,
}

#[derive(Debug, Clone, Default)]
pub struct Graph {
    pub view: String,
    pub nodes: Vec<NodeData>,
    pub links: Vec<LinkData>,
    pub ports: HashMap<u32, Vec<PortData>>,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub places: BTreeMap<String, [f32; 2]>,
    pub default_node: String,
    pub default_midi: String,
    pub hidden: Vec<String>,
    pub docked: BTreeMap<String, String>,
    pub pinned: Vec<String>,
    pub styles: BTreeMap<String, serde_json::Map<String, Value>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rules {
    pub count: usize,
    pub blocked: Vec<BlockedPair>,
}

#[derive(Clone, Default)]
pub struct Shown {
    pub status: Status,
    pub facts: Arc<Facts>,
    pub session: u64,
    pub session_name: String,
    pub sessions: Arc<SessionInfo>,
    pub viewport: Arc<Value>,
    pub subgraphs: Arc<Vec<SubgraphInfo>>,
    pub rules: Arc<Rules>,
    pub presets: Arc<HashMap<u32, PresetInfo>>,
    pub prefs: Arc<Value>,
    pub close_to_tray: bool,
    pub shortcuts_status: String,
    pub themes: Arc<Vec<CustomTheme>>,
    pub cpu_history: Arc<Vec<f64>>,
    pub flowing: Arc<HashSet<u32>>,
    pub levels: Arc<LiveLevels>,
}

pub fn parse<T: DeserializeOwned + Default>(text: &str) -> T {
    serde_json::from_str(text).unwrap_or_default()
}

pub(super) fn parse_list<T: DeserializeOwned>(text: &str) -> Vec<T> {
    parse::<Vec<Value>>(text).into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect()
}

pub fn sessions<T: DeserializeOwned + Default>(ctl: Pin<&mut AppController>) -> T {
    parse(&ctl.get_sessions_json())
}

impl Facts {
    pub fn read(mut ctl: Pin<&mut AppController>) -> Self {
        Self {
            version: ctl.as_mut().get_app_version(),
            toolkit: ctl.as_mut().get_toolkit_version(),
            tray_available: ctl.as_mut().tray_available(),
            tray_options: parse(&ctl.as_mut().tray_icon_options_json()),
            read_only: ctl.as_mut().read_only(),
            start_hidden: ctl.as_mut().start_hidden(),
            themes_folder: ctl.as_mut().themes_folder(),
            extensions_folder: ctl.as_mut().extensions_folder(),
            geometry: parse(&ctl.get_window_geometry_json()),
        }
    }
}

impl Graph {
    pub fn read(mut ctl: Pin<&mut AppController>) -> Self {
        let view = ctl.as_mut().get_subgraph_view();
        let nodes: Vec<NodeData> = parse_list(&ctl.as_mut().get_nodes_json());
        let links = parse_list(&ctl.as_mut().get_links_json());
        let ports = nodes.iter().map(|n| (n.id, parse_list(&ctl.as_mut().get_ports_json(n.id)))).collect();
        Self { view, nodes, links, ports }
    }
}

impl Layout {
    pub fn read(mut ctl: Pin<&mut AppController>) -> Self {
        Self {
            places: parse(&ctl.as_mut().get_layout_json()),
            default_node: ctl.as_mut().get_default_node(),
            default_midi: ctl.as_mut().get_default_midi(),
            hidden: parse(&ctl.as_mut().get_hidden_json()),
            docked: parse(&ctl.as_mut().get_docked_meters_json()),
            pinned: parse(&ctl.as_mut().get_pinned_json()),
            styles: parse(&ctl.get_node_styles_json()),
        }
    }
}

impl Rules {
    pub fn read(mut ctl: Pin<&mut AppController>) -> Self {
        Self {
            count: parse::<Vec<Value>>(&ctl.as_mut().get_rules_json()).len(),
            blocked: parse_list(&ctl.get_blocked_pairs_json()),
        }
    }
}

pub fn subgraphs(text: &str) -> Vec<SubgraphInfo> {
    subgraphs::list(&parse(text))
}

pub fn presets(ctl: Pin<&mut AppController>) -> HashMap<u32, PresetInfo> {
    parse::<BTreeMap<String, PresetInfo>>(&ctl.get_plugin_presets_all_json())
        .into_iter()
        .filter_map(|(id, info)| Some((id.parse().ok()?, info)))
        .collect()
}

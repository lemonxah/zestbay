use std::pin::Pin;

use serde::Deserialize;

use crate::gui::backend::shown::parse;
use super::cards::CardSpot;
use crate::ui::controller::AppController;

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct NodeData {
    pub id: u32,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub media_type: String,
    pub is_virtual: bool,
    pub is_jack: bool,
    pub layout_key: Option<String>,
    pub ready: bool,
    pub vdev_id: Option<String>,
    pub volume: Option<f32>,
    pub muted: Option<bool>,
    pub device_id: Option<u32>,
    pub hw_volume: Option<f32>,
    pub hw_db: Option<f32>,
    pub hw_muted: Option<bool>,
    pub hw_hidden: Option<bool>,
    pub media_name: Option<String>,
    pub plugin_format: Option<String>,
    pub plugin_has_ui: Option<bool>,
    pub meter_channels: Option<u32>,
    pub plugin_bypassed: Option<bool>,
    pub plugin_enabled: Option<bool>,
    pub out_node_id: Option<u32>,
    pub subgraph_bypassed: Option<bool>,
    pub subgraph_off: Option<bool>,
    pub volume_param: Option<String>,
    pub volume_scale: Option<String>,
    pub volume_db_offset: Option<f32>,
    pub volume_key: Option<String>,
    pub tray_volume: Option<bool>,
    pub tray_style: Option<String>,
    pub tray_style_set: Option<bool>,
    pub tray_color_hex: Option<String>,
    pub tray_letter: Option<String>,
    pub master_volume: Option<bool>,
    pub subgraph_id: Option<String>,
    pub subgraph_name: Option<String>,
    pub member_count: Option<u32>,
    pub missing: Option<u32>,
    pub nested_count: Option<u32>,
    pub inputs: Option<u32>,
    pub outputs: Option<u32>,
    pub as_sink: Option<bool>,
    pub as_source: Option<bool>,
    pub bypassed: Option<bool>,
    pub off: Option<bool>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl NodeData {
    pub fn key(&self) -> &str {
        self.layout_key.as_deref().unwrap_or("")
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PortData {
    pub id: u32,
    pub name: String,
    pub sort_name: Option<String>,
    pub direction: String,
    pub node_id: u32,
    pub media_type: String,
}

impl PortData {
    pub fn sort_key(&self) -> &str {
        match self.sort_name.as_deref() {
            Some(s) if !s.is_empty() => s,
            _ => &self.name,
        }
    }

    pub fn media(&self) -> &str {
        if self.media_type.is_empty() { "Unknown" } else { &self.media_type }
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LinkData {
    pub id: u32,
    pub output_node_id: u32,
    pub output_port_id: u32,
    pub input_node_id: u32,
    pub input_port_id: u32,
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LinkSig {
    pub o: u32,
    pub i: u32,
    pub on: u32,
    pub inn: u32,
}

impl LinkSig {
    pub fn of(link: &LinkData) -> Self {
        Self { o: link.output_port_id, i: link.input_port_id, on: link.output_node_id, inn: link.input_node_id }
    }

    pub fn matches(&self, link: Option<&LinkData>) -> bool {
        link.is_some_and(|l| *self == Self::of(l))
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BlockedPair {
    pub source: u32,
    pub target: u32,
    pub rule_id: String,
    pub label: String,
}

impl BlockedPair {
    pub fn key(&self) -> String {
        format!("{}|{}|{}", self.rule_id, self.source, self.target)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BlockGeom {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub mx: f32,
    pub my: f32,
    pub pair: BlockedPair,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct DeviceProfile {
    pub index: i32,
    pub name: String,
    pub description: String,
    pub available: bool,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct AudioDevice {
    pub id: u32,
    pub name: String,
    pub current: Option<i32>,
    pub profiles: Vec<DeviceProfile>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PresetInfo {
    pub name: String,
    pub is_default: bool,
    pub modified: bool,
    pub count: u32,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct PresetList {
    pub presets: Vec<String>,
    pub selected: String,
    #[serde(rename = "default")]
    pub default_name: String,
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct InsertPlan {
    pub remove: Vec<u32>,
    pub add: Vec<(u32, u32)>,
}

impl InsertPlan {
    pub fn read(ctl: Pin<&mut AppController>, link_id: u32, node_id: u32) -> Option<Self> {
        parse(&ctl.insert_on_link_preview_json(link_id, node_id))
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct InsertPreview {
    pub link_id: u32,
    pub node_id: u32,
    pub remove: std::collections::HashSet<u32>,
    pub add: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PortPos {
    pub cx: f32,
    pub cy: f32,
    pub node_id: u32,
    pub z: i64,
    pub label_x0: Option<f32>,
    pub label_x1: f32,
    pub alias: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WireId {
    Link(u32),
    Block(String),
    Drag(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VolKind {
    Pw,
    Hw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Pin,
    Ports,
    Toggle,
    Profile,
    Mute(VolKind),
    Volume(VolKind),
    Preset,
    PresetSave,
    Open,
    OnOff,
    SgBypass,
    Bypass,
    Ui,
    Params,
    Card(CardSpot),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ButtonHit {
    pub button: Button,
    pub node_id: u32,
    pub subgraph_id: String,
    pub enabled: bool,
    pub bypassed: bool,
    pub has_ui: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FooterKey {
    OnOff,
    Bypass,
    Ui,
    Params,
    Open,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FooterButton {
    pub key: FooterKey,
    pub rect: iced::Rectangle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumeRects {
    pub row: iced::Rectangle,
    pub mute: iced::Rectangle,
    pub tag: iced::Point,
    pub track: iced::Rectangle,
    pub hit: iced::Rectangle,
    pub text: iced::Point,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileRects {
    pub row: iced::Rectangle,
    pub b: iced::Rectangle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresetRects {
    pub name: iced::Rectangle,
    pub save: iced::Rectangle,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SortedPorts {
    pub inputs: Vec<PortData>,
    pub outputs: Vec<PortData>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NodeLayout {
    pub inputs: Vec<PortData>,
    pub outputs: Vec<PortData>,
    pub rows: usize,
    pub expandable: bool,
    pub expanded: bool,
    pub hidden_in: usize,
    pub hidden_out: usize,
    pub ports_top: f32,
    pub body_bottom: f32,
    pub height: f32,
}

pub fn in_rect(c: iced::Point, r: iced::Rectangle) -> bool {
    c.x >= r.x && c.x <= r.x + r.width && c.y >= r.y && c.y <= r.y + r.height
}

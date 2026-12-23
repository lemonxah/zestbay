use serde::{Deserialize, Serialize};

use crate::midi::types::{MappingMode, MidiCcMapping, MidiCcSource};

pub type ObjectId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaType {
    Audio,
    Video,
    Midi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NodeType {
    Sink,
    Source,
    StreamOutput,
    StreamInput,
    Duplex,
    Plugin,
}

impl NodeType {
    #[cfg(test)]
    pub fn has_outputs(&self) -> bool {
        matches!(
            self,
            NodeType::Source | NodeType::StreamOutput | NodeType::Duplex | NodeType::Plugin
        )
    }


    pub fn has_inputs(&self) -> bool {
        matches!(
            self,
            NodeType::Sink | NodeType::StreamInput | NodeType::Duplex | NodeType::Plugin
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PortDirection {
    Input,
    Output,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubgraphRole {
    In,
    Out,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubgraphSide {
    Both,
    External,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubgraphTag {
    pub id: String,
    pub role: SubgraphRole,
    pub side: SubgraphSide,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub id: ObjectId,
    pub name: String,
    pub description: String,
    pub media_type: Option<MediaType>,
    pub node_type: Option<NodeType>,
    pub is_virtual: bool,
    pub is_jack: bool,
    pub is_bridge: bool,
    pub ready: bool,
    pub subgraph: Option<SubgraphTag>,
    pub vdev_id: Option<String>,
    pub link_group: Option<String>,
    pub media_name: String,
    pub volume: Option<NodeVolume>,
    pub hw_volume: Option<HwVolume>,
    pub device_id: Option<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceProfile {
    pub index: i32,
    pub name: String,
    pub description: String,
    pub available: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: ObjectId,
    pub name: String,
    pub profiles: Vec<DeviceProfile>,
    pub current: Option<i32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Alignment {
    pub rate: u32,
    pub latency: std::collections::HashMap<ObjectId, u32>,
    pub delay: std::collections::HashMap<ObjectId, u32>,
    pub uneven: std::collections::BTreeMap<ObjectId, u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HwVolume {
    pub level: f32,
    pub db: Option<f32>,
    pub mute: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NodeVolume {
    pub channels: Vec<f32>,
    pub mute: bool,
}

impl NodeVolume {
    pub fn level(&self) -> f32 {
        self.channels
            .iter()
            .copied()
            .fold(0.0f32, f32::max)
            .max(0.0)
            .cbrt()
    }
}

impl Node {
    pub fn is_stream(&self) -> bool {
        matches!(
            self.node_type,
            Some(NodeType::StreamOutput) | Some(NodeType::StreamInput)
        )
    }

    pub fn full_name(&self) -> std::borrow::Cow<'_, str> {
        let name = self.display_name();
        if self.media_name.is_empty() || self.media_name == name {
            std::borrow::Cow::Borrowed(name)
        } else {
            std::borrow::Cow::Owned(format!("{} \u{2014} {}", name, self.media_name))
        }
    }

    pub fn display_name(&self) -> &str {
        if !self.description.is_empty() {
            &self.description
        } else if !self.name.is_empty() {
            &self.name
        } else {
            "Unknown"
        }
    }
}

#[derive(Debug, Clone)]
pub struct Port {
    pub id: ObjectId,
    pub node_id: ObjectId,
    pub name: String,
    pub direction: PortDirection,
    pub media_type: Option<MediaType>,
    pub channel: Option<String>,
    pub physical_index: Option<u32>,
    pub port_group: Option<String>,
    pub port_alias: Option<String>,
}

impl Port {
    pub fn display_name(&self) -> &str {
        if let Some(ref channel) = self.channel {
            channel
        } else if !self.name.is_empty() {
            &self.name
        } else {
            "port"
        }
    }
}

#[derive(Debug, Clone)]
pub struct Link {
    pub id: ObjectId,
    pub output_node_id: ObjectId,
    pub output_port_id: ObjectId,
    pub input_node_id: ObjectId,
    pub input_port_id: ObjectId,
    pub active: bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum PwEvent {
    NodeChanged(Node),
    NodeRemoved(ObjectId),
    PortChanged(Port),
    PortRemoved {
        port_id: ObjectId,
        node_id: ObjectId,
    },
    LinkChanged(Link),
    LinkRemoved(ObjectId),
    Error(String),
    Connected,
    BatchComplete,
    DevicesChanged,
    QuantumLimited {
        device: String,
        frames: u32,
    },
    Clock(super::clock::ClockStatus),
    Plugin(PluginEvent),
}

#[allow(dead_code)]
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PwCommand {
    Connect {
        output_port_id: ObjectId,
        input_port_id: ObjectId,
    },
    Disconnect {
        link_id: ObjectId,
    },
    AddPlugin {
        plugin_uri: String,
        instance_id: u64,
        display_name: String,
        format: String,
        scan_info: Option<crate::plugin::PluginInfo>,
        lv2_state: Vec<crate::lv2::state::StateEntry>,
        plugin_state: Option<Vec<u8>>,
        stable_id: String,
        enabled: bool,
        #[serde(default)]
        hold: bool,
    },
    RemovePlugin {
        instance_id: u64,
    },
    SetPluginParameter {
        instance_id: u64,
        port_index: usize,
        value: f32,
    },
    SetPluginBypass {
        instance_id: u64,
        bypassed: bool,
    },
    SetPluginEnabled {
        instance_id: u64,
        enabled: bool,
    },
    SetPluginHold {
        instance_id: u64,
        hold: bool,
    },
    SetPluginDelays {
        instance_id: u64,
        inputs: Vec<u32>,
        outputs: Vec<u32>,
    },
    RenamePlugin {
        instance_id: u64,
        display_name: String,
    },
    OpenPluginUI {
        instance_id: u64,
    },
    ClosePluginUI {
        instance_id: u64,
    },
    StartMidiLearn {
        instance_id: u64,
        port_index: usize,
        label: String,
        mode: MappingMode,
    },
    CancelMidiLearn,
    AddMidiMapping(MidiCcMapping),
    RemoveMidiMapping(MidiCcSource),
    RemoveMidiMappingsForPlugin {
        instance_id: u64,
    },
    RemoveMidiMappingsForDevice {
        device_name: String,
    },
    ReplaceMidiMappings(Vec<MidiCcMapping>),
    UseLv2Bundle {
        bundle_uri: String,
    },
    ReloadPluginWithState {
        instance_id: u64,
        lv2_state: Vec<crate::lv2::state::StateEntry>,
        params: Vec<(usize, f32)>,
    },
    RequestPluginStates,
    SetOwnedNode {
        key: String,
        spec: Option<OwnedNodeSpec>,
    },
    SetMediaNames {
        enabled: bool,
    },
    ForceQuantum {
        frames: u32,
    },
    ForceRate {
        rate: u32,
    },
    ResetXruns,
    SetNodeVolume {
        node_id: ObjectId,
        volume: f32,
    },
    SetNodeMute {
        node_id: ObjectId,
        mute: bool,
    },
    SetNodeHwVolume {
        node_id: ObjectId,
        volume: f32,
    },
    ResendNodeHwVolume {
        node_id: ObjectId,
    },
    SetNodeHwMute {
        node_id: ObjectId,
        mute: bool,
    },
    SetDeviceProfile {
        device_id: ObjectId,
        index: i32,
    },
    SetTempo(crate::tempo::Tempo),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OwnedNodeSpec {
    Pass(PassSpec),
    Loopback(LoopbackSpec),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassSpec {
    pub node_name: String,
    pub description: String,
    pub channels: Vec<String>,
    pub midi: bool,
    pub props: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopbackSpec {
    pub description: String,
    pub channels: Vec<String>,
    pub capture_props: Vec<(String, String)>,
    pub playback_props: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PluginEvent {
    PluginAdded {
        instance_id: u64,
        pw_node_id: ObjectId,
        display_name: String,
    },
    PluginRemoved {
        instance_id: u64,
    },
    ParameterChanged {
        instance_id: u64,
        port_index: usize,
        value: f32,
    },
    ParametersDescribed {
        instance_id: u64,
        params: Vec<crate::plugin::types::ParameterValue>,
    },
    OutputChanged {
        instance_id: u64,
        output: crate::plugin::types::ParameterValue,
    },
    PluginUiOpened {
        instance_id: u64,
    },
    PluginUiClosed {
        instance_id: u64,
    },
    PluginError {
        instance_id: Option<u64>,
        message: String,
        fatal: bool,
    },
    PluginSkipped {
        instance_id: u64,
    },
    PluginDied {
        instance_id: u64,
        reason: String,
        will_restart: bool,
        #[serde(default)]
        held: bool,
    },
    LatencyChanged {
        instance_id: u64,
        samples: u32,
    },
    CpuSnapshot {
        instance_id: u64,
        snapshot: crate::plugin::cpu_stats::PluginCpuSnapshot,
    },
    SignalChanged {
        instance_id: u64,
        signal: crate::plugin::signal::PluginSignal,
    },
    MidiLearnStarted {
        instance_id: u64,
        port_index: usize,
    },
    MidiLearnCancelled,
    MidiMappingAdded(MidiCcMapping),
    MidiMappingRemoved(MidiCcSource),
    MidiMappingConflict {
        source: MidiCcSource,
        existing_label: String,
    },
    MidiCcReceived {
        device_name: String,
        channel: u8,
        cc: u8,
        message_type: crate::midi::MidiMessageType,
    },
    PluginStateSaved {
        instance_id: u64,
        lv2_state: Vec<crate::lv2::state::StateEntry>,
        blob: Option<Vec<u8>>,
    },
    PluginStatesDone,
    GraphTempo {
        meter: Option<crate::tempo::Meter>,
    },
}

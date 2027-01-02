use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use std::path::PathBuf;

use crate::patchbay::{PatchbayManager, rules};
use crate::pipewire::{
    GraphState, Node, NodeType, PluginEvent, Port, PortDirection, PwCommand, PwEvent,
};
use crate::plugin::PluginManager;
use crate::subgraph::{
    self as sg, NamedLink, PlanEnd, SubgraphDef, VirtualDevice, VirtualDeviceKind,
};
use crate::tray::TrayState;
use crate::ui::subgraphs::{self as sgui, Subgraphs, ViewNodeKind};

use core::pin::Pin;

pub type Waker = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Clone, PartialEq)]
pub enum UiSignal {
    GraphChanged,
    ErrorOccurred(String),
    Notice(String),
    RulesChanged,
    ShowWindowRequested,
    TrayActionRequested(String),
    HideWindowRequested,
    SubgraphsChanged,
    ExtensionsChanged,
    SubgraphDuplicated(String),
    SessionChanging,
    SessionChanged,
    SessionListChanged,
    MidiMappingAdded(String),
    MidiMappingRemoved {
        instance_id: u64,
        port_index: u32,
    },
    MidiLearnStarted {
        instance_id: u64,
        port_index: u32,
    },
    MidiLearnCancelled,
    MidiMappingConflict {
        source_json: String,
        existing_label: String,
    },
    PluginDied {
        stable_id: String,
        name: String,
        reason: String,
        outcome: String,
    },
    PluginParameterChanged {
        instance_id: u64,
        port_index: u32,
        value: f32,
    },
}

#[derive(Default)]
pub struct AppController {
    rust: AppControllerRust,
    signals: Vec<UiSignal>,
    properties_changed: bool,
}

impl AppController {
    pub fn rust(&self) -> &AppControllerRust {
        &self.rust
    }

    pub fn rust_mut(self: Pin<&mut Self>) -> Pin<&mut AppControllerRust> {
        Pin::new(&mut self.get_mut().rust)
    }

    pub fn take_signals(&mut self) -> Vec<UiSignal> {
        std::mem::take(&mut self.signals)
    }

    pub fn has_signals(&self) -> bool {
        !self.signals.is_empty()
    }

    pub fn take_properties_changed(&mut self) -> bool {
        std::mem::take(&mut self.properties_changed)
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.rust.waker = Some(waker);
    }

    fn waker(&self) -> Option<Waker> {
        self.rust.waker.clone()
    }

    fn emit(self: Pin<&mut Self>, signal: UiSignal) {
        self.get_mut().signals.push(signal);
    }

    pub fn graph_changed(self: Pin<&mut Self>) {
        self.emit(UiSignal::GraphChanged);
    }

    pub fn error_occurred(self: Pin<&mut Self>, message: String) {
        self.emit(UiSignal::ErrorOccurred(message));
    }

    pub fn notice(self: Pin<&mut Self>, message: String) {
        self.emit(UiSignal::Notice(message));
    }

    pub fn rules_changed(self: Pin<&mut Self>) {
        self.emit(UiSignal::RulesChanged);
    }

    pub fn show_window_requested(self: Pin<&mut Self>) {
        self.emit(UiSignal::ShowWindowRequested);
    }

    pub fn tray_action_requested(self: Pin<&mut Self>, action: String) {
        self.emit(UiSignal::TrayActionRequested(action));
    }

    pub fn hide_window_requested(self: Pin<&mut Self>) {
        self.emit(UiSignal::HideWindowRequested);
    }

    pub fn subgraphs_changed(self: Pin<&mut Self>) {
        self.emit(UiSignal::SubgraphsChanged);
    }

    pub fn subgraph_duplicated(self: Pin<&mut Self>, placed_json: String) {
        self.emit(UiSignal::SubgraphDuplicated(placed_json));
    }

    pub fn extensions_changed(self: Pin<&mut Self>) {
        self.emit(UiSignal::ExtensionsChanged);
    }

    pub fn session_changing(self: Pin<&mut Self>) {
        self.emit(UiSignal::SessionChanging);
    }

    pub fn session_changed(self: Pin<&mut Self>) {
        self.emit(UiSignal::SessionChanged);
    }

    pub fn session_list_changed(self: Pin<&mut Self>) {
        self.emit(UiSignal::SessionListChanged);
    }

    pub fn midi_mapping_added(self: Pin<&mut Self>, mapping_json: String) {
        self.emit(UiSignal::MidiMappingAdded(mapping_json));
    }

    pub fn midi_mapping_removed(self: Pin<&mut Self>, instance_id: u64, port_index: u32) {
        self.emit(UiSignal::MidiMappingRemoved {
            instance_id,
            port_index,
        });
    }

    pub fn midi_learn_started(self: Pin<&mut Self>, instance_id: u64, port_index: u32) {
        self.emit(UiSignal::MidiLearnStarted {
            instance_id,
            port_index,
        });
    }

    pub fn midi_learn_cancelled(self: Pin<&mut Self>) {
        self.emit(UiSignal::MidiLearnCancelled);
    }

    pub fn midi_mapping_conflict(
        self: Pin<&mut Self>,
        source_json: String,
        existing_label: String,
    ) {
        self.emit(UiSignal::MidiMappingConflict {
            source_json,
            existing_label,
        });
    }

    pub fn plugin_died(
        self: Pin<&mut Self>,
        stable_id: String,
        name: String,
        reason: String,
        outcome: String,
    ) {
        self.emit(UiSignal::PluginDied {
            stable_id,
            name,
            reason,
            outcome,
        });
    }

    pub fn plugin_parameter_changed(
        self: Pin<&mut Self>,
        instance_id: u64,
        port_index: u32,
        value: f32,
    ) {
        self.emit(UiSignal::PluginParameterChanged {
            instance_id,
            port_index,
            value,
        });
    }
}

macro_rules! properties {
    ($($name:ident, $setter:ident: $ty:ty;)*) => {
        impl AppController {
            $(
                pub fn $name(&self) -> &$ty {
                    &self.rust.$name
                }

                pub fn $setter(self: Pin<&mut Self>, value: $ty) {
                    let this = self.get_mut();
                    if this.rust.$name != value {
                        this.rust.$name = value;
                        this.properties_changed = true;
                    }
                }
            )*
        }
    };
}

properties! {
    patchbay_enabled, set_patchbay_enabled: bool;
    patchbay_exclusive, set_patchbay_exclusive: bool;
    active_plugin_count, set_active_plugin_count: i32;
    node_count, set_node_count: i32;
    link_count, set_link_count: i32;
    cpu_usage, set_cpu_usage: String;
    desktop_color_scheme, set_desktop_color_scheme: i32;
    custom_themes_rev, set_custom_themes_rev: i32;
    plugins_scanning, set_plugins_scanning: bool;
    plugin_scan_progress, set_plugin_scan_progress: f64;
    plugins_rescanning, set_plugins_rescanning: bool;
    plugin_rescan_progress, set_plugin_rescan_progress: f64;
    tempo_bpm, set_tempo_bpm: f64;
    tempo_beats_per_bar, set_tempo_beats_per_bar: i32;
    tempo_beat_unit, set_tempo_beat_unit: i32;
    tempo_follow_graph, set_tempo_follow_graph: bool;
    graph_tempo_bpm, set_graph_tempo_bpm: f64;
    graph_tempo_beats_per_bar, set_graph_tempo_beats_per_bar: i32;
    graph_tempo_beat_unit, set_graph_tempo_beat_unit: i32;
    graph_transport, set_graph_transport: i32;
    clock, set_clock: crate::pipewire::clock::ClockStatus;
}

#[derive(Debug, Default)]
struct BridgeSplitState {
    virtual_to_real: HashMap<u32, (u32, String)>,
    real_to_virtual: HashMap<(u32, String), u32>,
    port_to_virtual: HashMap<u32, u32>,
    next_virtual_id: u32,
}

impl BridgeSplitState {
    const VIRTUAL_ID_BASE: u32 = 1_000_000;

    fn new() -> Self {
        Self {
            next_virtual_id: Self::VIRTUAL_ID_BASE,
            ..Default::default()
        }
    }

    fn clear_ports(&mut self) {
        self.port_to_virtual.clear();
    }

    fn get_or_create_virtual_id(&mut self, real_node_id: u32, group: &str) -> u32 {
        let key = (real_node_id, group.to_string());
        if let Some(&vid) = self.real_to_virtual.get(&key) {
            return vid;
        }
        let vid = self.next_virtual_id;
        self.next_virtual_id += 1;
        self.virtual_to_real
            .insert(vid, (real_node_id, group.to_string()));
        self.real_to_virtual.insert(key, vid);
        vid
    }

    fn register_port(&mut self, port_id: u32, virtual_node_id: u32) {
        self.port_to_virtual.insert(port_id, virtual_node_id);
    }

    fn resolve_virtual_node(&self, virtual_id: u32) -> Option<&(u32, String)> {
        self.virtual_to_real.get(&virtual_id)
    }

    fn resolve_port_virtual_node(&self, port_id: u32) -> Option<u32> {
        self.port_to_virtual.get(&port_id).copied()
    }

    fn is_virtual_id(&self, id: u32) -> bool {
        id >= Self::VIRTUAL_ID_BASE
    }
}

pub struct AppControllerRust {
    patchbay_enabled: bool,
    patchbay_exclusive: bool,
    active_plugin_count: i32,
    node_count: i32,
    link_count: i32,
    cpu_usage: String,
    desktop_color_scheme: i32,
    custom_themes_rev: i32,
    themes_stamp: system_checks::ThemesStamp,
    system_checks: Option<system_checks::SystemChecks>,
    plugins_scanning: bool,
    plugin_scan_progress: f64,
    plugins_rescanning: bool,
    plugin_rescan_progress: f64,
    tempo_bpm: f64,
    tempo_beats_per_bar: i32,
    tempo_beat_unit: i32,
    tempo_follow_graph: bool,
    graph_tempo_bpm: f64,
    graph_tempo_beats_per_bar: i32,
    graph_tempo_beat_unit: i32,
    graph_transport: i32,
    clock: crate::pipewire::clock::ClockStatus,
    tempo: crate::tempo::Tempo,
    tap: crate::tempo::TapTempo,
    last_plugin_scan: Option<Instant>,
    plugin_scan_rx: Option<Receiver<crate::plugin::scan::ScanEvent>>,
    rescan_pending: bool,
    pending_plugin_adds: Vec<PwCommand>,
    stashed_events: std::collections::VecDeque<PwEvent>,

    graph: Option<Arc<GraphState>>,
    event_rx: Option<Receiver<PwEvent>>,
    cmd_tx: Option<Sender<PwCommand>>,
    patchbay: Option<PatchbayManager>,
    plugin_manager: Option<PluginManager>,
    last_change_counter: u64,

    next_instance_id: u64,

    cached_nodes: Vec<Node>,

    last_change_time: Option<std::time::Instant>,
    rules_apply_pending: bool,
    rules_loaded: bool,

    params_dirty: bool,
    params_dirty_since: Option<std::time::Instant>,

    presets: crate::presets::PresetStore,
    preset_state_refresh: std::collections::HashMap<u64, (String, String)>,

    restore_instance_ids: std::collections::HashSet<u64>,
    restore_started_at: Option<std::time::Instant>,
    restore_batch_size: usize,
    pending_links: Vec<PendingLink>,
    last_graph_links: Vec<SavedPluginLink>,
    forgotten_link_nodes: std::collections::HashSet<String>,
    docked_meters: std::collections::HashMap<String, String>,
    reconnect_instances: std::collections::HashSet<u64>,
    reconnect_deadline: Option<Instant>,
    links_retry_due: bool,

    links_dirty: bool,
    links_dirty_since: Option<std::time::Instant>,

    last_learned_mapping: Option<crate::midi::MidiCcMapping>,
    pending_conflict_mapping: Option<crate::midi::MidiCcMapping>,

    state_request_sent_at: Option<Instant>,
    last_state_autosave: Instant,
    state_waits: Vec<state_waits::StateWait>,
    plugins_load_failed: bool,

    pw_reconnecting: bool,
    links_suppressed_until: Option<Instant>,
    dormant_midi_mappings: Vec<crate::midi::MidiCcMapping>,

    prefs: Preferences,

    tray_state: Option<TrayState>,

    cpu_history: Vec<f64>,
    flow_answer: Option<flow::Answer>,

    bridge_split: BridgeSplitState,
    subgraphs: Subgraphs,

    midi_mappings: Vec<crate::midi::MidiCcMapping>,
    midi_learn_target: Option<(u64, usize, String, crate::midi::MappingMode)>,
    plugins_frozen: bool,

    osc: Option<crate::osc::OscServer>,
    control: Option<crate::control::ControlServer>,
    extensions: Option<crate::extensions::Extensions>,
    default_node_key: Option<String>,
    default_midi_key: Option<String>,
    window_shown: bool,

    volumes: crate::volume::VolumeConfig,
    volume_pending: HashMap<u32, (Option<f64>, Option<bool>, Instant)>,
    hw_memory: crate::hw_memory::HwMemory,
    hw_memory_dirty_since: Option<Instant>,
    shortcuts: Option<crate::shortcuts::Shortcuts>,
    key_bindings: Vec<crate::key_bindings::KeyBinding>,
    held_keys: HashMap<String, keys::HeldKey>,

    session_swap: Option<SessionSwap>,
    waker: Option<Waker>,
}

struct SessionSwap {
    target: String,
    renames: Option<String>,
    started: Instant,
    saving: bool,
}

impl Default for AppControllerRust {
    fn default() -> Self {
        Self {
            patchbay_enabled: true,
            patchbay_exclusive: true,
            active_plugin_count: 0,
            node_count: 0,
            link_count: 0,
            graph: None,
            event_rx: None,
            cmd_tx: None,
            patchbay: None,
            plugin_manager: None,
            last_change_counter: 0,
            next_instance_id: 1,
            cached_nodes: Vec::new(),
            last_change_time: None,
            rules_apply_pending: false,
            rules_loaded: false,
            params_dirty: false,
            params_dirty_since: None,
            presets: load_presets(),
            preset_state_refresh: std::collections::HashMap::new(),
            restore_instance_ids: std::collections::HashSet::new(),
            restore_started_at: None,
            restore_batch_size: 0,
            pending_links: Vec::new(),
            last_graph_links: Vec::new(),
            forgotten_link_nodes: std::collections::HashSet::new(),
            docked_meters: std::collections::HashMap::new(),
            reconnect_instances: std::collections::HashSet::new(),
            reconnect_deadline: None,
            links_retry_due: false,
            links_dirty: false,
            links_dirty_since: None,
            last_learned_mapping: None,
            pending_conflict_mapping: None,
            state_request_sent_at: None,
            last_state_autosave: Instant::now(),
            state_waits: Vec::new(),
            plugins_load_failed: false,
            pw_reconnecting: false,
            links_suppressed_until: None,
            dormant_midi_mappings: Vec::new(),
            prefs: load_preferences(),
            tray_state: None,
            cpu_usage: String::from("0.0%"),
            desktop_color_scheme: 0,
            custom_themes_rev: 0,
            themes_stamp: Vec::new(),
            system_checks: None,
            plugins_scanning: false,
            plugin_scan_progress: -1.0,
            plugins_rescanning: false,
            plugin_rescan_progress: 0.0,
            tempo_bpm: crate::tempo::DEFAULT_BPM,
            tempo_beats_per_bar: 4,
            tempo_beat_unit: 4,
            tempo_follow_graph: true,
            graph_tempo_bpm: 0.0,
            graph_transport: 0,
            graph_tempo_beats_per_bar: 0,
            graph_tempo_beat_unit: 0,
            clock: Default::default(),
            tempo: crate::tempo::Tempo::default(),
            tap: crate::tempo::TapTempo::default(),
            last_plugin_scan: None,
            plugin_scan_rx: None,
            rescan_pending: false,
            pending_plugin_adds: Vec::new(),
            stashed_events: std::collections::VecDeque::new(),
            cpu_history: vec![0.0; 120],
            flow_answer: None,
            bridge_split: BridgeSplitState::new(),
            subgraphs: Subgraphs::default(),
            midi_mappings: Vec::new(),
            midi_learn_target: None,
            plugins_frozen: false,
            osc: None,
            control: None,
            extensions: None,
            default_node_key: None,
            default_midi_key: None,
            window_shown: true,
            volumes: crate::volume::VolumeConfig::default(),
            volume_pending: HashMap::new(),
            hw_memory: load_hw_memory(),
            hw_memory_dirty_since: None,
            shortcuts: None,
            key_bindings: Vec::new(),
            held_keys: HashMap::new(),
            session_swap: None,
            waker: None,
        }
    }
}

mod clock;
mod config;
mod control;
mod default_midi;
mod events;
mod extensions;
mod flow;
mod graph_model;
mod hw_memory;
mod keys;
mod layout;
mod links;
mod meters;
mod midi;
mod nsm;
mod osc;
mod parameters;
mod patchbay_rules;
mod plugin_paths;
mod plugin_state;
mod plugins;
mod preferences;
mod presets;
mod routing;
mod rule_backups;
mod saved_state;
mod sessions;
mod startup;
mod state_waits;
mod stats;
mod system_checks;
mod tempo;
mod tray;
mod volume;

use config::*;
use graph_model::*;
use hw_memory::*;
use links::*;
use meters::*;
use midi::*;
use patchbay_rules::*;
use plugin_state::*;
use preferences::*;
use presets::*;
use routing::*;
use saved_state::*;
use state_waits::AfterStates;
use stats::*;
pub use preferences::{draws_on_cpu, smooth_edges};
pub use stats::CPU_SAMPLE;

#[cfg(test)]
pub mod demo;
#[cfg(test)]
mod tests;

#[path = "subgraphs_bridge.rs"]
mod subgraphs_bridge;

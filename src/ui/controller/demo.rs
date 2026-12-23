use std::collections::BTreeMap;
use std::path::Path;

use serde_json::json;

use super::*;
use crate::ladspa::builtin;
use crate::midi::{MappingMode, MidiCcMapping, MidiCcSource, MidiCcTarget, MidiMessageType};
use crate::pipewire::{
    DeviceProfile, HwVolume, Link, MediaType, NodeVolume, SubgraphRole, SubgraphSide, SubgraphTag,
};
use crate::plugin::cpu_stats::{PluginCpuSnapshot, global_cpu_tracker};
use crate::plugin::{
    AtomicF32, ParameterValue, PluginCategory, PluginFormat, PluginInfo, PluginInstanceInfo, PluginRunState,
    PortSlot, PortUpdates,
};

pub const DAW_SINK: u32 = 20;
pub const MIXER: u32 = 30;
pub const MIXER_FIRST_INPUT: u32 = 3010;
pub const HEADPHONES: u32 = 41;

const PIANO_URI: &str = "urn:pianoteq9";
const MIXER_URI: &str = "http://lsp-plug.in/plugins/lv2/mixer_x4_stereo";
const GATE_URI: &str = "http://lsp-plug.in/plugins/lv2/gate_mono";
const LOOPBACKS: [(u32, u32); 2] = [(DAW_SINK, 70), (21, 71)];
const CUBE: i32 = 3;

type DeviceRow = (u32, &'static str, &'static [(&'static str, u32)]);
type CatalogRow = (&'static str, &'static str, PluginCategory, &'static str, [usize; 4], PluginFormat, bool);

struct Scene {
    graph: Arc<GraphState>,
    plugins: PluginManager,
}

fn blank(id: u32, name: &str, kind: NodeType) -> Node {
    Node {
        id,
        name: name.into(),
        description: name.into(),
        media_type: Some(MediaType::Audio),
        node_type: Some(kind),
        is_virtual: false,
        is_jack: false,
        is_bridge: false,
        ready: true,
        subgraph: None,
        vdev_id: None,
        link_group: None,
        media_name: String::new(),
        volume: None,
        hw_volume: None,
        device_id: None,
    }
}

fn with_volume(mut node: Node, level: f32) -> Node {
    node.volume = Some(NodeVolume { channels: vec![level.powi(CUBE); 2], mute: false });
    node
}

impl Scene {
    fn port(&self, id: u32, node_id: u32, name: &str, direction: PortDirection, media: MediaType) {
        let channel = name
            .rsplit_once('_')
            .map(|(_, channel)| channel)
            .filter(|channel| matches!(*channel, "FL" | "FR" | "MONO"))
            .map(str::to_string);
        self.graph.insert_port(Port {
            id,
            node_id,
            name: name.into(),
            direction,
            media_type: Some(media),
            channel,
            physical_index: None,
            port_group: None,
            port_alias: None,
        });
    }

    fn audio(&self, id: u32, node_id: u32, name: &str, direction: PortDirection) {
        self.port(id, node_id, name, direction, MediaType::Audio);
    }

    fn stereo_in(&self, node: u32) {
        self.audio(node * 100 + 1, node, "playback_FL", PortDirection::Input);
        self.audio(node * 100 + 2, node, "playback_FR", PortDirection::Input);
    }

    fn stereo_out(&self, node: u32, prefix: &str) {
        self.audio(node * 100 + 3, node, &format!("{prefix}_FL"), PortDirection::Output);
        self.audio(node * 100 + 4, node, &format!("{prefix}_FR"), PortDirection::Output);
    }

    fn plugin(&mut self, id: u32, name: &str, uri: &str, format: PluginFormat, parameters: Vec<ParameterValue>) {
        self.graph.insert_node(blank(id, name, NodeType::Plugin));
        self.plugins.register_instance(PluginInstanceInfo {
            id: id.into(),
            stable_id: format!("s{id}"),
            plugin_uri: uri.into(),
            format,
            scan_info: None,
            display_name: name.into(),
            pw_node_id: Some(id),
            parameters,
            outputs: Vec::new(),
            active: true,
            bypassed: false,
            enabled: true,
            lv2_state: Vec::new(),
            plugin_state: None,
            port_names: if id == MIXER { mixer_port_names() } else { BTreeMap::new() },
            run_state: PluginRunState::Running,
        });
    }

    fn meter(&mut self, id: u32, name: &str, levels: &[f32]) {
        self.plugin(id, name, &builtin::meter_uri(levels.len()), PluginFormat::Ladspa, Vec::new());
        for channel in 0..levels.len() as u32 {
            self.audio(id * 100 + 1 + channel, id, &format!("input_{channel}"), PortDirection::Input);
            self.audio(id * 100 + 11 + channel, id, &format!("output_{channel}"), PortDirection::Output);
        }
        let control_outputs = levels
            .iter()
            .enumerate()
            .map(|(port_index, level)| PortSlot { port_index, value: AtomicF32::new(*level) })
            .collect();
        let updates = PortUpdates {
            control_inputs: Vec::new(),
            control_outputs,
            atom_outputs: Vec::new(),
            atom_inputs: Vec::new(),
        };
        builtin::register(id.into(), Arc::new(updates));
    }

    fn links(&self, pairs: &[(u32, u32)]) {
        for (index, (output, input)) in pairs.iter().enumerate() {
            let (Some(from), Some(to)) = (self.graph.get_port(*output), self.graph.get_port(*input)) else {
                panic!("the demo link {output} -> {input} has no port");
            };
            self.graph.insert_link(Link {
                id: 9000 + index as u32,
                output_node_id: from.node_id,
                output_port_id: *output,
                input_node_id: to.node_id,
                input_port_id: *input,
                active: true,
            });
        }
    }

    fn sources(&self) {
        let mut piano = blank(1, "Roland Digital Piano", NodeType::Source);
        piano.media_type = Some(MediaType::Midi);
        self.graph.insert_node(piano);
        self.port(101, 1, "MIDI 1", PortDirection::Output, MediaType::Midi);

        let mut mic = with_volume(blank(2, "Microphone", NodeType::Source), 1.0);
        mic.is_virtual = true;
        self.graph.insert_node(mic);
        self.audio(201, 2, "capture_MONO", PortDirection::Output);

        self.graph.insert_node(with_volume(blank(3, "Headset Microphone", NodeType::Source), 0.9));
        self.audio(301, 3, "capture_MONO", PortDirection::Output);

        let mut webcam = blank(4, "C270 HD Webcam", NodeType::Source);
        webcam.media_type = Some(MediaType::Video);
        self.graph.insert_node(webcam);
        self.port(401, 4, "capture_1", PortDirection::Output, MediaType::Video);

        let mut firefox = with_volume(blank(12, "Firefox", NodeType::StreamOutput), 0.85);
        firefox.media_name = "Lofi Radio".into();
        self.graph.insert_node(firefox);
        self.stereo_out(12, "output");
        self.graph.insert_node(with_volume(blank(13, "Spotify", NodeType::StreamOutput), 0.7));
        self.stereo_out(13, "output");
    }

    fn virtual_sinks(&self) {
        for (id, out, name, level, out_level) in [
            (DAW_SINK, 70, "Daw Sink", 1.0, 0.75),
            (21, 71, "Media Sink", 0.8, 1.0),
            (22, 72, "Comms Sink", 0.9, 0.82),
        ] {
            let group = LOOPBACKS.contains(&(id, out)).then(|| format!("loopback-{id}"));
            let device = group.is_none().then(|| "vd-1".to_string());
            for (id, kind, level) in [(id, NodeType::Sink, level), (out, NodeType::StreamOutput, out_level)] {
                let mut node = with_volume(blank(id, name, kind), level);
                node.is_virtual = true;
                node.link_group = group.clone();
                node.vdev_id = device.clone();
                self.graph.insert_node(node);
            }
            self.stereo_in(id);
            self.stereo_out(id, "monitor");
        }
    }

    fn outputs(&self) {
        for (id, name, device, level, hardware, db) in [
            (40, "Speakers", 900, 0.6, 0.74, -12.0),
            (HEADPHONES, "Headphones", 901, 0.72, 0.68, -24.0),
        ] {
            let mut node = with_volume(blank(id, name, NodeType::Sink), level);
            node.device_id = Some(device);
            node.hw_volume = Some(HwVolume { level: hardware, db: Some(db), mute: Some(false) });
            self.graph.insert_node(node);
            self.stereo_in(id);
        }
        let devices: [DeviceRow; 2] = [
            (
                900,
                "Built-in Audio",
                &[
                    ("Off", 2),
                    ("Analog Stereo Duplex", 2),
                    ("Analog Stereo Output", 2),
                    ("Digital Stereo (HDMI) Output", 1),
                    ("Pro Audio", 2),
                ],
            ),
            (
                901,
                "USB Headset",
                &[
                    ("Off", 2),
                    ("Analog Stereo Output + Mono Input", 2),
                    ("Analog Stereo Output", 2),
                    ("Pro Audio", 2),
                ],
            ),
        ];
        for (id, name, profiles) in devices {
            self.graph.insert_device(id, name.into());
            for (index, (description, available)) in profiles.iter().enumerate() {
                let profile = DeviceProfile {
                    index: index as i32,
                    name: description.to_lowercase().replace(' ', "-"),
                    description: (*description).into(),
                    available: *available,
                };
                self.graph.set_device_profile(id, index as u32, profile);
            }
            self.graph.set_device_current(id, Some(1));
        }
    }

    fn effects(&mut self) {
        self.plugin(10, "Pianoteq 9", PIANO_URI, PluginFormat::Vst3, Vec::new());
        self.port(1001, 10, "midi_in", PortDirection::Input, MediaType::Midi);
        self.audio(1002, 10, "input_0", PortDirection::Input);
        self.port(1003, 10, "midi_out", PortDirection::Output, MediaType::Midi);
        for channel in 0..16 {
            self.audio(1010 + channel, 10, &format!("output_{channel}"), PortDirection::Output);
        }

        self.plugin(MIXER, "LSP Mixer x4 Stereo", MIXER_URI, PluginFormat::Lv2, mixer_parameters());
        self.port(3001, MIXER, "midi_in", PortDirection::Input, MediaType::Midi);
        self.port(3002, MIXER, "midi_out", PortDirection::Output, MediaType::Midi);
        self.audio(3003, MIXER, "output_0", PortDirection::Output);
        self.audio(3004, MIXER, "output_1", PortDirection::Output);
        for channel in 0..8 {
            self.audio(
                MIXER_FIRST_INPUT + channel,
                MIXER,
                &format!("input_{channel}"),
                PortDirection::Input,
            );
        }

        self.plugin(11, "LSP Gate Mono", GATE_URI, PluginFormat::Lv2, Vec::new());
        self.audio(1101, 11, "input_0", PortDirection::Input);
        self.audio(1102, 11, "output_0", PortDirection::Output);

        self.meter(60, "Meter (2 ch)", &[0.42, 0.37]);
        self.meter(61, "Daw Sink in meter", &[0.62, 0.55]);
        self.meter(62, "Microphone out meter", &[0.2]);
    }

    fn mic_chain(&self) {
        let edge = |id, name: &str, role, side, kind| {
            let mut node = blank(id, name, kind);
            node.subgraph = Some(SubgraphTag { id: "sg-1".into(), role, side });
            self.graph.insert_node(node);
        };
        edge(51, "Mic Chain In", SubgraphRole::In, SubgraphSide::Both, NodeType::Duplex);
        self.audio(5101, 51, "in_MONO", PortDirection::Input);
        self.audio(5102, 51, "out_MONO", PortDirection::Output);
        edge(52, "Mic Chain Out (internal)", SubgraphRole::Out, SubgraphSide::Internal, NodeType::Sink);
        self.stereo_in(52);
        edge(53, "Mic Chain Out", SubgraphRole::Out, SubgraphSide::External, NodeType::Source);
        self.stereo_out(53, "capture");
    }
}

fn mixer_port_names() -> BTreeMap<String, String> {
    ["Daw L", "Daw R", "Media L", "Media R", "Comms L", "Comms R", "Headset", "Spare"]
        .iter()
        .enumerate()
        .map(|(index, name)| (format!("input_{index}"), name.to_string()))
        .collect()
}

fn mixer_parameters() -> Vec<ParameterValue> {
    let rows: [(&str, &str, f32, f32, f32, f32); 7] = [
        ("mono", "Mono output", 0.0, 1.0, 0.0, 0.0),
        ("g_in", "Input gain", 0.0, 10.0, 1.0, 1.25),
        ("bal", "Balance", -1.0, 1.0, 0.0, -0.2),
        ("mute_1", "Mute channel 1", 0.0, 1.0, 0.0, 1.0),
        ("g_1", "Channel 1 gain", 0.0, 10.0, 1.0, 0.8),
        ("pan_1", "Channel 1 pan", -1.0, 1.0, 0.0, 0.3),
        ("g_out", "Output gain", 0.0, 10.0, 1.0, 1.0),
    ];
    rows.iter()
        .enumerate()
        .map(|(port_index, (symbol, name, min, max, default, value))| ParameterValue {
            port_index,
            symbol: (*symbol).into(),
            name: (*name).into(),
            value: *value,
            min: *min,
            max: *max,
            default: *default,
            is_toggle: *min == 0.0 && *max == 1.0,
        })
        .collect()
}

fn catalog() -> Vec<PluginInfo> {
    let rows: [CatalogRow; 8] = [
        (MIXER_URI, "LSP Mixer x4 Stereo", PluginCategory::Mixer, "LSP", [8, 2, 34, 12], PluginFormat::Lv2, true),
        (GATE_URI, "LSP Gate Mono", PluginCategory::Dynamics, "LSP", [1, 1, 39, 8], PluginFormat::Lv2, true),
        (PIANO_URI, "Pianoteq 9", PluginCategory::Instrument, "Modartt", [0, 2, 2, 0], PluginFormat::Vst3, true),
        (
            "urn:vital",
            "Vital",
            PluginCategory::Other("Synth".into()),
            "Matt Tytel",
            [0, 2, 0, 0],
            PluginFormat::Clap,
            true,
        ),
        (
            "urn:surge",
            "Surge XT Effects",
            PluginCategory::Other("Effects".into()),
            "Surge Synth Team",
            [2, 2, 0, 0],
            PluginFormat::Clap,
            true,
        ),
        (
            "urn:dragonfly",
            "Dragonfly Hall Reverb",
            PluginCategory::Reverb,
            "Michael Willis",
            [2, 2, 17, 0],
            PluginFormat::Lv2,
            true,
        ),
        (
            "urn:calfexciter",
            "Calf Exciter",
            PluginCategory::Distortion,
            "Calf Studio Gear",
            [2, 2, 9, 3],
            PluginFormat::Lv2,
            false,
        ),
        (
            "urn:x42eq",
            "x42 Parametric EQ",
            PluginCategory::Equaliser,
            "Robin Gareus",
            [2, 2, 30, 1],
            PluginFormat::Lv2,
            true,
        ),
    ];
    rows.into_iter()
        .map(|(uri, name, category, author, [audio_inputs, audio_outputs, control_inputs, control_outputs], format, has_ui)| {
            PluginInfo {
                uri: uri.into(),
                name: name.into(),
                format,
                category,
                author: Some(author.into()),
                ports: Vec::new(),
                audio_inputs,
                audio_outputs,
                control_inputs,
                control_outputs,
                required_features: Vec::new(),
                compatible: true,
                has_ui,
                library_path: String::new(),
                ladspa_ids: Vec::new(),
            }
        })
        .collect()
}

fn demo_rules() -> Vec<rules::AutoConnectRule> {
    use NodeType::{Plugin, Sink, Source, StreamOutput};
    let left_right = |a: &str, b: &str| {
        ["FL", "FR"].map(|channel| (format!("{a}_{channel}"), format!("{b}_{channel}"))).to_vec()
    };
    let numbered = |outputs: [&str; 2], inputs: [&str; 2]| {
        outputs.iter().zip(inputs).map(|(o, i)| (o.to_string(), i.to_string())).collect::<Vec<_>>()
    };
    let rows = [
        ("Firefox", StreamOutput, "Media Sink", Sink, left_right("output", "playback")),
        ("Spotify", StreamOutput, "Media Sink", Sink, left_right("output", "playback")),
        ("Pianoteq 9", Plugin, "Daw Sink", Sink, numbered(["output_0", "output_1"], ["playback_FL", "playback_FR"])),
        ("Microphone", Source, "LSP Gate Mono", Plugin, vec![("capture_MONO".into(), "input_0".into())]),
        (
            "Daw Sink",
            Sink,
            "LSP Mixer x4 Stereo",
            Plugin,
            numbered(["monitor_FL", "monitor_FR"], ["input_0", "input_1"]),
        ),
        ("LSP Mixer x4 Stereo", Plugin, "Speakers", Sink, Vec::new()),
        ("Headset Microphone", Source, "Comms Sink", Sink, Vec::new()),
        ("Spotify", StreamOutput, "Headphones", Sink, Vec::new()),
    ];
    rows.into_iter()
        .map(|(source, source_kind, target, target_kind, ports)| {
            let mut rule = rules::AutoConnectRule::new(source, Some(source_kind), target, Some(target_kind), None);
            for (output, input) in ports {
                rule.add_port_mapping(output, input);
            }
            rule.enabled = source != "Headset Microphone";
            if target == "Headphones" {
                rule = rule.with_action(rules::RuleAction::Block);
            }
            rule
        })
        .collect()
}

fn preset(parameters: &[ParameterValue], names: BTreeMap<String, String>) -> crate::presets::Preset {
    crate::presets::Preset {
        params: parameters
            .iter()
            .map(|p| crate::presets::PresetParam {
                symbol: p.symbol.clone(),
                port_index: p.port_index,
                value: p.value,
            })
            .collect(),
        lv2_state: Vec::new(),
        port_names: names,
    }
}

fn demo_presets() -> crate::presets::PresetStore {
    let mut store = crate::presets::PresetStore::default();
    let mixer = preset(&mixer_parameters(), mixer_port_names());
    let empty = preset(&[], BTreeMap::new());
    for (stable_id, uri, names, default, content) in [
        ("s10", PIANO_URI, &["Concert Grand", "Studio Close", "Upright"][..], true, &empty),
        ("s30", MIXER_URI, &["Stream mix", "Podcast"][..], true, &mixer),
        ("s11", GATE_URI, &["Voice gate"][..], false, &empty),
    ] {
        let entry = store.plugins.entry(uri.into()).or_default();
        entry.presets = names.iter().map(|name| (name.to_string(), content.clone())).collect();
        entry.default = default.then(|| names[0].to_string());
        store.selected.insert(stable_id.into(), names[0].into());
    }
    store
}

fn save(file: &str, value: &serde_json::Value) {
    let path = config_path(file);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).expect("the demo settings folder can be created");
    }
    std::fs::write(&path, value.to_string()).expect("the demo settings can be written");
}

fn write_settings(home: &Path, look: &Look) {
    for folder in [
        ".lv2",
        ".clap",
        ".vst3",
        ".vst",
        ".ladspa",
        "audio/bitwig/clap",
        "audio/reaper/vst3",
        "audio/yabridge/vst3",
    ] {
        std::fs::create_dir_all(home.join(folder)).expect("the demo plugin folders can be created");
    }
    for name in ["live", "streaming", "studio"] {
        std::fs::create_dir_all(crate::session::sessions_dir().join(name)).expect("the demo sessions can be created");
    }
    crate::session::init(crate::session::Choice::Name("studio".into())).expect("the demo session opens");
    save(
        "preferences.json",
        &json!({
            "theme": if look.dark { "dark" } else { "light" },
            "palette": look.palette,
            "wire_style": look.wires,
            "flow": true,
            "flow_style": "dots",
            "media_names": true,
            "osc_enabled": true,
            "plugin_paths": {
                "clap": { "extra": [home.join("audio/bitwig/clap")] },
                "vst3": { "extra": [home.join("audio/reaper/vst3"), home.join("audio/yabridge/vst3")] },
            },
        }),
    );
    save("window.json", &json!({ "width": 1440, "height": 860 }));
    save("viewport.json", &json!({ "panX": 16, "panY": 8, "zoom": 1 }));
    save(
        "layout.json",
        &json!({
            "Source:Roland Digital Piano": [48, 48], "Source:Microphone": [48, 168],
            "Source:Headset Microphone": [48, 288], "Source:C270 HD Webcam": [48, 408],
            "VST3:Pianoteq 9": [312, 48], "Subgraph:sg-1": [312, 264],
            "StreamOut:Firefox": [312, 408], "StreamOut:Spotify": [312, 552],
            "Sink:Daw Sink": [576, 48], "Sink:Media Sink": [576, 192], "Sink:Comms Sink": [576, 336],
            "LADSPA:Meter (2 ch)": [576, 480], "LADSPA:Daw Sink in meter": [576, 600],
            "LADSPA:Microphone out meter": [576, 648], "LV2:LSP Mixer x4 Stereo": [840, 96],
            "Sink:Speakers": [1104, 120], "Sink:Headphones": [1104, 336],
        }),
    );
    save("pinned.json", &json!(["VST3:Pianoteq 9", "LV2:LSP Mixer x4 Stereo", "Sink:Speakers"]));
    save(
        "hidden.json",
        &json!([
            "LADSPA:Daw Sink in meter", "LADSPA:Microphone out meter",
            "StreamOut:Daw Sink", "StreamOut:Media Sink", "StreamOut:Comms Sink"
        ]),
    );
    save(
        "docked-meters.json",
        &json!({ "LADSPA:Daw Sink in meter": "dest", "LADSPA:Microphone out meter": "source" }),
    );
    save(
        "virtual_devices.json",
        &json!([{ "id": "vd-1", "name": "Comms Sink", "kind": "sink", "channels": 2 }]),
    );
    save(
        "subgraphs.json",
        &json!([{ "id": "sg-1", "name": "Mic Chain", "inputs": 1, "outputs": 2, "asSource": true, "members": ["s11"] }]),
    );
    std::fs::write(config_path("default_node.txt"), "Sink:Speakers").expect("the demo default node can be written");
}

fn report_cpu() {
    for (id, name, percent, avg_us) in [
        (10, "Pianoteq 9", 1.92, 410),
        (30, "LSP Mixer x4 Stereo", 0.09, 12),
        (11, "LSP Gate Mono", 0.03, 4),
        (61, "Daw Sink in meter", 0.02, 2),
        (60, "Meter (2 ch)", 0.01, 1),
        (62, "Microphone out meter", 0.01, 1),
    ] {
        let snapshot = PluginCpuSnapshot {
            avg_ns: avg_us * 1000,
            last_ns: avg_us * 1000 - avg_us * avg_us / 10,
            calls: 100,
            dsp_percent: percent,
            worker_avg_ns: 0,
            worker_percent: 0.0,
            peak_ns: avg_us * 1400,
            peak_percent: percent * 1.4,
            over_budget: 0,
            over_budget_total: 0,
        };
        global_cpu_tracker().set_remote(id, name.into(), snapshot);
    }
}

#[derive(Clone)]
pub struct Look {
    pub dark: bool,
    pub palette: &'static str,
    pub wires: &'static str,
}

pub fn after_restart() -> AppController {
    wait_until_saved();
    let mut controller = AppController::default();
    Pin::new(&mut controller).startup_apply_preferences();
    controller
}

pub fn default_preferences() -> serde_json::Value {
    serde_json::to_value(Preferences::default()).expect("preferences are plain data")
}

pub fn controller(home: &Path, look: &Look) -> AppController {
    write_settings(home, look);
    let mut scene = Scene { graph: GraphState::new(), plugins: PluginManager::new() };
    scene.plugins.set_available_plugins(catalog());
    scene.sources();
    scene.virtual_sinks();
    scene.outputs();
    scene.effects();
    scene.mic_chain();
    scene.links(&[
        (101, 1001), (1010, 6101), (1011, 6102), (6111, 2001), (6112, 2002), (1203, 2101), (1204, 2102),
        (1303, 6001), (1304, 6002), (6011, 2101), (6012, 2102), (201, 6201), (6211, 5101), (5303, 2201),
        (5304, 2202), (2003, 3010), (2004, 3011), (2103, 3012), (2104, 3013), (2203, 3014), (2204, 3015),
        (3003, 4001), (3004, 4002), (301, 3016), (5102, 1101), (1102, 5201), (1102, 5202),
    ]);
    report_cpu();

    let mut controller = AppController::default();
    let mut this = Pin::new(&mut controller);
    this.as_mut().startup_apply_preferences();
    let mut patchbay = this.as_mut().startup_new_patchbay(&scene.graph);
    patchbay.set_rules(demo_rules());
    {
        let mut state = this.as_mut().rust_mut();
        state.graph = Some(scene.graph);
        state.plugin_manager = Some(scene.plugins);
        state.patchbay = Some(patchbay);
        state.presets = demo_presets();
        state.cpu_history = (0..600)
            .map(|i| i as f64)
            .map(|i| 1.1 + (i / 7.0).sin() * 0.35 + (i / 2.3).sin() * 0.12)
            .collect();
        state.midi_mappings = vec![MidiCcMapping {
            source: MidiCcSource {
                device_name: "APC MINI".into(),
                channel: Some(0),
                cc: 48,
                message_type: MidiMessageType::Cc,
            },
            target: MidiCcTarget { instance_id: MIXER.into(), port_index: 1 },
            mode: MappingMode::Continuous,
            label: "Input gain".into(),
        }];
    }
    this.as_mut().load_subgraphs();
    this.as_mut().set_cpu_usage("1.4%".into());
    this.as_mut().set_clock(crate::pipewire::clock::ClockStatus {
        drivers: vec![crate::pipewire::clock::DriverClock {
            id: 40,
            name: "Scarlett 2i2 USB".into(),
            quantum: 256,
            rate: 48000,
            followers: 6,
        }],
        watching: true,
        rate: Some(48000),
        quantum: Some(1024),
        min_quantum: Some(32),
        max_quantum: Some(2048),
        allowed_rates: vec![48000],
        ..Default::default()
    });
    this.as_mut().refresh_cache();
    controller
}

const CHURN_IDS: std::ops::Range<u32> = 200..260;
const CHURN_NAMES: [&str; 5] = ["Gate", "Firefox", "LSP Compressor Stereo With A Very Long Name Indeed", "\u{65e5}\u{672c}\u{8a9e} \u{1f3b5}", "x"];

pub fn churn(controller: &mut AppController, roll: &mut dyn FnMut(u32) -> u32) {
    let mut this = Pin::new(controller);
    let Some(graph) = this.rust().graph.clone() else {
        return;
    };
    let id = CHURN_IDS.start + roll(CHURN_IDS.len() as u32);
    let waiting: Vec<u64> = this
        .rust()
        .plugin_manager
        .iter()
        .flat_map(|m| m.active_instances().values())
        .filter(|i| i.pw_node_id.is_none())
        .map(|i| i.id)
        .collect();
    match roll(8) {
        0 | 1 if graph.get_node(id).is_none() => {
            let waiting = waiting.get(roll(8) as usize).copied();
            let name = match (waiting, this.as_mut().rust_mut().plugin_manager.as_mut()) {
                (Some(instance), Some(plugins)) => {
                    plugins.set_instance_pw_node_id(instance, id);
                    plugins.get_instance(instance).map(|i| i.display_name.clone())
                }
                _ => None,
            };
            let kind = match &name {
                Some(_) => NodeType::Plugin,
                None => [NodeType::StreamOutput, NodeType::Sink, NodeType::Source, NodeType::Duplex][roll(4) as usize],
            };
            let name = name.unwrap_or_else(|| CHURN_NAMES[roll(CHURN_NAMES.len() as u32) as usize].into());
            graph.insert_node(with_volume(blank(id, &name, kind), roll(100) as f32 / 100.0));
        }
        2 if graph.get_node(id).is_some() => {
            for (offset, direction, prefix) in [(0, PortDirection::Input, "input"), (40, PortDirection::Output, "output")] {
                for channel in 0..roll(12) {
                    graph.insert_port(Port {
                        id: id * 100 + offset + channel,
                        node_id: id,
                        name: format!("{prefix}_{channel}"),
                        direction,
                        media_type: Some([MediaType::Audio, MediaType::Audio, MediaType::Midi][roll(3) as usize]),
                        channel: None,
                        physical_index: None,
                        port_group: None,
                        port_alias: None,
                    });
                }
            }
        }
        3 => {
            let instance = this.rust().plugin_manager.iter().flat_map(|m| m.active_instances().values()).find(|i| i.pw_node_id == Some(id));
            let instance = instance.map(|i| i.id).or_else(|| waiting.get(roll(20) as usize).copied());
            if let (Some(instance), Some(plugins)) = (instance, this.as_mut().rust_mut().plugin_manager.as_mut()) {
                plugins.remove_instance(instance);
            }
            graph.cleanup_node(id);
            graph.remove_node(id);
        }
        4 | 5 => {
            let nodes = graph.get_all_nodes();
            let (from, to) = (nodes[roll(nodes.len() as u32) as usize].id, nodes[roll(nodes.len() as u32) as usize].id);
            let (outputs, inputs) = (graph.get_output_ports(from), graph.get_input_ports(to));
            if !outputs.is_empty() && !inputs.is_empty() {
                let output = &outputs[roll(outputs.len() as u32) as usize];
                let input = &inputs[roll(inputs.len() as u32) as usize];
                graph.insert_link(Link {
                    id: 20_000 + roll(150),
                    output_node_id: from,
                    output_port_id: output.id,
                    input_node_id: to,
                    input_port_id: input.id,
                    active: roll(4) > 0,
                });
            }
        }
        6 => {
            graph.remove_link(20_000 + roll(150));
        }
        _ => graph.set_node_running(id, roll(2) == 0),
    }
    this.as_mut().refresh_cache();
}

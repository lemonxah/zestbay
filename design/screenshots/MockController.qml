import QtQuick

QtObject {
    id: mock
    readonly property bool light: Qt.application.arguments.indexOf("light") >= 0
    readonly property string palette: "zest"
    readonly property string wireStyle: "bezier"

    property bool patchbay_hide_unnamed: true
    property int desktop_color_scheme: 0
    property int custom_themes_rev: 0
    property bool plugins_rescanning: false
    property real plugin_rescan_progress: 0
    function restart_pipewire() {}
    function connect_ports(o, i) {}
    function disconnect_link(id) {}
    function insert_node_on_link(a, b) {}
    function insert_on_link_preview_json(a, b) { return "{}" }
    function get_custom_themes_json() { return "[]" }
    function themes_folder() { return "" }
    function rescan_plugins() {}
    function rescan_plugins_if_stale() {}
    function add_plugin(a, b) { return "" }
    function open_plugin_ui(id) {}
    function rename_plugin(id, n) {}
    function rename_port(id, p, n) {}
    function plugin_node_for_instance(id) { return -1 }
    function set_plugin_parameter(a, b, c) {}
    function set_plugin_bypass(id, b) {}
    function set_node_volume(id, v) {}
    function set_node_mute(id, m) {}
    function set_node_hw_volume(id, v) {}
    function set_node_hw_mute(id, m) {}
    function save_modified_presets() { return 0 }
    function remove_plugin_by_stable_id(id) {}
    function reset_plugin_params_by_stable_id(id) {}
    function set_plugin_param_by_stable_id(a, b, c) {}
    function toggle_patchbay_hide_unnamed(e) { patchbay_hide_unnamed = e }
    function get_devices_json() {
        return JSON.stringify([
            { id: 900, name: "Built-in Audio", current: 1, profiles: [
                { index: 0, name: "off", description: "Off", available: true },
                { index: 1, name: "output:analog-stereo+input:analog-stereo", description: "Analog Stereo Duplex", available: true },
                { index: 2, name: "output:analog-stereo", description: "Analog Stereo Output", available: true },
                { index: 3, name: "output:hdmi-stereo", description: "Digital Stereo (HDMI) Output", available: false },
                { index: 4, name: "pro-audio", description: "Pro Audio", available: true }] },
            { id: 901, name: "USB Headset", current: 1, profiles: [
                { index: 0, name: "off", description: "Off", available: true },
                { index: 1, name: "output:analog-stereo+input:mono-fallback", description: "Analog Stereo Output + Mono Input", available: true },
                { index: 2, name: "output:analog-stereo", description: "Analog Stereo Output", available: true },
                { index: 3, name: "pro-audio", description: "Pro Audio", available: true }] }
        ])
    }
    function set_device_profile(id, i) {}
    function restore_rule_backup(n) {}
    function delete_rule_backup(n) {}
    function start_midi_learn(a, b, c, d) {}
    function cancel_midi_learn() {}
    function remove_midi_mapping_for_param(a, b) {}
    function set_midi_mapping_mode(a, b, c) {}
    function set_key_binding(a, b, c, d) {}
    function set_key_binding_mode(a, b) {}
    function remove_key_binding(a) {}
    function get_key_bindings_json(a) { return JSON.stringify({ status: "active", hyprland: false, bindings: [] }) }
    function restore_known_good() { return false }
    function reassign_midi_mapping(a, b, c) { return false }
    function dismiss_midi_conflict() {}

    property bool patchbay_enabled: true
    property bool patchbay_exclusive: true
    property int active_plugin_count: 6
    property int node_count: nodes.length
    property int link_count: links.length
    property string cpu_usage: "1.4%"
    property bool plugins_scanning: false
    property real plugin_scan_progress: -1
    signal graph_changed()
    signal error_occurred(string message)
    signal notice(string message)
    signal show_window_requested()
    signal hide_window_requested()
    signal tray_action_requested(string action)
    signal midi_mapping_added(string mapping_json)
    signal midi_mapping_removed(var instance_id, var port_index)
    signal midi_learn_started(var instance_id, var port_index)
    signal midi_learn_cancelled()
    signal midi_mapping_conflict(string source_json, string existing_label)
    signal crash_recovery_available(string crashed_uris)
    signal plugin_parameter_changed(var instance_id, var port_index, real value)
    signal subgraphs_changed()
    signal session_changing()
    signal session_changed()

    property string view: Qt.application.arguments.indexOf("sub") >= 0 ? "sg-1" : ""

    function stereoIn(base) {
        return [{ id: base + 1, name: "playback_FL", direction: "Input", mediaType: "Audio" },
                { id: base + 2, name: "playback_FR", direction: "Input", mediaType: "Audio" }]
    }
    function stereoOut(base, prefix) {
        return [{ id: base + 3, name: prefix + "_FL", direction: "Output", mediaType: "Audio" },
                { id: base + 4, name: prefix + "_FR", direction: "Output", mediaType: "Audio" }]
    }
    property var nodes: [
        { id: 1, name: "Roland Digital Piano", type: "Source", mediaType: "Midi", layoutKey: "MidiBridge:Roland", ready: true },
        { id: 2, name: "Microphone", type: "Source", isVirtual: true, layoutKey: "Source:Microphone", ready: true, volume: 1.0, muted: false },
        { id: 3, name: "Headset Microphone", type: "Source", layoutKey: "Source:Headset", ready: true, volume: 0.9, muted: false },
        { id: 4, name: "C270 HD Webcam", type: "Source", mediaType: "Video", layoutKey: "Source:Webcam", ready: true },
        { id: 10, name: "Pianoteq 9", type: "Plugin", layoutKey: "LV2:Pianoteq 9", pluginFormat: "LV2", pluginHasUi: true, ready: true },
        { id: 12, name: "Firefox", type: "StreamOutput", layoutKey: "StreamOut:Firefox", ready: true, volume: 0.85, muted: false, mediaName: "Lofi Radio - YouTube" },
        { id: 13, name: "Spotify", type: "StreamOutput", layoutKey: "StreamOut:Spotify", ready: true, volume: 0.7, muted: false },
        { id: 20, name: "Daw Sink", type: "Sink", isVirtual: true, layoutKey: "Sink:Daw Sink", ready: true, volume: 1.0, muted: false, outNodeId: 70 },
        { id: 21, name: "Media Sink", type: "Sink", isVirtual: true, layoutKey: "Sink:Media Sink", ready: true, volume: 0.8, muted: false, outNodeId: 71 },
        { id: 22, name: "Comms Sink", type: "Sink", isVirtual: true, vdevId: "vd-1", layoutKey: "Sink:Comms Sink", ready: true, volume: 0.9, muted: false, outNodeId: 72 },
        { id: 70, name: "Daw Sink", type: "StreamOutput", isVirtual: true, layoutKey: "StreamOut:Daw Sink", ready: true, volume: 0.75, muted: false },
        { id: 71, name: "Media Sink", type: "StreamOutput", isVirtual: true, layoutKey: "StreamOut:Media Sink", ready: true, volume: 1.0, muted: false },
        { id: 72, name: "Comms Sink", type: "StreamOutput", isVirtual: true, vdevId: "vd-1", layoutKey: "StreamOut:Comms Sink", ready: true, volume: 0.82, muted: false },
        { id: 30, name: "LSP Mixer x4 Stereo", type: "Plugin", layoutKey: "LV2:LSP Mixer", pluginFormat: "LV2", pluginHasUi: true, ready: true },
        { id: 40, name: "Speakers", type: "Sink", layoutKey: "Sink:Speakers", ready: true, volume: 0.6, muted: false, deviceId: 900, hwVolume: 0.74, hwDb: -12.0, hwMuted: false },
        { id: 41, name: "Headphones", type: "Sink", layoutKey: "Sink:Headphones", ready: true, volume: 0.72, muted: false, deviceId: 901, hwVolume: 0.68, hwDb: -24.0, hwMuted: false },
        { id: 50, name: "Mic Chain", type: "Subgraph", subgraphId: "sg-1", layoutKey: "Subgraph:sg-1", ready: true,
          memberCount: 1, missing: 0, inputs: 1, outputs: 2, asSink: false, asSource: true },
        { id: 60, name: "Meter (2 ch)", type: "Plugin", layoutKey: "LADSPA:Meter (2 ch)", pluginFormat: "LADSPA", pluginHasUi: false, meterChannels: 2, ready: true },
        { id: 61, name: "Daw Sink in meter", type: "Plugin", layoutKey: "LADSPA:Daw Sink in meter", pluginFormat: "LADSPA", pluginHasUi: false, meterChannels: 2, ready: true },
        { id: 62, name: "Microphone out meter", type: "Plugin", layoutKey: "LADSPA:Microphone out meter", pluginFormat: "LADSPA", pluginHasUi: false, meterChannels: 1, ready: true }
    ]
    function meterPorts(base, channels) {
        var a = []
        for (var i = 0; i < channels; i++) {
            a.push({ id: base + 1 + i, name: "input_" + i, direction: "Input", mediaType: "Audio" })
            a.push({ id: base + 11 + i, name: "output_" + i, direction: "Output", mediaType: "Audio" })
        }
        return a
    }
    property var subNodes: [
        { id: 11, name: "LSP Gate Mono", type: "Plugin", layoutKey: "LV2:LSP Gate Mono", pluginFormat: "LV2", pluginHasUi: true, ready: true },
        { id: 51, name: "Input", type: "SubgraphInput", subgraphId: "sg-1", layoutKey: "SubgraphIn:sg-1", ready: true },
        { id: 52, name: "Output", type: "SubgraphOutput", subgraphId: "sg-1", layoutKey: "SubgraphOut:sg-1", ready: true }
    ]
    property var ports: ({
        1: [{ id: 101, name: "MIDI 1", direction: "Output", mediaType: "Midi" }],
        2: [{ id: 201, name: "capture_MONO", direction: "Output", mediaType: "Audio" }],
        3: [{ id: 301, name: "capture_MONO", direction: "Output", mediaType: "Audio" }],
        4: [{ id: 401, name: "capture_1", direction: "Output", mediaType: "Video" }],
        10: (function() {
            var a = [{ id: 1001, name: "midi_in", direction: "Input", mediaType: "Midi" },
                     { id: 1002, name: "input_0", direction: "Input", mediaType: "Audio" },
                     { id: 1003, name: "midi_out", direction: "Output", mediaType: "Midi" }]
            for (var i = 0; i < 16; i++) a.push({ id: 1010 + i, name: "output_" + i, direction: "Output", mediaType: "Audio" })
            return a })(),
        11: [{ id: 1101, name: "input_0", direction: "Input", mediaType: "Audio" },
             { id: 1102, name: "output_0", direction: "Output", mediaType: "Audio" }],
        12: stereoOut(1200, "output"),
        13: stereoOut(1300, "output"),
        20: stereoIn(2000).concat(stereoOut(2000, "monitor")),
        21: stereoIn(2100).concat(stereoOut(2100, "monitor")),
        22: stereoIn(2200).concat(stereoOut(2200, "monitor")),
        30: (function() {
            var a = [{ id: 3001, name: "midi_in", direction: "Input", mediaType: "Midi" },
                     { id: 3002, name: "midi_out", direction: "Output", mediaType: "Midi" },
                     { id: 3003, name: "output_0", direction: "Output", mediaType: "Audio" },
                     { id: 3004, name: "output_1", direction: "Output", mediaType: "Audio" }]
            var renamed = ["Daw L", "Daw R", "Media L", "Media R", "Comms L", "Comms R", "Mic", "Mic"]
            for (var i = 0; i < 8; i++) a.push({ id: 3010 + i, name: renamed[i], direction: "Input", mediaType: "Audio" })
            return a })(),
        40: stereoIn(4000),
        41: stereoIn(4100),
        50: [{ id: 5001, name: "MONO", direction: "Input", mediaType: "Audio" },
             { id: 5003, name: "FL", direction: "Output", mediaType: "Audio" },
             { id: 5004, name: "FR", direction: "Output", mediaType: "Audio" }],
        60: meterPorts(6000, 2),
        61: meterPorts(6100, 2),
        62: meterPorts(6200, 1),
        51: [{ id: 5101, name: "MONO", direction: "Output", mediaType: "Audio" }],
        52: [{ id: 5201, name: "FL", direction: "Input", mediaType: "Audio" },
             { id: 5202, name: "FR", direction: "Input", mediaType: "Audio" }]
    })
    property var links: (function() {
        var l = [[101, 1001], [1010, 6101], [1011, 6102], [6111, 2001], [6112, 2002], [1203, 2101], [1204, 2102],
                 [1303, 6001], [1304, 6002], [6011, 2101], [6012, 2102],
                 [201, 6201], [6211, 5001], [5003, 2201], [5004, 2202], [2003, 3010], [2004, 3011], [2103, 3012], [2104, 3013],
                 [2203, 3014], [2204, 3015], [3003, 4001], [3004, 4002], [301, 3016]]
        var out = []
        for (var i = 0; i < l.length; i++) out.push({ id: 9000 + i, outputPortId: l[i][0], inputPortId: l[i][1], active: true })
        return out })()
    property var subLinks: [{ id: 9101, outputPortId: 5101, inputPortId: 1101, active: true },
                            { id: 9102, outputPortId: 1102, inputPortId: 5201, active: true },
                            { id: 9103, outputPortId: 1102, inputPortId: 5202, active: true }]
    property var layout: ({
        "Subgraph:sg-1": [312, 264], "SubgraphIn:sg-1": [48, 96], "SubgraphOut:sg-1": [600, 96],
        "MidiBridge:Roland": [48, 48], "Source:Microphone": [48, 168], "Source:Headset": [48, 288], "Source:Webcam": [48, 408],
        "LV2:Pianoteq 9": [312, 48], "LV2:LSP Gate Mono": [312, 96], "StreamOut:Firefox": [312, 408], "StreamOut:Spotify": [312, 552],
        "Sink:Daw Sink": [576, 48], "Sink:Media Sink": [576, 192], "Sink:Comms Sink": [576, 336],
        "LV2:LSP Mixer": [840, 96], "Sink:Speakers": [1104, 120], "Sink:Headphones": [1104, 360],
        "LADSPA:Meter (2 ch)": [576, 480], "LADSPA:Daw Sink in meter": [576, 600], "LADSPA:Microphone out meter": [576, 648]
    })

    property var rules: [
        { id: "r1", sourcePattern: "Firefox", sourceType: "App Out", targetPattern: "Media Sink", targetType: "Sink", sourceLabel: "Firefox", targetLabel: "Media Sink", enabled: true, portMappings: [{ outputPort: "output_FL", inputPort: "playback_FL" }, { outputPort: "output_FR", inputPort: "playback_FR" }] },
        { id: "r2", sourcePattern: "Spotify", sourceType: "App Out", targetPattern: "Media Sink", targetType: "Sink", sourceLabel: "Spotify", targetLabel: "Media Sink", enabled: true, portMappings: [{ outputPort: "output_FL", inputPort: "playback_FL" }, { outputPort: "output_FR", inputPort: "playback_FR" }] },
        { id: "r3", sourcePattern: "Pianoteq 9", sourceType: "Plugin", targetPattern: "Daw Sink", targetType: "Sink", sourceLabel: "Pianoteq 9", targetLabel: "Daw Sink", enabled: true, portMappings: [{ outputPort: "output_0", inputPort: "playback_FL" }, { outputPort: "output_1", inputPort: "playback_FR" }] },
        { id: "r4", sourcePattern: "Microphone", sourceType: "Source", targetPattern: "LSP Gate Mono", targetType: "Plugin", sourceLabel: "Microphone", targetLabel: "LSP Gate Mono", enabled: true, portMappings: [{ outputPort: "capture_MONO", inputPort: "input_0" }] },
        { id: "r5", sourcePattern: "Daw Sink", sourceType: "Sink", targetPattern: "LSP Mixer x4 Stereo", targetType: "Plugin", sourceLabel: "Daw Sink", targetLabel: "LSP Mixer x4 Stereo", enabled: true, portMappings: [{ outputPort: "monitor_FL", inputPort: "input_0" }, { outputPort: "monitor_FR", inputPort: "input_1" }] },
        { id: "r6", sourcePattern: "LSP Mixer x4 Stereo", sourceType: "Plugin", targetPattern: "Speakers", targetType: "Sink", sourceLabel: "LSP Mixer x4 Stereo", targetLabel: "Speakers", enabled: true, portMappings: [] },
        { id: "r7", sourcePattern: "Headset Microphone", sourceType: "Source", targetPattern: "Comms Sink", targetType: "Sink", sourceLabel: "Headset Microphone", targetLabel: "Comms Sink", enabled: false, portMappings: [] },
        { id: "r8", sourcePattern: "Spotify", sourceType: "App Out", targetPattern: "Headphones", targetType: "Sink", sourceLabel: "Spotify", targetLabel: "Headphones", enabled: true, action: "block", portMappings: [] }
    ]
    property var plugins: [
        { uri: "http://lsp-plug.in/plugins/lv2/mixer_x4_stereo", name: "LSP Mixer x4 Stereo", category: "Mixer", author: "LSP", audioIn: 8, audioOut: 2, controlIn: 34, controlOut: 12, compatible: true, requiredFeatures: [], hasUi: true, format: "LV2" },
        { uri: "http://lsp-plug.in/plugins/lv2/gate_mono", name: "LSP Gate Mono", category: "Dynamics", author: "LSP", audioIn: 1, audioOut: 1, controlIn: 39, controlOut: 8, compatible: true, requiredFeatures: [], hasUi: true, format: "LV2" },
        { uri: "urn:pianoteq9", name: "Pianoteq 9", category: "Instrument", author: "Modartt", audioIn: 0, audioOut: 2, controlIn: 2, controlOut: 0, compatible: true, requiredFeatures: [], hasUi: true, format: "VST3" },
        { uri: "urn:vital", name: "Vital", category: "Synth", author: "Matt Tytel", audioIn: 0, audioOut: 2, controlIn: 0, controlOut: 0, compatible: true, requiredFeatures: [], hasUi: true, format: "CLAP" },
        { uri: "urn:surge", name: "Surge XT Effects", category: "Effects", author: "Surge Synth Team", audioIn: 2, audioOut: 2, controlIn: 0, controlOut: 0, compatible: true, requiredFeatures: [], hasUi: true, format: "CLAP" },
        { uri: "urn:dragonfly", name: "Dragonfly Hall Reverb", category: "Reverb", author: "Michael Willis", audioIn: 2, audioOut: 2, controlIn: 17, controlOut: 0, compatible: true, requiredFeatures: [], hasUi: true, format: "LV2" },
        { uri: "urn:calfexciter", name: "Calf Exciter", category: "Distortion", author: "Calf Studio Gear", audioIn: 2, audioOut: 2, controlIn: 9, controlOut: 3, compatible: true, requiredFeatures: [], hasUi: false, format: "LV2" },
        { uri: "urn:x42eq", name: "x42 Parametric EQ", category: "EQ", author: "Robin Gareus", audioIn: 2, audioOut: 2, controlIn: 30, controlOut: 1, compatible: true, requiredFeatures: [], hasUi: true, format: "LV2" }
    ]
    property var params: ({ instanceId: 30, displayName: "LSP Mixer x4 Stereo", pluginUri: "http://lsp-plug.in/plugins/lv2/mixer_x4_stereo", bypassed: false, parameters: [
        { portIndex: 0, symbol: "mono", name: "Mono output", min: 0, max: 1, default: 0, value: 0, isToggle: true },
        { portIndex: 1, symbol: "g_in", name: "Input gain", min: 0, max: 10, default: 1, value: 1.25, isToggle: false },
        { portIndex: 2, symbol: "bal", name: "Balance", min: -1, max: 1, default: 0, value: -0.2, isToggle: false },
        { portIndex: 3, symbol: "mute_1", name: "Mute channel 1", min: 0, max: 1, default: 0, value: 1, isToggle: true },
        { portIndex: 4, symbol: "g_1", name: "Channel 1 gain", min: 0, max: 10, default: 1, value: 0.8, isToggle: false },
        { portIndex: 5, symbol: "pan_1", name: "Channel 1 pan", min: -1, max: 1, default: 0, value: 0.3, isToggle: false },
        { portIndex: 6, symbol: "g_out", name: "Output gain", min: 0, max: 10, default: 1, value: 1.0, isToggle: false }
    ] })
    property var cpuHist: (function() {
        var a = []
        for (var i = 0; i < 600; i++) a.push(0.9 + Math.sin(i / 7) * 0.35 + Math.sin(i / 2.3) * 0.12 + (i % 37 === 0 ? 4 : 0))
        return a })()

    readonly property bool presetsShot: Qt.application.arguments.indexOf("main-presets") >= 0
    property var presetNames: ({
        10: ["Concert Grand", "Studio Close", "Upright"],
        30: ["Podcast", "Stream mix"],
        11: ["Voice gate"]
    })
    property var presetSelected: ({
        10: { name: "Concert Grand", isDefault: true },
        30: { name: "Stream mix", isDefault: true },
        11: { name: "Voice gate", isDefault: false }
    })
    function get_plugin_presets_all_json() {
        var out = {}
        for (var id in presetSelected) {
            out[id] = { name: presetSelected[id].name, isDefault: presetSelected[id].isDefault,
                        modified: presetsShot && id === "30", count: presetNames[id].length }
        }
        return JSON.stringify(out)
    }
    function get_plugin_presets_json(id) {
        var sel = presetSelected[id] || { name: "", isDefault: false }
        var def = ""
        if (presetSelected[id] && presetSelected[id].isDefault) def = sel.name
        return JSON.stringify({ presets: presetNames[id] || [], selected: sel.name, "default": def,
                                changes: presetsShot && id === 30 ? ["Channel 1 gain: 0.800 \u2192 0.950"] : [] })
    }
    function apply_plugin_preset(id, name) { return true }
    function save_plugin_preset(id, name) { return true }
    function delete_plugin_preset(id, name) {}
    function set_default_plugin_preset(id, name) {}
    function start_new_plugin_preset(id) {}

    property Timer _kick: Timer { interval: 200; running: true; onTriggered: mock.graph_changed() }
    function init() {}
    function poll_events() {}
    function request_quit() { Qt.quit() }
    function get_window_geometry_json() { return JSON.stringify({ width: 1440, height: 860 }) }
    function save_window_geometry(j) {}
    function get_preferences_json() {
        return JSON.stringify({ rule_settle_ms: 500, params_persist_ms: 1000, links_persist_ms: 2000, poll_interval_ms: 100,
                                auto_learn_rules: true, start_minimized: false, close_to_tray: false, pw_tick_interval_ms: 10,
                                pw_operation_cooldown_ms: 50, patchbay_exclusive: true, snap_gap_px: 10, snap_to_grid: true,
                                grid_size_px: 24, theme: light ? "light" : "dark", palette: palette, wire_style: wireStyle,
                                hide_unnamed_nodes: true, osc_enabled: true, osc_port: 9000, osc_listen_all: false,
                                media_names: true, wheel_mode: "zoom" })
    }
    function get_poll_interval_ms() { return 100 }
    function get_viewport_json() { return JSON.stringify({ panX: 16, panY: 8, zoom: 1 }) }
    function get_layout_json() { return JSON.stringify(layout) }
    function get_default_node() { return "Sink:Speakers" }
    function get_hidden_json() { return JSON.stringify(["LADSPA:Daw Sink in meter", "LADSPA:Microphone out meter", "StreamOut:Daw Sink", "StreamOut:Media Sink", "StreamOut:Comms Sink"]) }
    function get_docked_meters_json() {
        return JSON.stringify({ "LADSPA:Daw Sink in meter": "dest", "LADSPA:Microphone out meter": "source" })
    }
    function save_docked_meters(j) {}
    function meter_levels_json() {
        var t = Date.now() / 1000
        var w = function(base, f) { return base * (1 + 0.08 * Math.sin(t * f)) }
        return JSON.stringify({ "60": [w(0.42, 3.1), w(0.37, 2.7)], "61": [w(0.62, 2.3), w(0.55, 1.9)], "62": [w(0.2, 4.0)] })
    }
    function add_meter(channels) { return "" }
    function rename_meter(id, name) { return "" }
    function remove_plugin(id) {}
    function get_pinned_json() { return JSON.stringify(["LV2:Pianoteq 9", "LV2:LSP Mixer", "Sink:Speakers"]) }
    function get_nodes_json() { return JSON.stringify(view === "" ? nodes : subNodes) }
    function get_links_json() { return JSON.stringify(view === "" ? links : subLinks) }
    function get_ports_json(id) { return JSON.stringify(ports[id] || []) }
    function get_rules_json() { return JSON.stringify(rules) }
    function get_node_names_json() { return JSON.stringify(nodes.map(function(n) { return { name: n.name, type: n.type, mediaType: n.mediaType || "Audio" } })) }
    function get_available_plugins_json() { return JSON.stringify(plugins) }
    function get_active_plugins_json() {
        return JSON.stringify([{ instanceId: 30, stableId: "s30", displayName: params.displayName, pluginUri: params.pluginUri, format: "LV2", bypassed: false, parameters: params.parameters }])
    }
    function get_plugin_params_json(nodeId) { return JSON.stringify(params) }
    function get_midi_mappings_json() {
        return JSON.stringify([{ instanceId: 30, portIndex: 1, label: "Input gain", deviceName: "APC MINI", channel: 0, cc: 48, mode: "continuous", pluginName: "LSP Mixer x4 Stereo", paramName: "Input gain" }])
    }
    function get_midi_mapping_for_param_json(a, b) { return a === 30 && b === 1 ? JSON.stringify({ cc: 48, channel: 0, deviceName: "APC MINI" }) : "" }
    function list_rule_backups_json() { return "[]" }
    function get_cpu_history() { return JSON.stringify(cpuHist) }
    function get_plugin_cpu_json() {
        return JSON.stringify([{ id: 10, name: "Pianoteq 9", dspPercent: 1.8 + Math.random() * 0.4, avgUs: 410, lastUs: 380, calls: 100 },
                               { id: 30, name: "LSP Mixer x4 Stereo", dspPercent: 0.09, avgUs: 12, lastUs: 11, calls: 100 },
                               { id: 11, name: "LSP Gate Mono", dspPercent: 0.03, avgUs: 4, lastUs: 4, calls: 100 },
                               { id: 61, name: "Daw Sink in meter", isMeter: true, dspPercent: 0.01, avgUs: 1, lastUs: 1, calls: 100 },
                               { id: 60, name: "Meter (2 ch)", isMeter: true, dspPercent: 0.01, avgUs: 1, lastUs: 1, calls: 100 },
                               { id: 62, name: "Microphone out meter", isMeter: true, dspPercent: 0.0, avgUs: 0, lastUs: 0, calls: 100 }])
    }
    function get_app_version() { return "1.0.0" }
    function get_qt_version() { return "6.12.0" }
    function get_install_kind() { return "Native" }
    function get_app_plugin_folder() { return "" }
    function auto_layout(a, b, c) { return "{}" }
    function save_layout(j) {}
    function save_viewport(j) {}
    function save_hidden(j) {}
    function save_pinned(j) {}
    function get_node_styles_json() { return "{}" }
    function save_node_styles(j) {}
    function set_plugin_enabled(id, e) {}
    function set_preference(k, v) {}
    function reset_preferences() {}
    function toggle_patchbay(e) { patchbay_enabled = e }
    function toggle_patchbay_exclusive(e) { patchbay_exclusive = e }
    function apply_rules() {}
    function snapshot_rules() {}
    function toggle_rule(id) {}
    function remove_rule(id) {}
    function add_rule() {}
    function block_link(id) {}
    function block_ports(o, i) {}
    function blocked_reason(o, i) { return "" }
    function get_blocked_pairs_json() { return JSON.stringify([{ source: 13, target: 41, ruleId: "r8", label: "Spotify \u2192 Headphones" }]) }
    signal rules_changed()
    function get_subgraphs_json() {
        return JSON.stringify({ current: view, subgraphs: [{ id: "sg-1", name: "Mic Chain", inputs: 1, outputs: 2, midiIn: false, midiOut: false,
                                                            asSink: false, asSource: true, memberCount: 1, missing: 0,
                                                            plugins: ["LSP Gate Mono"], view: null }] })
    }
    function get_subgraph_view() { return view }
    function set_subgraph_view(id) { view = id; graph_changed() }
    function save_subgraph_view_state(id, j) {}
    function infer_subgraph_io(ids) { return JSON.stringify({ plugins: 2, name: "Chain", inputs: 1, outputs: 2, midiIn: false, midiOut: false }) }
    function create_subgraph(ids, cfg) { return "" }
    function update_subgraph(id, cfg) {}
    function ungroup_subgraph(id) {}
    function delete_subgraph(id) {}
    function duplicate_subgraph(id, x, y) { return "" }
    function save_subgraph_template(id, name) { return "" }
    function list_subgraph_templates_json() {
        return JSON.stringify([{ file: "Mic Chain.json", name: "Mic Chain", inputs: 1, outputs: 2, asSink: false, asSource: true,
                                 plugins: ["LSP Gate Mono", "LSP Compressor Mono"] }])
    }
    function insert_subgraph_template(file, x, y) { return "" }
    function delete_subgraph_template(file) {}
    function get_virtual_devices_json() { return JSON.stringify([{ id: "vd-1", name: "Comms Sink", kind: "sink", channels: 2 }]) }
    function add_virtual_device(n, k, c) { return "" }
    function update_virtual_device(id, n, c) {}
    function remove_virtual_device(id) {}
    property string sessionName: "studio"
    function get_sessions_json() {
        return JSON.stringify({ current: sessionName, path: "/home/user/.config/zestbay/sessions/" + sessionName,
                                sessions: ["live", "streaming", "studio"] })
    }
    function create_session(n) { return "" }
    function switch_session(n) { return "" }
    function delete_session(n) { return "" }
    function backup_rules() {}
    function set_window_visible(v) {}
    function start_hidden() { return false }
    function close_to_tray() { return false }
    function tray_available() { return true }
    function read_only() { return false }
    function get_plugin_paths_json() {
        const fmt = (key, label, env, std, extra) => ({
            key: key, label: label, env_var: env, standard: true, standard_overridden: false,
            standard_dirs: std.map(p => ({ path: p, exists: p.indexOf("/usr/lib/") === 0 || p.indexOf("/home/user/.") === 0 })),
            env_dirs: [], cli_dirs: [],
            extra: extra.map(p => ({ path: p, exists: true }))
        });
        return JSON.stringify([
            fmt("lv2", "LV2", "LV2_PATH", ["/home/user/.lv2", "/usr/local/lib/lv2", "/usr/lib/lv2"], []),
            fmt("clap", "CLAP", "CLAP_PATH", ["/home/user/.clap", "/usr/lib/clap"], ["/home/user/audio/bitwig/clap"]),
            fmt("vst3", "VST3", "VST3_PATH", ["/home/user/.vst3", "/usr/lib/vst3"], ["/home/user/audio/reaper/vst3", "/opt/yabridge/vst3"]),
            fmt("vst2", "VST2", "VST_PATH", ["/home/user/.vst", "/usr/lib/vst"], []),
            fmt("ladspa", "LADSPA", "LADSPA_PATH", ["/home/user/.ladspa", "/usr/lib/ladspa"], [])
        ])
    }
    function add_plugin_path(f, p) { return "" }
    function remove_plugin_path(f, p) {}
    function set_plugin_standard_paths(f, e) {}
    function set_default_node(k) {}
}


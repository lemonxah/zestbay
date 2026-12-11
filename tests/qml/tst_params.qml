import QtQuick
import QtTest
import "../../qml"
import "../../qml/KeyTrigger.js" as KeyTrigger

TestCase {
    id: testCase
    name: "Params"
    when: windowShown
    width: 700
    height: 700
    visible: true

    property var params: null

    QtObject {
        id: backend
        signal plugin_parameter_changed(var instance_id, var port_index, real value)
        signal midi_mapping_added(string mapping_json)
        signal midi_mapping_removed(var instance_id, var port_index)
        property var keys: ({ status: "active", hyprland: false, bindings: [] })
        property string midiMode: ""
        property var calls: []
        function get_plugin_params_json(id) {
            return JSON.stringify({ instanceId: 7, displayName: "Push to Talk", pluginUri: "urn:test", enabled: true, parameters: [
                { portIndex: 4, symbol: "talk", name: "Talk", value: 0, min: 0, max: 1, "default": 0, isToggle: true },
                { portIndex: 6, symbol: "fade", name: "Fade", value: 10, min: 1, max: 200, "default": 10, isToggle: false }
            ] });
        }
        function get_volume_info_json(id) { return "{}"; }
        function tray_available() { return false; }
        function get_midi_mapping_for_param_json(instance, port) {
            if (midiMode === "" || port !== 4) return "";
            return JSON.stringify({ mode: midiMode, source: { channel: 0, cc: 48, message_type: "Cc" } });
        }
        function cancel_midi_learn() {}
        function start_midi_learn(instance, port, label, mode) { calls.push(["learn", port, mode]); }
        function set_midi_mapping_mode(instance, port, mode) { calls.push(["midiMode", port, mode]); }
        function get_key_bindings_json(instance) { return JSON.stringify(keys); }
        function set_key_binding(instance, port, action, trigger) { calls.push(["bind", port, action, trigger]); }
        function set_key_binding_mode(id, mode) { calls.push(["keyMode", id, mode]); }
        function remove_key_binding(id) { calls.push(["remove", id]); }
    }

    Component {
        id: paramsComponent
        PluginParams { controller: backend }
    }

    function init() {
        failOnWarning(/^(?!This plugin does not support raise)/);
        backend.keys = { status: "active", hyprland: false, bindings: [] };
        backend.midiMode = "";
        backend.calls = [];
        params = createTemporaryObject(paramsComponent, testCase);
        params.openForNode(3);
        tryVerify(() => find(params.contentItem, isButton("KEY")).length === 2);
    }

    function find(item, matches) {
        var found = matches(item) ? [item] : [];
        for (var i = 0; i < item.children.length; i++) found = found.concat(find(item.children[i], matches));
        return found;
    }

    function isButton(text) {
        return item => item.visible && item.text === text && item.clicked !== undefined;
    }

    function momentarySwitches() {
        return find(params.contentItem, item => item.visible && item.text === "Momentary" && item.toggled !== undefined);
    }

    function test_every_parameter_has_key_and_midi() {
        compare(find(params.contentItem, isButton("KEY")).length, 2);
        compare(find(params.contentItem, isButton("MIDI")).length, 2);
    }

    function test_a_switch_key_toggles_unless_made_momentary() {
        mouseClick(find(params.contentItem, isButton("KEY"))[0]);
        compare(params.keyCapturePort, 4);
        params.captureKey(Qt.Key_Control, Qt.ControlModifier);
        compare(params.keyCapturePort, 4);
        params.captureKey(Qt.Key_F9, Qt.ControlModifier);
        compare(backend.calls, [["bind", 4, "toggle", "CTRL+F9"]]);
        compare(params.keyCapturePort, -1);

        backend.keys = { status: "active", hyprland: false, bindings: [
            { id: "talk", portIndex: 4, action: "toggle", value: null, trigger: "CTRL+F9", key: "Ctrl+F9" }] };
        params.loadKeys();
        tryVerify(() => momentarySwitches().length === 1);
        compare(momentarySwitches()[0].checked, false);
        mouseClick(momentarySwitches()[0]);
        compare(backend.calls[1], ["keyMode", "talk", "momentary"]);
    }

    function test_rebinding_keeps_momentary() {
        backend.keys = { status: "active", hyprland: false, bindings: [
            { id: "talk", portIndex: 4, action: "momentary", value: null, trigger: "F9", key: "F9" }] };
        params.loadKeys();
        compare(params.switchKeyAction(4), "momentary");
        compare(params.switchKeyAction(6), "toggle");
    }

    function test_escape_cancels_capture() {
        mouseClick(find(params.contentItem, isButton("KEY"))[0]);
        keyClick(Qt.Key_Escape);
        compare(params.keyCapturePort, -1);
        compare(params.visible, true);
        compare(backend.calls, []);
    }

    function test_midi_switches_toggle_unless_made_momentary() {
        mouseClick(find(params.contentItem, isButton("MIDI"))[0]);
        compare(backend.calls, [["learn", 4, "toggle"]]);

        backend.midiMode = "Toggle";
        params.mappingsRevision++;
        tryVerify(() => momentarySwitches().length === 1);
        compare(momentarySwitches()[0].checked, false);
        mouseClick(momentarySwitches()[0]);
        compare(backend.calls[1], ["midiMode", 4, "momentary"]);
        backend.midiMode = "Momentary";
        params.mappingsRevision++;
        mouseClick(find(params.contentItem, isButton("MIDI"))[0]);
        compare(backend.calls[2], ["learn", 4, "momentary"]);
    }

    function test_sliders_have_no_momentary() {
        backend.keys = { status: "active", hyprland: true, bindings: [
            { id: "fade-up", portIndex: 6, action: "up", value: null, trigger: "LOGO+F9", key: "" }] };
        params.loadKeys();
        compare(momentarySwitches().length, 0);
        compare(find(params.contentItem, item => item.visible && item.text === "bind = SUPER, F9, global, zestbay:fade-up").length, 1);
    }

    function test_key_names() {
        compare(KeyTrigger.fromKey(Qt.Key_M, Qt.ShiftModifier | Qt.MetaModifier), "SHIFT+LOGO+m");
        compare(KeyTrigger.fromKey(Qt.Key_5, Qt.KeypadModifier), "KP_5");
        compare(KeyTrigger.fromKey(Qt.Key_5, Qt.NoModifier), "5");
        compare(KeyTrigger.fromKey(Qt.Key_F13, Qt.NoModifier), "F13");
        compare(KeyTrigger.fromKey(Qt.Key_Escape, Qt.NoModifier), "");
        compare(KeyTrigger.label("CTRL+LOGO+m"), "Ctrl+Super+M");
        compare(KeyTrigger.hyprlandBind("F9", "x"), "bind = , F9, global, zestbay:x");
    }
}

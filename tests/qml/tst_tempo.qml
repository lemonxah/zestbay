import QtQuick
import QtTest
import "../../qml"

TestCase {
    id: testCase
    name: "Tempo"
    when: windowShown
    width: 500
    height: 500
    visible: true

    property var button: null

    QtObject {
        id: backend
        property real tempo_bpm: 120
        property int tempo_beats_per_bar: 4
        property int tempo_beat_unit: 4
        property bool tempo_follow_graph: true
        property real graph_tempo_bpm: 0
        property int graph_tempo_beats_per_bar: 0
        property int graph_tempo_beat_unit: 0
        property int active_plugin_count: 1
        property var calls: []
        function change_tempo(bpm, beats, unit) {
            calls.push(["tempo", bpm, beats, unit]);
            tempo_bpm = bpm;
            tempo_beats_per_bar = beats;
            tempo_beat_unit = unit;
        }
        function follow_graph_tempo(on) {
            calls.push(["follow", on]);
            tempo_follow_graph = on;
        }
        function tap_tempo() {
            calls.push(["tap"]);
            return 0;
        }
    }

    Component {
        id: buttonComponent
        MainTempoButton { controller: backend }
    }

    function init() {
        failOnWarning(/.*/);
        backend.tempo_bpm = 120;
        backend.tempo_beats_per_bar = 4;
        backend.tempo_beat_unit = 4;
        backend.tempo_follow_graph = true;
        backend.graph_tempo_bpm = 0;
        backend.graph_tempo_beats_per_bar = 0;
        backend.graph_tempo_beat_unit = 0;
        backend.active_plugin_count = 1;
        backend.calls = [];
        button = createTemporaryObject(buttonComponent, testCase);
    }

    function find(item, matches) {
        var found = matches(item) ? [item] : [];
        for (var i = 0; i < item.children.length; i++) found = found.concat(find(item.children[i], matches));
        return found;
    }

    function named(name) {
        return find(button.popup.contentItem, item => item.objectName === name)[0];
    }

    function openPopup() {
        mouseClick(button);
        tryVerify(() => button.popup.opened);
    }

    function test_shows_own_tempo() {
        compare(button.text, "120 BPM · 4/4");
        backend.tempo_bpm = 97.5;
        compare(button.text, "97.5 BPM · 4/4");
    }

    function test_shows_graph_tempo_while_following() {
        backend.graph_tempo_bpm = 140;
        backend.graph_tempo_beats_per_bar = 7;
        backend.graph_tempo_beat_unit = 8;
        compare(button.text, "140 BPM · 7/8");
        verify(button.followingGraph);
        backend.tempo_follow_graph = false;
        compare(button.text, "120 BPM · 4/4");
        backend.tempo_follow_graph = true;
        backend.active_plugin_count = 0;
        compare(button.text, "120 BPM · 4/4");
    }

    function test_typing_a_tempo_sets_it() {
        openPopup();
        var field = named("tempoBpm");
        compare(field.text, "120");
        field.forceActiveFocus();
        field.selectAll();
        keyClick(Qt.Key_1);
        keyClick(Qt.Key_3);
        keyClick(Qt.Key_2);
        keyClick(Qt.Key_Return);
        compare(backend.calls[backend.calls.length - 1], ["tempo", 132, 4, 4]);
    }

    function test_steps_and_tap() {
        openPopup();
        mouseClick(named("tempoUp"));
        compare(backend.tempo_bpm, 121);
        mouseClick(named("tempoDown"));
        mouseClick(named("tempoDown"));
        compare(backend.tempo_bpm, 119);
        mouseClick(named("tempoTap"));
        compare(backend.calls[backend.calls.length - 1], ["tap"]);
    }

    function test_signature_buttons() {
        openPopup();
        var seven = find(button.popup.contentItem, item => item.visible && item.text === "7/8" && item.clicked !== undefined)[0];
        mouseClick(seven);
        compare(backend.calls[backend.calls.length - 1], ["tempo", 120, 7, 8]);
        compare(button.text, "120 BPM · 7/8");
    }

    function test_follow_switch() {
        openPopup();
        mouseClick(named("tempoFollow"));
        compare(backend.calls[backend.calls.length - 1], ["follow", false]);
    }
}

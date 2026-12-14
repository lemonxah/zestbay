import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ZbButton {
    id: tempoButton
    required property var controller

    readonly property bool graphTempo: controller.graph_tempo_bpm > 0 && controller.active_plugin_count > 0
    readonly property bool followingGraph: controller.tempo_follow_graph && graphTempo
    readonly property real shownBpm: followingGraph ? controller.graph_tempo_bpm : controller.tempo_bpm
    readonly property int shownBeats: followingGraph ? controller.graph_tempo_beats_per_bar : controller.tempo_beats_per_bar
    readonly property int shownUnit: followingGraph ? controller.graph_tempo_beat_unit : controller.tempo_beat_unit
    readonly property var signatures: ["2/4", "3/4", "4/4", "5/4", "6/8", "7/8", "12/8"]
    property alias popup: tempoPopup

    function bpmText(v) {
        var r = Math.round(v * 10) / 10;
        return r % 1 === 0 ? r.toFixed(0) : r.toFixed(1);
    }

    function setBpm(v) {
        if (!isFinite(v))
            return;
        controller.change_tempo(v, controller.tempo_beats_per_bar, controller.tempo_beat_unit);
    }

    function setSignature(text) {
        var parts = text.split("/");
        controller.change_tempo(controller.tempo_bpm, parseInt(parts[0]), parseInt(parts[1]));
    }

    text: bpmText(shownBpm) + " BPM · " + shownBeats + "/" + shownUnit
    textColor: followingGraph ? Theme.accent : Theme.textPrimary
    trailingIconName: "chevronDown"
    onClicked: tempoPopup.visible ? tempoPopup.close() : tempoPopup.open()

    ZbTooltip {
        visible: tempoButton.hovered && !tempoPopup.visible
        text: tempoButton.followingGraph ? "Tempo plugins sync to, set by another app on the PipeWire graph" : "Tempo plugins sync to"
    }

    Popup {
        id: tempoPopup
        y: tempoButton.height + 6
        x: Math.min(0, tempoButton.width - width)
        padding: 14
        width: 264
        onOpened: bpmField.text = tempoButton.bpmText(tempoButton.controller.tempo_bpm)

        background: Item {
            Repeater {
                model: 4
                Rectangle {
                    required property int index
                    anchors.fill: parent
                    anchors.margins: -(index * 3 + 2)
                    anchors.topMargin: -(index * 3 + 2) + Theme.shadowMenuY * 0.5
                    radius: Theme.radiusCard + index * 3 + 2
                    color: Theme.shadowMenu
                    opacity: 0.18 - index * 0.04
                }
            }
            Rectangle {
                anchors.fill: parent
                radius: Theme.radiusCard
                color: Theme.bgMenu
                border.width: 1
                border.color: Theme.borderStrong
            }
        }

        contentItem: ColumnLayout {
            spacing: 10

            ZbSectionLabel {
                text: "Plugin tempo"
            }

            RowLayout {
                spacing: 6
                ZbButton {
                    objectName: "tempoDown"
                    compact: true
                    iconName: "minus"
                    onClicked: tempoButton.setBpm(tempoButton.controller.tempo_bpm - 1)
                }
                ZbValueField {
                    id: bpmField
                    objectName: "tempoBpm"
                    Layout.preferredWidth: 70
                    horizontalAlignment: TextInput.AlignHCenter
                    validator: DoubleValidator { bottom: 20; top: 400; decimals: 1; notation: DoubleValidator.StandardNotation }
                    onEditingFinished: tempoButton.setBpm(parseFloat(text))
                    Keys.onUpPressed: tempoButton.setBpm(tempoButton.controller.tempo_bpm + 1)
                    Keys.onDownPressed: tempoButton.setBpm(tempoButton.controller.tempo_bpm - 1)
                }
                ZbButton {
                    objectName: "tempoUp"
                    compact: true
                    iconName: "plus"
                    onClicked: tempoButton.setBpm(tempoButton.controller.tempo_bpm + 1)
                }
                Text {
                    text: "BPM"
                    font.family: Theme.fontSans
                    font.pixelSize: Theme.sizeBody
                    color: Theme.textMuted
                }
                Item {
                    Layout.fillWidth: true
                }
                ZbButton {
                    objectName: "tempoTap"
                    compact: true
                    text: "Tap"
                    onClicked: tempoButton.controller.tap_tempo()
                    ZbTooltip {
                        visible: parent.hovered
                        text: "Click on each beat to set the tempo"
                    }
                }
            }

            GridLayout {
                Layout.fillWidth: true
                columns: 4
                rowSpacing: 4
                columnSpacing: 4
                Repeater {
                    model: tempoButton.signatures
                    delegate: ZbButton {
                        required property string modelData
                        Layout.fillWidth: true
                        compact: true
                        text: modelData
                        kind: modelData === tempoButton.controller.tempo_beats_per_bar + "/" + tempoButton.controller.tempo_beat_unit ? "primary" : "ghost"
                        onClicked: tempoButton.setSignature(modelData)
                    }
                }
            }

            ZbDivider {
                Layout.fillWidth: true
            }

            RowLayout {
                spacing: 8
                Text {
                    Layout.fillWidth: true
                    text: "Follow the PipeWire graph tempo"
                    wrapMode: Text.WordWrap
                    font.family: Theme.fontSans
                    font.pixelSize: Theme.sizeBody
                    color: Theme.textPrimary
                }
                ZbSwitch {
                    objectName: "tempoFollow"
                    compact: true
                    checked: tempoButton.controller.tempo_follow_graph
                    onToggled: tempoButton.controller.follow_graph_tempo(checked)
                }
            }

            Text {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeCaption
                color: Theme.textMuted
                text: !tempoButton.graphTempo
                      ? "Only used when another app sets a tempo on the PipeWire graph."
                      : tempoButton.followingGraph
                        ? "Plugins follow " + tempoButton.bpmText(tempoButton.controller.graph_tempo_bpm) + " BPM, " + tempoButton.controller.graph_tempo_beats_per_bar + "/" + tempoButton.controller.graph_tempo_beat_unit + " from the graph."
                        : "The graph has " + tempoButton.bpmText(tempoButton.controller.graph_tempo_bpm) + " BPM; plugins use the tempo above instead."
            }
        }
    }

    Connections {
        target: tempoButton.controller
        function onTempo_bpmChanged() {
            if (!bpmField.activeFocus)
                bpmField.text = tempoButton.bpmText(tempoButton.controller.tempo_bpm);
        }
    }
}

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ZbDialog {
    id: dialog

    property string mode: "create"
    property var nodeIds: []
    property string subgraphId: ""
    property int pluginCount: 0
    property bool nested: false

    signal submitted(var config)

    title: mode !== "create" ? "Edit subgraph" : (nodeIds.length === 0 ? "New subgraph" : "Group into subgraph")
    primaryText: mode === "create" ? "Create subgraph" : "Save"
    secondaryText: "Cancel"
    width: Math.min(parent ? parent.width - 2 * Theme.dialogPadding : 480, 480)
    primaryEnabled: nameField.text.trim().length > 0
                    && (inputs.value > 0 || outputs.value > 0 || midiIn.checked || midiOut.checked)

    function load(cfg) {
        nameField.text = cfg.name || ""
        inputs.value = cfg.inputs !== undefined ? cfg.inputs : 2
        outputs.value = cfg.outputs !== undefined ? cfg.outputs : 2
        midiIn.checked = !!cfg.midiIn
        midiOut.checked = !!cfg.midiOut
        asSink.checked = !nested && !!cfg.asSink
        asSource.checked = !nested && !!cfg.asSource
    }

    onOpened: {
        nameField.forceActiveFocus()
        nameField.selectAll()
    }
    onAccepted: submitted({
        name: nameField.text.trim(),
        inputs: inputs.value,
        outputs: outputs.value,
        midiIn: midiIn.checked && !asSink.checked,
        midiOut: midiOut.checked && !asSource.checked,
        asSink: asSink.checked,
        asSource: asSource.checked
    })

    component Caption: Text {
        font.family: Theme.fontSans
        font.pixelSize: Theme.sizeCaption
        color: Theme.textMuted
        wrapMode: Text.WordWrap
    }

    component Stepper: RowLayout {
        id: stepper
        property string label: ""
        property int value: 0
        property int from: 0
        property int to: 16
        spacing: 6
        Text {
            text: stepper.label
            Layout.fillWidth: true
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            color: Theme.textPrimary
        }
        ZbButton {
            iconName: "minus"
            compact: true
            implicitWidth: 26
            enabled: stepper.value > stepper.from
            onClicked: stepper.value = Math.max(stepper.from, stepper.value - 1)
        }
        Text {
            Layout.preferredWidth: 28
            horizontalAlignment: Text.AlignHCenter
            text: stepper.value
            font.family: Theme.fontMono
            font.pixelSize: Theme.sizeValue
            color: Theme.textPrimary
        }
        ZbButton {
            iconName: "plus"
            compact: true
            implicitWidth: 26
            enabled: stepper.value < stepper.to
            onClicked: stepper.value = Math.min(stepper.to, stepper.value + 1)
        }
    }

    ColumnLayout {
        width: parent ? parent.width : 400
        spacing: 8

        Caption {
            Layout.fillWidth: true
            visible: dialog.mode === "create"
            text: dialog.nodeIds.length === 0
                  ? "Starts empty, with only its inputs and outputs. Open it to add plugins."
                  : dialog.pluginCount + (dialog.pluginCount === 1 ? " plugin" : " plugins")
                    + " move into the subgraph. Wires from outside are rerouted through its inputs and outputs."
        }

        ZbSectionLabel { text: "Name" }
        ZbTextField {
            id: nameField
            Layout.fillWidth: true
            placeholderText: "e.g. Mic Chain"
            onAccepted: if (dialog.primaryEnabled) dialog.accept()
        }

        Item { implicitHeight: 4 }
        ZbSectionLabel { text: "Channels" }
        Stepper { id: inputs; Layout.fillWidth: true; label: "Inputs" }
        Stepper { id: outputs; Layout.fillWidth: true; label: "Outputs" }
        ZbSwitch {
            id: midiIn
            text: "MIDI in"
            enabled: !asSink.checked
        }
        ZbSwitch {
            id: midiOut
            text: "MIDI out"
            enabled: !asSource.checked
        }

        Item { implicitHeight: 4; visible: !dialog.nested }
        ZbSectionLabel { text: "Show to apps as a device"; visible: !dialog.nested }
        ZbSwitch {
            id: asSink
            text: "Output device"
            visible: !dialog.nested
            enabled: inputs.value > 0
        }
        Caption {
            Layout.fillWidth: true
            visible: !dialog.nested
            text: "Apps can play into “" + (nameField.text.trim() || "the subgraph") + " In”, like any speaker."
        }
        ZbSwitch {
            id: asSource
            text: "Input device"
            visible: !dialog.nested
            enabled: outputs.value > 0
        }
        Caption {
            Layout.fillWidth: true
            visible: !dialog.nested
            text: "Apps can record from “" + (nameField.text.trim() || "the subgraph") + " Out”, like a microphone (pick it in Discord)."
        }
    }
}

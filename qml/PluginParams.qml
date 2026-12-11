import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "KeyTrigger.js" as KeyTrigger

ZbWindow {
    id: pluginParams
    title: pluginName ? pluginName + " - Parameters" : "Plugin Parameters"
    width: 600
    height: 720
    minimumWidth: 460
    minimumHeight: 420
    visible: false

    required property var controller

    property int pluginNodeId: -1
    property string pluginName: ""
    property string pluginUri: ""
    property bool pluginBypassed: false
    property bool pluginEnabled: true
    property int instanceId: -1
    property var paramPorts: []
    property int mappingsRevision: 0

    property int midiLearnInstanceId: -1
    property int midiLearnPortIndex: -1

    property var keyInfo: ({ status: "off", hyprland: false, bindings: [] })
    property int keyCapturePort: -1
    property string keyCaptureAction: ""
    property bool keyRejected: false

    property string conflictSourceJson: ""
    property string conflictExistingLabel: ""

    property string filterText: ""

    property int volumePort: -1
    property string volumeParamName: ""
    property bool volumeTray: false
    property bool volumeMaster: false
    property string volumeScale: ""
    property var volumeTop: null
    property var volumeDefaultTop: null
    property bool volumeCustomTop: false
    property string volumeMuteMode: "lower"
    property string volumeMuteSwitch: ""
    property var volumeSwitches: []
    readonly property var muteModes: ["lower", "off", "both"]

    ListModel {
        id: paramModel
    }

    Timer {
        id: refreshTimer
        interval: 1000
        running: pluginParams.visible
        repeat: true
        onTriggered: pluginParams.loadParams()
    }

    Connections {
        target: pluginParams.controller
        function onPlugin_parameter_changed(instance_id, port_index, value) {
            if (!pluginParams.visible || instance_id !== pluginParams.instanceId) return
            var row = pluginParams.rowForPort(port_index)
            if (row >= 0) paramModel.setProperty(row, "value", value)
        }
        function onMidi_mapping_added(mapping_json) {
            pluginParams.mappingsRevision++
        }
        function onMidi_mapping_removed(instance_id, port_index) {
            pluginParams.mappingsRevision++
        }
    }

    Shortcut {
        sequence: "Escape"
        enabled: pluginParams.visible
        onActivated: {
            if (midiConflictDialog.opened) {
                midiConflictDialog.reject()
                return
            }
            var item = pluginParams.activeFocusItem
            if (item && item.paramEditor === true) {
                item.cancelEdit()
                return
            }
            if (filterField.activeFocus && filterField.text.length > 0) {
                filterField.text = ""
                return
            }
            pluginParams.visible = false
        }
    }

    function rowForPort(portIndex) {
        for (var i = 0; i < paramModel.count; i++) {
            if (paramModel.get(i).portIndex === portIndex) return i
        }
        return -1
    }

    function findParamByPort(portIndex) {
        var row = rowForPort(portIndex)
        return row >= 0 ? paramModel.get(row) : null
    }

    function openForNode(nodeId) {
        if (nodeId !== pluginNodeId) {
            paramModel.clear()
            paramPorts = []
            filterField.text = ""
            instanceId = -1
            endKeyCapture()
        }
        pluginNodeId = nodeId
        loadParams()
        visible = true
        raise()
        requestActivate()
    }

    function loadParams() {
        if (pluginNodeId < 0) return
        try {
            var data = JSON.parse(controller.get_plugin_params_json(pluginNodeId))
            if (instanceId >= 0 && (!data || !data.parameters || data.instanceId !== instanceId)) {
                var moved = controller.plugin_node_for_instance(instanceId)
                if (moved >= 0 && moved !== pluginNodeId) {
                    pluginNodeId = moved
                    data = JSON.parse(controller.get_plugin_params_json(pluginNodeId))
                }
            }
            if (!data || !data.parameters) return
            loadVolume()
            pluginName = data.displayName || ""
            pluginUri = data.pluginUri || ""
            pluginBypassed = data.bypassed || false
            pluginEnabled = data.enabled !== false
            instanceId = data.instanceId || -1
            loadKeys()
            var params = data.parameters || []
            var ports = params.map(function(p) { return p.portIndex })
            var sameSet = ports.length === paramPorts.length
            for (var k = 0; sameSet && k < ports.length; k++) {
                if (ports[k] !== paramPorts[k]) sameSet = false
            }
            if (!sameSet) {
                paramModel.clear()
                for (var i = 0; i < params.length; i++) {
                    var p = params[i]
                    paramModel.append({
                        portIndex: p.portIndex,
                        symbol: p.symbol || "",
                        name: p.name || "",
                        value: p.value,
                        min: p.min,
                        max: p.max,
                        defaultValue: p["default"],
                        isToggle: !!p.isToggle
                    })
                }
                paramPorts = ports
            } else {
                for (var j = 0; j < params.length; j++) {
                    if (paramModel.get(j).value !== params[j].value)
                        paramModel.setProperty(j, "value", params[j].value)
                }
            }
        } catch(e) {
            paramModel.clear()
            paramPorts = []
        }
    }

    function loadVolume() {
        if (pluginNodeId < 0) return
        var info = {}
        try {
            info = JSON.parse(controller.get_volume_info_json(pluginNodeId))
        } catch (e) {
            info = {}
        }
        volumePort = info.param ? info.param.portIndex : -1
        volumeParamName = info.param ? (info.param.name || info.param.symbol || "") : ""
        volumeTray = !!info.tray
        volumeMaster = !!info.master
        volumeScale = info.param ? info.param.scale : ""
        volumeTop = info.param ? info.param.top : null
        volumeDefaultTop = info.param ? info.param.defaultTop : null
        volumeCustomTop = !!info.param && info.param.ceiling !== null && info.param.ceiling !== undefined
        volumeMuteMode = info.mute || "lower"
        volumeMuteSwitch = info.muteSwitch || ""
        volumeSwitches = info.switches || []
    }

    function volumeValueText(v) {
        if (v === null || v === undefined) return ""
        var t = Math.abs(v - Math.round(v)) < 0.005 ? String(Math.round(v)) : v.toFixed(2)
        return volumeScale === "db" ? t + " dB" : t
    }

    function switchLabel(symbol) {
        for (var i = 0; i < volumeSwitches.length; i++)
            if (volumeSwitches[i].symbol === symbol) return volumeSwitches[i].name
        return symbol
    }

    function setVolumeTop(text) {
        if (pluginNodeId < 0 || volumePort < 0) return
        controller.set_volume_ceiling(pluginNodeId, text)
        loadVolume()
    }

    function setMute(mode, switchSymbol) {
        if (pluginNodeId < 0 || volumePort < 0) return
        controller.set_volume_mute(pluginNodeId, mode, switchSymbol)
        loadVolume()
    }

    function toggleVolumeParam(portIndex) {
        if (pluginNodeId < 0 || portIndex === undefined) return
        controller.set_volume_param(pluginNodeId, portIndex === volumePort ? -1 : portIndex, "")
        loadVolume()
    }

    function setParam(portIndex, value) {
        if (pluginNodeId < 0 || portIndex === undefined || value === undefined) return
        controller.set_plugin_parameter(pluginNodeId, portIndex, value)
        var row = rowForPort(portIndex)
        if (row >= 0) paramModel.setProperty(row, "value", value)
    }

    function resetAllParams() {
        for (var i = 0; i < paramModel.count; i++) {
            var p = paramModel.get(i)
            if (p.defaultValue !== undefined && p.value !== p.defaultValue)
                setParam(p.portIndex, p.defaultValue)
        }
    }

    function matchesFilter(name, symbol, filter) {
        if (!filter) return true
        var f = filter.toLowerCase()
        return (name || "").toLowerCase().indexOf(f) >= 0
            || (symbol || "").toLowerCase().indexOf(f) >= 0
    }

    readonly property int matchCount: {
        var f = filterText
        var c = 0
        for (var i = 0; i < paramModel.count; i++) {
            var p = paramModel.get(i)
            if (matchesFilter(p.name, p.symbol, f)) c++
        }
        return c
    }

    function formatNumber(v) {
        return v !== undefined && v !== null ? Number(v).toFixed(3) : ""
    }

    onVisibleChanged: if (!visible) endKeyCapture()
    onActiveChanged: if (!active) endKeyCapture()

    function loadKeys() {
        var info = { status: "off", hyprland: false, bindings: [] }
        if (instanceId >= 0) {
            try {
                info = JSON.parse(controller.get_key_bindings_json(instanceId))
            } catch (e) {
                info = { status: "off", hyprland: false, bindings: [] }
            }
        }
        if (JSON.stringify(info) !== JSON.stringify(keyInfo)) keyInfo = info
    }

    function keysForPort(portIndex, info) {
        return info.bindings.filter(function(b) { return b.portIndex === portIndex })
    }

    function startKeyCapture(portIndex, action) {
        controller.cancel_midi_learn()
        clearMidiLearnState()
        keyCapturePort = portIndex
        keyCaptureAction = action
        keyRejected = false
        keyCatcher.forceActiveFocus()
    }

    function endKeyCapture() {
        keyCapturePort = -1
        keyCaptureAction = ""
        keyRejected = false
    }

    function captureKey(key, modifiers) {
        if (KeyTrigger.isModifier(key)) return
        if (key === Qt.Key_Escape) {
            endKeyCapture()
            return
        }
        var trigger = KeyTrigger.fromKey(key, modifiers)
        if (trigger === "") {
            keyRejected = true
            return
        }
        controller.set_key_binding(instanceId, keyCapturePort, keyCaptureAction, trigger)
        endKeyCapture()
        loadKeys()
    }

    function switchKeyAction(portIndex) {
        var bound = keysForPort(portIndex, keyInfo)
        return bound.length > 0 ? bound[0].action : "toggle"
    }

    function keyText(binding) {
        var key = binding.key !== "" ? binding.key : KeyTrigger.label(binding.trigger)
        if (binding.action === "up") return key + " up"
        if (binding.action === "down") return key + " down"
        if (binding.action === "set") return key + " sets " + formatNumber(binding.value)
        if (binding.action === "hold-set") return key + " held sets " + formatNumber(binding.value)
        return key
    }

    function keyNote(binding, info) {
        if (binding.key !== "") return ""
        if (info.status === "starting") return "Waiting for the desktop\u2026"
        if (info.status.indexOf("unavailable") === 0)
            return "This key does nothing yet: " + info.status.replace(/^unavailable: /, "") + ". Bind it to zbctl param in your desktop's settings instead."
        if (info.hyprland) return "Add this to your Hyprland config:"
        return "If the key does nothing, choose one for ZestBay in your desktop's shortcut settings."
    }

    function midiMapping(portIndex, revision) {
        if (instanceId < 0 || portIndex === undefined) return null
        try {
            var json = controller.get_midi_mapping_for_param_json(instanceId, portIndex)
            return json ? JSON.parse(json) : null
        } catch (e) {
            return null
        }
    }

    function clearMidiLearnState() {
        midiLearnInstanceId = -1
        midiLearnPortIndex = -1
    }

    function showConflictDialog(sourceJson, existingLabel) {
        conflictSourceJson = sourceJson
        conflictExistingLabel = existingLabel
        midiConflictDialog.open()
    }

    function getMidiMappingText(portIndex, revision) {
        if (instanceId < 0 || portIndex === undefined) return ""
        try {
            var json = controller.get_midi_mapping_for_param_json(instanceId, portIndex)
            if (!json || json === "") return ""
            var m = JSON.parse(json)
            if (!m || !m.source) return ""
            var ch = m.source.channel !== null && m.source.channel !== undefined ? (m.source.channel + 1) : "*"
            var prefix = m.source.message_type === "Note" ? "Note " : "CC "
            return prefix + m.source.cc + " ch" + ch
        } catch(e) {
            return ""
        }
    }

    Item {
        id: keyCatcher
        Keys.onShortcutOverride: event => event.accepted = pluginParams.keyCapturePort >= 0
        Keys.onPressed: event => {
            if (pluginParams.keyCapturePort < 0) return
            event.accepted = true
            if (!event.isAutoRepeat) pluginParams.captureKey(event.key, event.modifiers)
        }
        onActiveFocusChanged: if (!activeFocus && !keyMenu.visible) pluginParams.endKeyCapture()
    }

    ZbMenu {
        id: keyMenu
        property int portIndex: -1
        property real value: 0
        implicitWidth: 260
        onClosed: if (pluginParams.keyCapturePort >= 0) keyCatcher.forceActiveFocus()

        ZbMenuItem {
            text: "Step up"
            onTriggered: pluginParams.startKeyCapture(keyMenu.portIndex, "up")
        }
        ZbMenuItem {
            text: "Step down"
            onTriggered: pluginParams.startKeyCapture(keyMenu.portIndex, "down")
        }
        ZbMenuItem {
            text: "Set to " + pluginParams.formatNumber(keyMenu.value)
            onTriggered: pluginParams.startKeyCapture(keyMenu.portIndex, "set")
        }
        ZbMenuItem {
            text: "Set to " + pluginParams.formatNumber(keyMenu.value) + " while held"
            onTriggered: pluginParams.startKeyCapture(keyMenu.portIndex, "hold-set")
        }
    }

    Dialog {
        id: midiConflictDialog
        title: "MIDI mapping conflict"
        anchors.centerIn: parent
        modal: true
        width: Math.min(pluginParams.width * 0.8, 400)
        padding: 20
        topPadding: 12

        onRejected: {
            pluginParams.controller.dismiss_midi_conflict()
            pluginParams.clearMidiLearnState()
        }

        background: Rectangle {
            color: Theme.bgPanel
            border.width: 1
            border.color: Theme.borderStrong
            radius: Theme.radiusCard
        }

        header: Item {
            implicitHeight: conflictTitle.implicitHeight + 20
            Text {
                id: conflictTitle
                x: 20
                y: 20
                width: parent.width - 40
                text: midiConflictDialog.title
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeListPrimary
                font.weight: Font.DemiBold
                color: Theme.textPrimary
                elide: Text.ElideRight
            }
        }

        ColumnLayout {
            width: parent.width
            spacing: 16

            Text {
                text: {
                    try {
                        var src = JSON.parse(pluginParams.conflictSourceJson)
                        var ch = src.channel !== null && src.channel !== undefined ? (src.channel + 1) : "*"
                        var prefix = src.message_type === "Note" ? "Note " : "CC "
                        return prefix + src.cc + " on channel " + ch + " from \"" + src.device_name + "\" is already assigned to:\n\n\"" + pluginParams.conflictExistingLabel + "\"\n\nReassign to the current parameter?"
                    } catch(e) {
                        return "This control is already assigned to \"" + pluginParams.conflictExistingLabel + "\". Reassign?"
                    }
                }
                wrapMode: Text.WordWrap
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeBody
                color: Theme.textPrimary
                Layout.fillWidth: true
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Item { Layout.fillWidth: true }

                ZbButton {
                    text: "Cancel"
                    onClicked: midiConflictDialog.reject()
                }

                ZbButton {
                    kind: "primary"
                    text: "Reassign"
                    onClicked: {
                        pluginParams.controller.reassign_midi_mapping()
                        pluginParams.clearMidiLearnState()
                        midiConflictDialog.close()
                    }
                }
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: Theme.dialogPadding
        anchors.rightMargin: Theme.dialogPadding
        anchors.topMargin: 20
        anchors.bottomMargin: Theme.dialogPadding
        spacing: 12

        RowLayout {
            Layout.fillWidth: true
            spacing: 16

            RowLayout {
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignTop
                spacing: 10

                Rectangle {
                    Layout.alignment: Qt.AlignVCenter
                    implicitWidth: 28
                    implicitHeight: 28
                    radius: Theme.radiusSmall
                    color: Theme.tint(Theme.catPlugin, Theme.chipAlpha)
                    ZbIcon {
                        anchors.centerIn: parent
                        name: "plug"
                        size: 16
                        color: Theme.catPlugin
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Text {
                        Layout.fillWidth: true
                        text: pluginParams.pluginName || "Plugin"
                        font.family: Theme.fontSans
                        font.pixelSize: Theme.sizeTitle
                        font.weight: Font.DemiBold
                        font.letterSpacing: -Theme.sizeTitle * 0.01
                        color: Theme.textPrimary
                        elide: Text.ElideRight
                    }
                    Text {
                        id: uriText
                        readonly property bool isLink: /^https?:\/\//.test(pluginParams.pluginUri)
                        visible: pluginParams.pluginUri.length > 0
                        Layout.fillWidth: true
                        text: pluginParams.pluginUri.replace(/^https?:\/\//, "")
                        font.family: Theme.fontMono
                        font.pixelSize: Theme.sizeMono
                        font.underline: isLink && uriMouse.containsMouse
                        color: Theme.textMuted
                        elide: Text.ElideRight

                        MouseArea {
                            id: uriMouse
                            anchors.fill: parent
                            enabled: uriText.isLink
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: Qt.openUrlExternally(pluginParams.pluginUri)
                        }
                        ZbTooltip {
                            visible: uriMouse.containsMouse
                            text: pluginParams.pluginUri
                        }
                    }
                }
            }

            ZbSwitch {
                id: enabledSwitch
                Layout.alignment: Qt.AlignTop
                Layout.topMargin: 5
                text: "On"
                checked: pluginParams.pluginEnabled
                onToggled: {
                    if (pluginParams.pluginNodeId >= 0) {
                        pluginParams.controller.set_plugin_enabled(pluginParams.pluginNodeId, checked)
                        pluginParams.pluginEnabled = checked
                    }
                }
            }

            ZbSwitch {
                id: bypassSwitch
                Layout.alignment: Qt.AlignTop
                Layout.topMargin: 5
                text: "Bypass"
                checked: pluginParams.pluginBypassed
                onToggled: {
                    if (pluginParams.pluginNodeId >= 0) {
                        pluginParams.controller.set_plugin_bypass(pluginParams.pluginNodeId, checked)
                        pluginParams.pluginBypassed = checked
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 12

            ZbSearchField {
                id: filterField
                Layout.fillWidth: true
                placeholderText: "Filter parameters"
                onTextChanged: pluginParams.filterText = text
            }

            Text {
                text: pluginParams.filterText.length > 0
                      ? pluginParams.matchCount + " of " + paramModel.count + " parameters"
                      : paramModel.count + " parameter" + (paramModel.count !== 1 ? "s" : "")
                font.family: Theme.fontMono
                font.pixelSize: Theme.sizeMono
                color: Theme.textMuted
            }

            ZbButton {
                text: "Reset all"
                enabled: paramModel.count > 0
                onClicked: pluginParams.resetAllParams()
                ZbTooltip {
                    visible: parent.hovered
                    text: "Reset every parameter to its default"
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            visible: paramModel.count > 0

            ZbIcon {
                Layout.alignment: Qt.AlignVCenter
                name: "speaker"
                size: 14
                color: pluginParams.volumePort >= 0 ? Theme.accent : Theme.textMuted
            }

            Text {
                Layout.fillWidth: true
                text: pluginParams.volumePort >= 0
                      ? "Volume: " + pluginParams.volumeParamName
                      : "No volume. Press VOL on a parameter to use it as this plugin's volume."
                elide: Text.ElideRight
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeCaption
                color: pluginParams.volumePort >= 0 ? Theme.textPrimary : Theme.textMuted
            }

            ZbSwitch {
                visible: pluginParams.volumePort >= 0 && pluginParams.controller.tray_available()
                compact: true
                text: "Tray"
                checked: pluginParams.volumeTray
                onToggled: {
                    pluginParams.controller.set_tray_volume(pluginParams.pluginNodeId, checked)
                    pluginParams.loadVolume()
                }
                ZbTooltip {
                    visible: parent.hovered
                    text: "Show a tray icon you can scroll to change this volume"
                }
            }

            ZbSwitch {
                visible: pluginParams.volumePort >= 0
                compact: true
                text: "Master"
                checked: pluginParams.volumeMaster
                onToggled: {
                    pluginParams.controller.set_master_volume(pluginParams.pluginNodeId, checked)
                    pluginParams.loadVolume()
                }
                ZbTooltip {
                    visible: parent.hovered
                    text: "Make this the master volume: scrolling on the ZestBay tray icon, the global volume shortcuts and zbctl master change it"
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            visible: paramModel.count > 0 && pluginParams.volumePort >= 0

            Text {
                text: "100% is"
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeCaption
                color: Theme.textSecondary
            }

            ZbTextField {
                id: volumeTopField
                Layout.preferredWidth: 84
                horizontalAlignment: TextInput.AlignRight
                text: pluginParams.volumeValueText(pluginParams.volumeTop)
                placeholderText: pluginParams.volumeValueText(pluginParams.volumeDefaultTop)
                onEditingFinished: {
                    if (text !== pluginParams.volumeValueText(pluginParams.volumeTop))
                        pluginParams.setVolumeTop(text)
                }
                ZbTooltip {
                    visible: parent.hovered
                    text: "The parameter value the volume reaches at 100%, in the parameter's own unit. Lower it to keep the volume from going too loud; clear it for the default (" + pluginParams.volumeValueText(pluginParams.volumeDefaultTop) + ")."
                }
            }

            ZbButton {
                visible: pluginParams.volumeCustomTop
                text: "Reset"
                onClicked: pluginParams.setVolumeTop("")
            }

            Item { Layout.fillWidth: true }

            Text {
                text: "Mute"
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeCaption
                color: Theme.textSecondary
            }

            ZbSegmented {
                Layout.alignment: Qt.AlignVCenter
                model: ["Lower", "Off", "Both"]
                currentIndex: Math.max(0, pluginParams.muteModes.indexOf(pluginParams.volumeMuteMode))
                onActivated: index => pluginParams.setMute(pluginParams.muteModes[index], pluginParams.volumeMuteSwitch)
                ZbTooltip {
                    visible: muteModeHover.hovered
                    text: "Lower: mute sets the volume parameter to its lowest value\nOff: mute switches the plugin off, which makes it silent\nBoth: does both"
                }
                HoverHandler { id: muteModeHover }
            }

            ZbButton {
                id: muteSwitchButton
                visible: pluginParams.volumeSwitches.length > 0
                text: pluginParams.volumeMuteSwitch === "" ? "Also flip\u2026" : "Also flip " + pluginParams.switchLabel(pluginParams.volumeMuteSwitch)
                trailingIconName: "chevronDown"
                onClicked: muteSwitchMenu.popup(muteSwitchButton, 0, muteSwitchButton.height + 6)
                ZbTooltip {
                    visible: parent.hovered && !muteSwitchMenu.visible
                    text: "Also flip one of the plugin's own on/off switches while muted, and flip it back when unmuted"
                }

                ZbMenu {
                    id: muteSwitchMenu
                    ZbMenuItem {
                        text: "No switch"
                        selected: pluginParams.volumeMuteSwitch === ""
                        onTriggered: pluginParams.setMute(pluginParams.volumeMuteMode, "")
                    }
                    Repeater {
                        model: pluginParams.volumeSwitches
                        delegate: ZbMenuItem {
                            required property var modelData
                            text: modelData.name
                            selected: modelData.symbol === pluginParams.volumeMuteSwitch
                            onTriggered: pluginParams.setMute(pluginParams.volumeMuteMode, modelData.symbol)
                        }
                    }
                }
            }
        }

        ZbCard {
            Layout.fillWidth: true
            Layout.fillHeight: true

            Item {
                anchors.fill: parent
                anchors.margins: 1

                ListView {
                    id: paramList
                    ZbWheelScroll { flickable: paramList }
                    anchors.left: parent.left
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    anchors.right: paramBar.visible ? paramBar.left : parent.right
                    anchors.rightMargin: paramBar.visible ? Theme.scrollGap : 0
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    model: paramModel
                    ScrollBar.vertical: paramBar

                    delegate: Item {
                        id: paramDelegate
                        required property int index
                        required property var model

                        property var param: model
                        readonly property bool matches: pluginParams.matchesFilter(param.name, param.symbol,
                                                                                   pluginParams.filterText)
                        property bool isLearning: pluginParams.midiLearnInstanceId === pluginParams.instanceId
                                                  && pluginParams.midiLearnPortIndex === param.portIndex
                        property string midiMapping: pluginParams.getMidiMappingText(param.portIndex,
                                                                                     pluginParams.mappingsRevision)
                        readonly property var midiSource: pluginParams.midiMapping(param.portIndex,
                                                                                   pluginParams.mappingsRevision)
                        readonly property bool isCapturing: pluginParams.keyCapturePort === param.portIndex
                        readonly property var keys: pluginParams.keysForPort(param.portIndex, pluginParams.keyInfo)
                        readonly property real minValue: param.min !== undefined ? param.min : 0
                        readonly property real maxValue: param.max !== undefined ? param.max : 1
                        readonly property bool bipolar: minValue < 0 && maxValue > 0
                                                        && /(^|[^a-z])(bal|balance|pan|panning)([^a-z]|$)/i.test((param.name || "") + " " + (param.symbol || ""))

                        visible: matches
                        width: ListView.view.width
                        height: matches ? rowContent.implicitHeight + 24 : 0

                        ColumnLayout {
                            id: rowContent
                            x: Theme.cardPadding
                            y: 12
                            width: parent.width - 2 * Theme.cardPadding
                            spacing: 8

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8

                                Text {
                                    Layout.fillWidth: true
                                    text: paramDelegate.param.name || ""
                                    elide: Text.ElideRight
                                    font.family: Theme.fontSans
                                    font.pixelSize: Theme.sizeBody
                                    font.weight: Font.Medium
                                    color: Theme.textPrimary
                                }

                                Text {
                                    visible: paramDelegate.isLearning || paramDelegate.isCapturing
                                    text: !paramDelegate.isCapturing ? "Listening…"
                                        : pluginParams.keyRejected ? "Try another key…" : "Press a key…"
                                    font.family: Theme.fontMono
                                    font.pixelSize: Theme.sizeBadge
                                    color: paramDelegate.isCapturing ? Theme.accent : Theme.sigMidi

                                    SequentialAnimation on opacity {
                                        running: paramDelegate.isLearning || paramDelegate.isCapturing
                                        loops: Animation.Infinite
                                        NumberAnimation { to: 0.3; duration: 600 }
                                        NumberAnimation { to: 1.0; duration: 600 }
                                    }
                                }

                                ZbValueField {
                                    id: valueField
                                    readonly property bool paramEditor: true
                                    readonly property real current: paramDelegate.param.value !== undefined
                                                                    ? paramDelegate.param.value : 0
                                    inputMethodHints: Qt.ImhFormattedNumbersOnly

                                    Component.onCompleted: text = pluginParams.formatNumber(current)
                                    onCurrentChanged: if (!activeFocus) text = pluginParams.formatNumber(current)
                                    onAccepted: paramList.forceActiveFocus()
                                    onActiveFocusChanged: {
                                        if (activeFocus) selectAll()
                                        else commit()
                                    }

                                    function commit() {
                                        var num = parseFloat(text)
                                        if (!isNaN(num) && paramDelegate.param.portIndex !== undefined) {
                                            num = Math.max(paramDelegate.minValue, Math.min(paramDelegate.maxValue, num))
                                            if (Math.abs(num - current) > 1e-9)
                                                pluginParams.setParam(paramDelegate.param.portIndex, num)
                                        }
                                        text = pluginParams.formatNumber(current)
                                    }

                                    function cancelEdit() {
                                        text = pluginParams.formatNumber(current)
                                        paramList.forceActiveFocus()
                                    }
                                }

                                ZbButton {
                                    readonly property bool isVolume: paramDelegate.param.portIndex === pluginParams.volumePort
                                    visible: !paramDelegate.param.isToggle
                                    compact: true
                                    text: "VOL"
                                    font.family: Theme.fontMono
                                    font.pixelSize: Theme.sizeBadge
                                    textColor: isVolume ? Theme.accent : Theme.textSecondary
                                    onClicked: pluginParams.toggleVolumeParam(paramDelegate.param.portIndex)
                                    ZbTooltip {
                                        visible: parent.hovered
                                        text: parent.isVolume ? "Stop using this parameter as the plugin's volume"
                                            : "Use this parameter as the plugin's volume (mixer, tray, master volume and zbctl volume)"
                                    }
                                }

                                ZbButton {
                                    id: keyButton
                                    compact: true
                                    text: "KEY"
                                    font.family: Theme.fontMono
                                    font.pixelSize: Theme.sizeBadge
                                    textColor: paramDelegate.isCapturing ? Theme.accent : Theme.textSecondary
                                    onClicked: {
                                        if (paramDelegate.isCapturing) {
                                            pluginParams.endKeyCapture()
                                        } else if (pluginParams.instanceId >= 0 && paramDelegate.param.portIndex !== undefined) {
                                            if (paramDelegate.param.isToggle) {
                                                pluginParams.startKeyCapture(paramDelegate.param.portIndex,
                                                    pluginParams.switchKeyAction(paramDelegate.param.portIndex))
                                            } else {
                                                keyMenu.portIndex = paramDelegate.param.portIndex
                                                keyMenu.value = paramDelegate.param.value
                                                keyMenu.popup(keyButton, 0, keyButton.height + 6)
                                            }
                                        }
                                    }
                                    ZbTooltip {
                                        visible: parent.hovered && !keyMenu.visible
                                        text: paramDelegate.isCapturing ? "Cancel (Esc)"
                                            : "Keyboard key: press one to control this parameter from any window"
                                    }
                                }

                                ZbButton {
                                    compact: true
                                    text: "MIDI"
                                    font.family: Theme.fontMono
                                    font.pixelSize: Theme.sizeBadge
                                    textColor: paramDelegate.isLearning ? Theme.sigMidi : Theme.textSecondary
                                    onClicked: {
                                        if (paramDelegate.isLearning) {
                                            pluginParams.controller.cancel_midi_learn()
                                        } else if (pluginParams.instanceId >= 0 && paramDelegate.param.portIndex !== undefined) {
                                            pluginParams.controller.start_midi_learn(
                                                pluginParams.instanceId,
                                                paramDelegate.param.portIndex,
                                                pluginParams.pluginName + " > " + (paramDelegate.param.name || ""),
                                                !paramDelegate.param.isToggle ? "continuous"
                                                    : paramDelegate.midiSource && paramDelegate.midiSource.mode !== "Toggle"
                                                    ? "momentary" : "toggle"
                                            )
                                        }
                                    }
                                    ZbTooltip {
                                        visible: parent.hovered
                                        text: paramDelegate.isLearning ? "Cancel MIDI learn"
                                            : paramDelegate.midiMapping !== "" ? "Re-learn MIDI control"
                                            : "MIDI learn: move a control to map it"
                                    }
                                }

                                ZbButton {
                                    compact: true
                                    iconName: "reset"
                                    iconSize: 13
                                    onClicked: pluginParams.setParam(paramDelegate.param.portIndex,
                                                                     paramDelegate.param.defaultValue)
                                    ZbTooltip {
                                        visible: parent.hovered
                                        text: "Reset to default (" + pluginParams.formatNumber(paramDelegate.param.defaultValue) + ")"
                                    }
                                }
                            }

                            Loader {
                                Layout.fillWidth: true
                                sourceComponent: paramDelegate.param.isToggle ? toggleComponent : sliderComponent

                                Component {
                                    id: toggleComponent
                                    RowLayout {
                                        spacing: 10
                                        ZbSwitch {
                                            id: toggleSwitch
                                            compact: true
                                            checked: paramDelegate.param.value !== undefined
                                                     ? paramDelegate.param.value > 0.5 : false
                                            onToggled: pluginParams.setParam(paramDelegate.param.portIndex,
                                                                             checked ? 1.0 : 0.0)
                                        }
                                        Text {
                                            text: toggleSwitch.checked ? "On" : "Off"
                                            font.family: Theme.fontSans
                                            font.pixelSize: Theme.sizeCaption
                                            color: Theme.textSecondary
                                        }
                                        Item { Layout.fillWidth: true }
                                    }
                                }

                                Component {
                                    id: sliderComponent
                                    ColumnLayout {
                                        spacing: 4
                                        ZbSlider {
                                            Layout.fillWidth: true
                                            leftPadding: 0
                                            rightPadding: 0
                                            from: paramDelegate.minValue
                                            to: paramDelegate.maxValue
                                            value: paramDelegate.param.value !== undefined ? paramDelegate.param.value : 0
                                            onMoved: pluginParams.setParam(paramDelegate.param.portIndex, value)
                                        }
                                        RowLayout {
                                            Layout.fillWidth: true
                                            Text {
                                                text: (paramDelegate.bipolar ? "L " : "")
                                                      + pluginParams.formatNumber(paramDelegate.minValue)
                                                font.family: Theme.fontMono
                                                font.pixelSize: Theme.sizeBadge
                                                color: Theme.textMuted
                                            }
                                            Item { Layout.fillWidth: true }
                                            Text {
                                                text: (paramDelegate.bipolar ? "R " : "")
                                                      + pluginParams.formatNumber(paramDelegate.maxValue)
                                                font.family: Theme.fontMono
                                                font.pixelSize: Theme.sizeBadge
                                                color: Theme.textMuted
                                            }
                                        }
                                    }
                                }
                            }

                            ParamBinding {
                                visible: paramDelegate.midiMapping !== "" && !paramDelegate.isLearning
                                text: paramDelegate.midiMapping
                                dotColor: Theme.sigMidi
                                removeHint: "Remove MIDI mapping"
                                isSwitch: paramDelegate.param.isToggle === true
                                momentary: paramDelegate.midiSource !== null && paramDelegate.midiSource.mode !== "Toggle"
                                onRemoved: {
                                    if (pluginParams.instanceId >= 0 && paramDelegate.param.portIndex !== undefined)
                                        pluginParams.controller.remove_midi_mapping_for_param(
                                            pluginParams.instanceId, paramDelegate.param.portIndex)
                                }
                                onMomentaryToggled: on => pluginParams.controller.set_midi_mapping_mode(
                                    pluginParams.instanceId, paramDelegate.param.portIndex, on ? "momentary" : "toggle")
                            }

                            Repeater {
                                model: paramDelegate.keys
                                delegate: ParamBinding {
                                    required property var modelData
                                    text: pluginParams.keyText(modelData)
                                    removeHint: "Remove key"
                                    isSwitch: paramDelegate.param.isToggle === true
                                    momentary: modelData.action === "momentary"
                                    note: pluginParams.keyNote(modelData, pluginParams.keyInfo)
                                    copyText: pluginParams.keyInfo.hyprland && modelData.key === ""
                                              && pluginParams.keyInfo.status === "active"
                                              ? KeyTrigger.hyprlandBind(modelData.trigger, modelData.id) : ""
                                    onRemoved: {
                                        pluginParams.controller.remove_key_binding(modelData.id)
                                        pluginParams.loadKeys()
                                    }
                                    onMomentaryToggled: on => {
                                        pluginParams.controller.set_key_binding_mode(modelData.id, on ? "momentary" : "toggle")
                                        pluginParams.loadKeys()
                                    }
                                }
                            }
                        }

                        ZbDivider {
                            visible: paramDelegate.index < paramModel.count - 1
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.bottom: parent.bottom
                        }
                    }
                }

                ZbScrollBar {
                    id: paramBar
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    anchors.right: parent.right
                    anchors.topMargin: Theme.scrollGap
                    anchors.bottomMargin: Theme.scrollGap
                    anchors.rightMargin: Theme.scrollGap
                }

                Text {
                    anchors.centerIn: parent
                    visible: paramModel.count === 0 || pluginParams.matchCount === 0
                    text: paramModel.count === 0 ? "No control parameters" : "No matching parameters"
                    font.family: Theme.fontSans
                    font.pixelSize: Theme.sizeCaption
                    color: Theme.textMuted
                }
            }
        }
    }
}

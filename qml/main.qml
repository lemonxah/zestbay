import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZestBay

ZbWindow {
    id: mainWindow
    visible: false
    width: 1280
    height: 800
    minimumWidth: 760
    minimumHeight: 480
    title: "ZestBay"

    Component.onCompleted: {
        loadSessions();
        try {
            var geo = JSON.parse(controller.get_window_geometry_json());
            if (geo.width && geo.height) {
                mainWindow.width = geo.width;
                mainWindow.height = geo.height;
            }
            if (geo.x !== undefined && geo.y !== undefined) {
                mainWindow.x = geo.x;
                mainWindow.y = geo.y;
            }
        } catch (e) {}

        try {
            var prefs = JSON.parse(controller.get_preferences_json());
            if (prefs.theme)
                Theme.mode = prefs.theme;
            if (prefs.snap_gap_px !== undefined)
                graphView.snapGap = prefs.snap_gap_px;
            if (prefs.grid_size_px !== undefined)
                graphView.gridSize = prefs.grid_size_px;
            if (prefs.snap_to_grid !== undefined)
                graphView.snapToGrid = prefs.snap_to_grid;
            if (prefs.wheel_mode)
                graphView.wheelMode = prefs.wheel_mode;
            if (prefs.drag_action)
                graphView.dragAction = prefs.drag_action;
            if (prefs.node_spacing_px !== undefined)
                graphView.nodeSpacing = prefs.node_spacing_px;
            if (prefs.card_row_px !== undefined)
                graphView.cardRow = prefs.card_row_px;
            if (prefs.node_max_width_px !== undefined)
                graphView.nodeMaxWidth = prefs.node_max_width_px;
            if (prefs.wire_style)
                graphView.wireStyle = prefs.wire_style;
            if (prefs.gradient_wires !== undefined)
                graphView.gradientWires = prefs.gradient_wires;
            if (prefs.volume_in_db !== undefined)
                graphView.volumeDb = prefs.volume_in_db;
            if (prefs.volume_step_percent !== undefined)
                graphView.volumeStepPercent = prefs.volume_step_percent;
            if (prefs.volume_step_db !== undefined)
                graphView.volumeStepDb = prefs.volume_step_db;
            mainWindow.loadCustomThemes();
            if (prefs.palette)
                Theme.palette = prefs.palette;
            if (prefs.rule_settle_ms !== undefined)
                graphView.settleWindowMs = Math.max(8000, prefs.rule_settle_ms + 4000);
            if (controller.start_hidden()) {
                controller.set_window_visible(false);
                return;
            }
        } catch (e) {}
        mainWindow.visible = true;
    }

    onClosing: function (close) {
        if (controller.close_to_tray()) {
            close.accepted = false;
            mainWindow.visible = false;
            controller.set_window_visible(false);
            return;
        }
        controller.request_quit();
    }

    onWidthChanged: saveGeometryTimer.restart()
    onHeightChanged: saveGeometryTimer.restart()
    onXChanged: saveGeometryTimer.restart()
    onYChanged: saveGeometryTimer.restart()

    Timer {
        id: saveGeometryTimer
        interval: 500
        repeat: false
        onTriggered: {
            var geo = JSON.stringify({
                x: mainWindow.x,
                y: mainWindow.y,
                width: mainWindow.width,
                height: mainWindow.height
            });
            controller.save_window_geometry(geo);
        }
    }

    AppController {
        id: controller
        Component.onCompleted: controller.init()
    }

    Binding {
        target: Theme
        property: "desktopScheme"
        value: controller.desktop_color_scheme
    }

    property int ruleCount: 0
    function refreshRuleCount() {
        try {
            ruleCount = JSON.parse(controller.get_rules_json()).length;
        } catch (e) {
            ruleCount = 0;
        }
    }

    function loadCustomThemes() {
        var list = [];
        try {
            list = JSON.parse(controller.get_custom_themes_json());
        } catch (e) {}
        var map = {};
        var ids = [];
        var names = [];
        for (var i = 0; i < list.length; i++) {
            map[list[i].id] = {
                dark: list[i].dark,
                light: list[i].light
            };
            ids.push(list[i].id);
            names.push(list[i].name);
        }
        Theme.customPalettes = map;
        Theme.customIds = ids;
        Theme.customNames = names;
    }

    Connections {
        target: controller
        function onCustom_themes_revChanged() {
            mainWindow.loadCustomThemes();
        }
    }

    Connections {
        target: controller
        function onGraph_changed() {
            graphView.refreshData();
            mainWindow.refreshRuleCount();
        }
        function onRules_changed() {
            mainWindow.refreshRuleCount();
        }
        function onError_occurred(message) {
            if (errorDialog.visible) {
                if (errorDialogText.text.indexOf(message) < 0) {
                    var combined = errorDialogText.text + "\n\n" + message;
                    if (combined.length > 4000)
                        combined = "\u2026" + combined.substring(combined.length - 4000);
                    errorDialogText.text = combined;
                }
            } else {
                errorDialogText.text = message;
                errorDialog.open();
            }
        }
        function onShow_window_requested() {
            mainWindow.visible = true;
            mainWindow.raise();
            mainWindow.requestActivate();
            controller.set_window_visible(true);
            graphView.refreshData();
            graphView.forceActiveFocus();
        }
        function onTray_action_requested(action) {
            if (action === "add_plugin")
                mainWindow.addPluginAtCenter();
            else if (action === "rules")
                ruleEditor.open();
            else if (action === "preferences")
                preferencesDialog.open();
        }
        function onHide_window_requested() {
            mainWindow.visible = false;
            controller.set_window_visible(false);
        }
        function onMidi_learn_started(instance_id, port_index) {
            pluginParamsDialog.midiLearnInstanceId = instance_id;
            pluginParamsDialog.midiLearnPortIndex = port_index;
        }
        function onMidi_learn_cancelled() {
            pluginParamsDialog.clearMidiLearnState();
        }
        function onMidi_mapping_added(mapping_json) {
            pluginParamsDialog.clearMidiLearnState();
        }
        function onMidi_mapping_removed(instance_id, port_index) {
        }
        function onMidi_mapping_conflict(source_json, existing_label) {
            pluginParamsDialog.showConflictDialog(source_json, existing_label);
        }
        function onPlugin_died(stable_id, name, reason, restarting) {
            if (restarting) {
                graphView.showToast(name + " " + reason + " \u2014 restarting it");
                return;
            }
            pluginStoppedDialog.queue = pluginStoppedDialog.queue.concat([{
                    stableId: stable_id,
                    name: name,
                    reason: reason
                }]);
            if (!pluginStoppedDialog.visible)
                pluginStoppedDialog.showNext();
        }
    }

    ZbDialog {
        id: errorDialog
        title: "Error"
        primaryText: "OK"
        width: Math.min(mainWindow.width * 0.6, 500)

        Text {
            id: errorDialogText
            width: parent ? parent.width : 400
            wrapMode: Text.WordWrap
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            color: Theme.textPrimary
        }
    }

    property var sessionInfo: ({
            current: "",
            path: "",
            sessions: []
        })
    readonly property string sessionLabel: sessionInfo.current !== "" ? sessionInfo.current : (sessionInfo.path.split("/").filter(s => s.length > 0).pop() || "Session")
    property string pendingSession: ""

    function loadSessions() {
        try {
            sessionInfo = JSON.parse(controller.get_sessions_json());
        } catch (e) {
            sessionInfo = {
                current: "",
                path: "",
                sessions: []
            };
        }
    }

    ZbDialog {
        id: switchSessionDialog
        title: "Switch session?"
        primaryText: "Switch"
        secondaryText: "Cancel"
        width: Math.min(mainWindow.width * 0.6, 460)

        Text {
            width: parent ? parent.width : 400
            wrapMode: Text.WordWrap
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            color: Theme.textPrimary
            text: "ZestBay saves this session, stops its plugins and loads \u201c" + mainWindow.pendingSession + "\u201d. Audio through ZestBay's plugins stops for a few seconds."
        }
        onAccepted: {
            const err = controller.switch_session(mainWindow.pendingSession);
            if (err !== "")
                graphView.showToast(err);
        }
    }

    ZbDialog {
        id: deleteSessionDialog
        title: "Delete session?"
        primaryText: "Delete"
        secondaryText: "Cancel"
        width: Math.min(mainWindow.width * 0.6, 460)

        Text {
            width: parent ? parent.width : 400
            wrapMode: Text.WordWrap
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            color: Theme.textPrimary
            text: "The session \u201c" + mainWindow.pendingSession + "\u201d and everything saved in it (plugins, links, rules, layout) is deleted. This can't be undone. Presets and settings are kept."
        }
        onAccepted: {
            const err = controller.delete_session(mainWindow.pendingSession);
            if (err !== "")
                graphView.showToast(err);
            mainWindow.loadSessions();
        }
    }

    Connections {
        target: controller
        function onSession_changed() {
            mainWindow.loadSessions();
            graphView.showToast("Session \u201c" + mainWindow.sessionLabel + "\u201d is open");
        }
    }

    ZbDialog {
        id: newSessionDialog
        title: "New session"
        primaryText: "Create and switch"
        secondaryText: "Cancel"
        width: 380
        primaryEnabled: newSessionField.text.trim().length > 0 && mainWindow.sessionInfo.sessions.indexOf(newSessionField.text.trim()) < 0

        ColumnLayout {
            width: parent ? parent.width : 340
            spacing: 8
            ZbTextField {
                id: newSessionField
                Layout.fillWidth: true
                placeholderText: "Session name"
                onAccepted: if (newSessionDialog.primaryEnabled)
                    newSessionDialog.accept()
            }
            Text {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeCaption
                color: Theme.textMuted
                text: "The new session starts empty. ZestBay saves this one and switches to it."
            }
        }
        onAboutToShow: newSessionField.text = ""
        onOpened: newSessionField.forceActiveFocus()
        onAccepted: {
            const name = newSessionField.text.trim();
            let err = controller.create_session(name);
            if (err === "")
                err = controller.switch_session(name);
            mainWindow.loadSessions();
            if (err !== "")
                graphView.showToast(err);
        }
    }

    ZbDialog {
        id: restartPipewireDialog
        title: "Restart PipeWire?"
        primaryText: "Restart"
        secondaryText: "Cancel"
        width: Math.min(mainWindow.width * 0.6, 460)

        Text {
            width: parent ? parent.width : 400
            wrapMode: Text.WordWrap
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            color: Theme.textPrimary
            text: "This restarts PipeWire, PipeWire-Pulse and WirePlumber. All audio stops for a few seconds and some applications may need to reconnect or be restarted. ZestBay reconnects and restores its plugins and links by itself."
        }
        onAccepted: controller.restart_pipewire()
    }

    ZbDialog {
        id: pluginStoppedDialog
        title: current ? current.name + " stopped" : "Plugin stopped"
        primaryText: "Restart"
        secondaryText: "Keep off"
        closePolicy: Popup.NoAutoClose
        width: Math.min(mainWindow.width * 0.6, 480)

        property var queue: []
        property var current: null

        function showNext() {
            if (queue.length === 0) {
                current = null;
                return;
            }
            current = queue[0];
            queue = queue.slice(1);
            open();
        }

        onAccepted: {
            if (current)
                controller.start_plugin(current.stableId);
            Qt.callLater(showNext);
        }
        onRejected: {
            if (current)
                controller.keep_plugin_off(current.stableId);
            Qt.callLater(showNext);
        }

        Text {
            width: parent ? parent.width : 420
            wrapMode: Text.WordWrap
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            color: Theme.textPrimary
            text: pluginStoppedDialog.current ? "It " + pluginStoppedDialog.current.reason + " twice within 30 seconds, so ZestBay stopped restarting it. It ran in its own process, so the rest of your setup kept running.\n\nAudio routed into it stays silent until it runs again. Keep off remembers the choice across restarts; you can start it again from Manage plugins." : ""
        }
    }

    Timer {
        id: pollTimer
        interval: controller.get_poll_interval_ms()
        running: true
        repeat: true
        onTriggered: controller.poll_events()
    }

    function setWheelMode(mode) {
        if (graphView.wheelMode === mode)
            return;
        controller.set_preference("wheel_mode", mode);
        graphView.wheelMode = mode;
        graphView.showToast(mode === "pan" ? "Scroll wheel pans. Ctrl+scroll zooms." : "Scroll wheel zooms. Ctrl+scroll pans. Touchpad scrolling and sideways scrolling always pan.");
    }

    function setSnapToGrid(on) {
        controller.set_preference("snap_to_grid", String(on));
        graphView.snapToGrid = on;
    }
    function setGridSize(px) {
        controller.set_preference("grid_size_px", String(px));
        graphView.gridSize = px;
    }

    readonly property var densityPresets: [
        { name: "Compact", px: 8 },
        { name: "Normal", px: 20 },
        { name: "Spacious", px: 40 }
    ]
    readonly property var cardPresets: [
        { name: "Compact", px: 18 },
        { name: "Normal", px: 22 },
        { name: "Spacious", px: 26 }
    ]
    function presetName(presets, px) {
        for (var i = 0; i < presets.length; i++) {
            if (presets[i].px === Math.round(px))
                return presets[i].name;
        }
        return "Custom";
    }
    function densityName(px) {
        return presetName(densityPresets, px);
    }
    function cardName(px) {
        return presetName(cardPresets, px);
    }
    function setNodeSpacing(px) {
        controller.set_preference("node_spacing_px", String(px));
        graphView.nodeSpacing = px;
        graphView.showToast("Graph density: " + densityName(px) + " (" + px + " px between nodes). It applies to new nodes and to Auto layout; use Re-space now to apply it to the whole graph.");
    }
    function setCardRow(px) {
        controller.set_preference("card_row_px", String(px));
        graphView.cardRow = px;
        var moved = graphView.densityMoved;
        graphView.showToast("Card density: " + cardName(px) + " (" + px + " px rows). Cards resized"
            + (moved > 0 ? "; " + moved + (moved === 1 ? " node" : " nodes") + " moved apart (Ctrl+Z undoes)" : "")
            + ". Use Re-space now or Auto layout to tidy the rest.");
    }

    function addPluginAtCenter() {
        var center = graphView.toCanvas(graphView.width / 2, graphView.height / 2);
        graphView.pendingPluginPosition = {
            x: center.x,
            y: center.y
        };
        pluginBrowser.allowSubgraphs = graphView.currentSubgraph === "";
        pluginBrowser.open();
    }

    Shortcut {
        sequence: "Ctrl+F"
        onActivated: searchField.forceActiveFocus()
    }

    Shortcut {
        sequence: "Ctrl+S"
        onActivated: {
            var n = controller.save_modified_presets();
            graphView.presetChanged();
            graphView.showToast(n === 0 ? "No modified presets to save" : (n === 1 ? "Saved 1 preset" : "Saved " + n + " presets"));
        }
    }

    header: Rectangle {
        id: toolbar
        readonly property int oneRowWidth: Theme.toolbarPadding * 2 + 11 * 8 + toolbarLogo.implicitWidth + sessionTitle.implicitWidth + 5 + sessionButton.implicitWidth + 12 + searchField.Layout.minimumWidth + addPluginButton.implicitWidth + rulesButton.implicitWidth + viewDivider.implicitWidth + 8 + viewTools.implicitWidth + settingsDivider.implicitWidth + 8 + settingsButton.implicitWidth + menuButton.implicitWidth
        readonly property bool twoRows: width < oneRowWidth
        implicitHeight: Theme.toolbarHeight + (twoRows ? Theme.controlHeight + 8 : 0)
        color: Theme.bgPanel

        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: 1
            color: Theme.borderPanel
        }

        RowLayout {
            id: primaryRow
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            height: Theme.toolbarHeight
            anchors.leftMargin: Theme.toolbarPadding
            anchors.rightMargin: Theme.toolbarPadding
            spacing: 8

            ZbLogo {
                id: toolbarLogo
                size: 26
            }
            Text {
                id: sessionTitle
                text: "Current Session"
                font.family: Theme.fontSans
                font.pixelSize: 14
                font.weight: Font.DemiBold
                color: Theme.textStrong
                Layout.leftMargin: 4
                Layout.rightMargin: 1
            }

            ZbButton {
                id: sessionButton
                Layout.rightMargin: 12
                text: mainWindow.sessionLabel
                trailingIconName: "chevronDown"
                onClicked: {
                    mainWindow.loadSessions();
                    sessionMenu.popup(sessionButton, 0, sessionButton.height + 6);
                }
                ZbTooltip {
                    visible: parent.hovered && !sessionMenu.visible
                    text: "Session: " + mainWindow.sessionInfo.path
                }

                ZbMenu {
                    id: sessionMenu
                    implicitWidth: 220
                    Repeater {
                        model: mainWindow.sessionInfo.sessions.map(n => ({ name: n, isNew: false })).concat([{ name: "New session\u2026", isNew: true }])
                        delegate: ZbMenuItem {
                            required property var modelData
                            implicitWidth: 208
                            text: modelData.name
                            selected: !modelData.isNew && modelData.name === mainWindow.sessionInfo.current
                            rightPadding: modelData.isNew || selected ? 10 : 36
                            onTriggered: {
                                if (modelData.isNew) {
                                    newSessionDialog.open();
                                    return;
                                }
                                if (selected)
                                    return;
                                mainWindow.pendingSession = modelData.name;
                                switchSessionDialog.open();
                            }

                            ZbButton {
                                id: deleteButton
                                z: 1
                                anchors.right: parent.right
                                anchors.rightMargin: 4
                                anchors.verticalCenter: parent.verticalCenter
                                visible: !modelData.isNew && modelData.name !== mainWindow.sessionInfo.current
                                compact: true
                                iconName: "trash"
                                iconSize: 14
                                destructive: true
                                onClicked: {
                                    mainWindow.pendingSession = modelData.name;
                                    sessionMenu.close();
                                    deleteSessionDialog.open();
                                }
                                ZbTooltip {
                                    visible: deleteButton.hovered
                                    text: "Delete session"
                                }
                            }
                        }
                    }
                }
            }

            ZbSearchField {
                id: searchField
                Layout.preferredWidth: 280
                Layout.minimumWidth: 160
                Layout.fillWidth: true
                Layout.maximumWidth: 280
                placeholderText: "Search nodes and ports"
                onTextChanged: graphView.searchText = text
                Keys.onEscapePressed: {
                    text = "";
                    graphView.forceActiveFocus();
                }
            }

            Item {
                Layout.fillWidth: true
            }

            ZbButton {
                id: addPluginButton
                kind: "primary"
                text: "Add plugin"
                iconName: "plus"
                onClicked: mainWindow.addPluginAtCenter()
            }

            ZbButton {
                id: rulesButton
                implicitWidth: rulesRow.implicitWidth + 24
                onClicked: ruleEditor.open()
                contentItem: Item {
                    implicitWidth: rulesRow.implicitWidth
                    Row {
                        id: rulesRow
                        anchors.centerIn: parent
                        spacing: 8
                        Rectangle {
                            visible: controller.patchbay_enabled
                            anchors.verticalCenter: parent.verticalCenter
                            width: 7
                            height: 7
                            radius: 3.5
                            color: Theme.accent
                        }
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            text: "Rules"
                            font.family: Theme.fontSans
                            font.pixelSize: Theme.sizeButton
                            font.weight: Font.Medium
                            color: Theme.textPrimary
                        }
                        ZbCountPill {
                            anchors.verticalCenter: parent.verticalCenter
                            text: mainWindow.ruleCount
                        }
                    }
                }
            }

            ZbDivider {
                id: viewDivider
                visible: !toolbar.twoRows
                vertical: true
                strong: true
                Layout.leftMargin: 4
                Layout.rightMargin: 4
            }

            Item {
                id: viewSlot
                visible: !toolbar.twoRows
                Layout.preferredWidth: viewTools.implicitWidth
                Layout.preferredHeight: Theme.controlHeight
            }


            ZbDivider {
                id: settingsDivider
                vertical: true
                strong: true
                Layout.leftMargin: 4
                Layout.rightMargin: 4
            }

            ZbButton {
                id: settingsButton
                iconName: "settings"
                iconSize: 16
                textColor: Theme.textIcon
                onClicked: preferencesDialog.open()
                ZbTooltip {
                    visible: parent.hovered
                    text: "Preferences"
                }
            }

            ZbButton {
                id: menuButton
                iconName: "menu"
                iconSize: 16
                textColor: Theme.textIcon
                onClicked: appMenu.popup(menuButton, menuButton.width - appMenu.width, menuButton.height + 6)

                ZbMenu {
                    id: appMenu
                    ZbMenuItem {
                        text: "Enable rules"
                        checkable: true
                        checked: controller.patchbay_enabled
                        onToggled: controller.toggle_patchbay(!controller.patchbay_enabled)
                    }
                    ZbMenuItem {
                        text: "Exclusive mode"
                        checkable: true
                        enabled: controller.patchbay_enabled
                        checked: controller.patchbay_exclusive
                        onToggled: controller.toggle_patchbay_exclusive(!controller.patchbay_exclusive)
                    }
                    ZbMenuItem {
                        text: "Apply rules now"
                        onTriggered: controller.apply_rules()
                    }
                    ZbMenuItem {
                        text: "Snapshot connections"
                        onTriggered: controller.snapshot_rules()
                    }
                    ZbMenuSeparator {}
                    ZbMenuItem {
                        text: "Snap to grid"
                        checkable: true
                        checked: graphView.snapToGrid
                        onToggled: mainWindow.setSnapToGrid(!graphView.snapToGrid)
                    }
                    ZbMenuSeparator {}
                    ZbMenuItem {
                        text: "Manage plugins…"
                        onTriggered: pluginManagerDialog.open()
                    }
                    ZbMenuItem {
                        text: "MIDI mappings…"
                        onTriggered: midiMappingsDialog.open()
                    }
                    ZbMenuItem {
                        text: "CPU usage…"
                        onTriggered: cpuOverlayDialog.open()
                    }
                    ZbMenuSeparator {}
                    ZbMenuItem {
                        text: "Restart PipeWire\u2026"
                        onTriggered: restartPipewireDialog.open()
                    }
                    ZbMenuSeparator {}
                    ZbMenuItem {
                        text: "Keyboard shortcuts\u2026"
                        shortcutHint: "F1"
                        onTriggered: shortcutsDialog.open()
                    }
                    ZbMenuItem {
                        text: "About ZestBay"
                        onTriggered: aboutDialog.open()
                    }
                    ZbMenuItem {
                        text: "Quit"
                        shortcutHint: "Ctrl+Q"
                        onTriggered: controller.request_quit()
                    }
                }
            }
        }

        RowLayout {
            id: viewTools
            spacing: 8
            x: toolbar.twoRows ? Theme.toolbarPadding : primaryRow.x + viewSlot.x
            y: toolbar.twoRows ? Theme.toolbarHeight - 2 : (Theme.toolbarHeight - height) / 2

            Rectangle {
                implicitHeight: Theme.controlHeight
                implicitWidth: wheelRow.implicitWidth + 2
                radius: Theme.radiusControl
                color: Theme.bgRaised
                border.width: 1
                border.color: Theme.borderStrong

                Row {
                    id: wheelRow
                    anchors.centerIn: parent
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        leftPadding: 10
                        rightPadding: 6
                        text: "Scroll"
                        font.family: Theme.fontSans
                        font.pixelSize: 11
                        color: Theme.textMuted
                    }
                    ZoomCell {
                        width: 70
                        iconName: "search"
                        label: "Zoom"
                        active: graphView.wheelMode === "zoom"
                        tip: "Scroll wheel zooms. Ctrl+scroll pans; touchpad and sideways scrolling always pan"
                        onClicked: mainWindow.setWheelMode("zoom")
                    }
                    Rectangle {
                        width: 1
                        height: Theme.controlHeight - 2
                        color: Theme.borderHairline
                    }
                    ZoomCell {
                        width: 62
                        iconName: "grab"
                        label: "Pan"
                        active: graphView.wheelMode === "pan"
                        tip: "Scroll wheel pans. Ctrl+scroll zooms"
                        onClicked: mainWindow.setWheelMode("pan")
                    }
                }
            }

            Rectangle {
                implicitHeight: Theme.controlHeight
                implicitWidth: zoomRow.implicitWidth + 2
                radius: Theme.radiusControl
                color: Theme.bgRaised
                border.width: 1
                border.color: Theme.borderStrong

                Row {
                    id: zoomRow
                    anchors.centerIn: parent
                    ZoomCell {
                        iconName: "minus"
                        tip: "Zoom out"
                        onClicked: graphView.zoomAt(graphView.width / 2, graphView.height / 2, graphView.zoom / 1.1)
                    }
                    Rectangle {
                        width: 1
                        height: Theme.controlHeight - 2
                        color: Theme.borderHairline
                    }
                    ZoomCell {
                        width: 44
                        label: Math.round(graphView.zoom * 100) + "%"
                        tip: "Reset zoom"
                        onClicked: graphView.zoomAt(graphView.width / 2, graphView.height / 2, 1.0)
                    }
                    Rectangle {
                        width: 1
                        height: Theme.controlHeight - 2
                        color: Theme.borderHairline
                    }
                    ZoomCell {
                        iconName: "plus"
                        tip: "Zoom in"
                        onClicked: graphView.zoomAt(graphView.width / 2, graphView.height / 2, graphView.zoom * 1.1)
                    }
                    ZoomCell {
                        iconName: "fit"
                        tip: "Fit to view (Home)"
                        onClicked: graphView.fitToView()
                    }
                }
            }

            Rectangle {
                implicitHeight: Theme.controlHeight
                implicitWidth: gridRow.implicitWidth + 2
                radius: Theme.radiusControl
                color: Theme.bgRaised
                border.width: 1
                border.color: Theme.borderStrong

                Row {
                    id: gridRow
                    anchors.centerIn: parent
                    ZoomCell {
                        iconName: "grid"
                        active: graphView.snapToGrid
                        tip: graphView.snapToGrid ? "Snap to grid: on" : "Snap to grid: off"
                        onClicked: mainWindow.setSnapToGrid(!graphView.snapToGrid)
                    }
                    Rectangle {
                        width: 1
                        height: Theme.controlHeight - 2
                        color: Theme.borderHairline
                    }
                    ZoomCell {
                        id: gridSizeCell
                        width: 60
                        label: Math.round(graphView.gridSize) + "px"
                        trailingIcon: "chevronDown"
                        tip: "Grid size"
                        onClicked: gridSizeMenu.popup(gridSizeCell, 0, gridSizeCell.height + 6)

                        ZbMenu {
                            id: gridSizeMenu
                            implicitWidth: 140
                            Repeater {
                                model: [8, 12, 16, 20, 24, 32, 40, 48, 64, 96]
                                delegate: ZbMenuItem {
                                    required property int modelData
                                    implicitWidth: 128
                                    text: modelData + " px"
                                    selected: Math.round(graphView.gridSize) === modelData
                                    onTriggered: mainWindow.setGridSize(modelData)
                                }
                            }
                        }
                    }
                }
            }

            Rectangle {
                implicitHeight: Theme.controlHeight
                implicitWidth: densityRow.implicitWidth + 2
                radius: Theme.radiusControl
                color: Theme.bgRaised
                border.width: 1
                border.color: Theme.borderStrong

                Row {
                    id: densityRow
                    anchors.centerIn: parent

                    ZoomCell {
                        id: densityCell
                        width: 78
                        iconName: "density"
                        label: Math.round(graphView.nodeSpacing) + "px"
                        trailingIcon: "chevronDown"
                        tip: "Graph density: " + mainWindow.densityName(graphView.nodeSpacing) + " (" + Math.round(graphView.nodeSpacing) + " px between nodes)"
                        onClicked: densityMenu.popup(densityCell, 0, densityCell.height + 6)

                        ZbMenu {
                            id: densityMenu
                            implicitWidth: 212
                            ZbMenuItem {
                                implicitWidth: 200
                                text: "Graph density"
                                enabled: false
                            }
                            ZbMenuSeparator {}
                            Repeater {
                                model: mainWindow.densityPresets
                                delegate: ZbMenuItem {
                                    required property var modelData
                                    implicitWidth: 200
                                    text: modelData.name
                                    shortcutHint: modelData.px + " px"
                                    selected: Math.round(graphView.nodeSpacing) === modelData.px
                                    onTriggered: mainWindow.setNodeSpacing(modelData.px)
                                }
                            }
                            ZbMenuSeparator {}
                            Repeater {
                                model: [4, 12, 16, 24, 32, 48, 64, 96]
                                delegate: ZbMenuItem {
                                    required property int modelData
                                    implicitWidth: 200
                                    text: modelData + " px"
                                    selected: Math.round(graphView.nodeSpacing) === modelData
                                    onTriggered: mainWindow.setNodeSpacing(modelData)
                                }
                            }
                            ZbMenuSeparator {}
                            ZbMenuItem {
                                implicitWidth: 200
                                text: "Re-space now (Auto layout)"
                                onTriggered: graphView.requestAutoLayout(false)
                            }
                        }
                    }
                    Rectangle {
                        width: 1
                        height: Theme.controlHeight - 2
                        color: Theme.borderHairline
                    }
                    ZoomCell {
                        id: cardCell
                        width: 78
                        iconName: "cards"
                        label: Math.round(graphView.cardRow) + "px"
                        trailingIcon: "chevronDown"
                        tip: "Card density: " + mainWindow.cardName(graphView.cardRow) + " (" + Math.round(graphView.cardRow) + " px port rows)"
                        onClicked: cardMenu.popup(cardCell, 0, cardCell.height + 6)

                        ZbMenu {
                            id: cardMenu
                            implicitWidth: 212
                            ZbMenuItem {
                                implicitWidth: 200
                                text: "Card density"
                                enabled: false
                            }
                            ZbMenuSeparator {}
                            Repeater {
                                model: mainWindow.cardPresets
                                delegate: ZbMenuItem {
                                    required property var modelData
                                    implicitWidth: 200
                                    text: modelData.name
                                    shortcutHint: modelData.px + " px"
                                    selected: Math.round(graphView.cardRow) === modelData.px
                                    onTriggered: mainWindow.setCardRow(modelData.px)
                                }
                            }
                            ZbMenuSeparator {}
                            Repeater {
                                model: [16, 20, 24, 28, 30, 32]
                                delegate: ZbMenuItem {
                                    required property int modelData
                                    implicitWidth: 200
                                    text: modelData + " px"
                                    selected: Math.round(graphView.cardRow) === modelData
                                    onTriggered: mainWindow.setCardRow(modelData)
                                }
                            }
                            ZbMenuSeparator {}
                            ZbMenuItem {
                                implicitWidth: 200
                                text: "Re-space now (Auto layout)"
                                onTriggered: graphView.requestAutoLayout(false)
                            }
                        }
                    }
                }
            }
        }
    }

    Shortcut {
        sequence: "Ctrl+Q"
        onActivated: controller.request_quit()
    }

    component ZoomCell: AbstractButton {
        id: cell
        property string iconName: ""
        property string label: ""
        property string trailingIcon: ""
        property string tip: ""
        property bool active: false
        readonly property color fg: active ? Theme.accent : Theme.textIcon
        width: Theme.controlHeight
        height: Theme.controlHeight - 2
        hoverEnabled: true
        focusPolicy: Qt.TabFocus
        background: Rectangle {
            radius: Theme.radiusControl - 1
            color: cell.active ? Theme.accentFaint : cell.hovered || cell.down ? Theme.bgHover : "transparent"
        }
        contentItem: Item {
            Row {
                anchors.centerIn: parent
                spacing: 5
                ZbIcon {
                    visible: cell.iconName.length > 0
                    anchors.verticalCenter: parent.verticalCenter
                    name: cell.iconName
                    size: 14
                    color: cell.fg
                }
                Text {
                    visible: cell.label.length > 0
                    anchors.verticalCenter: parent.verticalCenter
                    text: cell.label
                    font.family: Theme.fontMono
                    font.pixelSize: Theme.sizeMono
                    color: cell.active ? Theme.accent : Theme.textPrimary
                }
                ZbIcon {
                    visible: cell.trailingIcon.length > 0
                    anchors.verticalCenter: parent.verticalCenter
                    name: cell.trailingIcon
                    size: 8
                    color: Theme.textMuted
                }
            }
        }
        ZbTooltip {
            visible: cell.hovered && cell.tip.length > 0
            text: cell.tip
        }
    }

    footer: Rectangle {
        implicitHeight: Theme.statusBarHeight
        color: Theme.bgPanel

        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            height: 1
            color: Theme.borderPanel
        }

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: Theme.toolbarPadding
            anchors.rightMargin: Theme.toolbarPadding
            spacing: 16

            StatusText {
                text: controller.node_count + " nodes · " + controller.link_count + " links"
            }

            Row {
                visible: !controller.plugins_scanning || mainWindow.width >= 1100
                spacing: 14
                Repeater {
                    model: [
                        {
                            label: "Audio",
                            color: Theme.sigAudio,
                            hollow: false
                        },
                        {
                            label: "MIDI",
                            color: Theme.sigMidi,
                            hollow: false
                        },
                        {
                            label: "Video",
                            color: Theme.sigVideo,
                            hollow: false
                        },
                        {
                            label: "Unconnected",
                            color: Theme.textMuted,
                            hollow: true
                        }
                    ]
                    Row {
                        required property var modelData
                        spacing: 6
                        Rectangle {
                            anchors.verticalCenter: parent.verticalCenter
                            width: 8
                            height: 8
                            radius: 4
                            color: modelData.hollow ? "transparent" : modelData.color
                            border.width: modelData.hollow ? 1.5 : 0
                            border.color: modelData.color
                        }
                        StatusText {
                            text: modelData.label
                        }
                    }
                }
            }

            Item {
                Layout.fillWidth: true
            }

            Row {
                visible: controller.plugins_scanning
                spacing: 8
                StatusText {
                    text: controller.plugin_scan_progress < 0 ? "Discovering plugins…" : "Discovering plugins… " + Math.floor(controller.plugin_scan_progress * 100) + "%"
                }
                Rectangle {
                    visible: controller.plugin_scan_progress >= 0
                    anchors.verticalCenter: parent.verticalCenter
                    width: 72
                    height: 4
                    radius: 2
                    color: Theme.borderPanel
                    Rectangle {
                        width: parent.width * Math.max(0, controller.plugin_scan_progress)
                        height: parent.height
                        radius: parent.radius
                        color: Theme.accent
                    }
                }
            }

            Item {
                implicitWidth: cpuRow.implicitWidth
                implicitHeight: cpuRow.implicitHeight
                Row {
                    id: cpuRow
                    spacing: 8
                    Canvas {
                        id: cpuSparkline
                        anchors.verticalCenter: parent.verticalCenter
                        width: 64
                        height: 14
                        property var cpuData: []

                        Timer {
                            interval: pollTimer.interval
                            running: mainWindow.visible
                            repeat: true
                            onTriggered: {
                                try {
                                    cpuSparkline.cpuData = JSON.parse(controller.get_cpu_history());
                                } catch (e) {
                                    cpuSparkline.cpuData = [];
                                }
                                cpuSparkline.requestPaint();
                            }
                        }
                        Connections {
                            target: Theme
                            function onColorsChanged() {
                                cpuSparkline.requestPaint();
                            }
                        }

                        onPaint: {
                            var ctx = getContext("2d");
                            ctx.reset();
                            var d = cpuData;
                            if (d.length < 2)
                                return;
                            var maxV = 1;
                            for (var i = 0; i < d.length; i++)
                                maxV = Math.max(maxV, d[i]);
                            ctx.strokeStyle = "" + Theme.catHardware;
                            ctx.lineWidth = 1.5;
                            ctx.lineJoin = "round";
                            ctx.beginPath();
                            for (var j = 0; j < d.length; j++) {
                                var x = j * (width - 1) / (d.length - 1) + 0.5;
                                var y = height - 1.5 - (d[j] / maxV) * (height - 3);
                                if (j === 0)
                                    ctx.moveTo(x, y);
                                else
                                    ctx.lineTo(x, y);
                            }
                            ctx.stroke();
                        }
                    }
                    StatusText {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "CPU " + controller.cpu_usage
                    }
                }
                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: cpuOverlayDialog.open()
                }
            }

            Rectangle {
                implicitHeight: 20
                implicitWidth: chipRow.implicitWidth + 16
                radius: Theme.radiusSmall
                color: controller.patchbay_enabled ? Theme.accentFaint : "transparent"
                border.width: controller.patchbay_enabled ? 0 : 1
                border.color: Theme.borderStrong
                Row {
                    id: chipRow
                    anchors.centerIn: parent
                    spacing: 6
                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter
                        width: 6
                        height: 6
                        radius: 3
                        color: controller.patchbay_enabled ? Theme.accent : Theme.textMuted
                    }
                    StatusText {
                        text: controller.patchbay_enabled ? (controller.patchbay_exclusive ? "Rules active" : "Rules active · non-exclusive") : "Rules off"
                        color: controller.patchbay_enabled ? Theme.accent : Theme.textMuted
                    }
                }
                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: ruleEditor.open()
                }
            }
        }
    }

    component StatusText: Text {
        font.family: Theme.fontMono
        font.pixelSize: Theme.sizeMono
        color: Theme.textMuted
    }

    GraphView {
        id: graphView
        anchors.fill: parent
        controller: controller
        onOpenPluginBrowser: {
            pluginBrowser.allowSubgraphs = graphView.currentSubgraph === "";
            pluginBrowser.open();
        }
        Component.onCompleted: mainWindow.refreshRuleCount()
        onOpenPluginParams: nodeId => pluginParamsDialog.openForNode(nodeId)
        onShowShortcuts: shortcutsDialog.open()
    }

    PluginBrowser {
        id: pluginBrowser
        controller: controller
        onPluginAdded: displayName => {
            graphView.pendingPluginName = displayName;
        }
        onCancelled: {
            graphView.pendingPluginPosition = null;
            graphView.pendingPluginName = "";
        }
        onTemplateChosen: file => graphView.insertTemplate(file)
    }

    PluginParams {
        id: pluginParamsDialog
        controller: controller
    }

    RuleEditor {
        id: ruleEditor
        controller: controller
        onVisibleChanged: if (!visible)
            mainWindow.refreshRuleCount()
    }

    PluginManager {
        id: pluginManagerDialog
        controller: controller
    }

    MidiMappings {
        id: midiMappingsDialog
        controller: controller
    }

    Preferences {
        id: preferencesDialog
        controller: controller
        onPollIntervalChanged: intervalMs => {
            pollTimer.interval = intervalMs;
        }
        onSnapGapChanged: px => graphView.snapGap = px
        onSnapToGridChanged: enabled => graphView.snapToGrid = enabled
        onGridSizeChanged: px => graphView.gridSize = px
        currentWheelMode: graphView.wheelMode
        onWheelModeChanged: mode => mainWindow.setWheelMode(mode)
        currentDragAction: graphView.dragAction
        onDragActionChanged: action => {
            controller.set_preference("drag_action", action);
            graphView.dragAction = action;
        }
        onNodeSpacingChanged: px => graphView.nodeSpacing = px
        onCardRowChanged: px => graphView.cardRow = px
        onNodeMaxWidthChanged: px => graphView.nodeMaxWidth = px
        onWireStyleChanged: style => graphView.wireStyle = style
        onGradientWiresChanged: enabled => graphView.gradientWires = enabled
        onVolumeDbChanged: enabled => graphView.volumeDb = enabled
        onVolumeStepPercentChanged: percent => graphView.volumeStepPercent = percent
        onVolumeStepDbChanged: db => graphView.volumeStepDb = db
    }

    CpuOverlay {
        id: cpuOverlayDialog
        controller: controller
    }

    About {
        id: aboutDialog
        controller: controller
    }

    ShortcutsDialog {
        id: shortcutsDialog
    }

    Shortcut {
        sequence: "F1"
        onActivated: shortcutsDialog.open()
    }
}

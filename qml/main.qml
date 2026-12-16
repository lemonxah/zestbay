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
        function onNotice(message) {
            graphView.showToast(message);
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
        function onPlugin_died(stable_id, name, reason, outcome) {
            if (outcome === "restarting") {
                graphView.showToast(name + " " + reason + " \u2014 restarting it");
                return;
            }
            pluginStoppedDialog.queue = pluginStoppedDialog.queue.concat([{
                    stableId: stable_id,
                    name: name,
                    reason: reason,
                    outcome: outcome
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
        title: current ? current.name + (bypassed ? " bypassed" : " stopped") : "Plugin stopped"
        primaryText: bypassed ? "Run again" : "Restart"
        secondaryText: bypassed ? "Leave bypassed" : "Keep off"
        closePolicy: Popup.NoAutoClose
        width: Math.min(mainWindow.width * 0.6, 480)

        property var queue: []
        property var current: null
        readonly property bool bypassed: !!current && current.outcome === "bypassed"

        function explain(entry) {
            const crashed = "It " + entry.reason + " twice within 30 seconds, so ZestBay ";
            if (entry.outcome === "bypassed")
                return crashed + "started it once more with its processing switched off. Audio now passes straight through it unchanged, and the plugin's own audio code is no longer run.\n\nRun again switches its processing back on; you can also do that later from Manage plugins.";
            const stopped = crashed + "stopped restarting it. It ran in its own process, so the rest of your setup kept running.\n\n";
            const after = " Keep off remembers the choice across restarts; you can start it again from Manage plugins.";
            if (entry.outcome === "routed")
                return stopped + "Whatever fed it is now connected straight to where its output went, without the effect, wherever your patchbay rules describe both connections. Anything else routed into it stays silent." + after;
            return stopped + "Audio routed into it stays silent until it runs again." + after;
        }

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
            if (current && !bypassed)
                controller.keep_plugin_off(current.stableId);
            Qt.callLater(showNext);
        }

        Text {
            width: parent ? parent.width : 420
            wrapMode: Text.WordWrap
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            color: Theme.textPrimary
            text: pluginStoppedDialog.current ? pluginStoppedDialog.explain(pluginStoppedDialog.current) : ""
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
        pluginBrowser.open();
    }

    Shortcut {
        sequence: "Ctrl+F"
        onActivated: toolbar.focusSearch()
    }

    Shortcut {
        sequence: "Ctrl+S"
        onActivated: {
            var n = controller.save_modified_presets();
            graphView.presetChanged();
            graphView.showToast(n === 0 ? "No modified presets to save" : (n === 1 ? "Saved 1 preset" : "Saved " + n + " presets"));
        }
    }

    header: MainToolbar {
        id: toolbar
        mainWindow: mainWindow
        controller: controller
        graphView: graphView
        onOpenNewSession: newSessionDialog.open()
        onOpenSwitchSession: switchSessionDialog.open()
        onOpenDeleteSession: deleteSessionDialog.open()
        onOpenRules: ruleEditor.open()
        onSnapshotRules: ruleEditor.confirmSnapshot()
        onOpenPreferences: preferencesDialog.open()
        onOpenPluginManager: pluginManagerDialog.open()
        onOpenExtensions: extensionsWindow.open()
        onOpenMidiMappings: midiMappingsDialog.open()
        onOpenCpuOverlay: cpuOverlayDialog.open()
        onOpenRestartPipewire: restartPipewireDialog.open()
        onShowShortcuts: shortcutsDialog.open()
        onOpenAbout: aboutDialog.open()
    }

    Shortcut {
        sequence: "Ctrl+Q"
        onActivated: controller.request_quit()
    }

    footer: MainStatusBar {
        mainWindow: mainWindow
        controller: controller
        pollInterval: pollTimer.interval
        onOpenCpuOverlay: cpuOverlayDialog.open()
        onOpenRules: ruleEditor.open()
    }

    GraphView {
        id: graphView
        anchors.fill: parent
        controller: controller
        onOpenPluginBrowser: {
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

    ExtensionsWindow {
        id: extensionsWindow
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

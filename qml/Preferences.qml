import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs

ZbWindow {
    id: prefsWindow
    title: "Preferences"
    width: 720
    height: 760
    minimumWidth: 480
    minimumHeight: 400
    visible: false

    required property var controller

    signal pollIntervalChanged(int intervalMs)
    signal snapGapChanged(int px)
    signal snapToGridChanged(bool enabled)
    signal wheelModeChanged(string mode)
    signal dragActionChanged(string action)
    signal gridSizeChanged(int px)
    signal nodeSpacingChanged(int px)
    signal cardRowChanged(int px)
    signal nodeMaxWidthChanged(int px)
    signal wireStyleChanged(string style)
    signal gradientWiresChanged(bool enabled)
    signal volumeDbChanged(bool enabled)
    signal volumeStepPercentChanged(int percent)
    signal volumeStepDbChanged(int db)

    readonly property var densityPresets: [8, 20, 40]
    readonly property var cardPresets: [18, 22, 26]
    function densityIndex() {
        return densityPresets.indexOf(pref("node_spacing_px", 20));
    }
    function cardIndex() {
        return cardPresets.indexOf(pref("card_row_px", 22));
    }
    function setDensity(px) {
        setPref("node_spacing_px", px);
        densitySegmented.currentIndex = Qt.binding(() => prefsWindow.densityIndex());
    }
    function setCardDensity(px) {
        setPref("card_row_px", px);
        cardSegmented.currentIndex = Qt.binding(() => prefsWindow.cardIndex());
    }

    property var prefs: ({})
    property var pluginPaths: []
    property var pluginPathErrors: ({})
    property string folderPickFormat: ""
    readonly property bool readOnly: controller.read_only()
    property var sessionInfo: ({ current: "", path: "", sessions: [] })
    property string sessionError: ""
    property string sessionToDelete: ""

    ZbDialog {
        id: deleteSessionConfirm
        title: "Delete session?"
        primaryText: "Delete"
        secondaryText: "Cancel"
        width: Math.min(prefsWindow.width * 0.8, 420)

        Text {
            width: parent ? parent.width : 380
            wrapMode: Text.WordWrap
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            color: Theme.textPrimary
            text: "The session \u201c" + prefsWindow.sessionToDelete + "\u201d and everything saved in it (plugins, links, rules, layout) is deleted. This can't be undone. Presets and settings are kept."
        }
        onAccepted: {
            prefsWindow.sessionError = controller.delete_session(prefsWindow.sessionToDelete);
            prefsWindow.sessionToDelete = "";
            prefsWindow.loadSessions();
        }
    }

    Connections {
        target: controller
        function onSession_changed() {
            prefsWindow.loadSessions();
        }
    }


    readonly property var themeModes: ["system", "dark", "light"]
    readonly property var wireStyles: ["bezier", "straight", "stepped", "circuit"]
    readonly property var wheelModes: ["zoom", "pan"]
    property string currentWheelMode: "zoom"
    readonly property var dragActions: ["pan", "select"]
    property string currentDragAction: "pan"

    function wireStyleIndex() {
        return Math.max(0, wireStyles.indexOf(pref("wire_style", "bezier")));
    }

    function paletteIndex() {
        return Math.max(0, Theme.paletteIds.indexOf(Theme.palette));
    }

    property string themesFolder: ""

    function setPalette(id) {
        Theme.palette = id;
        setPref("palette", id);
    }

    function setWireStyle(style) {
        setPref("wire_style", style);
        wireStyleChanged(style);
        wireSegmented.currentIndex = Qt.binding(() => prefsWindow.wireStyleIndex());
    }

    function loadPrefs() {
        try {
            prefs = JSON.parse(controller.get_preferences_json());
        } catch (e) {
            prefs = {};
        }
    }

    function loadPluginPaths() {
        try {
            pluginPaths = JSON.parse(controller.get_plugin_paths_json());
        } catch (e) {
            pluginPaths = [];
        }
    }

    function setPluginPathError(format, message) {
        const errors = Object.assign({}, pluginPathErrors);
        errors[format] = message;
        pluginPathErrors = errors;
    }

    function addPluginPath(format, path) {
        const err = controller.add_plugin_path(format, path);
        setPluginPathError(format, err);
        loadPluginPaths();
        return err === "";
    }

    function removePluginPath(format, path) {
        controller.remove_plugin_path(format, path);
        setPluginPathError(format, "");
        loadPluginPaths();
    }

    function setStandardPluginPaths(format, enabled) {
        controller.set_plugin_standard_paths(format, enabled);
        loadPluginPaths();
    }

    function dirLines(dirs) {
        return dirs.map(d => d.exists ? d.path : d.path + "  (missing)").join("\n");
    }

    function loadSessions() {
        try {
            sessionInfo = JSON.parse(controller.get_sessions_json());
        } catch (e) {
            sessionInfo = { current: "", path: "", sessions: [] };
        }
    }

    function open() {
        themesFolder = controller.themes_folder();
        loadPrefs();
        loadSessions();
        loadPluginPaths();
        pluginPathErrors = {};
        sessionError = "";
        searchField.text = "";
        prefsWindow.visible = true;
        prefsWindow.raise();
        prefsWindow.requestActivate();
    }

    function pref(key, fallback) {
        const v = prefs[key];
        return v !== undefined ? v : fallback;
    }

    function setPref(key, value) {
        controller.set_preference(key, String(value));
        loadPrefs();
        if (key === "poll_interval_ms") {
            pollIntervalChanged(value);
        }
        if (key === "snap_gap_px") {
            snapGapChanged(value);
        }
        if (key === "snap_to_grid") {
            snapToGridChanged(value);
        }
        if (key === "grid_size_px") {
            gridSizeChanged(value);
        }
        if (key === "node_spacing_px") {
            nodeSpacingChanged(value);
        }
        if (key === "card_row_px") {
            cardRowChanged(value);
        }
        if (key === "node_max_width_px") {
            nodeMaxWidthChanged(value);
        }
        if (key === "gradient_wires") {
            gradientWiresChanged(value);
        }
        if (key === "volume_in_db") {
            volumeDbChanged(value);
        }
        if (key === "volume_step_percent") {
            volumeStepPercentChanged(pref("volume_step_percent", 5));
        }
        if (key === "volume_step_db") {
            volumeStepDbChanged(pref("volume_step_db", 2));
        }
    }

    function themeIndex() {
        return Math.max(0, themeModes.indexOf(Theme.mode));
    }

    function setTheme(mode) {
        Theme.mode = mode;
        setPref("theme", mode);
        themeSegmented.currentIndex = Qt.binding(() => prefsWindow.themeIndex());
    }

    function resetToDefaults() {
        controller.reset_preferences();
        loadPrefs();
        loadPluginPaths();
        pluginPathErrors = {};
        pollIntervalChanged(pref("poll_interval_ms", 100));
        snapGapChanged(pref("snap_gap_px", 10));
        snapToGridChanged(pref("snap_to_grid", true));
        gridSizeChanged(pref("grid_size_px", 24));
        nodeSpacingChanged(pref("node_spacing_px", 20));
        cardRowChanged(pref("card_row_px", 22));
        nodeMaxWidthChanged(pref("node_max_width_px", 320));
        wireStyleChanged(pref("wire_style", "bezier"));
        gradientWiresChanged(pref("gradient_wires", false));
        volumeDbChanged(pref("volume_in_db", false));
        volumeStepPercentChanged(pref("volume_step_percent", 5));
        volumeStepDbChanged(pref("volume_step_db", 2));
        Theme.palette = "zest";
        wireSegmented.currentIndex = Qt.binding(() => prefsWindow.wireStyleIndex());
        wheelModeChanged(pref("wheel_mode", "zoom"));
        wheelSegmented.currentIndex = Qt.binding(() => Math.max(0, prefsWindow.wheelModes.indexOf(prefsWindow.currentWheelMode)));
        dragActionChanged(pref("drag_action", "pan"));
        dragSegmented.currentIndex = Qt.binding(() => Math.max(0, prefsWindow.dragActions.indexOf(prefsWindow.currentDragAction)));
        Theme.mode = "system";
        themeSegmented.currentIndex = Qt.binding(() => prefsWindow.themeIndex());
    }

    function formatNumber(n) {
        const s = String(n);
        return s.length > 4 ? s.replace(/\B(?=(\d{3})+(?!\d))/g, " ") : s;
    }

    FolderDialog {
        id: pluginFolderDialog
        title: "Choose a plugin folder"
        onAccepted: prefsWindow.addPluginPath(prefsWindow.folderPickFormat, String(selectedFolder))
    }

    Shortcut {
        sequence: "Escape"
        enabled: prefsWindow.visible
        onActivated: {
            if (searchField.text !== "")
                searchField.text = "";
            else
                prefsWindow.visible = false;
        }
    }

    Shortcut {
        sequences: [StandardKey.Find]
        enabled: prefsWindow.visible
        onActivated: {
            searchField.forceActiveFocus();
            searchField.selectAll();
        }
    }

    property bool noMatches: false

    function searchWords(q) {
        return q.toLowerCase().split(/\s+/).filter(w => w.length > 0);
    }

    function matchesWords(text, words) {
        const t = text.toLowerCase();
        return words.every(w => t.indexOf(w) >= 0);
    }

    function searchText(item) {
        let out = "";
        if (typeof item.title === "string")
            out += " " + item.title;
        if (typeof item.description === "string")
            out += " " + item.description;
        if (Array.isArray(item.model))
            out += " " + item.model.filter(m => typeof m === "string").join(" ");
        const kids = item.children || [];
        for (let i = 0; i < kids.length; i++)
            out += searchText(kids[i]);
        return out;
    }

    function applySearch() {
        const words = searchWords(searchField.text);
        let any = false;
        const sections = settingsColumn.children;
        for (let i = 0; i < sections.length; i++) {
            if (typeof sections[i].applyFilter === "function" && sections[i].applyFilter(words))
                any = true;
        }
        noMatches = words.length > 0 && !any;
        prefsFlickable.contentY = 0;
    }

    component RowText: ColumnLayout {
        id: rowText
        property string title
        property string description
        spacing: Theme.grid
        Text {
            Layout.fillWidth: true
            text: rowText.title
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            font.weight: Font.Medium
            color: Theme.textPrimary
            wrapMode: Text.WordWrap
        }
        Text {
            Layout.fillWidth: true
            visible: text.length > 0
            text: rowText.description
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeCaption
            color: Theme.textMuted
            wrapMode: Text.WordWrap
        }
    }

    component SettingsSection: ColumnLayout {
        id: section
        property string label
        property string hint: ""
        property bool filterRows: true
        property bool matched: true
        default property alias rows: rowsColumn.data
        Layout.fillWidth: true
        spacing: Theme.grid * 2
        visible: matched

        function showAllRows() {
            if (!filterRows)
                return;
            const kids = rowsColumn.children;
            for (let i = 0; i < kids.length; i++)
                kids[i].visible = true;
        }

        function applyFilter(words) {
            if (words.length === 0) {
                showAllRows();
                matched = true;
                return true;
            }
            if (prefsWindow.matchesWords(label, words)) {
                showAllRows();
                matched = true;
                return true;
            }
            if (!filterRows) {
                matched = prefsWindow.matchesWords(label + " " + hint + " " + prefsWindow.searchText(rowsColumn), words);
                return matched;
            }
            let any = false;
            let pending = null;
            const kids = rowsColumn.children;
            for (let i = 0; i < kids.length; i++) {
                const kid = kids[i];
                const text = prefsWindow.searchText(kid);
                if (text.trim() === "") {
                    kid.visible = false;
                    if (any)
                        pending = kid;
                    continue;
                }
                const ok = prefsWindow.matchesWords(label + " " + text, words);
                kid.visible = ok;
                if (ok) {
                    if (pending)
                        pending.visible = true;
                    pending = null;
                    any = true;
                }
            }
            matched = any;
            return any;
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.grid * 2
            ZbSectionLabel {
                Layout.alignment: Qt.AlignBaseline
                text: section.label
            }
            Text {
                Layout.alignment: Qt.AlignBaseline
                Layout.fillWidth: true
                visible: section.hint.length > 0
                text: section.hint
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeCaption
                color: Theme.textMuted
                elide: Text.ElideRight
            }
        }

        ZbCard {
            Layout.fillWidth: true
            implicitHeight: rowsColumn.implicitHeight + 2
            ColumnLayout {
                id: rowsColumn
                x: 1
                y: 1
                width: parent.width - 2
                spacing: 0
            }
        }
    }

    component ToggleRow: RowLayout {
        id: toggleRow
        property string title
        property string description
        property string key
        property bool fallback: false
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.grid * 3
        Layout.bottomMargin: Theme.grid * 3
        spacing: Theme.grid * 4

        RowText {
            Layout.fillWidth: true
            title: toggleRow.title
            description: toggleRow.description
        }
        ZbSwitch {
            id: toggle
            Layout.alignment: Qt.AlignVCenter
            checked: prefsWindow.pref(toggleRow.key, toggleRow.fallback)
            onToggled: {
                prefsWindow.setPref(toggleRow.key, checked);
                checked = Qt.binding(() => prefsWindow.pref(toggleRow.key, toggleRow.fallback));
            }
        }
    }

    component NumberRow: RowLayout {
        id: numberRow
        property string title
        property string description
        property string key
        property int fallback: 0
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.grid * 3
        Layout.bottomMargin: Theme.grid * 3
        spacing: Theme.grid * 4

        RowText {
            Layout.fillWidth: true
            title: numberRow.title
            description: numberRow.description
        }
        ZbTextField {
            Layout.alignment: Qt.AlignVCenter
            Layout.preferredWidth: 90
            horizontalAlignment: TextInput.AlignRight
            inputMethodHints: Qt.ImhDigitsOnly
            validator: IntValidator { bottom: 1024; top: 65535 }
            text: String(prefsWindow.pref(numberRow.key, numberRow.fallback))
            onEditingFinished: {
                if (acceptableInput)
                    prefsWindow.setPref(numberRow.key, parseInt(text));
                text = Qt.binding(() => String(prefsWindow.pref(numberRow.key, numberRow.fallback)));
            }
        }
    }

    component SliderRow: ColumnLayout {
        id: sliderRow
        property string title
        property string description
        property string key
        property real from: 0
        property real to: 100
        property real stepSize: 1
        property real fallback: 0
        property string unit: "ms"
        property string zeroText: ""
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.cardPadding
        Layout.bottomMargin: Theme.grid * 3
        spacing: Theme.grid * 2

        function commit() {
            prefsWindow.setPref(key, Math.round(slider.value));
            slider.value = Qt.binding(() => prefsWindow.pref(sliderRow.key, sliderRow.fallback));
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.grid * 4
            RowText {
                Layout.fillWidth: true
                title: sliderRow.title
                description: sliderRow.description
            }
            Rectangle {
                Layout.alignment: Qt.AlignVCenter
                implicitWidth: readout.implicitWidth + Theme.grid * 5
                implicitHeight: Theme.compactButtonHeight
                radius: Theme.radiusSmall
                color: Theme.bgInset
                border.width: 1
                border.color: Theme.borderStrong
                Row {
                    id: readout
                    anchors.centerIn: parent
                    spacing: Theme.grid
                    Text {
                        text: sliderRow.zeroText !== "" && Math.round(slider.value) === 0 ? sliderRow.zeroText : Math.round(slider.value)
                        font.family: Theme.fontMono
                        font.pixelSize: Theme.sizeCaption
                        color: Theme.textPrimary
                    }
                    Text {
                        visible: !(sliderRow.zeroText !== "" && Math.round(slider.value) === 0)
                        text: sliderRow.unit
                        font.family: Theme.fontMono
                        font.pixelSize: Theme.sizeCaption
                        color: Theme.textMuted
                    }
                }
            }
        }

        ZbSlider {
            id: slider
            Layout.fillWidth: true
            leftPadding: 0
            rightPadding: 0
            from: sliderRow.from
            to: sliderRow.to
            stepSize: sliderRow.stepSize
            snapMode: Slider.SnapAlways
            value: prefsWindow.pref(sliderRow.key, sliderRow.fallback)
            onPressedChanged: {
                if (!pressed)
                    sliderRow.commit();
            }
            onMoved: {
                if (!pressed)
                    sliderRow.commit();
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.grid * 2
            Text {
                text: prefsWindow.formatNumber(sliderRow.from) + " " + sliderRow.unit
                font.family: Theme.fontMono
                font.pixelSize: Theme.sizeBadge
                color: Theme.textMuted
            }
            Item { Layout.fillWidth: true }
            Text {
                text: prefsWindow.formatNumber(sliderRow.to) + " " + sliderRow.unit
                font.family: Theme.fontMono
                font.pixelSize: Theme.sizeBadge
                color: Theme.textMuted
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        ZbDialogHeader {
            Layout.leftMargin: Theme.dialogPadding
            Layout.rightMargin: Theme.dialogPadding
            Layout.topMargin: Theme.dialogPadding - Theme.grid
            Layout.bottomMargin: Theme.grid * 4
            title: "Preferences"
        }

        ZbSearchField {
            id: searchField
            Layout.fillWidth: true
            Layout.leftMargin: Theme.dialogPadding
            Layout.rightMargin: Theme.dialogPadding
            Layout.bottomMargin: Theme.grid * 4
            placeholderText: "Search settings (Ctrl+F)"
            onTextChanged: prefsWindow.applySearch()
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.top: parent.top
                anchors.topMargin: Theme.dialogPadding * 2
                width: parent.width - Theme.dialogPadding * 2
                horizontalAlignment: Text.AlignHCenter
                visible: prefsWindow.noMatches
                wrapMode: Text.WordWrap
                text: "No settings match \u201c" + searchField.text.trim() + "\u201d"
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeBody
                color: Theme.textMuted
            }

            Flickable {
                id: prefsFlickable
                ZbWheelScroll { flickable: prefsFlickable }
                anchors.left: parent.left
                anchors.leftMargin: Theme.dialogPadding
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                anchors.right: prefsScrollBar.visible ? prefsScrollBar.left : parent.right
                anchors.rightMargin: prefsScrollBar.visible ? Theme.scrollGap : Theme.dialogPadding
                contentWidth: width
                contentHeight: settingsColumn.implicitHeight + Theme.grid * 4
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: prefsScrollBar

                ColumnLayout {
                    id: settingsColumn
                    width: prefsFlickable.width
                    spacing: Theme.dialogPadding

                    SettingsSection {
                        label: "Session"
                        hint: "Switching saves this session and loads the other."
                        filterRows: false

                        RowText {
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.topMargin: Theme.grid * 3
                            Layout.bottomMargin: Theme.grid * 3
                            title: prefsWindow.sessionInfo.current !== "" ? "Current: " + prefsWindow.sessionInfo.current : "Current: opened from a folder"
                            description: prefsWindow.sessionInfo.path
                        }
                        Repeater {
                            model: prefsWindow.sessionInfo.sessions
                            delegate: ColumnLayout {
                                required property string modelData
                                Layout.fillWidth: true
                                spacing: 0
                                ZbDivider { Layout.fillWidth: true }
                                RowLayout {
                                    Layout.fillWidth: true
                                    Layout.leftMargin: Theme.grid * 4
                                    Layout.rightMargin: Theme.grid * 4
                                    Layout.topMargin: Theme.grid * 2
                                    Layout.bottomMargin: Theme.grid * 2
                                    spacing: Theme.grid * 4
                                    Text {
                                        Layout.fillWidth: true
                                        text: modelData
                                        elide: Text.ElideRight
                                        font.family: Theme.fontSans
                                        font.pixelSize: Theme.sizeBody
                                        color: Theme.textPrimary
                                    }
                                    ZbIcon {
                                        visible: modelData === prefsWindow.sessionInfo.current
                                        name: "check"
                                        size: 14
                                        color: Theme.accent
                                    }
                                    ZbButton {
                                        id: switchButton
                                        visible: modelData !== prefsWindow.sessionInfo.current
                                        iconName: "switch"
                                        iconSize: 14
                                        textColor: Theme.textIcon
                                        onClicked: {
                                            prefsWindow.sessionError = controller.switch_session(modelData);
                                            prefsWindow.loadSessions();
                                        }
                                        ZbTooltip {
                                            visible: switchButton.hovered
                                            text: "Switch to session"
                                        }
                                    }
                                    ZbButton {
                                        id: deleteButton
                                        visible: modelData !== prefsWindow.sessionInfo.current
                                        iconName: "trash"
                                        iconSize: 14
                                        destructive: true
                                        onClicked: {
                                            prefsWindow.sessionToDelete = modelData;
                                            deleteSessionConfirm.open();
                                        }
                                        ZbTooltip {
                                            visible: deleteButton.hovered
                                            text: "Delete session"
                                        }
                                    }
                                }
                            }
                        }
                        ZbDivider { Layout.fillWidth: true }
                        RowLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.topMargin: Theme.grid * 3
                            Layout.bottomMargin: Theme.grid * 3
                            spacing: Theme.grid * 3
                            ZbTextField {
                                id: newSessionField
                                Layout.fillWidth: true
                                placeholderText: "New session name"
                                onAccepted: createSessionButton.clicked()
                            }
                            ZbButton {
                                id: createSessionButton
                                text: "Create"
                                enabled: newSessionField.text.trim().length > 0
                                onClicked: {
                                    const err = controller.create_session(newSessionField.text.trim());
                                    prefsWindow.sessionError = err;
                                    if (err === "") {
                                        newSessionField.text = "";
                                        prefsWindow.loadSessions();
                                    }
                                }
                            }
                        }
                        Text {
                            visible: prefsWindow.sessionError !== ""
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.bottomMargin: Theme.grid * 3
                            wrapMode: Text.Wrap
                            text: prefsWindow.sessionError
                            font.family: Theme.fontSans
                            font.pixelSize: Theme.sizeCaption
                            color: Theme.textDestructive
                        }
                    }

                    SettingsSection {
                        label: "General"

                        ToggleRow {
                            title: "Start minimized to tray"
                            description: "Launch with the window hidden; show it from the tray icon."
                            key: "start_minimized"
                            fallback: false
                        }
                        ZbDivider { Layout.fillWidth: true }
                        ToggleRow {
                            title: "Close to tray"
                            description: "The window close button hides ZestBay instead of quitting."
                            key: "close_to_tray"
                            fallback: false
                        }
                        ZbDivider { Layout.fillWidth: true }
                        ToggleRow {
                            title: "Auto-learn patchbay rules"
                            description: "Create or update a rule whenever you connect ports by hand."
                            key: "auto_learn_rules"
                            fallback: true
                        }
                    }

                    SettingsSection {
                        label: "Plugin folders"
                        hint: "LV2, CLAP, VST3, VST2 and LADSPA search paths. Changes rescan right away."
                        filterRows: false

                        Text {
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.topMargin: Theme.grid * 3
                            Layout.bottomMargin: Theme.grid * 3
                            wrapMode: Text.WordWrap
                            font.family: Theme.fontSans
                            font.pixelSize: Theme.sizeCaption
                            color: Theme.textMuted
                            text: controller.plugins_rescanning
                                ? "Rescanning plugins\u2026 " + Math.floor(controller.plugin_rescan_progress * 100) + "%"
                                : "Folders are searched in this order: command line, your folders, the format's environment variable, then the standard locations. Subfolders are included."
                        }

                        Repeater {
                            model: prefsWindow.pluginPaths
                            delegate: ColumnLayout {
                                id: formatBlock
                                required property var modelData
                                readonly property string formatKey: modelData.key
                                Layout.fillWidth: true
                                spacing: 0

                                ZbDivider { Layout.fillWidth: true }

                                RowLayout {
                                    Layout.fillWidth: true
                                    Layout.leftMargin: Theme.grid * 4
                                    Layout.rightMargin: Theme.grid * 4
                                    Layout.topMargin: Theme.grid * 3
                                    Layout.bottomMargin: Theme.grid * 2
                                    spacing: Theme.grid * 4

                                    RowText {
                                        Layout.fillWidth: true
                                        title: formatBlock.modelData.label
                                        description: formatBlock.modelData.standard_overridden
                                            ? "Standard locations are off for this run (--no-standard-plugin-paths)."
                                            : formatBlock.modelData.env_replaces_standard
                                            ? "$" + formatBlock.modelData.env_var + " is set, so it is searched instead of the standard locations."
                                            : "Also search the standard " + formatBlock.modelData.label + " locations."
                                    }
                                    ZbSwitch {
                                        Layout.alignment: Qt.AlignVCenter
                                        checked: formatBlock.modelData.standard
                                        onToggled: {
                                            prefsWindow.setStandardPluginPaths(formatBlock.formatKey, checked);
                                            checked = Qt.binding(() => formatBlock.modelData.standard);
                                        }
                                    }
                                }

                                Text {
                                    Layout.fillWidth: true
                                    Layout.leftMargin: Theme.grid * 4
                                    Layout.rightMargin: Theme.grid * 4
                                    Layout.bottomMargin: Theme.grid * 2
                                    visible: formatBlock.modelData.standard && !formatBlock.modelData.standard_overridden && !formatBlock.modelData.env_replaces_standard
                                    wrapMode: Text.WrapAnywhere
                                    font.family: Theme.fontMono
                                    font.pixelSize: Theme.sizeCaption
                                    color: Theme.textMuted
                                    text: prefsWindow.dirLines(formatBlock.modelData.standard_dirs)
                                }

                                Text {
                                    Layout.fillWidth: true
                                    Layout.leftMargin: Theme.grid * 4
                                    Layout.rightMargin: Theme.grid * 4
                                    Layout.bottomMargin: Theme.grid * 2
                                    visible: formatBlock.modelData.env_dirs.length > 0
                                    wrapMode: Text.WrapAnywhere
                                    font.family: Theme.fontMono
                                    font.pixelSize: Theme.sizeCaption
                                    color: Theme.textMuted
                                    text: "From $" + formatBlock.modelData.env_var + ":\n" + prefsWindow.dirLines(formatBlock.modelData.env_dirs)
                                }

                                Text {
                                    Layout.fillWidth: true
                                    Layout.leftMargin: Theme.grid * 4
                                    Layout.rightMargin: Theme.grid * 4
                                    Layout.bottomMargin: Theme.grid * 2
                                    visible: formatBlock.modelData.cli_dirs.length > 0
                                    wrapMode: Text.WrapAnywhere
                                    font.family: Theme.fontMono
                                    font.pixelSize: Theme.sizeCaption
                                    color: Theme.textMuted
                                    text: "From the command line (this run only):\n" + prefsWindow.dirLines(formatBlock.modelData.cli_dirs)
                                }

                                Repeater {
                                    model: formatBlock.modelData.extra
                                    delegate: RowLayout {
                                        id: extraRow
                                        required property var modelData
                                        Layout.fillWidth: true
                                        Layout.leftMargin: Theme.grid * 4
                                        Layout.rightMargin: Theme.grid * 4
                                        Layout.bottomMargin: Theme.grid
                                        spacing: Theme.grid * 3
                                        Text {
                                            Layout.fillWidth: true
                                            text: extraRow.modelData.path
                                            elide: Text.ElideMiddle
                                            font.family: Theme.fontMono
                                            font.pixelSize: Theme.sizeCaption
                                            color: Theme.textPrimary
                                        }
                                        Text {
                                            visible: !extraRow.modelData.exists
                                            text: "missing"
                                            font.family: Theme.fontSans
                                            font.pixelSize: Theme.sizeCaption
                                            color: Theme.textDestructive
                                        }
                                        ZbButton {
                                            id: removePathButton
                                            iconName: "trash"
                                            iconSize: 14
                                            destructive: true
                                            onClicked: prefsWindow.removePluginPath(formatBlock.formatKey, extraRow.modelData.path)
                                            ZbTooltip {
                                                visible: removePathButton.hovered
                                                text: "Remove folder"
                                            }
                                        }
                                    }
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    Layout.leftMargin: Theme.grid * 4
                                    Layout.rightMargin: Theme.grid * 4
                                    Layout.topMargin: Theme.grid
                                    Layout.bottomMargin: Theme.grid * 3
                                    spacing: Theme.grid * 3
                                    ZbTextField {
                                        id: newPathField
                                        Layout.fillWidth: true
                                        placeholderText: "Add a folder, e.g. ~/plugins/" + formatBlock.formatKey
                                        onAccepted: addPathButton.clicked()
                                    }
                                    ZbButton {
                                        text: "Browse\u2026"
                                        onClicked: {
                                            prefsWindow.folderPickFormat = formatBlock.formatKey;
                                            pluginFolderDialog.open();
                                        }
                                    }
                                    ZbButton {
                                        id: addPathButton
                                        text: "Add"
                                        enabled: newPathField.text.trim().length > 0
                                        onClicked: {
                                            if (prefsWindow.addPluginPath(formatBlock.formatKey, newPathField.text))
                                                newPathField.text = "";
                                        }
                                    }
                                }

                                Text {
                                    readonly property string message: prefsWindow.pluginPathErrors[formatBlock.formatKey] || ""
                                    visible: message !== ""
                                    Layout.fillWidth: true
                                    Layout.leftMargin: Theme.grid * 4
                                    Layout.rightMargin: Theme.grid * 4
                                    Layout.bottomMargin: Theme.grid * 3
                                    wrapMode: Text.Wrap
                                    text: message
                                    font.family: Theme.fontSans
                                    font.pixelSize: Theme.sizeCaption
                                    color: Theme.textDestructive
                                }
                            }
                        }
                    }

                    SettingsSection {
                        id: volumeSection
                        label: "Master volume"
                        hint: "Mark a node as the master volume from its right-click menu. Without one, the default node is used."
                        property string shortcutStatus: "off"

                        Timer {
                            interval: 1000
                            repeat: true
                            running: prefsWindow.visible
                            triggeredOnStart: true
                            onTriggered: volumeSection.shortcutStatus = prefsWindow.controller.volume_shortcuts_status()
                        }

                        ToggleRow {
                            title: "Global volume shortcuts"
                            description: "Ask the desktop for system-wide Master volume up, down and mute shortcuts. Your desktop may already use the volume keys: assign them to ZestBay in its shortcut settings."
                            key: "volume_shortcuts"
                            fallback: false
                        }
                        Text {
                            visible: volumeSection.shortcutStatus !== "off"
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.bottomMargin: Theme.grid * 2
                            wrapMode: Text.Wrap
                            font.family: Theme.fontSans
                            font.pixelSize: Theme.sizeCaption
                            color: volumeSection.shortcutStatus.indexOf("unavailable") === 0 ? Theme.textDestructive : Theme.textMuted
                            text: volumeSection.shortcutStatus === "active" ? "Registered with the desktop."
                                : volumeSection.shortcutStatus === "starting" ? "Waiting for the desktop…"
                                : "Not available: " + volumeSection.shortcutStatus.replace(/^unavailable: /, "") + ". Bind your volume keys to zbctl master +5%, zbctl master -5% and zbctl master --mute instead."
                        }
                        ZbDivider { Layout.fillWidth: true }
                        ToggleRow {
                            title: "Show volumes in dB"
                            description: "Show volume levels in decibels instead of percent on nodes, in the mixer, in the tray and in the volume pop-up. 100% is 0 dB. Plugin volumes that aren't a gain stay in percent."
                            key: "volume_in_db"
                            fallback: false
                        }
                        ZbDivider { Layout.fillWidth: true }
                        ToggleRow {
                            title: "Volume pop-up"
                            description: "Show a notification with the new level when the tray icons, the volume shortcuts or zbctl master change a volume."
                            key: "volume_osd"
                            fallback: true
                        }
                        ZbDivider { Layout.fillWidth: true }
                        ToggleRow {
                            title: "Reverse tray scroll"
                            description: "Swap which way scrolling on the tray icons changes the volume. Trays disagree on the direction; ZestBay guesses from your desktop."
                            key: "tray_scroll_reverse"
                            fallback: false
                        }
                        ZbDivider { Layout.fillWidth: true }
                        NumberRow {
                            title: "Volume step (%)"
                            description: "How much one scroll notch, shortcut press or tray step changes the volume in percent. 1–25."
                            key: "volume_step_percent"
                            fallback: 5
                        }
                        ZbDivider { Layout.fillWidth: true }
                        NumberRow {
                            title: "Volume step (dB)"
                            description: "The step used instead while volumes show in dB. Stepping below -60 dB goes silent. 1–12."
                            key: "volume_step_db"
                            fallback: 2
                        }
                    }

                    SettingsSection {
                        label: "Remote control (OSC)"
                        hint: "Control plugins and volumes over UDP. Links can't be controlled."

                        ToggleRow {
                            title: "Enable OSC"
                            description: "Listen for OSC messages. Changes apply immediately."
                            key: "osc_enabled"
                            fallback: false
                        }
                        ZbDivider { Layout.fillWidth: true }
                        NumberRow {
                            title: "UDP port"
                            description: "1024\u201365535."
                            key: "osc_port"
                            fallback: 9000
                        }
                        ZbDivider { Layout.fillWidth: true }
                        ToggleRow {
                            title: "Accept from other devices"
                            description: "Listen on the network instead of only on this computer. There is no password, so anyone who can reach the port can control your plugins."
                            key: "osc_listen_all"
                            fallback: false
                        }
                        ZbDivider { Layout.fillWidth: true }
                        Text {
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.topMargin: Theme.grid * 3
                            Layout.bottomMargin: Theme.grid * 3
                            wrapMode: Text.Wrap
                            font.family: Theme.fontMono
                            font.pixelSize: Theme.sizeCaption
                            color: Theme.textMuted
                            text: "/zestbay/plugins\n"
                                + "/zestbay/plugin/<name>/enable <1|0>\n"
                                + "/zestbay/plugin/<name>/bypass <1|0>\n"
                                + "/zestbay/plugin/<name>/toggle\n"
                                + "/zestbay/plugin/<name>/param/<param> <value>\n"
                                + "/zestbay/plugin/<name>/param/<param>/normalized <0..1>\n"
                                + "/zestbay/plugin/<name>/preset <preset name>\n"
                                + "/zestbay/plugin/<name>/params\n"
                                + "/zestbay/nodes\n"
                                + "/zestbay/node/<node>/volume <0..1>\n"
                                + "/zestbay/node/<node>/mute [1|0]\n"
                                + "/zestbay/master/volume <0..1>\n"
                                + "/zestbay/master/step <n>\n"
                                + "/zestbay/master/up, /zestbay/master/down\n"
                                + "/zestbay/master/mute [1|0]\n\n"
                                + "<name>: the plugin's name in lowercase, _ for spaces.\n"
                                + "<node>: a node's name the same way, or its id.\n"
                                + "<param>: parameter symbol, name or port index."
                        }
                    }

                    SettingsSection {
                        label: "Appearance"

                        RowLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.topMargin: Theme.grid * 3
                            Layout.bottomMargin: Theme.grid * 3
                            spacing: Theme.grid * 4

                            RowText {
                                Layout.fillWidth: true
                                title: "Theme"
                                description: "System follows the desktop's colour scheme."
                            }
                            ZbSegmented {
                                id: themeSegmented
                                Layout.alignment: Qt.AlignVCenter
                                model: ["System", "Dark", "Light"]
                                currentIndex: prefsWindow.themeIndex()
                                onActivated: index => prefsWindow.setTheme(prefsWindow.themeModes[index])
                            }
                        }
                        ZbDivider { Layout.fillWidth: true }
                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.topMargin: Theme.grid * 3
                            Layout.bottomMargin: Theme.grid * 3
                            spacing: Theme.grid * 2
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Theme.grid * 4
                                RowText {
                                    Layout.fillWidth: true
                                    title: "Palette"
                                    description: "Colours for the whole app. Each palette has a dark and a light version, picked by Theme. Your own themes are .css files in the themes folder; they show up here and reload as soon as the file changes."
                                }
                                ZbButton {
                                    id: paletteButton
                                    Layout.alignment: Qt.AlignVCenter
                                    text: Theme.paletteNames[prefsWindow.paletteIndex()] || "Zest"
                                    trailingIconName: "chevronDown"
                                    onClicked: paletteMenu.opened ? paletteMenu.close() : paletteMenu.open()

                                    ZbMenu {
                                        id: paletteMenu
                                        y: paletteButton.height + 4

                                        Instantiator {
                                            model: Theme.paletteIds
                                            delegate: ZbMenuItem {
                                                required property var modelData
                                                required property int index
                                                text: Theme.paletteNames[index] || modelData
                                                selected: Theme.palette === modelData
                                                onTriggered: prefsWindow.setPalette(modelData)
                                            }
                                            onObjectAdded: (index, object) => paletteMenu.insertItem(index, object)
                                            onObjectRemoved: (index, object) => paletteMenu.removeItem(object)
                                        }
                                    }
                                }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Theme.grid * 2
                                Text {
                                    Layout.fillWidth: true
                                    text: prefsWindow.themesFolder
                                    elide: Text.ElideMiddle
                                    font.family: Theme.fontMono
                                    font.pixelSize: Theme.sizeCaption
                                    color: Theme.textMuted
                                }
                                ZbButton {
                                    text: "Open themes folder"
                                    onClicked: Qt.openUrlExternally("file://" + prefsWindow.themesFolder)
                                }
                            }
                        }
                    }

                    SettingsSection {
                        label: "Graph"

                        RowLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.topMargin: Theme.grid * 3
                            Layout.bottomMargin: Theme.grid * 3
                            spacing: Theme.grid * 4
                            RowText {
                                Layout.fillWidth: true
                                title: "Graph density"
                                description: "How far apart nodes are. Auto layout and newly placed nodes leave this much room between nodes. None is highlighted when Node spacing is set to a value of its own."
                            }
                            ZbSegmented {
                                id: densitySegmented
                                Layout.alignment: Qt.AlignVCenter
                                model: ["Compact", "Normal", "Spacious"]
                                currentIndex: prefsWindow.densityIndex()
                                onActivated: index => prefsWindow.setDensity(prefsWindow.densityPresets[index])
                            }
                        }
                        ZbDivider { Layout.fillWidth: true }
                        SliderRow {
                            title: "Node spacing"
                            description: "Graph density in pixels: the gap between stacked nodes (at 100 % zoom); columns are 2.5\u00d7 as far apart. With snap to grid on, gaps round up to the grid. Run Auto layout to re-space the nodes already on the canvas."
                            key: "node_spacing_px"
                            from: 4
                            to: 96
                            stepSize: 1
                            fallback: 20
                            unit: "px"
                        }
                        ZbDivider { Layout.fillWidth: true }
                        SliderRow {
                            title: "Wrap tall columns"
                            description: "Auto layout splits a column with more nodes than this into a grid of side-by-side columns, so long stacks of apps or devices take less height. Off keeps every column in one stack."
                            key: "column_wrap"
                            from: 0
                            to: 20
                            stepSize: 1
                            fallback: 0
                            unit: "nodes"
                            zeroText: "Off"
                        }
                        ZbDivider { Layout.fillWidth: true }
                        RowLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.topMargin: Theme.grid * 3
                            Layout.bottomMargin: Theme.grid * 3
                            spacing: Theme.grid * 4
                            RowText {
                                Layout.fillWidth: true
                                title: "Card density"
                                description: "How big the node cards are. Compact packs more nodes on screen; Spacious makes ports easier to hit. Text sizes stay the same. None is highlighted when Card row height is set to a value of its own."
                            }
                            ZbSegmented {
                                id: cardSegmented
                                Layout.alignment: Qt.AlignVCenter
                                model: ["Compact", "Normal", "Spacious"]
                                currentIndex: prefsWindow.cardIndex()
                                onActivated: index => prefsWindow.setCardDensity(prefsWindow.cardPresets[index])
                            }
                        }
                        ZbDivider { Layout.fillWidth: true }
                        SliderRow {
                            title: "Card row height"
                            description: "Card density in pixels: the height of one port row; the header, footer, padding, pins and width of a card follow it. Cards that end up overlapping are pushed apart."
                            key: "card_row_px"
                            from: 16
                            to: 32
                            stepSize: 1
                            fallback: 22
                            unit: "px"
                        }
                        ZbDivider { Layout.fillWidth: true }
                        RowLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.topMargin: Theme.grid * 3
                            Layout.bottomMargin: Theme.grid * 3
                            spacing: Theme.grid * 4
                            RowText {
                                Layout.fillWidth: true
                                title: "Wire style"
                                description: "How wires are drawn. Circuit uses right angles with rounded corners and gives side-by-side wires their own lanes, which keeps dense graphs readable."
                            }
                            ZbSegmented {
                                id: wireSegmented
                                Layout.alignment: Qt.AlignVCenter
                                model: ["Curved", "Straight", "Stepped", "Circuit"]
                                currentIndex: prefsWindow.wireStyleIndex()
                                onActivated: index => prefsWindow.setWireStyle(prefsWindow.wireStyles[index])
                            }
                        }
                        ZbDivider { Layout.fillWidth: true }
                        RowLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.topMargin: Theme.grid * 3
                            Layout.bottomMargin: Theme.grid * 3
                            spacing: Theme.grid * 4
                            RowText {
                                Layout.fillWidth: true
                                title: "Scroll wheel"
                                description: "What the scroll wheel does on the canvas. Hold Ctrl to do the other one. Sideways scrolling (Shift+scroll, a tilting wheel or a touchpad swipe) always pans, and touchpad scrolling pans in both modes: pinch or Ctrl+scroll to zoom. The same switch is in the top bar."
                            }
                            ZbSegmented {
                                id: wheelSegmented
                                Layout.alignment: Qt.AlignVCenter
                                model: ["Zoom", "Pan"]
                                currentIndex: Math.max(0, prefsWindow.wheelModes.indexOf(prefsWindow.currentWheelMode))
                                onActivated: index => {
                                    prefsWindow.wheelModeChanged(prefsWindow.wheelModes[index]);
                                    wheelSegmented.currentIndex = Qt.binding(() => Math.max(0, prefsWindow.wheelModes.indexOf(prefsWindow.currentWheelMode)));
                                }
                            }
                        }
                        ZbDivider { Layout.fillWidth: true }
                        RowLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: Theme.grid * 4
                            Layout.rightMargin: Theme.grid * 4
                            Layout.topMargin: Theme.grid * 3
                            Layout.bottomMargin: Theme.grid * 3
                            spacing: Theme.grid * 4
                            RowText {
                                Layout.fillWidth: true
                                title: "Drag on empty canvas"
                                description: "What a left-drag on empty canvas does. Hold Shift to do the other one, or press W on the canvas to switch. Holding Space always pans, and middle-drag always pans."
                            }
                            ZbSegmented {
                                id: dragSegmented
                                Layout.alignment: Qt.AlignVCenter
                                model: ["Pan", "Select"]
                                currentIndex: Math.max(0, prefsWindow.dragActions.indexOf(prefsWindow.currentDragAction))
                                onActivated: index => {
                                    prefsWindow.dragActionChanged(prefsWindow.dragActions[index]);
                                    dragSegmented.currentIndex = Qt.binding(() => Math.max(0, prefsWindow.dragActions.indexOf(prefsWindow.currentDragAction)));
                                }
                            }
                        }
                        ZbDivider { Layout.fillWidth: true }
                        ToggleRow {
                            title: "Gradient wires"
                            description: "Audio wires fade from the source node's colour to the destination's (set a node's colour from its right-click menu). MIDI and video wires keep their signal colours."
                            key: "gradient_wires"
                            fallback: false
                        }
                        ZbDivider { Layout.fillWidth: true }
                        ToggleRow {
                            title: "Show media names"
                            description: "Show what a playing stream is, such as the Firefox tab title, next to the app name on stream nodes."
                            key: "media_names"
                            fallback: false
                        }
                        ZbDivider { Layout.fillWidth: true }
                        SliderRow {
                            title: "Maximum node width"
                            description: "Nodes widen to fit their names and port names, up to this width (at 100 % zoom). Names that still don't fit end in \u2026 and show in full when you hover the title. At the lowest setting nodes keep a fixed width."
                            key: "node_max_width_px"
                            from: 184
                            to: 640
                            stepSize: 8
                            fallback: 320
                            unit: "px"
                        }
                        ZbDivider { Layout.fillWidth: true }
                        ToggleRow {
                            title: "Snap to grid"
                            description: "Keep every node on the grid when dragging, placing and running Auto layout."
                            key: "snap_to_grid"
                            fallback: true
                        }
                        ZbDivider { Layout.fillWidth: true }
                        SliderRow {
                            title: "Grid size"
                            description: "Spacing of the grid and its dots (at 100 % zoom)."
                            key: "grid_size_px"
                            from: 8
                            to: 96
                            stepSize: 4
                            fallback: 24
                            unit: "px"
                        }
                        ZbDivider { Layout.fillWidth: true }
                        SliderRow {
                            title: "Snap gap"
                            description: "Space left between nodes when Shift-dragging snaps one above, below or beside another (at 100 % zoom). Not used while snap to grid is on."
                            key: "snap_gap_px"
                            from: 0
                            to: 48
                            stepSize: 1
                            fallback: 10
                            unit: "px"
                        }
                    }

                    SettingsSection {
                        label: "Timing"
                        hint: "Trade responsiveness against reliability."

                        SliderRow {
                            title: "Rule settle time"
                            description: "Wait this long after the graph stops changing before applying rules. Higher is safer on slow hardware."
                            key: "rule_settle_ms"
                            from: 0
                            to: 2000
                            stepSize: 50
                            fallback: 500
                        }
                        ZbDivider { Layout.fillWidth: true }
                        SliderRow {
                            title: "Poll interval"
                            description: "How often the UI checks for PipeWire events. Lower is smoother but uses more CPU."
                            key: "poll_interval_ms"
                            from: 16
                            to: 500
                            stepSize: 1
                            fallback: 100
                        }
                        ZbDivider { Layout.fillWidth: true }
                        SliderRow {
                            title: "Parameter save debounce"
                            description: "Wait this long after the last parameter change before writing to disk."
                            key: "params_persist_ms"
                            from: 100
                            to: 10000
                            stepSize: 100
                            fallback: 1000
                        }
                    }

                    SettingsSection {
                        label: "Advanced"
                        hint: "Rarely needed; some take effect after a restart."

                        ToggleRow {
                            title: "Hide unnamed nodes"
                            description: "Leave out nodes that have no name of their own, such as the level-meter streams pavucontrol creates."
                            key: "hide_unnamed_nodes"
                            fallback: true
                        }
                        ZbDivider { Layout.fillWidth: true }
                        ToggleRow {
                            title: "Let idle devices sleep"
                            description: "Mark effect plugins as passive, so a mic or output linked only through plugins can suspend when nothing else uses it. Off keeps chains like mic \u2192 effect \u2192 headset running. Applies to plugins added or reloaded afterwards."
                            key: "passive_plugins"
                            fallback: false
                        }
                        ZbDivider { Layout.fillWidth: true }
                        SliderRow {
                            title: "Link save debounce"
                            description: "Wait this long after the last link change before saving plugin connections to disk."
                            key: "links_persist_ms"
                            from: 100
                            to: 10000
                            stepSize: 100
                            fallback: 2000
                        }
                        ZbDivider { Layout.fillWidth: true }
                        SliderRow {
                            title: "PipeWire tick interval"
                            description: "How often the PipeWire thread checks for pending operations. Lower reduces link latency. Requires restart."
                            key: "pw_tick_interval_ms"
                            from: 1
                            to: 200
                            stepSize: 1
                            fallback: 10
                        }
                        ZbDivider { Layout.fillWidth: true }
                        SliderRow {
                            title: "Plugin operation cooldown"
                            description: "Minimum gap between heavy operations (plugin add/remove). Connecting and disconnecting are always instant. Requires restart."
                            key: "pw_operation_cooldown_ms"
                            from: 10
                            to: 1000
                            stepSize: 10
                            fallback: 50
                        }
                    }
                }
            }

            ZbScrollBar {
                id: prefsScrollBar
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                anchors.right: parent.right
                anchors.rightMargin: Theme.dialogPadding - Theme.scrollBarWidth - Theme.scrollGap
            }
        }

        ZbDivider { Layout.fillWidth: true }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.dialogPadding
            Layout.rightMargin: Theme.dialogPadding
            Layout.topMargin: Theme.grid * 4
            Layout.bottomMargin: Theme.grid * 5
            spacing: Theme.grid * 2

            ZbButton {
                text: "Reset to defaults"
                onClicked: prefsWindow.resetToDefaults()
            }
            Item { Layout.fillWidth: true }
            Text {
                text: prefsWindow.readOnly ? "Started with --no-save: changes apply but won't be saved." : "Changes apply immediately."
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeCaption
                color: Theme.textMuted
            }
        }
    }
}

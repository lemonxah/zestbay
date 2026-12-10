import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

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
        graphSection.densitySegmented.currentIndex = Qt.binding(() => prefsWindow.densityIndex());
    }
    function setCardDensity(px) {
        setPref("card_row_px", px);
        graphSection.cardSegmented.currentIndex = Qt.binding(() => prefsWindow.cardIndex());
    }

    property var prefs: ({})
    property var pluginPaths: []
    property var pluginPathErrors: ({})
    property string folderPickFormat: ""
    property var folderPicker: null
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
    readonly property var recoveryModes: ["silent", "bypass", "direct"]
    readonly property var wheelModes: ["zoom", "pan"]
    property string currentWheelMode: "zoom"
    readonly property var dragActions: ["pan", "select"]
    property string currentDragAction: "pan"

    function wireStyleIndex() {
        return Math.max(0, wireStyles.indexOf(pref("wire_style", "bezier")));
    }

    function recoveryIndex() {
        return Math.max(0, recoveryModes.indexOf(pref("plugin_recovery", "silent")));
    }

    function setRecovery(mode) {
        setPref("plugin_recovery", mode);
        generalSection.recoverySegmented.currentIndex = Qt.binding(() => prefsWindow.recoveryIndex());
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
        graphSection.wireSegmented.currentIndex = Qt.binding(() => prefsWindow.wireStyleIndex());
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

    function browsePluginFolder(format) {
        folderPickFormat = format;
        if (!folderPicker)
            folderPicker = createFolderPicker();
        if (folderPicker)
            folderPicker.open();
        else
            setPluginPathError(format, "The folder picker needs the Qt module QtQuick.Dialogs. Type the folder's path instead.");
    }

    function createFolderPicker() {
        const component = Qt.createComponent("PrefsFolderPicker.qml");
        if (component.status !== Component.Ready) {
            console.warn(component.errorString());
            return null;
        }
        const picker = component.createObject(prefsWindow, {
            parentWindow: prefsWindow
        });
        picker.accepted.connect(() => addPluginPath(folderPickFormat, String(picker.selectedFolder)));
        return picker;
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

    function confirmDeleteSession(name) {
        sessionToDelete = name;
        deleteSessionConfirm.open();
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
        appearanceSection.themeSegmented.currentIndex = Qt.binding(() => prefsWindow.themeIndex());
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
        graphSection.wireSegmented.currentIndex = Qt.binding(() => prefsWindow.wireStyleIndex());
        wheelModeChanged(pref("wheel_mode", "zoom"));
        graphSection.wheelSegmented.currentIndex = Qt.binding(() => Math.max(0, prefsWindow.wheelModes.indexOf(prefsWindow.currentWheelMode)));
        dragActionChanged(pref("drag_action", "pan"));
        graphSection.dragSegmented.currentIndex = Qt.binding(() => Math.max(0, prefsWindow.dragActions.indexOf(prefsWindow.currentDragAction)));
        Theme.mode = "system";
        appearanceSection.themeSegmented.currentIndex = Qt.binding(() => prefsWindow.themeIndex());
    }

    function formatNumber(n) {
        const s = String(n);
        return s.length > 4 ? s.replace(/\B(?=(\d{3})+(?!\d))/g, " ") : s;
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

                    PrefsSessionSection {
                        dialog: prefsWindow
                    }

                    PrefsGeneralSection {
                        id: generalSection
                        dialog: prefsWindow
                    }

                    PrefsPluginFoldersSection {
                        dialog: prefsWindow
                    }

                    PrefsVolumeSection {
                        dialog: prefsWindow
                    }

                    PrefsOscSection {
                        dialog: prefsWindow
                    }

                    PrefsAppearanceSection {
                        id: appearanceSection
                        dialog: prefsWindow
                    }

                    PrefsGraphSection {
                        id: graphSection
                        dialog: prefsWindow
                    }

                    PrefsTimingSection {
                        dialog: prefsWindow
                    }

                    PrefsAdvancedSection {
                        dialog: prefsWindow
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

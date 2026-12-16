import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ZbWindow {
    id: extWindow
    title: "Extensions"
    width: 820
    height: 640
    minimumWidth: 560
    minimumHeight: 420
    visible: false

    required property var controller

    property int page: 0
    property var installed: []
    property var catalog: ({ state: "empty", error: "", entries: [], busy: null, last: null, source: "" })
    property string actionError: ""
    property string folder: ""
    readonly property bool working: catalog.state === "loading" || (catalog.busy !== null && catalog.busy !== undefined)
    readonly property int updates: installed.filter(e => !!e.update).length

    function loadInstalled() {
        try {
            installed = JSON.parse(controller.get_extensions_json());
        } catch (e) {
            installed = [];
        }
    }

    function loadCatalog() {
        try {
            catalog = JSON.parse(controller.extension_catalog_json(searchBox.text));
        } catch (e) {
            catalog = { state: "failed", error: String(e), entries: [], busy: null, last: null, source: "" };
        }
    }

    function reload() {
        loadInstalled();
        loadCatalog();
    }

    function open() {
        actionError = "";
        searchBox.text = "";
        folder = controller.extensions_folder();
        controller.refresh_extension_catalog(false);
        reload();
        page = installed.length === 0 ? 1 : 0;
        visible = true;
        raise();
        requestActivate();
    }

    function install(id) {
        actionError = controller.install_extension(id);
        reload();
    }

    function uninstall(id) {
        actionError = controller.uninstall_extension(id);
        reload();
    }

    function setEnabled(id, on) {
        actionError = controller.set_extension_enabled(id, on);
        reload();
    }

    function restart(id) {
        actionError = controller.restart_extension(id);
        reload();
    }

    Connections {
        target: extWindow.controller
        function onExtensions_changed() {
            if (extWindow.visible)
                extWindow.reload();
        }
    }

    Shortcut {
        sequence: "Escape"
        enabled: extWindow.visible
        onActivated: extWindow.visible = false
    }

    component Caption: Text {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        visible: text !== ""
        font.family: Theme.fontSans
        font.pixelSize: Theme.sizeCaption
        color: Theme.textMuted
    }

    component Title: RowLayout {
        id: titleRow
        property var ext
        property bool showInstalled: false
        spacing: Theme.grid * 2
        Text {
            text: titleRow.ext.name + (titleRow.ext.version ? " " + titleRow.ext.version : "")
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            font.weight: Font.DemiBold
            color: Theme.textPrimary
        }
        ZbBadge {
            small: true
            text: titleRow.ext.control ? "can change your setup" : "read only"
            tone: titleRow.ext.control ? "orange" : "neutral"
        }
        ZbBadge {
            small: true
            visible: titleRow.showInstalled && !!titleRow.ext.installed && !titleRow.ext.update
            text: "installed"
        }
        ZbBadge {
            small: true
            visible: !!titleRow.ext.update
            text: "update " + (typeof titleRow.ext.update === "string" ? titleRow.ext.update : titleRow.ext.version)
            tone: "teal"
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Theme.dialogPadding
        spacing: 16

        ZbDialogHeader {
            title: "Extensions"
            subtitle: extWindow.installed.length + " installed" + (extWindow.updates > 0 ? " · " + extWindow.updates + (extWindow.updates === 1 ? " update" : " updates") : "")
            ZbSegmented {
                id: pageSwitch
                model: ["Installed", "Browse"]
                currentIndex: extWindow.page
                onActivated: index => extWindow.page = index
            }
        }

        Text {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeCaption
            color: extWindow.actionError !== "" || (extWindow.page === 1 && extWindow.catalog.state === "failed") ? Theme.textDestructive : Theme.textMuted
            text: {
                if (extWindow.actionError !== "")
                    return extWindow.actionError;
                if (extWindow.page === 0)
                    return "Extensions are programs that add tray and node menu items and react to changes. They run as you, with your permissions. New ones stay off until you switch them on.";
                if (extWindow.catalog.state === "loading")
                    return "Loading the extension list…";
                if (extWindow.catalog.state === "failed")
                    return "Could not load the extension list: " + extWindow.catalog.error;
                if (extWindow.catalog.busy)
                    return "Installing " + extWindow.catalog.busy + "…";
                const last = extWindow.catalog.last;
                if (last && !last.ok)
                    return last.id + ": " + last.message;
                if (last && last.ok) {
                    const done = extWindow.catalog.entries.find(e => e.id === last.id);
                    if (done && !done.enabled)
                        return last.id + " is installed. It stays off until you switch it on under Installed.";
                }
                return "Extensions are written by other people. Read what one does, and its code, before you install it.";
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: extWindow.page === 1
            spacing: Theme.grid * 2
            ZbSearchField {
                id: searchBox
                Layout.fillWidth: true
                placeholderText: "Search by name, author or tag"
                onTextChanged: extWindow.loadCatalog()
            }
            ZbButton {
                id: reloadButton
                iconName: "switch"
                enabled: !extWindow.working
                onClicked: {
                    extWindow.controller.refresh_extension_catalog(true);
                    extWindow.loadCatalog();
                }
                ZbTooltip {
                    visible: reloadButton.hovered
                    text: "Download the list again"
                }
            }
        }

        ZbCard {
            Layout.fillWidth: true
            Layout.fillHeight: true

            ListView {
                id: installedList
                visible: extWindow.page === 0
                anchors.fill: parent
                anchors.margins: 1
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: extWindow.installed
                ScrollBar.vertical: ZbScrollBar {}
                ZbWheelScroll { flickable: installedList }

                Text {
                    anchors.centerIn: parent
                    width: parent.width - Theme.cardPadding * 4
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    visible: installedList.count === 0
                    text: "No extensions installed yet. Find some under Browse."
                    font.family: Theme.fontSans
                    font.pixelSize: Theme.sizeBody
                    color: Theme.textMuted
                }

                delegate: ColumnLayout {
                    id: row
                    required property var modelData
                    required property int index
                    readonly property bool failed: modelData.error !== undefined && modelData.error !== ""
                    readonly property var missing: modelData.missing || []
                    width: ListView.view.width
                    spacing: 0

                    ZbDivider {
                        Layout.fillWidth: true
                        visible: row.index > 0
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.margins: Theme.cardPadding
                        spacing: Theme.grid * 4
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: Theme.grid
                            Title { ext: row.modelData }
                            Caption {
                                text: row.modelData.description || ""
                                color: Theme.textSecondary
                            }
                            Caption {
                                text: row.missing.length > 0 ? "Needs " + row.missing.join(", ") + ", which is not installed." : ""
                                color: Theme.textDestructive
                            }
                            Caption {
                                text: row.failed ? row.modelData.state + ": " + row.modelData.error : row.modelData.state
                                color: row.failed ? Theme.textDestructive : Theme.textMuted
                            }
                        }
                        ZbButton {
                            visible: !!row.modelData.homepage
                            text: "Code"
                            onClicked: Qt.openUrlExternally(row.modelData.homepage)
                        }
                        ZbButton {
                            id: restartButton
                            visible: !!row.modelData.enabled
                            iconName: "switch"
                            onClicked: extWindow.restart(row.modelData.id)
                            ZbTooltip {
                                visible: restartButton.hovered
                                text: "Restart"
                            }
                        }
                        ZbButton {
                            visible: !!row.modelData.update
                            kind: "primary"
                            text: extWindow.catalog.busy === row.modelData.id ? "Updating…" : "Update"
                            enabled: !extWindow.working
                            onClicked: extWindow.install(row.modelData.id)
                        }
                        ZbButton {
                            visible: !!row.modelData.installed
                            text: "Uninstall"
                            destructive: true
                            enabled: !extWindow.working
                            onClicked: extWindow.uninstall(row.modelData.id)
                        }
                        ZbSwitch {
                            Layout.alignment: Qt.AlignVCenter
                            visible: !!row.modelData.installed
                            checked: !!row.modelData.enabled
                            onToggled: extWindow.setEnabled(row.modelData.id, checked)
                        }
                    }
                }
            }

            ListView {
                id: browseList
                visible: extWindow.page === 1
                anchors.fill: parent
                anchors.margins: 1
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: extWindow.catalog.entries
                ScrollBar.vertical: ZbScrollBar {}
                ZbWheelScroll { flickable: browseList }

                Text {
                    anchors.centerIn: parent
                    visible: browseList.count === 0 && extWindow.catalog.state === "ready"
                    text: searchBox.text !== "" ? "No extensions match" : "The list is empty"
                    font.family: Theme.fontSans
                    font.pixelSize: Theme.sizeBody
                    color: Theme.textMuted
                }

                delegate: ColumnLayout {
                    id: entry
                    required property var modelData
                    required property int index
                    readonly property bool installing: extWindow.catalog.busy === modelData.id
                    width: ListView.view.width
                    spacing: 0

                    ZbDivider {
                        Layout.fillWidth: true
                        visible: entry.index > 0
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.margins: Theme.cardPadding
                        spacing: Theme.grid * 4
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: Theme.grid
                            Title {
                                ext: entry.modelData
                                showInstalled: true
                            }
                            Caption {
                                text: entry.modelData.description
                                color: Theme.textSecondary
                            }
                            Caption {
                                text: {
                                    const parts = [];
                                    if (entry.modelData.author !== "")
                                        parts.push("by " + entry.modelData.author);
                                    if (entry.modelData.license !== "")
                                        parts.push(entry.modelData.license);
                                    if (entry.modelData.tags.length > 0)
                                        parts.push(entry.modelData.tags.join(", "));
                                    return parts.join("  ·  ");
                                }
                            }
                            Caption {
                                text: !entry.modelData.compatible ? "Needs a newer ZestBay."
                                    : entry.modelData.missing.length > 0 ? "Needs " + entry.modelData.missing.join(", ") + ", which is not installed." : ""
                                color: Theme.textDestructive
                            }
                        }
                        ZbButton {
                            visible: entry.modelData.homepage !== ""
                            text: "Code"
                            onClicked: Qt.openUrlExternally(entry.modelData.homepage)
                        }
                        ZbButton {
                            visible: entry.modelData.installed
                            text: "Uninstall"
                            destructive: true
                            enabled: !extWindow.working
                            onClicked: extWindow.uninstall(entry.modelData.id)
                        }
                        ZbButton {
                            visible: !entry.modelData.installed || entry.modelData.update
                            kind: "primary"
                            text: entry.installing ? "Installing…" : entry.modelData.installed ? "Update" : "Install"
                            enabled: !extWindow.working && entry.modelData.compatible
                            onClicked: extWindow.install(entry.modelData.id)
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.grid * 2
            Text {
                Layout.fillWidth: true
                text: extWindow.folder
                elide: Text.ElideMiddle
                font.family: Theme.fontMono
                font.pixelSize: Theme.sizeCaption
                color: Theme.textMuted
            }
            ZbButton {
                text: "Open folder"
                onClicked: Qt.openUrlExternally("file://" + extWindow.controller.extensions_folder())
            }
        }
    }
}

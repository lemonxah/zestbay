import QtQuick
import QtQuick.Layouts

Rectangle {
    id: toolbar
    required property var mainWindow
    required property var controller
    required property var graphView

    signal openNewSession
    signal openSwitchSession
    signal openDeleteSession
    signal openRules
    signal snapshotRules
    signal openPreferences
    signal openPluginManager
    signal openExtensions
    signal openMidiMappings
    signal openCpuOverlay
    signal openRestartPipewire
    signal showShortcuts
    signal openAbout

    readonly property int oneRowWidth: Theme.toolbarPadding * 2 + 11 * 8 + toolbarLogo.implicitWidth + sessionTitle.implicitWidth + 5 + sessionButton.implicitWidth + 12 + searchField.Layout.minimumWidth + addPluginButton.implicitWidth + rulesButton.implicitWidth + tempoButton.implicitWidth + 8 + viewDivider.implicitWidth + 8 + viewTools.implicitWidth + settingsDivider.implicitWidth + 8 + settingsButton.implicitWidth + menuButton.implicitWidth
    readonly property bool twoRows: width < oneRowWidth
    implicitHeight: Theme.toolbarHeight + (twoRows ? Theme.controlHeight + 8 : 0)
    color: Theme.bgPanel

    function focusSearch() {
        searchField.forceActiveFocus();
    }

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
                                toolbar.openNewSession();
                                return;
                            }
                            if (selected)
                                return;
                            mainWindow.pendingSession = modelData.name;
                            toolbar.openSwitchSession();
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
                                toolbar.openDeleteSession();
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
            onClicked: toolbar.openRules()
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

        MainTempoButton {
            id: tempoButton
            controller: toolbar.controller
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
            onClicked: toolbar.openPreferences()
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
                    text: "Snapshot connections…"
                    onTriggered: toolbar.snapshotRules()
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
                    onTriggered: toolbar.openPluginManager()
                }
                ZbMenuItem {
                    text: "Extensions…"
                    onTriggered: toolbar.openExtensions()
                }
                ZbMenuItem {
                    text: "MIDI mappings…"
                    onTriggered: toolbar.openMidiMappings()
                }
                ZbMenuItem {
                    text: "CPU usage…"
                    onTriggered: toolbar.openCpuOverlay()
                }
                ZbMenuSeparator {}
                ZbMenuItem {
                    text: "Restart PipeWire\u2026"
                    onTriggered: toolbar.openRestartPipewire()
                }
                ZbMenuSeparator {}
                ZbMenuItem {
                    text: "Keyboard shortcuts\u2026"
                    shortcutHint: "F1"
                    onTriggered: toolbar.showShortcuts()
                }
                ZbMenuItem {
                    text: "About ZestBay"
                    onTriggered: toolbar.openAbout()
                }
                ZbMenuItem {
                    text: "Quit"
                    shortcutHint: "Ctrl+Q"
                    onTriggered: controller.request_quit()
                }
            }
        }
    }

    MainViewTools {
        id: viewTools
        mainWindow: toolbar.mainWindow
        graphView: toolbar.graphView
        x: toolbar.twoRows ? Theme.toolbarPadding : primaryRow.x + viewSlot.x
        y: toolbar.twoRows ? Theme.toolbarHeight - 2 : (Theme.toolbarHeight - height) / 2
    }
}

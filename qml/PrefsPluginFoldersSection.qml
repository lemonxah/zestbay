import QtQuick
import QtQuick.Layouts

PrefsSection {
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
        text: dialog.controller.plugins_rescanning
            ? "Rescanning plugins\u2026 " + Math.floor(dialog.controller.plugin_rescan_progress * 100) + "%"
            : "Folders are searched in this order: command line, your folders, the format's environment variable, then the standard locations. Subfolders are included."
    }

    Repeater {
        model: dialog.pluginPaths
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

                PrefsRowText {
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
                        dialog.setStandardPluginPaths(formatBlock.formatKey, checked);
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
                text: dialog.dirLines(formatBlock.modelData.standard_dirs)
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
                text: "From $" + formatBlock.modelData.env_var + ":\n" + dialog.dirLines(formatBlock.modelData.env_dirs)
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
                text: "From the command line (this run only):\n" + dialog.dirLines(formatBlock.modelData.cli_dirs)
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
                        onClicked: dialog.removePluginPath(formatBlock.formatKey, extraRow.modelData.path)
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
                    onClicked: dialog.browsePluginFolder(formatBlock.formatKey)
                }
                ZbButton {
                    id: addPathButton
                    text: "Add"
                    enabled: newPathField.text.trim().length > 0
                    onClicked: {
                        if (dialog.addPluginPath(formatBlock.formatKey, newPathField.text))
                            newPathField.text = "";
                    }
                }
            }

            Text {
                readonly property string message: dialog.pluginPathErrors[formatBlock.formatKey] || ""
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

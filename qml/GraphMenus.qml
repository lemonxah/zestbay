import QtQuick
import QtQuick.Controls

Item {
    id: graphMenus
    required property var graph
    anchors.fill: parent

    readonly property var elements: ({
        nodeContextMenu: nodeContextMenu,
        blockContextMenu: blockContextMenu,
        linkContextMenu: linkContextMenu,
        portContextMenu: portContextMenu,
        canvasContextMenu: canvasContextMenu,
        subgraphDialog: subgraphDialog,
        vdevDialog: vdevDialog,
        presetMenu: presetMenu,
        profileMenu: profileMenu,
        presetSaveDialog: presetSaveDialog,
        deleteSelectionDialog: deleteSelectionDialog
    })

    GraphMenuNode {
        id: nodeContextMenu
        graph: graphMenus.graph
        dialogs: ({
            templateNameDialog: templateNameDialog,
            templateNameField: templateNameField,
            renameDialog: renameDialog,
            renameField: renameField,
            deleteSubgraphDialog: deleteSubgraphDialog
        })
    }

    GraphMenuBlock {
        id: blockContextMenu
        graph: graphMenus.graph
    }

    GraphMenuLink {
        id: linkContextMenu
        graph: graphMenus.graph
    }

    GraphMenuPort {
        id: portContextMenu
        graph: graphMenus.graph
        dialogs: ({
            renamePortDialog: renamePortDialog,
            renamePortField: renamePortField
        })
    }

    GraphMenuCanvas {
        id: canvasContextMenu
        graph: graphMenus.graph
    }

    SubgraphDialog {
        id: subgraphDialog
        onSubmitted: cfg => {
            if (mode === "create") {
                var newId = graph.controller.create_subgraph(JSON.stringify(nodeIds), JSON.stringify(cfg));
                if (newId && graph.groupAnchor) {
                    graph.savedLayout["Subgraph:" + newId] = [graph.groupAnchor.x, graph.groupAnchor.y];
                    graph.controller.save_layout(JSON.stringify(graph.savedLayout));
                }
                graph.clearSelection();
            } else {
                graph.controller.update_subgraph(subgraphId, JSON.stringify(cfg));
            }
        }
    }

    VirtualDeviceDialog {
        id: vdevDialog
        onSubmitted: (name, kind, channels) => {
            if (vdevId === "")
                graph.controller.add_virtual_device(name, kind, channels);
            else
                graph.controller.update_virtual_device(vdevId, name, channels);
        }
    }

    GraphMenuProfile {
        id: profileMenu
        graph: graphMenus.graph
    }

    GraphMenuPreset {
        id: presetMenu
        graph: graphMenus.graph
    }

    ZbDialog {
        id: presetSaveDialog
        property string selectedName: ""
        readonly property string trimmed: presetNameField.text.trim()
        readonly property bool exists: graph.presetSaveNames.indexOf(trimmed) >= 0
        title: "Save preset"
        primaryText: exists ? "Replace preset" : "Save as new preset"
        secondaryText: "Cancel"
        width: 380
        primaryEnabled: trimmed.length > 0

        Column {
            width: parent ? parent.width : 320
            spacing: 8
            ZbTextField {
                id: presetNameField
                width: parent.width
                placeholderText: "New preset name"
                onAccepted: if (presetSaveDialog.primaryEnabled)
                    presetSaveDialog.accept()
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeCaption
                color: Theme.textMuted
                text: presetSaveDialog.exists ? "A preset with this name exists; saving replaces its values with the current settings." : "Saves the current parameter values as a new preset for this plugin."
            }
            ZbButton {
                visible: presetSaveDialog.selectedName !== ""
                text: "Update \u201c" + presetSaveDialog.selectedName + "\u201d with the current settings"
                onClicked: {
                    graph.controller.save_plugin_preset(graph.presetSaveNodeId, presetSaveDialog.selectedName);
                    graph.presetChanged();
                    presetSaveDialog.close();
                }
            }
        }
        onAboutToShow: presetNameField.text = ""
        onOpened: presetNameField.forceActiveFocus()
        onAccepted: {
            graph.controller.save_plugin_preset(graph.presetSaveNodeId, trimmed);
            graph.presetChanged();
        }
    }

    ZbDialog {
        id: templateNameDialog
        title: "Save as template"
        primaryText: "Save template"
        secondaryText: "Cancel"
        width: 380
        primaryEnabled: templateNameField.text.trim().length > 0

        Column {
            width: parent ? parent.width : 320
            spacing: 8
            ZbTextField {
                id: templateNameField
                width: parent.width
                placeholderText: "Template name"
                onAccepted: if (templateNameDialog.primaryEnabled)
                    templateNameDialog.accept()
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeCaption
                color: Theme.textMuted
                text: "Saves the plugins with their settings and wiring. Insert it again from Add plugin \u203a Subgraphs."
            }
        }
        onOpened: {
            templateNameField.forceActiveFocus();
            templateNameField.selectAll();
        }
        onAccepted: graph.controller.save_subgraph_template(graph.templateSubgraphId, templateNameField.text.trim())
    }

    ZbDialog {
        id: deleteSubgraphDialog
        property string subgraphId: ""
        property string subgraphName: ""
        property int plugins: 0
        property int nested: 0
        readonly property string contents: {
            var parts = [];
            if (plugins > 0)
                parts.push(graph.counted(plugins, "plugin", "plugins"));
            if (nested > 0)
                parts.push(graph.counted(nested, "nested subgraph", "nested subgraphs"));
            return parts.join(" and ");
        }
        title: "Delete subgraph?"
        primaryText: "Delete"
        secondaryText: "Cancel"
        width: 400
        Text {
            width: parent ? parent.width : 340
            wrapMode: Text.WordWrap
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            color: Theme.textPrimary
            text: deleteSubgraphDialog.contents === ""
                  ? "\u201c" + deleteSubgraphDialog.subgraphName + "\u201d is empty and will be removed."
                  : "\u201c" + deleteSubgraphDialog.subgraphName + "\u201d and everything inside it will be removed: "
                    + deleteSubgraphDialog.contents + ". To keep them, use Ungroup instead."
        }
        onAccepted: graph.controller.delete_subgraph(subgraphId)
    }

    ZbDialog {
        id: deleteSelectionDialog
        title: "Delete selection?"
        primaryText: "Delete"
        secondaryText: "Cancel"
        width: 420
        focus: true
        onOpened: deleteLines.forceActiveFocus()
        Column {
            id: deleteLines
            width: parent ? parent.width : 360
            spacing: 6
            Keys.onReturnPressed: deleteSelectionDialog.accept()
            Keys.onEnterPressed: deleteSelectionDialog.accept()
            Repeater {
                model: deleteSelectionDialog.visible ? graph.deletePlanLines() : []
                Text {
                    required property string modelData
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.family: Theme.fontSans
                    font.pixelSize: Theme.sizeBody
                    color: Theme.textPrimary
                    text: "\u2022  " + modelData
                }
            }
            Text {
                width: parent.width
                topPadding: 6
                wrapMode: Text.WordWrap
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeBody
                color: Theme.textMuted
                text: "Removing can\u2019t be undone."
            }
        }
        onAccepted: graph.performDelete()
        onRejected: graph.deletePlan = null
    }

    ZbDialog {
        id: renameDialog
        title: "Rename plugin"
        primaryText: "Rename"
        secondaryText: "Cancel"
        width: 360

        ZbTextField {
            id: renameField
            width: parent ? parent.width : 300
            placeholderText: "New name"
            onAccepted: renameDialog.accept()
        }

        onOpened: {
            renameField.forceActiveFocus();
            renameField.selectAll();
        }
        onAccepted: {
            var newName = renameField.text.trim();
            if (newName.length > 0 && graph.contextNodeId >= 0) {
                graph.controller.rename_plugin(graph.contextNodeId, newName);
            }
        }
    }

    ZbDialog {
        id: renamePortDialog
        property int portId: -1
        title: "Rename port"
        primaryText: "Rename"
        secondaryText: "Cancel"
        width: 360

        ZbTextField {
            id: renamePortField
            width: parent ? parent.width : 300
            placeholderText: "Port name (empty restores the original)"
            onAccepted: renamePortDialog.accept()
        }

        onOpened: {
            renamePortField.forceActiveFocus();
            renamePortField.selectAll();
        }
        onAccepted: {
            if (portId >= 0) {
                graph.controller.rename_port(portId, renamePortField.text.trim());
                graph.presetChanged();
            }
        }
    }


}

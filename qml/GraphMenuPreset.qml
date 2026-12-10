import QtQuick

ZbMenu {
    id: presetMenu
    required property var graph

    Instantiator {
        model: graph.presetMenuNames
        delegate: ZbMenuItem {
            required property var modelData
            text: (modelData === graph.presetMenuDefault ? "\u2605 " : "") + modelData
            selected: modelData === graph.presetMenuSelected
            onTriggered: {
                graph.controller.apply_plugin_preset(graph.presetMenuNodeId, modelData);
                graph.presetChanged();
            }
        }
        onObjectAdded: (index, object) => presetMenu.insertItem(index, object)
        onObjectRemoved: (index, object) => presetMenu.removeItem(object)
    }

    ZbMenuItem {
        text: "No presets saved yet"
        enabled: false
        visible: graph.presetMenuNames.length === 0
        height: visible ? implicitHeight : 0
    }

    ZbMenuSeparator {}

    ZbMenuItem {
        text: "New preset (reset to defaults)"
        onTriggered: {
            graph.controller.start_new_plugin_preset(graph.presetMenuNodeId);
            graph.presetChanged();
        }
    }

    ZbMenuSeparator {}

    ZbMenuItem {
        text: "Changed: " + (graph.presetMenuChanges.length > 0 ? graph.presetMenuChanges[0].split(": ")[0] : "") + (graph.presetMenuChanges.length > 1 ? "  (+" + (graph.presetMenuChanges.length - 1) + " more)" : "")
        enabled: false
        visible: graph.presetMenuChanges.length > 0
        height: visible ? implicitHeight : 0
    }

    ZbMenuItem {
        text: "Set \u201c" + graph.presetMenuSelected + "\u201d as default"
        enabled: graph.presetMenuSelected !== "" && graph.presetMenuSelected !== graph.presetMenuDefault
        onTriggered: {
            graph.controller.set_default_plugin_preset(graph.presetMenuNodeId, graph.presetMenuSelected);
            graph.presetChanged();
        }
    }

    ZbMenuItem {
        text: "Clear default"
        enabled: graph.presetMenuDefault !== ""
        onTriggered: {
            graph.controller.set_default_plugin_preset(graph.presetMenuNodeId, "");
            graph.presetChanged();
        }
    }

    ZbMenuItem {
        text: "Delete \u201c" + graph.presetMenuSelected + "\u201d"
        destructive: true
        enabled: graph.presetMenuSelected !== ""
        onTriggered: {
            graph.controller.delete_plugin_preset(graph.presetMenuNodeId, graph.presetMenuSelected);
            graph.presetChanged();
        }
    }
}

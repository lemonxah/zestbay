import QtQuick

ZbMenu {
    id: nodeContextMenu
    required property var graph
    required property var dialogs

    readonly property string extensionKind: {
        if (!graph.contextNode || graph.contextIsMeter)
            return "";
        if (graph.contextIsSubgraph)
            return "subgraph";
        if (graph.contextIsVdev)
            return "virtual";
        if (graph.contextIsPlugin)
            return "plugin";
        const t = graph.contextNode.type;
        return t === "StreamOutput" || t === "StreamInput" ? "app" : "device";
    }
    property var extensionItems: []
    readonly property var extensionShown: extensionItems.filter(i => extensionKind !== "" && i.nodes.indexOf(extensionKind) >= 0)

    function loadExtensionItems() {
        try {
            extensionItems = JSON.parse(graph.controller.extension_node_menu_json());
        } catch (e) {
            extensionItems = [];
        }
    }

    function runExtensionItem(item) {
        const n = graph.contextNode;
        graph.controller.run_extension_node_item(item.ext, item.id, JSON.stringify({
            id: n.id,
            name: n.name,
            type: n.type,
            subgraphId: n.subgraphId || "",
            vdevId: n.vdevId || "",
            kind: extensionKind
        }));
    }

    Component.onCompleted: loadExtensionItems()

    Connections {
        target: nodeContextMenu.graph.controller
        function onExtensions_changed() {
            nodeContextMenu.loadExtensionItems();
        }
    }

    ZbMenuItem {
        text: "Open subgraph"
        visible: graph.contextIsSubgraph
        height: visible ? implicitHeight : 0
        onTriggered: graph.enterSubgraph(graph.contextNode.subgraphId)
    }
    ZbMenuItem {
        text: "Edit subgraph\u2026"
        visible: graph.contextIsSubgraph
        height: visible ? implicitHeight : 0
        onTriggered: graph.openSubgraphEditor(graph.contextNode.subgraphId)
    }
    ZbMenuItem {
        text: graph.contextNode && graph.contextNode.bypassed === true ? "Stop bypassing" : "Bypass subgraph"
        visible: graph.contextIsSubgraph
        height: visible ? implicitHeight : 0
        onTriggered: graph.controller.set_subgraph_bypass(graph.contextNode.subgraphId, graph.contextNode.bypassed !== true)
    }
    ZbMenuItem {
        text: graph.contextNode && graph.contextNode.off === true ? "Switch subgraph on" : "Switch subgraph off"
        visible: graph.contextIsSubgraph
        height: visible ? implicitHeight : 0
        onTriggered: graph.controller.set_subgraph_off(graph.contextNode.subgraphId, graph.contextNode.off !== true)
    }
    ZbMenuItem {
        text: "Duplicate"
        visible: graph.contextIsSubgraph
        height: visible ? implicitHeight : 0
        onTriggered: graph.duplicateSubgraph(graph.contextNode)
    }
    ZbMenuItem {
        text: "Save as template\u2026"
        visible: graph.contextIsSubgraph
        height: visible ? implicitHeight : 0
        onTriggered: {
            graph.templateSubgraphId = graph.contextNode.subgraphId;
            dialogs.templateNameField.text = graph.contextNode.name;
            dialogs.templateNameDialog.open();
        }
    }
    ZbMenuSeparator {
        visible: graph.contextIsSubgraph
        height: visible ? implicitHeight : 0
    }

    ZbMenuItem {
        readonly property int snapped: graph.contextNode ? graph.metersSnappedOn(graph.contextNode.id).length : 0
        text: snapped > 1 ? "Unsnap " + snapped + " meters" : "Unsnap meter"
        visible: snapped > 0
        height: visible ? implicitHeight : 0
        onTriggered: graph.unsnapMetersOn(graph.contextNode.id)
    }

    ZbMenuItem {
        readonly property int snapped: graph.contextNode ? graph.metersSnappedOn(graph.contextNode.id).length : 0
        text: snapped > 1 ? "Remove " + snapped + " snapped meters" : "Remove snapped meter"
        destructive: true
        visible: snapped > 0
        height: visible ? implicitHeight : 0
        onTriggered: graph.removeMetersOn(graph.contextNode.id)
    }

    ZbMenuItem {
        readonly property int count: graph.contextNode ? graph.audioPortsOf(graph.contextNode.id, false).length : 0
        text: "Meter inputs" + (count > 0 ? " (" + count + ")" : "")
        visible: graph.canMeterPorts(graph.contextNode, false)
        height: visible ? implicitHeight : 0
        onTriggered: graph.addMetersTo(graph.contextNode, false)
    }

    ZbMenuItem {
        readonly property int count: graph.contextNode ? graph.audioPortsOf(graph.contextNode.id, true).length : 0
        text: "Meter outputs" + (count > 0 ? " (" + count + ")" : "")
        visible: graph.canMeterPorts(graph.contextNode, true)
        height: visible ? implicitHeight : 0
        onTriggered: graph.addMetersTo(graph.contextNode, true)
    }

    ZbMenuItem {
        readonly property bool hwShown: graph.contextNode !== null && typeof graph.contextNode.hwVolume === "number"
        readonly property bool hwHidden: graph.contextNode !== null && graph.contextNode.hwHidden === true
        text: hwHidden ? "Show hardware volume" : "Hide hardware volume"
        visible: hwShown || hwHidden
        height: visible ? implicitHeight : 0
        onTriggered: graph.controller.set_hw_volume_hidden(graph.contextNode.layoutKey, !hwHidden)
    }

    ZbMenuItem {
        readonly property var liveNode: {
            graph.nodes;
            return graph.contextNode !== null ? graph.findNodeData(graph.contextNode.id) : null;
        }
        readonly property bool hasVolume: liveNode !== null && typeof liveNode.volume === "number"
        text: "Volume icon in tray"
        checkable: true
        checked: liveNode !== null && liveNode.trayVolume === true
        visible: hasVolume && !graph.contextIsMeter && graph.controller.tray_available()
        height: visible ? implicitHeight : 0
        onToggled: graph.controller.set_tray_volume(liveNode.id, !checked)
    }

    GraphMenuNodeTrayIcon {
        graph: nodeContextMenu.graph
    }

    ZbMenuItem {
        readonly property var liveNode: {
            graph.nodes;
            return graph.contextNode !== null ? graph.findNodeData(graph.contextNode.id) : null;
        }
        readonly property bool hasVolume: liveNode !== null && typeof liveNode.volume === "number"
        text: "Master volume"
        checkable: true
        checked: liveNode !== null && liveNode.masterVolume === true
        visible: hasVolume && !graph.contextIsMeter
        height: visible ? implicitHeight : 0
        onToggled: graph.controller.set_master_volume(liveNode.id, !checked)
    }

    ZbMenuItem {
        text: graph.contextNode && graph.contextNode.volumeParam ? "Volume: " + graph.contextNode.volumeParam + "…" : "Choose volume parameter…"
        visible: graph.contextIsPlugin && !graph.contextIsMeter
        height: visible ? implicitHeight : 0
        onTriggered: {
            if (graph.contextNodeId >= 0)
                graph.openPluginParams(graph.contextNodeId);
        }
    }

    ZbMenuItem {
        text: "Hide"
        onTriggered: {
            if (graph.contextNode && graph.contextNode.layoutKey) {
                graph.hiddenNodes[graph.contextNode.layoutKey] = true;
                graph.hiddenNodes = graph.hiddenNodes;
                graph.persistHidden();
                graph.pushUndo({
                    kind: "hide",
                    label: "hide 1 node",
                    keys: [graph.contextNode.layoutKey]
                });
                graph.elements.canvas.requestPaint();
            }
        }
    }

    ZbMenuItem {
        text: graph.contextNode && graph.contextNode.layoutKey && graph.pinnedNodes[graph.contextNode.layoutKey] ? "Unpin" : "Pin"
        onTriggered: graph.togglePinned(graph.contextNode)
    }

    ZbMenuItem {
        text: "Connected ports only"
        checkable: true
        checked: !!graph.contextNode && !!graph.nodeStyles && graph.isConnectedOnly(graph.contextNode)
        visible: !!graph.contextNode && !!graph.contextNode.layoutKey && !graph.contextIsMeter
        height: visible ? implicitHeight : 0
        onToggled: graph.setNodeStyle(graph.contextNode, "connectedOnly", !graph.isConnectedOnly(graph.contextNode))
    }

    GraphMenuNodeColor {
        graph: nodeContextMenu.graph
    }

    ZbMenuSeparator {
        visible: graph.contextCanBeDefault
        height: visible ? implicitHeight : 0
    }

    ZbMenuItem {
        text: graph.contextNode && graph.contextNode.layoutKey === graph.defaultNodeKey && graph.defaultNodeKey !== "" ? "Clear default" : "Set as default"
        visible: graph.contextCanBeDefault
        height: visible ? implicitHeight : 0
        onTriggered: {
            if (graph.contextNode) {
                var key = graph.contextNode.layoutKey || "";
                if (key === graph.defaultNodeKey && graph.defaultNodeKey !== "") {
                    graph.defaultNodeKey = "";
                    graph.controller.set_default_node("");
                } else if (key !== "") {
                    graph.defaultNodeKey = key;
                    graph.controller.set_default_node(key);
                }
                graph.elements.canvas.requestPaint();
            }
        }
    }

    ZbMenuSeparator {
        visible: graph.contextIsPlugin
        height: visible ? implicitHeight : 0
    }

    ZbMenuItem {
        text: "Group into subgraph\u2026"
        visible: graph.contextIsPlugin
        height: visible ? implicitHeight : 0
        onTriggered: graph.groupIntoSubgraph(graph.contextNodeId)
    }

    ZbMenuItem {
        text: "Rename\u2026"
        visible: graph.contextIsPlugin
        height: visible ? implicitHeight : 0
        onTriggered: {
            dialogs.renameField.text = graph.contextNode ? graph.contextNode.name : "";
            dialogs.renameDialog.open();
        }
    }

    ZbMenuItem {
        text: "Snap to source port"
        visible: graph.contextIsMeter
        enabled: graph.contextIsMeter && graph.canSnapMeter(graph.contextNode, "source")
        height: visible ? implicitHeight : 0
        onTriggered: graph.snapMeter(graph.contextNode, "source")
    }

    ZbMenuItem {
        text: "Snap to destination port"
        visible: graph.contextIsMeter
        enabled: graph.contextIsMeter && graph.canSnapMeter(graph.contextNode, "dest")
        height: visible ? implicitHeight : 0
        onTriggered: graph.snapMeter(graph.contextNode, "dest")
    }

    ZbMenuItem {
        readonly property string snappedSide: graph.contextIsMeter && graph.contextNode.layoutKey ? (graph.dockedMeters[graph.contextNode.layoutKey] || "") : ""
        text: "Unsnap meter"
        visible: snappedSide !== ""
        height: visible ? implicitHeight : 0
        onTriggered: {
            var key = graph.contextNode.layoutKey;
            var prev = snappedSide;
            graph.setMeterSnapped(key, "");
            graph.pushUndo({
                kind: "snap",
                label: "unsnap meter",
                key: key,
                side: "",
                prevSide: prev
            });
        }
    }

    ZbMenuItem {
        text: "Open UI\u2026"
        visible: graph.contextIsPlugin && !graph.contextIsMeter
        enabled: graph.contextIsPlugin && graph.contextNode.pluginHasUi !== false
        height: visible ? implicitHeight : 0
        onTriggered: {
            if (graph.contextNodeId >= 0)
                graph.controller.open_plugin_ui(graph.contextNodeId);
        }
    }

    ZbMenuSeparator {
        visible: graph.contextIsPlugin
        height: visible ? implicitHeight : 0
    }

    ZbMenuItem {
        text: graph.contextIsMeter ? "Remove meter" : "Remove plugin"
        destructive: true
        visible: graph.contextIsPlugin
        height: visible ? implicitHeight : 0
        onTriggered: {
            if (graph.contextNodeId >= 0) {
                graph.forgetMeterWhenGone(graph.contextNode);
                graph.controller.remove_plugin(graph.contextNodeId);
            }
        }
    }

    ZbMenuSeparator {
        visible: graph.contextIsSubgraph || graph.contextIsVdev
        height: visible ? implicitHeight : 0
    }
    ZbMenuItem {
        text: "Ungroup"
        visible: graph.contextIsSubgraph
        height: visible ? implicitHeight : 0
        onTriggered: graph.controller.ungroup_subgraph(graph.contextNode.subgraphId)
    }
    ZbMenuItem {
        text: "Delete subgraph"
        destructive: true
        visible: graph.contextIsSubgraph
        height: visible ? implicitHeight : 0
        onTriggered: {
            dialogs.deleteSubgraphDialog.subgraphId = graph.contextNode.subgraphId;
            dialogs.deleteSubgraphDialog.subgraphName = graph.contextNode.name;
            dialogs.deleteSubgraphDialog.plugins = graph.contextNode.memberCount || 0;
            dialogs.deleteSubgraphDialog.nested = graph.contextNode.nestedCount || 0;
            dialogs.deleteSubgraphDialog.open();
        }
    }
    ZbMenuItem {
        text: "Edit virtual device\u2026"
        visible: graph.contextIsVdev
        height: visible ? implicitHeight : 0
        onTriggered: graph.openVdevEditor(graph.contextNode.vdevId)
    }
    ZbMenuItem {
        text: "Remove virtual device"
        destructive: true
        visible: graph.contextIsVdev
        height: visible ? implicitHeight : 0
        onTriggered: graph.controller.remove_virtual_device(graph.contextNode.vdevId)
    }

    ZbMenuSeparator {
        visible: nodeContextMenu.extensionShown.length > 0
        height: visible ? implicitHeight : 0
    }
    ZbMenu {
        id: extensionMenu
        title: "Extensions"
        shown: nodeContextMenu.extensionShown.length > 0
        enabled: shown
        Instantiator {
            model: nodeContextMenu.extensionShown
            delegate: ZbMenuItem {
                required property var modelData
                text: modelData.label
                onTriggered: nodeContextMenu.runExtensionItem(modelData)
            }
            onObjectAdded: (index, object) => extensionMenu.insertItem(index, object)
            onObjectRemoved: (index, object) => extensionMenu.removeItem(object)
        }
    }
}

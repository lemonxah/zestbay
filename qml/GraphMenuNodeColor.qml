import QtQuick

ZbMenu {
    id: nodeColorMenu
    required property var graph
    title: "Colour"
    enabled: !!graph.contextNode && !!graph.contextNode.layoutKey
    readonly property string current: graph.contextNode && graph.nodeStyles ? ((graph.nodeStyle(graph.contextNode) || {}).color || "") : ""
    ZbMenuItem {
        text: "Default"
        selected: nodeColorMenu.current === ""
        onTriggered: graph.setNodeStyle(graph.contextNode, "color", "")
    }
    ZbMenuSeparator {}
    ZbMenuItem {
        text: "Teal"
        swatch: Theme.catHardware
        selected: nodeColorMenu.current === "catHardware"
        onTriggered: graph.setNodeStyle(graph.contextNode, "color", "catHardware")
    }
    ZbMenuItem {
        text: "Blue"
        swatch: Theme.catVirtual
        selected: nodeColorMenu.current === "catVirtual"
        onTriggered: graph.setNodeStyle(graph.contextNode, "color", "catVirtual")
    }
    ZbMenuItem {
        text: "Green"
        swatch: Theme.catSubgraph
        selected: nodeColorMenu.current === "catSubgraph"
        onTriggered: graph.setNodeStyle(graph.contextNode, "color", "catSubgraph")
    }
    ZbMenuItem {
        text: "Accent"
        swatch: Theme.accent
        selected: nodeColorMenu.current === "accent"
        onTriggered: graph.setNodeStyle(graph.contextNode, "color", "accent")
    }
    ZbMenuItem {
        text: "Orange"
        swatch: Theme.catApp
        selected: nodeColorMenu.current === "catApp"
        onTriggered: graph.setNodeStyle(graph.contextNode, "color", "catApp")
    }
    ZbMenuItem {
        text: "Purple"
        swatch: Theme.catPlugin
        selected: nodeColorMenu.current === "catPlugin"
        onTriggered: graph.setNodeStyle(graph.contextNode, "color", "catPlugin")
    }
    ZbMenuItem {
        text: "Pink"
        swatch: Theme.catMidi
        selected: nodeColorMenu.current === "catMidi"
        onTriggered: graph.setNodeStyle(graph.contextNode, "color", "catMidi")
    }
    ZbMenuItem {
        text: "Red"
        swatch: Theme.textDestructive
        selected: nodeColorMenu.current === "textDestructive"
        onTriggered: graph.setNodeStyle(graph.contextNode, "color", "textDestructive")
    }
}

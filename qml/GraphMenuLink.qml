import QtQuick

ZbMenu {
    id: linkContextMenu
    required property var graph

    ZbMenuItem {
        text: graph.contextLinkIds.length > 1 ? "Disconnect " + graph.contextLinkIds.length + " links" : "Disconnect"
        shortcutHint: "Del"
        onTriggered: {
            graph.disconnectLinks(graph.contextLinkIds);
            graph.selectedLinks = {};
            graph.elements.canvas.requestPaint();
        }
    }

    ZbMenuItem {
        text: graph.contextLinkIds.length > 1 ? "Block " + graph.contextLinkIds.length + " connections" : "Block this connection"
        destructive: true
        onTriggered: graph.blockLinks(graph.contextLinkIds)
    }
}

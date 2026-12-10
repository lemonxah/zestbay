import QtQuick

ZbMenu {
    id: portContextMenu
    required property var graph
    required property var dialogs

    ZbMenuItem {
        text: "Rename port\u2026"
        visible: graph.contextIsPlugin
        height: visible ? implicitHeight : 0
        onTriggered: {
            dialogs.renamePortField.text = graph.portName(graph.contextPortId);
            dialogs.renamePortDialog.portId = graph.contextPortId;
            dialogs.renamePortDialog.open();
        }
    }

    ZbMenuItem {
        readonly property var attached: graph.contextPortId >= 0 ? graph.visibleLinksOfPort(graph.contextPortId) : []
        text: attached.length > 1 ? "Disconnect " + attached.length + " links" : "Disconnect"
        enabled: attached.length > 0
        onTriggered: {
            graph.disconnectLinks(attached);
            graph.elements.canvas.requestPaint();
        }
    }
}

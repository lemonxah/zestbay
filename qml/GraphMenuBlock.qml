import QtQuick

ZbMenu {
    id: blockContextMenu
    required property var graph
    onClosed: {
        graph.contextBlock = null;
        graph.elements.canvas.requestPaint();
    }

    ZbMenuItem {
        text: graph.contextBlock ? "Blocked: " + graph.contextBlock.label : ""
        enabled: false
    }

    ZbMenuSeparator {}

    ZbMenuItem {
        text: "Remove block"
        onTriggered: {
            if (graph.contextBlock)
                graph.controller.remove_rule(graph.contextBlock.ruleId);
        }
    }
}

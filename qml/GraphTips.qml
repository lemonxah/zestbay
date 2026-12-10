import QtQuick

Item {
    id: tips
    required property var graph
    anchors.fill: parent

    readonly property var elements: ({
        pinTip: pinTip,
        nameTip: nameTip,
        nameMetrics: nameMetrics,
        nameTimer: nameTimer
    })

    ZbTooltip {
        id: pinTip
        delay: 300
    }

    ZbTooltip {
        id: nameTip
        delay: 0
    }

    ZbTooltip {
        id: connectAllTip
        delay: 0
        timeout: -1
        visible: tips.graph.connectFromPortId >= 0 && !tips.graph.connectBlocking && tips.graph.connectAllCount > 1
        text: visible ? tips.graph.connectAllText() : ""
        x: Math.max(8, Math.min(tips.graph.width - width - 8, tips.graph.connectMouseX + 16))
        y: Math.max(8, Math.min(tips.graph.height - height - 8, tips.graph.connectMouseY + 20))
    }
    TextMetrics {
        id: nameMetrics
        font: nameTip.font
        text: nameTip.text
    }
    Timer {
        id: nameTimer
        interval: 350
        onTriggered: tips.graph.showNameTip()
    }
}

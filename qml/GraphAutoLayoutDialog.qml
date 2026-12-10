import QtQuick

ZbDialog {
    id: dialog
    required property var graph

    title: "Everything is pinned"
    primaryText: "Lay out all"
    secondaryText: "Cancel"
    width: 420
    Text {
        width: parent ? parent.width : 360
        wrapMode: Text.WordWrap
        font.family: Theme.fontSans
        font.pixelSize: Theme.sizeBody
        color: Theme.textPrimary
        text: "All " + dialog.graph.visibleNodeCount() + " nodes are pinned, and Auto layout never moves pinned nodes. Lay them out anyway? They keep their pin, at their new place. Ctrl+Z undoes it."
    }
    onAccepted: dialog.graph.runAutoLayout(true)
}

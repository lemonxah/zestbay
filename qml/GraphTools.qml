import QtQuick
import QtQuick.Controls

Item {
    required property var graph
    anchors.fill: parent

    readonly property var elements: ({
        toast: toast,
        toastText: toastText,
        toastTimer: toastTimer,
        hScrollBar: hScrollBar,
        vScrollBar: vScrollBar
    })

    Rectangle {
        id: autoLayoutButton
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.rightMargin: 12 + (vScrollBar.visible ? vScrollBar.width : 0)
        anchors.topMargin: 12
        height: 34
        width: 34
        radius: Theme.radiusControl
        color: Theme.bgPanel
        border.width: 1
        border.color: Theme.borderStrong

        AbstractButton {
            id: autoLayoutCell
            anchors.centerIn: parent
            width: 28
            height: 28
            hoverEnabled: true
            focusPolicy: Qt.NoFocus
            Accessible.name: "Auto layout"
            onClicked: graph.requestAutoLayout(graph.shiftHeld)
            background: Rectangle {
                radius: Theme.radiusSmall
                color: autoLayoutCell.down ? Theme.borderStrong : autoLayoutCell.hovered ? Theme.hoverOverlay : "transparent"
            }
            contentItem: Item {
                ZbIcon {
                    anchors.centerIn: parent
                    name: "autoLayout"
                    size: 18
                    color: autoLayoutCell.hovered ? Theme.textPrimary : Theme.textIcon
                }
            }
            ZbTooltip {
                visible: autoLayoutCell.hovered
                text: "Auto layout (L). Pinned nodes stay put; Shift+click (Shift+L) lays them out too."
            }
        }
    }

    Rectangle {
        id: helpButton
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.rightMargin: 12 + (vScrollBar.visible ? vScrollBar.width : 0)
        anchors.bottomMargin: 12 + (hScrollBar.visible ? hScrollBar.height : 0)
        width: 28
        height: 28
        radius: width / 2
        color: Theme.bgPanel
        border.width: 1
        border.color: Theme.borderStrong

        AbstractButton {
            id: helpCell
            anchors.fill: parent
            hoverEnabled: true
            focusPolicy: Qt.NoFocus
            Accessible.name: "Keyboard shortcuts"
            onClicked: graph.showShortcuts()
            background: Rectangle {
                radius: width / 2
                color: helpCell.down ? Theme.borderStrong : helpCell.hovered ? Theme.hoverOverlay : "transparent"
            }
            contentItem: Text {
                text: "?"
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                font.family: Theme.fontMono
                font.pixelSize: 13
                font.weight: Font.Medium
                color: helpCell.hovered ? Theme.textPrimary : Theme.textMuted
            }
            ZbTooltip {
                visible: helpCell.hovered
                text: "Keyboard shortcuts (? or F1)"
            }
        }
    }

    Rectangle {
        id: mixerButton
        anchors.right: helpButton.left
        anchors.rightMargin: 8
        anchors.verticalCenter: helpButton.verticalCenter
        width: 28
        height: 28
        radius: width / 2
        color: graph.mixerOpen ? Theme.accentFaint : Theme.bgPanel
        border.width: 1
        border.color: graph.mixerOpen ? Theme.accentRing : Theme.borderStrong

        AbstractButton {
            id: mixerCell
            anchors.fill: parent
            hoverEnabled: true
            focusPolicy: Qt.NoFocus
            Accessible.name: "Volume mixer"
            onClicked: graph.mixerOpen = !graph.mixerOpen
            background: Rectangle {
                radius: width / 2
                color: mixerCell.down ? Theme.borderStrong : mixerCell.hovered && !graph.mixerOpen ? Theme.hoverOverlay : "transparent"
            }
            contentItem: Item {
                ZbIcon {
                    anchors.centerIn: parent
                    name: "mixer"
                    size: 14
                    color: graph.mixerOpen ? Theme.accent : mixerCell.hovered ? Theme.textPrimary : Theme.textMuted
                }
            }
            ZbTooltip {
                visible: mixerCell.hovered
                text: graph.mixerOpen ? "Hide volume mixer" : "Volume mixer"
            }
        }
    }

    GraphMixer {
        id: mixerPanel
        graph: parent.graph
        visible: graph.mixerOpen
        anchors.right: parent.right
        anchors.bottom: helpButton.top
        anchors.rightMargin: 12 + (vScrollBar.visible ? vScrollBar.width : 0)
        anchors.bottomMargin: 8
        maxWidth: parent.width - 24 - (vScrollBar.visible ? vScrollBar.width : 0)
    }

    Rectangle {
        id: breadcrumb
        visible: graph.currentSubgraph !== ""
        anchors.left: parent.left
        anchors.leftMargin: 12
        anchors.top: parent.top
        anchors.topMargin: 12
        height: 34
        width: crumbRow.implicitWidth + 12
        radius: Theme.radiusControl
        color: Theme.bgPanel
        border.width: 1
        border.color: Theme.borderStrong

        Row {
            id: crumbRow
            anchors.verticalCenter: parent.verticalCenter
            anchors.left: parent.left
            anchors.leftMargin: 4
            spacing: 4
            ZbButton {
                id: crumbHome
                kind: "subtle"
                compact: true
                text: "Main"
                anchors.verticalCenter: parent.verticalCenter
                onClicked: graph.gotoSubgraph("")
                ZbTooltip {
                    visible: crumbHome.hovered
                    text: graph.subgraphPath.length > 1 ? "Back to the main graph" : "Back to the main graph (Esc)"
                }
            }
            Repeater {
                model: Math.max(0, graph.subgraphPath.length - 1)
                delegate: Row {
                    id: crumb
                    required property int index
                    readonly property var level: graph.subgraphPath[index] || ({})
                    anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                    spacing: 4
                    ZbIcon {
                        name: "chevronRight"
                        size: 10
                        color: Theme.textMuted
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    ZbButton {
                        id: crumbButton
                        kind: "subtle"
                        compact: true
                        text: crumb.level.name || ""
                        anchors.verticalCenter: parent.verticalCenter
                        onClicked: graph.gotoSubgraph(crumb.level.id)
                        ZbTooltip {
                            visible: crumbButton.hovered
                            text: "Back to \u201c" + (crumb.level.name || "") + "\u201d"
                                  + (crumb.index === graph.subgraphPath.length - 2 ? " (Esc)" : "")
                        }
                    }
                }
            }
            ZbIcon {
                name: "chevronRight"
                size: 10
                color: Theme.textMuted
                anchors.verticalCenter: parent.verticalCenter
            }
            ZbIcon {
                name: "subgraph"
                size: 14
                color: Theme.catSubgraph
                anchors.verticalCenter: parent.verticalCenter
            }
            Text {
                text: graph.currentSubgraphName
                anchors.verticalCenter: parent.verticalCenter
                rightPadding: 6
                font.family: Theme.fontSans
                font.pixelSize: Theme.sizeBody
                font.weight: Font.DemiBold
                color: Theme.textPrimary
            }
        }
    }

    Repeater {
        model: graph.edgeMarkers
        delegate: Rectangle {
            id: marker
            required property var modelData
            x: Math.max(8, Math.min(graph.width - width - 8, modelData.x - width / 2))
            y: Math.max(8, Math.min(graph.height - height - 8, modelData.y - height / 2))
            width: markerRow.implicitWidth + 20
            height: 26
            radius: height / 2
            color: Theme.bgPanel
            border.width: 1
            border.color: Theme.accentRing

            Rectangle {
                anchors.fill: parent
                radius: parent.radius
                color: markerMouse.containsMouse ? Theme.accentRing : Theme.accentFaint
            }
            Row {
                id: markerRow
                anchors.centerIn: parent
                spacing: 6
                ZbIcon {
                    name: "arrow"
                    size: 12
                    color: Theme.accent
                    rotation: marker.modelData.angle
                    anchors.verticalCenter: parent.verticalCenter
                }
                Text {
                    text: "New: " + marker.modelData.name
                    width: Math.min(implicitWidth, 180)
                    elide: Text.ElideRight
                    anchors.verticalCenter: parent.verticalCenter
                    font.family: Theme.fontSans
                    font.pixelSize: 11
                    font.weight: Font.Medium
                    color: Theme.textPrimary
                }
            }
            MouseArea {
                id: markerMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: graph.revealNode(marker.modelData.id)
            }
        }
    }

    Rectangle {
        id: overrideHint
        readonly property bool active: graph.overrideState !== ""
        readonly property string action: graph.overrideState !== "" ? graph.overrideState : "select"
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 18
        height: 28
        width: hintRow.implicitWidth + 22
        radius: Theme.radiusControl
        color: Theme.bgPanel
        border.width: 1
        border.color: active ? Theme.accentRing : Theme.borderStrong

        Rectangle {
            anchors.fill: parent
            radius: parent.radius
            color: Theme.accentFaint
            visible: overrideHint.active
        }

        component HintText: Text {
            property bool on: false
            anchors.verticalCenter: parent.verticalCenter
            font.family: Theme.fontSans
            font.pixelSize: 11
            font.weight: on ? Font.DemiBold : Font.Normal
            color: on ? Theme.accent : Theme.textMuted
        }

        component HintKey: Rectangle {
            property string key
            property bool on: false
            anchors.verticalCenter: parent.verticalCenter
            height: 18
            width: hintKeyText.implicitWidth + 12
            radius: Theme.radiusTag
            color: "transparent"
            border.width: 1
            border.color: on ? Theme.accent : Theme.borderStrong
            Text {
                id: hintKeyText
                anchors.centerIn: parent
                text: parent.key
                font.family: Theme.fontMono
                font.pixelSize: 10
                color: parent.on ? Theme.accent : Theme.textIcon
            }
        }

        component HintDot: Text {
            anchors.verticalCenter: parent.verticalCenter
            leftPadding: 4
            rightPadding: 4
            text: "\u00b7"
            font.family: Theme.fontSans
            font.pixelSize: 11
            color: Theme.textDisabled
        }

        Row {
            id: hintRow
            anchors.centerIn: parent
            spacing: 6
            readonly property bool dragSelects: graph.dragAction === "select"
            ZbIcon {
                name: overrideHint.action === "pan" || (!overrideHint.active && hintRow.dragSelects) ? "grab" : "select"
                size: 14
                color: overrideHint.active ? Theme.accent : Theme.textMuted
                anchors.verticalCenter: parent.verticalCenter
            }
            HintText {
                visible: overrideHint.active
                on: true
                text: overrideHint.action === "pan" ? "Panning \u2014 release" : "Selecting \u2014 release"
            }
            HintKey {
                visible: overrideHint.active
                on: true
                key: graph.spaceHeld ? "Space" : "Shift"
            }
            HintText {
                visible: overrideHint.active
                on: true
                text: "to stop"
            }
            HintKey {
                visible: !overrideHint.active
                key: "Shift"
            }
            HintText {
                visible: !overrideHint.active
                text: hintRow.dragSelects ? "drag to pan" : "drag to select"
            }
            HintDot { visible: !overrideHint.active }
            HintKey {
                visible: !overrideHint.active
                key: "Space"
            }
            HintText {
                visible: !overrideHint.active
                text: "pan"
            }
            HintDot { visible: !overrideHint.active }
            HintKey {
                visible: !overrideHint.active
                key: "Ctrl"
            }
            HintText {
                visible: !overrideHint.active
                text: graph.wheelMode === "pan" ? "scroll to zoom" : "scroll to pan"
            }
        }
    }

    Rectangle {
        id: toast
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: overrideHint.top
        anchors.bottomMargin: 10
        width: Math.min(toastText.implicitWidth + 32, parent.width - 32)
        height: toastText.implicitHeight + 16
        radius: Theme.radiusControl
        color: Theme.bgTooltip
        border.width: 1
        border.color: Theme.borderStrong
        opacity: 0
        visible: opacity > 0
        Behavior on opacity {
            NumberAnimation {
                duration: 150
            }
        }

        Text {
            id: toastText
            anchors.centerIn: parent
            width: Math.min(implicitWidth, toast.parent.width - 64)
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeBody
            color: Theme.textPrimary
            wrapMode: Text.WordWrap
        }

        Timer {
            id: toastTimer
            interval: 3500
            onTriggered: toast.opacity = 0
        }
    }

    ZbScrollBar {
        id: hScrollBar
        orientation: Qt.Horizontal
        anchors.left: parent.left
        anchors.right: vScrollBar.visible ? vScrollBar.left : parent.right
        anchors.bottom: parent.bottom
        visible: size < 1
        policy: ScrollBar.AlwaysOn
        property real rangeLo: 0
        property real rangeLen: 1
        onPositionChanged: {
            if (!pressed)
                return;
            graph.panX = -(rangeLo + position * rangeLen) * graph.zoom;
            graph.elements.canvas.requestPaint();
        }
        onPressedChanged: if (!pressed)
            graph.elements.canvas.requestPaint()
    }

    ZbScrollBar {
        id: vScrollBar
        orientation: Qt.Vertical
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.bottom: hScrollBar.visible ? hScrollBar.top : parent.bottom
        visible: size < 1
        policy: ScrollBar.AlwaysOn
        property real rangeLo: 0
        property real rangeLen: 1
        onPositionChanged: {
            if (!pressed)
                return;
            graph.panY = -(rangeLo + position * rangeLen) * graph.zoom;
            graph.elements.canvas.requestPaint();
        }
        onPressedChanged: if (!pressed)
            graph.elements.canvas.requestPaint()
    }

}

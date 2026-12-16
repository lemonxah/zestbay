import QtQuick
import QtQuick.Controls

AbstractButton {
    id: cell
    property string iconName: ""
    property string label: ""
    property string trailingIcon: ""
    property string tip: ""
    property bool active: false
    readonly property color fg: active ? Theme.accent : Theme.textIcon
    width: Theme.controlHeight
    height: Theme.controlHeight - 2
    hoverEnabled: true
    focusPolicy: Qt.TabFocus
    background: Rectangle {
        radius: Theme.radiusControl - 1
        color: cell.active ? Theme.accentFaint : cell.hovered || cell.down ? Theme.controlHover : "transparent"
    }
    contentItem: Item {
        Row {
            anchors.centerIn: parent
            spacing: 5
            ZbIcon {
                visible: cell.iconName.length > 0
                anchors.verticalCenter: parent.verticalCenter
                name: cell.iconName
                size: 14
                color: cell.fg
            }
            Text {
                visible: cell.label.length > 0
                anchors.verticalCenter: parent.verticalCenter
                text: cell.label
                font.family: Theme.fontMono
                font.pixelSize: Theme.sizeMono
                color: cell.active ? Theme.accent : Theme.textPrimary
            }
            ZbIcon {
                visible: cell.trailingIcon.length > 0
                anchors.verticalCenter: parent.verticalCenter
                name: cell.trailingIcon
                size: 8
                color: Theme.textMuted
            }
        }
    }
    ZbTooltip {
        visible: cell.hovered && cell.tip.length > 0
        text: cell.tip
    }
}

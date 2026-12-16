import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: root
    property string text: ""
    property string removeHint: ""
    property color dotColor: Theme.accent
    property bool isSwitch: false
    property bool momentary: false
    property string note: ""
    property string copyText: ""
    signal removed()
    signal momentaryToggled(bool on)

    Layout.fillWidth: true
    spacing: 4

    RowLayout {
        Layout.fillWidth: true
        spacing: 12

        Rectangle {
            implicitHeight: 22
            implicitWidth: chipRow.implicitWidth + 14
            radius: Theme.radiusSmall
            color: chipMouse.containsMouse ? Theme.hoverOverlay : "transparent"
            border.width: 1
            border.color: chipMouse.containsMouse ? Theme.borderHover : Theme.borderStrong

            Row {
                id: chipRow
                anchors.centerIn: parent
                spacing: 6
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 6
                    height: 6
                    radius: 3
                    color: root.dotColor
                }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: root.text
                    font.family: Theme.fontMono
                    font.pixelSize: Theme.sizeBadge
                    font.weight: Font.Medium
                    color: Theme.textSecondary
                }
                ZbIcon {
                    anchors.verticalCenter: parent.verticalCenter
                    name: "close"
                    size: 10
                    color: chipMouse.containsMouse ? Theme.textPrimary : Theme.textMuted
                }
            }

            MouseArea {
                id: chipMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: root.removed()
            }
            ZbTooltip {
                visible: chipMouse.containsMouse
                text: root.removeHint
            }
        }

        ZbSwitch {
            visible: root.isSwitch
            compact: true
            text: "Momentary"
            checked: root.momentary
            onToggled: root.momentaryToggled(checked)
            ZbTooltip {
                visible: parent.hovered
                text: "On: the parameter is on only while the key or button is held.\nOff: each press switches it on or off."
            }
        }

        Item { Layout.fillWidth: true }
    }

    Text {
        visible: root.note !== ""
        Layout.fillWidth: true
        text: root.note
        wrapMode: Text.Wrap
        font.family: Theme.fontSans
        font.pixelSize: Theme.sizeCaption
        color: Theme.textMuted
    }

    TextEdit {
        visible: root.copyText !== ""
        Layout.fillWidth: true
        text: root.copyText
        readOnly: true
        selectByMouse: true
        wrapMode: TextEdit.Wrap
        font.family: Theme.fontMono
        font.pixelSize: Theme.sizeMono
        color: Theme.textSecondary
        selectionColor: Theme.accent
        selectedTextColor: Theme.textOnAccent
    }
}

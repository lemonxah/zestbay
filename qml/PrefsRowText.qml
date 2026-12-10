import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: rowText
    property string title
    property string description
    spacing: Theme.grid
    Text {
        Layout.fillWidth: true
        text: rowText.title
        font.family: Theme.fontSans
        font.pixelSize: Theme.sizeBody
        font.weight: Font.Medium
        color: Theme.textPrimary
        wrapMode: Text.WordWrap
    }
    Text {
        Layout.fillWidth: true
        visible: text.length > 0
        text: rowText.description
        font.family: Theme.fontSans
        font.pixelSize: Theme.sizeCaption
        color: Theme.textMuted
        wrapMode: Text.WordWrap
    }
}

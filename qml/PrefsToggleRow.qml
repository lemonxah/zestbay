import QtQuick
import QtQuick.Layouts

RowLayout {
    id: toggleRow
    required property var dialog
    property string title
    property string description
    property string key
    property bool fallback: false
    Layout.fillWidth: true
    Layout.leftMargin: Theme.grid * 4
    Layout.rightMargin: Theme.grid * 4
    Layout.topMargin: Theme.grid * 3
    Layout.bottomMargin: Theme.grid * 3
    spacing: Theme.grid * 4

    PrefsRowText {
        Layout.fillWidth: true
        title: toggleRow.title
        description: toggleRow.description
    }
    ZbSwitch {
        id: toggle
        Layout.alignment: Qt.AlignVCenter
        checked: dialog.pref(toggleRow.key, toggleRow.fallback)
        onToggled: {
            dialog.setPref(toggleRow.key, checked);
            checked = Qt.binding(() => dialog.pref(toggleRow.key, toggleRow.fallback));
        }
    }
}

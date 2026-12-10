import QtQuick
import QtQuick.Layouts

RowLayout {
    id: numberRow
    required property var dialog
    property string title
    property string description
    property string key
    property int fallback: 0
    property int min: 1024
    property int max: 65535
    Layout.fillWidth: true
    Layout.leftMargin: Theme.grid * 4
    Layout.rightMargin: Theme.grid * 4
    Layout.topMargin: Theme.grid * 3
    Layout.bottomMargin: Theme.grid * 3
    spacing: Theme.grid * 4

    PrefsRowText {
        Layout.fillWidth: true
        title: numberRow.title
        description: numberRow.description
    }
    ZbTextField {
        Layout.alignment: Qt.AlignVCenter
        Layout.preferredWidth: 90
        horizontalAlignment: TextInput.AlignRight
        inputMethodHints: Qt.ImhDigitsOnly
        validator: IntValidator { bottom: numberRow.min; top: numberRow.max }
        text: String(dialog.pref(numberRow.key, numberRow.fallback))
        onEditingFinished: {
            if (acceptableInput)
                dialog.setPref(numberRow.key, parseInt(text));
            text = Qt.binding(() => String(dialog.pref(numberRow.key, numberRow.fallback)));
        }
    }
}

import QtQuick
import QtQuick.Layouts

PrefsSection {
    label: "Session"
    hint: "Switching saves this session and loads the other."
    filterRows: false

    PrefsRowText {
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.grid * 3
        Layout.bottomMargin: Theme.grid * 3
        title: dialog.sessionInfo.current !== "" ? "Current: " + dialog.sessionInfo.current : "Current: opened from a folder"
        description: dialog.sessionInfo.path
    }
    Repeater {
        model: dialog.sessionInfo.sessions
        delegate: ColumnLayout {
            required property string modelData
            Layout.fillWidth: true
            spacing: 0
            ZbDivider { Layout.fillWidth: true }
            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: Theme.grid * 4
                Layout.rightMargin: Theme.grid * 4
                Layout.topMargin: Theme.grid * 2
                Layout.bottomMargin: Theme.grid * 2
                spacing: Theme.grid * 4
                Text {
                    Layout.fillWidth: true
                    text: modelData
                    elide: Text.ElideRight
                    font.family: Theme.fontSans
                    font.pixelSize: Theme.sizeBody
                    color: Theme.textPrimary
                }
                ZbIcon {
                    visible: modelData === dialog.sessionInfo.current
                    name: "check"
                    size: 14
                    color: Theme.accent
                }
                ZbButton {
                    id: switchButton
                    visible: modelData !== dialog.sessionInfo.current
                    iconName: "switch"
                    iconSize: 14
                    textColor: Theme.textIcon
                    onClicked: {
                        dialog.sessionError = dialog.controller.switch_session(modelData);
                        dialog.loadSessions();
                    }
                    ZbTooltip {
                        visible: switchButton.hovered
                        text: "Switch to session"
                    }
                }
                ZbButton {
                    id: deleteButton
                    visible: modelData !== dialog.sessionInfo.current
                    iconName: "trash"
                    iconSize: 14
                    destructive: true
                    onClicked: dialog.confirmDeleteSession(modelData)
                    ZbTooltip {
                        visible: deleteButton.hovered
                        text: "Delete session"
                    }
                }
            }
        }
    }
    ZbDivider { Layout.fillWidth: true }
    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.grid * 3
        Layout.bottomMargin: Theme.grid * 3
        spacing: Theme.grid * 3
        ZbTextField {
            id: newSessionField
            Layout.fillWidth: true
            placeholderText: "New session name"
            onAccepted: createSessionButton.clicked()
        }
        ZbButton {
            id: createSessionButton
            text: "Create"
            enabled: newSessionField.text.trim().length > 0
            onClicked: {
                const err = dialog.controller.create_session(newSessionField.text.trim());
                dialog.sessionError = err;
                if (err === "") {
                    newSessionField.text = "";
                    dialog.loadSessions();
                }
            }
        }
    }
    Text {
        visible: dialog.sessionError !== ""
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.bottomMargin: Theme.grid * 3
        wrapMode: Text.Wrap
        text: dialog.sessionError
        font.family: Theme.fontSans
        font.pixelSize: Theme.sizeCaption
        color: Theme.textDestructive
    }
}

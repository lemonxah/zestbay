import QtQuick
import QtQuick.Layouts

PrefsSection {
    id: appearanceSection
    property alias themeSegmented: themeSegmented
    label: "Appearance"

    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.grid * 3
        Layout.bottomMargin: Theme.grid * 3
        spacing: Theme.grid * 4

        PrefsRowText {
            Layout.fillWidth: true
            title: "Theme"
            description: "System follows the desktop's colour scheme."
        }
        ZbSegmented {
            id: themeSegmented
            Layout.alignment: Qt.AlignVCenter
            model: ["System", "Dark", "Light"]
            currentIndex: dialog.themeIndex()
            onActivated: index => dialog.setTheme(dialog.themeModes[index])
        }
    }
    ZbDivider { Layout.fillWidth: true }
    ColumnLayout {
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.grid * 3
        Layout.bottomMargin: Theme.grid * 3
        spacing: Theme.grid * 2
        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.grid * 4
            PrefsRowText {
                Layout.fillWidth: true
                title: "Palette"
                description: "Colours for the whole app. Each palette has a dark and a light version, picked by Theme. Your own themes are .css files in the themes folder; they show up here and reload as soon as the file changes."
            }
            ZbButton {
                id: paletteButton
                Layout.alignment: Qt.AlignVCenter
                text: Theme.paletteNames[dialog.paletteIndex()] || "Zest"
                trailingIconName: "chevronDown"
                onClicked: paletteMenu.opened ? paletteMenu.close() : paletteMenu.open()

                ZbMenu {
                    id: paletteMenu
                    y: paletteButton.height + 4

                    Instantiator {
                        model: Theme.paletteIds
                        delegate: ZbMenuItem {
                            required property var modelData
                            required property int index
                            text: Theme.paletteNames[index] || modelData
                            selected: Theme.palette === modelData
                            onTriggered: dialog.setPalette(modelData)
                        }
                        onObjectAdded: (index, object) => paletteMenu.insertItem(index, object)
                        onObjectRemoved: (index, object) => paletteMenu.removeItem(object)
                    }
                }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.grid * 2
            Text {
                Layout.fillWidth: true
                text: dialog.themesFolder
                elide: Text.ElideMiddle
                font.family: Theme.fontMono
                font.pixelSize: Theme.sizeCaption
                color: Theme.textMuted
            }
            ZbButton {
                text: "Open themes folder"
                onClicked: Qt.openUrlExternally("file://" + dialog.themesFolder)
            }
        }
    }
}

import QtQuick

ZbMenu {
    id: profileMenu
    required property var graph

    ZbMenuItem {
        text: graph.profileMenuName
        enabled: false
    }

    ZbMenuSeparator {}

    Instantiator {
        model: graph.profileMenuProfiles
        delegate: ZbMenuItem {
            required property var modelData
            text: modelData.description
            selected: modelData.index === graph.profileMenuCurrent
            enabled: modelData.available
            onTriggered: graph.selectProfile(graph.profileMenuDeviceId, modelData)
        }
        onObjectAdded: (index, object) => profileMenu.insertItem(index + 2, object)
        onObjectRemoved: (index, object) => profileMenu.removeItem(object)
    }

    ZbMenuSeparator {}

    ZbMenuItem {
        text: "Reset device (off and back on)"
        enabled: graph.profileMenuCurrent >= 0 && graph.profileMenuProfiles.some(p => p.name === "off") && graph.profileMenuProfiles.some(p => p.index === graph.profileMenuCurrent && p.name !== "off")
        onTriggered: graph.resetDevice(graph.profileMenuDeviceId)
    }
}

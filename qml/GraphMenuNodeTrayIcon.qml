import QtQuick

ZbMenu {
    id: trayIconMenu
    required property var graph
    title: "Tray icon"
    readonly property var liveNode: {
        graph.nodes;
        return graph.contextNode !== null ? graph.findNodeData(graph.contextNode.id) : null;
    }
    readonly property bool inTray: liveNode !== null && liveNode.trayVolume === true
    readonly property string letter: inTray && liveNode.trayLetter ? liveNode.trayLetter : ""
    readonly property string color: inTray && liveNode.trayColor ? liveNode.trayColor : ""
    readonly property var options: JSON.parse(graph.controller.tray_icon_options_json())
    shown: inTray && !graph.contextIsMeter && graph.controller.tray_available()
    enabled: shown

    ZbMenu {
        id: trayStyleMenu
        title: "Style"
        ZbMenuItem {
            text: "Automatic"
            selected: trayIconMenu.inTray && trayIconMenu.liveNode.trayStyleSet !== true
            onTriggered: graph.controller.set_tray_icon_style(trayIconMenu.liveNode.id, "")
        }
        ZbMenuSeparator {}
        Instantiator {
            model: trayIconMenu.options.styles
            delegate: ZbMenuItem {
                required property var modelData
                text: modelData.label
                selected: trayIconMenu.inTray && trayIconMenu.liveNode.trayStyleSet === true
                          && trayIconMenu.liveNode.trayStyle === modelData.key
                onTriggered: graph.controller.set_tray_icon_style(trayIconMenu.liveNode.id, modelData.key)
            }
            onObjectAdded: (index, object) => trayStyleMenu.insertItem(index + 2, object)
            onObjectRemoved: (index, object) => trayStyleMenu.removeItem(object)
        }
    }

    ZbMenu {
        id: trayColorMenu
        title: "Colour"
        Instantiator {
            model: trayIconMenu.options.colors
            delegate: ZbMenuItem {
                required property var modelData
                text: modelData.label
                swatch: modelData.hex
                selected: trayIconMenu.color === modelData.key
                onTriggered: graph.controller.set_tray_icon_color(trayIconMenu.liveNode.id, modelData.key)
            }
            onObjectAdded: (index, object) => trayColorMenu.insertItem(index, object)
            onObjectRemoved: (index, object) => trayColorMenu.removeItem(object)
        }
        ZbMenuItem {
            readonly property bool custom: trayIconMenu.color.charAt(0) === "#"
            text: "Custom (" + trayIconMenu.color + ")"
            swatch: custom ? trayIconMenu.color : "transparent"
            selected: true
            visible: custom
            height: visible ? implicitHeight : 0
        }
    }

    ZbMenuSeparator {}

    ZbMenuItem {
        text: "No letter"
        selected: trayIconMenu.letter === ""
        onTriggered: graph.controller.set_tray_icon_letter(trayIconMenu.liveNode.id, "")
    }

    ZbMenuItem {
        text: "First letter of the name"
        selected: trayIconMenu.letter === "auto"
        onTriggered: graph.controller.set_tray_icon_letter(trayIconMenu.liveNode.id, "auto")
    }

    ZbMenuItem {
        text: "Letter " + trayIconMenu.letter
        selected: true
        visible: trayIconMenu.letter.length === 1
        height: visible ? implicitHeight : 0
    }
}

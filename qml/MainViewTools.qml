import QtQuick
import QtQuick.Layouts

RowLayout {
    id: viewTools
    required property var mainWindow
    required property var graphView

    spacing: 8

    Rectangle {
        implicitHeight: Theme.controlHeight
        implicitWidth: wheelRow.implicitWidth + 2
        radius: Theme.radiusControl
        color: Theme.bgRaised
        border.width: 1
        border.color: Theme.borderStrong

        Row {
            id: wheelRow
            anchors.centerIn: parent
            Text {
                anchors.verticalCenter: parent.verticalCenter
                leftPadding: 10
                rightPadding: 6
                text: "Scroll"
                font.family: Theme.fontSans
                font.pixelSize: 11
                color: Theme.textMuted
            }
            MainZoomCell {
                width: 70
                iconName: "search"
                label: "Zoom"
                active: graphView.wheelMode === "zoom"
                tip: "Scroll wheel zooms. Ctrl+scroll pans; touchpad and sideways scrolling always pan"
                onClicked: mainWindow.setWheelMode("zoom")
            }
            Rectangle {
                width: 1
                height: Theme.controlHeight - 2
                color: Theme.borderHairline
            }
            MainZoomCell {
                width: 62
                iconName: "grab"
                label: "Pan"
                active: graphView.wheelMode === "pan"
                tip: "Scroll wheel pans. Ctrl+scroll zooms"
                onClicked: mainWindow.setWheelMode("pan")
            }
        }
    }

    Rectangle {
        implicitHeight: Theme.controlHeight
        implicitWidth: zoomRow.implicitWidth + 2
        radius: Theme.radiusControl
        color: Theme.bgRaised
        border.width: 1
        border.color: Theme.borderStrong

        Row {
            id: zoomRow
            anchors.centerIn: parent
            MainZoomCell {
                iconName: "minus"
                tip: "Zoom out"
                onClicked: graphView.zoomAt(graphView.width / 2, graphView.height / 2, graphView.zoom / 1.1)
            }
            Rectangle {
                width: 1
                height: Theme.controlHeight - 2
                color: Theme.borderHairline
            }
            MainZoomCell {
                width: 44
                label: Math.round(graphView.zoom * 100) + "%"
                tip: "Reset zoom"
                onClicked: graphView.zoomAt(graphView.width / 2, graphView.height / 2, 1.0)
            }
            Rectangle {
                width: 1
                height: Theme.controlHeight - 2
                color: Theme.borderHairline
            }
            MainZoomCell {
                iconName: "plus"
                tip: "Zoom in"
                onClicked: graphView.zoomAt(graphView.width / 2, graphView.height / 2, graphView.zoom * 1.1)
            }
            MainZoomCell {
                iconName: "fit"
                tip: "Fit to view (Home)"
                onClicked: graphView.fitToView()
            }
        }
    }

    Rectangle {
        implicitHeight: Theme.controlHeight
        implicitWidth: gridRow.implicitWidth + 2
        radius: Theme.radiusControl
        color: Theme.bgRaised
        border.width: 1
        border.color: Theme.borderStrong

        Row {
            id: gridRow
            anchors.centerIn: parent
            MainZoomCell {
                iconName: "grid"
                active: graphView.snapToGrid
                tip: graphView.snapToGrid ? "Snap to grid: on" : "Snap to grid: off"
                onClicked: mainWindow.setSnapToGrid(!graphView.snapToGrid)
            }
            Rectangle {
                width: 1
                height: Theme.controlHeight - 2
                color: Theme.borderHairline
            }
            MainZoomCell {
                id: gridSizeCell
                width: 60
                label: Math.round(graphView.gridSize) + "px"
                trailingIcon: "chevronDown"
                tip: "Grid size"
                onClicked: gridSizeMenu.popup(gridSizeCell, 0, gridSizeCell.height + 6)

                ZbMenu {
                    id: gridSizeMenu
                    implicitWidth: 140
                    Repeater {
                        model: [8, 12, 16, 20, 24, 32, 40, 48, 64, 96]
                        delegate: ZbMenuItem {
                            required property int modelData
                            implicitWidth: 128
                            text: modelData + " px"
                            selected: Math.round(graphView.gridSize) === modelData
                            onTriggered: mainWindow.setGridSize(modelData)
                        }
                    }
                }
            }
        }
    }

    Rectangle {
        implicitHeight: Theme.controlHeight
        implicitWidth: densityRow.implicitWidth + 2
        radius: Theme.radiusControl
        color: Theme.bgRaised
        border.width: 1
        border.color: Theme.borderStrong

        Row {
            id: densityRow
            anchors.centerIn: parent

            MainZoomCell {
                id: densityCell
                width: 78
                iconName: "density"
                label: Math.round(graphView.nodeSpacing) + "px"
                trailingIcon: "chevronDown"
                tip: "Graph density: " + mainWindow.densityName(graphView.nodeSpacing) + " (" + Math.round(graphView.nodeSpacing) + " px between nodes)"
                onClicked: densityMenu.popup(densityCell, 0, densityCell.height + 6)

                ZbMenu {
                    id: densityMenu
                    implicitWidth: 212
                    ZbMenuItem {
                        implicitWidth: 200
                        text: "Graph density"
                        enabled: false
                    }
                    ZbMenuSeparator {}
                    Repeater {
                        model: mainWindow.densityPresets
                        delegate: ZbMenuItem {
                            required property var modelData
                            implicitWidth: 200
                            text: modelData.name
                            shortcutHint: modelData.px + " px"
                            selected: Math.round(graphView.nodeSpacing) === modelData.px
                            onTriggered: mainWindow.setNodeSpacing(modelData.px)
                        }
                    }
                    ZbMenuSeparator {}
                    Repeater {
                        model: [4, 12, 16, 24, 32, 48, 64, 96]
                        delegate: ZbMenuItem {
                            required property int modelData
                            implicitWidth: 200
                            text: modelData + " px"
                            selected: Math.round(graphView.nodeSpacing) === modelData
                            onTriggered: mainWindow.setNodeSpacing(modelData)
                        }
                    }
                    ZbMenuSeparator {}
                    ZbMenuItem {
                        implicitWidth: 200
                        text: "Re-space now (Auto layout)"
                        onTriggered: graphView.requestAutoLayout(false)
                    }
                }
            }
            Rectangle {
                width: 1
                height: Theme.controlHeight - 2
                color: Theme.borderHairline
            }
            MainZoomCell {
                id: cardCell
                width: 78
                iconName: "cards"
                label: Math.round(graphView.cardRow) + "px"
                trailingIcon: "chevronDown"
                tip: "Card density: " + mainWindow.cardName(graphView.cardRow) + " (" + Math.round(graphView.cardRow) + " px port rows)"
                onClicked: cardMenu.popup(cardCell, 0, cardCell.height + 6)

                ZbMenu {
                    id: cardMenu
                    implicitWidth: 212
                    ZbMenuItem {
                        implicitWidth: 200
                        text: "Card density"
                        enabled: false
                    }
                    ZbMenuSeparator {}
                    Repeater {
                        model: mainWindow.cardPresets
                        delegate: ZbMenuItem {
                            required property var modelData
                            implicitWidth: 200
                            text: modelData.name
                            shortcutHint: modelData.px + " px"
                            selected: Math.round(graphView.cardRow) === modelData.px
                            onTriggered: mainWindow.setCardRow(modelData.px)
                        }
                    }
                    ZbMenuSeparator {}
                    Repeater {
                        model: [16, 20, 24, 28, 30, 32]
                        delegate: ZbMenuItem {
                            required property int modelData
                            implicitWidth: 200
                            text: modelData + " px"
                            selected: Math.round(graphView.cardRow) === modelData
                            onTriggered: mainWindow.setCardRow(modelData)
                        }
                    }
                    ZbMenuSeparator {}
                    ZbMenuItem {
                        implicitWidth: 200
                        text: "Re-space now (Auto layout)"
                        onTriggered: graphView.requestAutoLayout(false)
                    }
                }
            }
        }
    }
}

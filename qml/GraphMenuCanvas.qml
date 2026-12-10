import QtQuick

ZbMenu {
    id: canvasContextMenu
    required property var graph
    onAboutToShow: graph.refreshAudioDevices()

    ZbMenuItem {
        text: graph.canUndo ? "Undo " + graph.undoStack[graph.undoStack.length - 1].label : "Undo"
        shortcutHint: "Ctrl+Z"
        enabled: graph.canUndo
        onTriggered: graph.undo()
    }

    ZbMenuItem {
        text: graph.canRedo ? "Redo " + graph.redoStack[graph.redoStack.length - 1].label : "Redo"
        shortcutHint: "Ctrl+Shift+Z"
        enabled: graph.canRedo
        onTriggered: graph.redo()
    }

    ZbMenuSeparator {}

    ZbMenuItem {
        text: "Select all"
        shortcutHint: "Ctrl+A"
        onTriggered: graph.selectAll()
    }

    ZbMenuItem {
        text: "Delete selected links"
        enabled: {
            for (var k in graph.selectedLinks)
                return true;
            return false;
        }
        onTriggered: graph.deleteSelectedLinks()
    }

    ZbMenuItem {
        text: "Block selected links"
        destructive: true
        enabled: {
            for (var k in graph.selectedLinks)
                return true;
            return false;
        }
        onTriggered: graph.blockSelectedLinks()
    }

    ZbMenuSeparator {}

    ZbMenuItem {
        text: "Add plugin\u2026"
        onTriggered: {
            if (graph.contextCanvasPos) {
                graph.pendingPluginPosition = {
                    x: graph.contextCanvasPos.x,
                    y: graph.contextCanvasPos.y
                };
                graph.pendingPluginName = "";
            }
            graph.openPluginBrowser();
        }
    }

    ZbMenu {
        id: devicesMenu
        title: "Audio devices"
        enabled: graph.audioDevices.length > 0

        Instantiator {
            model: graph.audioDevices
            delegate: ZbMenuItem {
                required property var modelData
                text: modelData.name + "\u2026"
                onTriggered: graph.openProfileMenu(modelData.id)
            }
            onObjectAdded: (index, object) => devicesMenu.insertItem(index, object)
            onObjectRemoved: (index, object) => devicesMenu.removeItem(object)
        }
    }

    ZbMenu {
        title: "Add meter"
        ZbMenuItem {
            text: "1 channel (mono)"
            onTriggered: graph.addMeter(1)
        }
        ZbMenuItem {
            text: "2 channels (stereo)"
            onTriggered: graph.addMeter(2)
        }
        ZbMenuItem {
            text: "3 channels"
            onTriggered: graph.addMeter(3)
        }
        ZbMenuItem {
            text: "4 channels"
            onTriggered: graph.addMeter(4)
        }
        ZbMenuItem {
            text: "5 channels"
            onTriggered: graph.addMeter(5)
        }
        ZbMenuItem {
            text: "6 channels"
            onTriggered: graph.addMeter(6)
        }
        ZbMenuItem {
            text: "8 channels (7.1)"
            onTriggered: graph.addMeter(8)
        }
    }

    ZbMenuItem {
        readonly property int snapped: graph.snappedMeterCount()
        text: snapped > 1 ? "Unsnap all " + snapped + " meters" : "Unsnap meter"
        visible: snapped > 0
        height: visible ? implicitHeight : 0
        onTriggered: graph.unsnapAllMeters()
    }

    ZbMenuItem {
        text: "Group into subgraph\u2026"
        enabled: graph.selectedPluginIds().length > 0
        onTriggered: graph.groupIntoSubgraph(-1)
    }

    ZbMenuItem {
        text: "New empty subgraph\u2026"
        onTriggered: graph.newEmptySubgraph()
    }

    ZbMenuItem {
        text: "Add virtual device\u2026"
        visible: graph.currentSubgraph === ""
        height: visible ? implicitHeight : 0
        onTriggered: graph.openVdevEditor("")
    }

    ZbMenuSeparator {}

    ZbMenuItem {
        text: "Unhide all"
        enabled: {
            for (var k in graph.hiddenNodes)
                return true;
            return false;
        }
        onTriggered: {
            graph.snapSuspended = {};
            graph.snapUnanchoredSince = {};
            graph.hiddenNodes = {};
            graph.persistHidden();
            graph.elements.canvas.requestPaint();
        }
    }

    ZbMenuItem {
        text: "Fit to view"
        shortcutHint: "Home"
        onTriggered: graph.fitToView()
    }

    ZbMenuItem {
        text: "Reset zoom"
        onTriggered: graph.zoomAt(width / 2, height / 2, 1.0)
    }

    ZbMenuItem {
        text: "Auto layout"
        shortcutHint: "L"
        onTriggered: graph.requestAutoLayout(false)
    }

    ZbMenuItem {
        text: "Auto layout, including pinned"
        shortcutHint: "Shift+L"
        onTriggered: graph.requestAutoLayout(true)
    }
}

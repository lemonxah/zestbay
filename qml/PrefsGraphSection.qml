import QtQuick
import QtQuick.Layouts

PrefsSection {
    id: graphSection
    property alias densitySegmented: densitySegmented
    property alias cardSegmented: cardSegmented
    property alias wireSegmented: wireSegmented
    property alias wheelSegmented: wheelSegmented
    property alias dragSegmented: dragSegmented
    label: "Graph"

    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.grid * 3
        Layout.bottomMargin: Theme.grid * 3
        spacing: Theme.grid * 4
        PrefsRowText {
            Layout.fillWidth: true
            title: "Graph density"
            description: "How far apart nodes are. Auto layout and newly placed nodes leave this much room between nodes. None is highlighted when Node spacing is set to a value of its own."
        }
        ZbSegmented {
            id: densitySegmented
            Layout.alignment: Qt.AlignVCenter
            model: ["Compact", "Normal", "Spacious"]
            currentIndex: dialog.densityIndex()
            onActivated: index => dialog.setDensity(dialog.densityPresets[index])
        }
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsSliderRow {
        dialog: graphSection.dialog
        title: "Node spacing"
        description: "Graph density in pixels: the gap between stacked nodes (at 100 % zoom); columns are 2.5\u00d7 as far apart. With snap to grid on, gaps round up to the grid. Run Auto layout to re-space the nodes already on the canvas."
        key: "node_spacing_px"
        from: 4
        to: 96
        stepSize: 1
        fallback: 20
        unit: "px"
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsSliderRow {
        dialog: graphSection.dialog
        title: "Wrap tall columns"
        description: "Auto layout splits a column with more nodes than this into a grid of side-by-side columns, so long stacks of apps or devices take less height. Off keeps every column in one stack."
        key: "column_wrap"
        from: 0
        to: 20
        stepSize: 1
        fallback: 0
        unit: "nodes"
        zeroText: "Off"
    }
    ZbDivider { Layout.fillWidth: true }
    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.grid * 3
        Layout.bottomMargin: Theme.grid * 3
        spacing: Theme.grid * 4
        PrefsRowText {
            Layout.fillWidth: true
            title: "Card density"
            description: "How big the node cards are. Compact packs more nodes on screen; Spacious makes ports easier to hit. Text sizes stay the same. None is highlighted when Card row height is set to a value of its own."
        }
        ZbSegmented {
            id: cardSegmented
            Layout.alignment: Qt.AlignVCenter
            model: ["Compact", "Normal", "Spacious"]
            currentIndex: dialog.cardIndex()
            onActivated: index => dialog.setCardDensity(dialog.cardPresets[index])
        }
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsSliderRow {
        dialog: graphSection.dialog
        title: "Card row height"
        description: "Card density in pixels: the height of one port row; the header, footer, padding, pins and width of a card follow it. Cards that end up overlapping are pushed apart."
        key: "card_row_px"
        from: 16
        to: 32
        stepSize: 1
        fallback: 22
        unit: "px"
    }
    ZbDivider { Layout.fillWidth: true }
    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.grid * 3
        Layout.bottomMargin: Theme.grid * 3
        spacing: Theme.grid * 4
        PrefsRowText {
            Layout.fillWidth: true
            title: "Wire style"
            description: "How wires are drawn. Circuit uses right angles with rounded corners and gives side-by-side wires their own lanes, which keeps dense graphs readable."
        }
        ZbSegmented {
            id: wireSegmented
            Layout.alignment: Qt.AlignVCenter
            model: ["Curved", "Straight", "Stepped", "Circuit"]
            currentIndex: dialog.wireStyleIndex()
            onActivated: index => dialog.setWireStyle(dialog.wireStyles[index])
        }
    }
    ZbDivider { Layout.fillWidth: true }
    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.grid * 3
        Layout.bottomMargin: Theme.grid * 3
        spacing: Theme.grid * 4
        PrefsRowText {
            Layout.fillWidth: true
            title: "Scroll wheel"
            description: "What the scroll wheel does on the canvas. Hold Ctrl to do the other one. Sideways scrolling (Shift+scroll, a tilting wheel or a touchpad swipe) always pans, and touchpad scrolling pans in both modes: pinch or Ctrl+scroll to zoom. The same switch is in the top bar."
        }
        ZbSegmented {
            id: wheelSegmented
            Layout.alignment: Qt.AlignVCenter
            model: ["Zoom", "Pan"]
            currentIndex: Math.max(0, dialog.wheelModes.indexOf(dialog.currentWheelMode))
            onActivated: index => {
                dialog.wheelModeChanged(dialog.wheelModes[index]);
                wheelSegmented.currentIndex = Qt.binding(() => Math.max(0, dialog.wheelModes.indexOf(dialog.currentWheelMode)));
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
        spacing: Theme.grid * 4
        PrefsRowText {
            Layout.fillWidth: true
            title: "Drag on empty canvas"
            description: "What a left-drag on empty canvas does. Hold Shift to do the other one, or press W on the canvas to switch. Holding Space always pans, and middle-drag always pans."
        }
        ZbSegmented {
            id: dragSegmented
            Layout.alignment: Qt.AlignVCenter
            model: ["Pan", "Select"]
            currentIndex: Math.max(0, dialog.dragActions.indexOf(dialog.currentDragAction))
            onActivated: index => {
                dialog.dragActionChanged(dialog.dragActions[index]);
                dragSegmented.currentIndex = Qt.binding(() => Math.max(0, dialog.dragActions.indexOf(dialog.currentDragAction)));
            }
        }
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: graphSection.dialog
        title: "Gradient wires"
        description: "Audio wires fade from the source node's colour to the destination's (set a node's colour from its right-click menu). MIDI and video wires keep their signal colours."
        key: "gradient_wires"
        fallback: false
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: graphSection.dialog
        title: "Show media names"
        description: "Show what a playing stream is, such as the Firefox tab title, next to the app name on stream nodes."
        key: "media_names"
        fallback: false
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsSliderRow {
        dialog: graphSection.dialog
        title: "Maximum node width"
        description: "Nodes widen to fit their names and port names, up to this width (at 100 % zoom). Names that still don't fit end in \u2026 and show in full when you hover the title. At the lowest setting nodes keep a fixed width."
        key: "node_max_width_px"
        from: 184
        to: 640
        stepSize: 8
        fallback: 320
        unit: "px"
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: graphSection.dialog
        title: "Snap to grid"
        description: "Keep every node on the grid when dragging, placing and running Auto layout."
        key: "snap_to_grid"
        fallback: true
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsSliderRow {
        dialog: graphSection.dialog
        title: "Grid size"
        description: "Spacing of the grid and its dots (at 100 % zoom)."
        key: "grid_size_px"
        from: 8
        to: 96
        stepSize: 4
        fallback: 24
        unit: "px"
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsSliderRow {
        dialog: graphSection.dialog
        title: "Snap gap"
        description: "Space left between nodes when Shift-dragging snaps one above, below or beside another (at 100 % zoom). Not used while snap to grid is on."
        key: "snap_gap_px"
        from: 0
        to: 48
        stepSize: 1
        fallback: 10
        unit: "px"
    }
}

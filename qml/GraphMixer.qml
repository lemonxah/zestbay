import QtQuick
import QtQuick.Controls

Rectangle {
    id: mixer
    required property var graph

    readonly property int stripHeight: 260
    readonly property int nameWidth: 16
    readonly property int faderWidth: 36
    readonly property var groupOrder: ["Sink", "Source", "StreamOutput", "StreamInput", "Duplex", "Plugin"]

    property var stripIds: []

    width: Math.min(strips.implicitWidth + 16, maxWidth)
    height: header.height + stripHeight + (stripScroll.visible ? stripScroll.height : 0) + 14
    property real maxWidth: 600
    radius: Theme.radiusControl
    color: Theme.bgPanel
    border.width: 1
    border.color: Theme.borderStrong

    function hasAnyVolume(n) {
        return mixer.graph.hasVolume(n) || mixer.graph.hasHwVolume(n);
    }

    function groupIndex(n) {
        var i = groupOrder.indexOf(n.type);
        return i < 0 ? groupOrder.length : i;
    }

    function refreshStrips() {
        var list = [];
        var nodes = mixer.graph.nodes;
        for (var i = 0; i < nodes.length; i++) {
            var n = nodes[i];
            if (n.ready === false || !hasAnyVolume(n))
                continue;
            if (n.layoutKey && mixer.graph.hiddenNodes[n.layoutKey])
                continue;
            list.push(n);
        }
        var paired = {};
        for (var j = 0; j < list.length; j++) {
            if (typeof list[j].outNodeId === "number")
                paired[list[j].outNodeId] = true;
        }
        list = list.filter(function (n) {
            return !paired[n.id];
        });
        list.sort(function (a, b) {
            var g = groupIndex(a) - groupIndex(b);
            if (g !== 0)
                return g;
            return mixer.graph.nodeTitle(a).localeCompare(mixer.graph.nodeTitle(b));
        });
        var ids = list.map(function (n) {
            return n.id;
        });
        if (ids.join(",") !== stripIds.join(","))
            stripIds = ids;
    }

    function fadersFor(n) {
        var out = [];
        if (!n)
            return out;
        var partner = typeof n.outNodeId === "number" ? mixer.graph.findNodeData(n.outNodeId) : null;
        if (partner && !mixer.graph.hasVolume(partner))
            partner = null;
        var own = mixer.graph.hasVolume(n) ? { id: n.id, kind: "pw", tag: "" } : null;
        if (partner) {
            var ownIn = n.type === "Sink" || n.type === "StreamInput";
            var other = { id: partner.id, kind: "pw", tag: ownIn ? "OUT" : "IN" };
            if (own)
                own.tag = ownIn ? "IN" : "OUT";
            if (!ownIn)
                out.push(other);
            if (own)
                out.push(own);
            if (ownIn)
                out.push(other);
        } else if (own) {
            out.push(own);
        }
        if (mixer.graph.hasHwVolume(n))
            out.push({ id: n.id, kind: "hw", tag: "HW" });
        return out;
    }

    function categoryColor(n) {
        if (!n)
            return Theme.textMuted;
        if (n.type === "StreamOutput" || n.type === "StreamInput")
            return Theme.catApp;
        if (n.type === "Plugin")
            return Theme.catPlugin;
        return n.isVirtual ? Theme.catVirtual : Theme.catHardware;
    }

    Component.onCompleted: refreshStrips()
    onVisibleChanged: if (visible)
        refreshStrips()

    Connections {
        target: mixer.graph
        function onNodesChanged() {
            if (mixer.visible)
                mixer.refreshStrips();
        }
        function onHiddenNodesChanged() {
            if (mixer.visible)
                mixer.refreshStrips();
        }
    }

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.AllButtons
        onWheel: wheel => wheel.accepted = true
    }

    Item {
        id: header
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        height: 32

        Text {
            anchors.left: parent.left
            anchors.leftMargin: 12
            anchors.verticalCenter: parent.verticalCenter
            text: "Mixer"
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeSection
            font.weight: Font.DemiBold
            font.capitalization: Font.AllUppercase
            font.letterSpacing: 0.6
            color: Theme.textMuted
        }

        AbstractButton {
            id: closeCell
            anchors.right: parent.right
            anchors.rightMargin: 6
            anchors.verticalCenter: parent.verticalCenter
            width: 22
            height: 22
            hoverEnabled: true
            focusPolicy: Qt.NoFocus
            Accessible.name: "Close mixer"
            onClicked: mixer.graph.mixerOpen = false
            background: Rectangle {
                radius: Theme.radiusSmall
                color: closeCell.down ? Theme.borderStrong : closeCell.hovered ? Theme.hoverOverlay : "transparent"
            }
            contentItem: Item {
                ZbIcon {
                    anchors.centerIn: parent
                    name: "close"
                    size: 12
                    color: closeCell.hovered ? Theme.textPrimary : Theme.textMuted
                }
            }
        }
    }

    ZbScrollBar {
        id: stripScroll
        orientation: Qt.Horizontal
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.leftMargin: 8
        anchors.rightMargin: 8
        anchors.bottomMargin: 4
        z: 2
    }

    Text {
        visible: mixer.stripIds.length === 0
        anchors.centerIn: stripView
        width: 220
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: "No nodes with a volume control"
        font.family: Theme.fontSans
        font.pixelSize: Theme.sizeBody
        color: Theme.textMuted
    }

    Flickable {
        id: stripView
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: header.bottom
        anchors.leftMargin: 8
        anchors.rightMargin: 8
        height: mixer.stripHeight
        clip: true
        contentWidth: strips.implicitWidth
        contentHeight: height
        flickableDirection: Flickable.HorizontalFlick
        boundsBehavior: Flickable.StopAtBounds
        interactive: false
        ScrollBar.horizontal: stripScroll

        WheelHandler {
            acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
            onWheel: event => {
                var d = event.angleDelta.x !== 0 ? event.angleDelta.x : event.angleDelta.y;
                var maxX = Math.max(0, stripView.contentWidth - stripView.width);
                stripView.contentX = Math.max(0, Math.min(maxX, stripView.contentX - d));
            }
        }

        Row {
            id: strips
            height: parent.height
            spacing: 4

            Repeater {
                model: mixer.stripIds

                Item {
                    id: strip
                    required property int modelData
                    required property int index
                    readonly property var node: {
                        mixer.graph.nodes;
                        return mixer.graph.findNodeData(modelData);
                    }
                    readonly property var faders: {
                        mixer.graph.nodes;
                        return mixer.fadersFor(node);
                    }
                    readonly property bool groupStart: {
                        if (index === 0 || !node)
                            return false;
                        var prev = mixer.graph.findNodeData(mixer.stripIds[index - 1]);
                        return !!prev && mixer.groupIndex(prev) !== mixer.groupIndex(node);
                    }
                    readonly property string title: node ? mixer.graph.nodeTitle(node) : ""

                    width: stripRow.implicitWidth + (groupStart ? 9 : 0)
                    height: parent.height

                    Rectangle {
                        visible: strip.groupStart
                        x: 2
                        y: 8
                        width: 1
                        height: parent.height - 16
                        color: Theme.borderHairline
                    }

                    Rectangle {
                        anchors.fill: stripRow
                        anchors.topMargin: 4
                        anchors.bottomMargin: 4
                        radius: Theme.radiusSmall
                        color: stripHover.hovered ? Theme.hoverOverlay : "transparent"
                    }

                    HoverHandler {
                        id: stripHover
                    }

                    Row {
                        id: stripRow
                        x: strip.groupStart ? 9 : 0
                        height: parent.height
                        spacing: 0

                        Item {
                            id: nameColumn
                            width: mixer.nameWidth + 6
                            height: parent.height

                            Rectangle {
                                anchors.horizontalCenter: parent.horizontalCenter
                                anchors.horizontalCenterOffset: 1
                                y: 10
                                width: 6
                                height: 6
                                radius: 3
                                color: mixer.categoryColor(strip.node)
                            }

                            Text {
                                id: nameText
                                anchors.centerIn: parent
                                anchors.horizontalCenterOffset: 1
                                anchors.verticalCenterOffset: 6
                                width: parent.height - 34
                                height: mixer.nameWidth
                                rotation: -90
                                text: strip.title
                                elide: Text.ElideRight
                                horizontalAlignment: Text.AlignLeft
                                verticalAlignment: Text.AlignVCenter
                                font.family: Theme.fontSans
                                font.pixelSize: Theme.sizeCaption
                                font.weight: Font.Medium
                                color: Theme.textPrimary
                            }

                            HoverHandler {
                                id: nameHover
                            }

                            ZbTooltip {
                                visible: nameHover.hovered && nameText.truncated
                                text: strip.title
                            }
                        }

                        Repeater {
                            model: strip.faders

                            Item {
                                id: fader
                                required property var modelData
                                readonly property string kind: modelData.kind
                                readonly property int nodeId: modelData.id
                                readonly property string tag: modelData.tag
                                readonly property var node: {
                                    mixer.graph.nodes;
                                    return mixer.graph.findNodeData(nodeId);
                                }
                                property int muteBump: 0
                                readonly property real level: {
                                    muteBump;
                                    return fader.node ? mixer.graph.nodeVolume(fader.node, kind) : 0;
                                }
                                readonly property bool muted: {
                                    muteBump;
                                    return fader.node ? mixer.graph.nodeMuted(fader.node, kind) : false;
                                }
                                readonly property bool canMute: fader.node ? mixer.graph.hasMuteSwitch(fader.node, kind) : false
                                readonly property color tint: muted ? Theme.textDisabled : kind === "hw" ? Theme.accentAlt : Theme.accent

                                width: mixer.faderWidth
                                height: parent.height

                                Text {
                                    id: kindTag
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    y: 6
                                    text: fader.tag
                                    height: 12
                                    font.family: Theme.fontMono
                                    font.pixelSize: Theme.sizeBadge
                                    font.weight: Font.DemiBold
                                    color: Theme.textMuted
                                }

                                Text {
                                    id: valueText
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    anchors.top: kindTag.bottom
                                    anchors.topMargin: 2
                                    text: fader.kind === "hw" ? (mixer.graph.volumeDb && fader.node && typeof fader.node.hwDb === "number" && !slider.pressed ? (fader.node.hwDb <= -99 ? "-\u221e" : fader.node.hwDb.toFixed(1)) + " dB" : Math.round(slider.value * 100) + "%") : mixer.graph.volumeInDb(fader.node) ? mixer.graph.volumeDbText(slider.value, fader.node) : Math.round(slider.value * 100) + "%"
                                    font.family: Theme.fontMono
                                    font.pixelSize: Theme.sizeBadge
                                    color: fader.muted ? Theme.textDisabled : Theme.textSecondary
                                }

                                Slider {
                                    id: slider
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    anchors.top: valueText.bottom
                                    anchors.topMargin: 6
                                    anchors.bottom: muteCell.top
                                    anchors.bottomMargin: 6
                                    width: 24
                                    orientation: Qt.Vertical
                                    from: 0
                                    to: 1
                                    stepSize: 0.05
                                    snapMode: Slider.NoSnap
                                    wheelEnabled: false
                                    hoverEnabled: true
                                    focusPolicy: Qt.NoFocus
                                    padding: 0
                                    topPadding: 7
                                    bottomPadding: 7
                                    Accessible.name: strip.title + (fader.tag === "" ? "" : " " + fader.tag) + " volume"

                                    property real wheelRest: 0

                                    WheelHandler {
                                        acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                                        onWheel: event => {
                                            var d = event.angleDelta.y !== 0 ? event.angleDelta.y : -event.angleDelta.x;
                                            if (event.inverted)
                                                d = -d;
                                            if (slider.wheelRest !== 0 && (slider.wheelRest > 0) !== (d > 0))
                                                slider.wheelRest = 0;
                                            slider.wheelRest += d;
                                            var notches = slider.wheelRest > 0 ? Math.floor(slider.wheelRest / 120) : Math.ceil(slider.wheelRest / 120);
                                            event.accepted = true;
                                            if (notches === 0 || !fader.node)
                                                return;
                                            slider.wheelRest -= notches * 120;
                                            mixer.graph.setVolume(fader.nodeId, mixer.graph.stepVolumeLevel(fader.node, fader.kind, fader.level, notches), true, fader.kind);
                                        }
                                    }

                                    onMoved: mixer.graph.setVolume(fader.nodeId, value, false, fader.kind)
                                    onPressedChanged: if (!pressed)
                                        mixer.graph.setVolume(fader.nodeId, value, true, fader.kind)

                                    Binding {
                                        target: slider
                                        property: "value"
                                        value: fader.level
                                        when: !slider.pressed
                                        restoreMode: Binding.RestoreNone
                                    }

                                    background: Rectangle {
                                        x: slider.leftPadding + slider.availableWidth / 2 - width / 2
                                        y: slider.topPadding
                                        width: 4
                                        height: slider.availableHeight
                                        radius: 2
                                        color: Theme.borderStrong

                                        Rectangle {
                                            anchors.bottom: parent.bottom
                                            width: parent.width
                                            height: (1 - slider.visualPosition) * parent.height
                                            radius: 2
                                            color: fader.tint
                                        }
                                    }

                                    handle: Rectangle {
                                        x: slider.leftPadding + slider.availableWidth / 2 - width / 2
                                        y: slider.topPadding + slider.visualPosition * (slider.availableHeight - height)
                                        width: 14
                                        height: 14
                                        radius: 7
                                        color: fader.tint
                                        border.width: 2
                                        border.color: Theme.bgPanel
                                        scale: slider.pressed ? 1.1 : slider.hovered ? 1.05 : 1
                                    }

                                    ZbTooltip {
                                        visible: slider.hovered && !slider.pressed
                                        text: strip.title + (fader.kind === "hw" ? " (hardware)" : fader.tag === "" ? "" : " (" + fader.tag.toLowerCase() + ")") + ": " + Math.round(slider.value * 100) + "%" + (fader.kind === "hw" && fader.node && typeof fader.node.hwDb === "number" ? ", " + fader.node.hwDb.toFixed(1) + " dB" : fader.kind !== "hw" && mixer.graph.volumeHasDb(fader.node) ? ", " + mixer.graph.volumeDbText(slider.value, fader.node) : "")
                                    }
                                }

                                AbstractButton {
                                    id: muteCell
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    anchors.bottom: parent.bottom
                                    anchors.bottomMargin: 6
                                    width: 24
                                    height: 24
                                    enabled: fader.canMute
                                    hoverEnabled: true
                                    focusPolicy: Qt.NoFocus
                                    Accessible.name: fader.muted ? "Unmute" : "Mute"
                                    onClicked: {
                                        mixer.graph.toggleMute(fader.node, fader.kind);
                                        fader.muteBump++;
                                    }
                                    background: Rectangle {
                                        radius: Theme.radiusSmall
                                        color: muteCell.down ? Theme.borderStrong : muteCell.hovered ? Theme.hoverOverlay : "transparent"
                                    }
                                    contentItem: Item {
                                        ZbIcon {
                                            anchors.centerIn: parent
                                            name: "speaker"
                                            size: 14
                                            color: fader.muted ? Theme.textDestructive : !fader.canMute ? Theme.textDisabled : muteCell.hovered ? Theme.textPrimary : Theme.textIcon
                                        }
                                        Rectangle {
                                            visible: fader.muted
                                            anchors.centerIn: parent
                                            width: 18
                                            height: 1.6
                                            radius: 0.8
                                            rotation: 45
                                            color: Theme.textDestructive
                                        }
                                    }
                                    ZbTooltip {
                                        visible: muteCell.hovered
                                        text: fader.muted ? "Unmute" : "Mute"
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

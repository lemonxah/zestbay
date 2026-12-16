import QtQuick
import QtQuick.Layouts

Rectangle {
    id: statusBar
    required property var mainWindow
    required property var controller
    required property int pollInterval

    signal openCpuOverlay
    signal openRules

    implicitHeight: Theme.statusBarHeight
    color: Theme.bgPanel

    Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        height: 1
        color: Theme.borderPanel
    }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: Theme.toolbarPadding
        anchors.rightMargin: Theme.toolbarPadding
        spacing: 16

        StatusText {
            text: controller.node_count + " nodes · " + controller.link_count + " links"
        }

        Row {
            visible: !controller.plugins_scanning || mainWindow.width >= 1100
            spacing: 14
            Repeater {
                model: [
                    {
                        label: "Audio",
                        color: Theme.sigAudio,
                        hollow: false
                    },
                    {
                        label: "MIDI",
                        color: Theme.sigMidi,
                        hollow: false
                    },
                    {
                        label: "Video",
                        color: Theme.sigVideo,
                        hollow: false
                    },
                    {
                        label: "Unconnected",
                        color: Theme.textMuted,
                        hollow: true
                    }
                ]
                Row {
                    required property var modelData
                    spacing: 6
                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter
                        width: 8
                        height: 8
                        radius: 4
                        color: modelData.hollow ? "transparent" : modelData.color
                        border.width: modelData.hollow ? 1.5 : 0
                        border.color: modelData.color
                    }
                    StatusText {
                        text: modelData.label
                    }
                }
            }
        }

        Item {
            Layout.fillWidth: true
        }

        Row {
            visible: controller.plugins_scanning
            spacing: 8
            StatusText {
                text: controller.plugin_scan_progress < 0 ? "Discovering plugins…" : "Discovering plugins… " + Math.floor(controller.plugin_scan_progress * 100) + "%"
            }
            Rectangle {
                visible: controller.plugin_scan_progress >= 0
                anchors.verticalCenter: parent.verticalCenter
                width: 72
                height: 4
                radius: 2
                color: Theme.borderPanel
                Rectangle {
                    width: parent.width * Math.max(0, controller.plugin_scan_progress)
                    height: parent.height
                    radius: parent.radius
                    color: Theme.accent
                }
            }
        }

        Rectangle {
            implicitWidth: cpuRow.implicitWidth + 12
            implicitHeight: 20
            radius: Theme.radiusSmall
            color: cpuMouse.containsMouse ? Theme.hoverOverlay : "transparent"
            Row {
                id: cpuRow
                anchors.centerIn: parent
                spacing: 8
                Canvas {
                    id: cpuSparkline
                    anchors.verticalCenter: parent.verticalCenter
                    width: 64
                    height: 14
                    property var cpuData: []

                    Timer {
                        interval: statusBar.pollInterval
                        running: mainWindow.visible
                        repeat: true
                        onTriggered: {
                            try {
                                cpuSparkline.cpuData = JSON.parse(controller.get_cpu_history());
                            } catch (e) {
                                cpuSparkline.cpuData = [];
                            }
                            cpuSparkline.requestPaint();
                        }
                    }
                    Connections {
                        target: Theme
                        function onColorsChanged() {
                            cpuSparkline.requestPaint();
                        }
                    }

                    onPaint: {
                        var ctx = getContext("2d");
                        ctx.reset();
                        var d = cpuData;
                        if (d.length < 2)
                            return;
                        var maxV = 1;
                        for (var i = 0; i < d.length; i++)
                            maxV = Math.max(maxV, d[i]);
                        ctx.strokeStyle = "" + Theme.catHardware;
                        ctx.lineWidth = 1.5;
                        ctx.lineJoin = "round";
                        ctx.beginPath();
                        for (var j = 0; j < d.length; j++) {
                            var x = j * (width - 1) / (d.length - 1) + 0.5;
                            var y = height - 1.5 - (d[j] / maxV) * (height - 3);
                            if (j === 0)
                                ctx.moveTo(x, y);
                            else
                                ctx.lineTo(x, y);
                        }
                        ctx.stroke();
                    }
                }
                StatusText {
                    anchors.verticalCenter: parent.verticalCenter
                    text: "CPU " + controller.cpu_usage
                }
            }
            MouseArea {
                id: cpuMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: statusBar.openCpuOverlay()
            }
        }

        Rectangle {
            implicitHeight: 20
            implicitWidth: chipRow.implicitWidth + 16
            radius: Theme.radiusSmall
            color: controller.patchbay_enabled ? (rulesMouse.containsMouse ? Theme.accentRing : Theme.accentFaint) : (rulesMouse.containsMouse ? Theme.hoverOverlay : "transparent")
            border.width: controller.patchbay_enabled ? 0 : 1
            border.color: rulesMouse.containsMouse ? Theme.borderHover : Theme.borderStrong
            Row {
                id: chipRow
                anchors.centerIn: parent
                spacing: 6
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 6
                    height: 6
                    radius: 3
                    color: controller.patchbay_enabled ? Theme.accent : Theme.textMuted
                }
                StatusText {
                    text: controller.patchbay_enabled ? (controller.patchbay_exclusive ? "Rules active" : "Rules active · non-exclusive") : "Rules off"
                    color: controller.patchbay_enabled ? Theme.accent : Theme.textMuted
                }
            }
            MouseArea {
                id: rulesMouse
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: statusBar.openRules()
            }
        }
    }

    component StatusText: Text {
        font.family: Theme.fontMono
        font.pixelSize: Theme.sizeMono
        color: Theme.textMuted
    }
}

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: sliderRow
    required property var dialog
    property string title
    property string description
    property string key
    property real from: 0
    property real to: 100
    property real stepSize: 1
    property real fallback: 0
    property string unit: "ms"
    property string zeroText: ""
    Layout.fillWidth: true
    Layout.leftMargin: Theme.grid * 4
    Layout.rightMargin: Theme.grid * 4
    Layout.topMargin: Theme.cardPadding
    Layout.bottomMargin: Theme.grid * 3
    spacing: Theme.grid * 2

    function commit() {
        dialog.setPref(key, Math.round(slider.value));
        slider.value = Qt.binding(() => dialog.pref(sliderRow.key, sliderRow.fallback));
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: Theme.grid * 4
        PrefsRowText {
            Layout.fillWidth: true
            title: sliderRow.title
            description: sliderRow.description
        }
        Rectangle {
            Layout.alignment: Qt.AlignVCenter
            implicitWidth: readout.implicitWidth + Theme.grid * 5
            implicitHeight: Theme.compactButtonHeight
            radius: Theme.radiusSmall
            color: Theme.bgInset
            border.width: 1
            border.color: Theme.borderStrong
            Row {
                id: readout
                anchors.centerIn: parent
                spacing: Theme.grid
                Text {
                    text: sliderRow.zeroText !== "" && Math.round(slider.value) === 0 ? sliderRow.zeroText : Math.round(slider.value)
                    font.family: Theme.fontMono
                    font.pixelSize: Theme.sizeCaption
                    color: Theme.textPrimary
                }
                Text {
                    visible: !(sliderRow.zeroText !== "" && Math.round(slider.value) === 0)
                    text: sliderRow.unit
                    font.family: Theme.fontMono
                    font.pixelSize: Theme.sizeCaption
                    color: Theme.textMuted
                }
            }
        }
    }

    ZbSlider {
        id: slider
        Layout.fillWidth: true
        leftPadding: 0
        rightPadding: 0
        from: sliderRow.from
        to: sliderRow.to
        stepSize: sliderRow.stepSize
        snapMode: Slider.SnapAlways
        value: dialog.pref(sliderRow.key, sliderRow.fallback)
        onPressedChanged: {
            if (!pressed)
                sliderRow.commit();
        }
        onMoved: {
            if (!pressed)
                sliderRow.commit();
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: Theme.grid * 2
        Text {
            text: dialog.formatNumber(sliderRow.from) + " " + sliderRow.unit
            font.family: Theme.fontMono
            font.pixelSize: Theme.sizeBadge
            color: Theme.textMuted
        }
        Item { Layout.fillWidth: true }
        Text {
            text: dialog.formatNumber(sliderRow.to) + " " + sliderRow.unit
            font.family: Theme.fontMono
            font.pixelSize: Theme.sizeBadge
            color: Theme.textMuted
        }
    }
}

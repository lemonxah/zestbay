import QtQuick
import QtQuick.Layouts

PrefsSection {
    id: volumeSection
    label: "Master volume"
    hint: "Mark a node as the master volume from its right-click menu. Without one, the default node is used."
    property string shortcutStatus: "off"

    Timer {
        interval: 1000
        repeat: true
        running: dialog.visible
        triggeredOnStart: true
        onTriggered: volumeSection.shortcutStatus = dialog.controller.volume_shortcuts_status()
    }

    PrefsToggleRow {
        dialog: volumeSection.dialog
        title: "Global volume shortcuts"
        description: "Ask the desktop for system-wide Master volume up, down and mute shortcuts. Your desktop may already use the volume keys: assign them to ZestBay in its shortcut settings."
        key: "volume_shortcuts"
        fallback: false
    }
    Text {
        visible: volumeSection.shortcutStatus !== "off"
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.bottomMargin: Theme.grid * 2
        wrapMode: Text.Wrap
        font.family: Theme.fontSans
        font.pixelSize: Theme.sizeCaption
        color: volumeSection.shortcutStatus.indexOf("unavailable") === 0 ? Theme.textDestructive : Theme.textMuted
        text: volumeSection.shortcutStatus === "active" ? "Registered with the desktop."
            : volumeSection.shortcutStatus === "starting" ? "Waiting for the desktop…"
            : "Not available: " + volumeSection.shortcutStatus.replace(/^unavailable: /, "") + ". Bind your volume keys to zbctl master +5%, zbctl master -5% and zbctl master --mute instead."
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: volumeSection.dialog
        title: "Show volumes in dB"
        description: "Show volume levels in decibels instead of percent on nodes, in the mixer, in the tray and in the volume pop-up. 100% is 0 dB. Plugin volumes that aren't a gain stay in percent."
        key: "volume_in_db"
        fallback: false
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: volumeSection.dialog
        title: "Remember hardware volume"
        description: "Put each device's hardware volume (the HW bar) back to the level it last had when the device reconnects or ZestBay starts. Useful for headsets and dongles that come back quiet. Turning this on starts from the levels the devices have right now."
        key: "remember_hw_volume"
        fallback: false
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: volumeSection.dialog
        title: "Volume pop-up"
        description: "Show the new level on screen when the tray icons, the volume shortcuts or zbctl master change a volume. Plasma shows it like its own volume display, other desktops as a notification."
        key: "volume_osd"
        fallback: true
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: volumeSection.dialog
        title: "Reverse tray scroll"
        description: "Swap which way scrolling on the tray icons changes the volume. Trays disagree on the direction; ZestBay guesses from your desktop."
        key: "tray_scroll_reverse"
        fallback: false
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsNumberRow {
        dialog: volumeSection.dialog
        title: "Volume step (%)"
        description: "How much one scroll notch, shortcut press or tray step changes the volume in percent. 1–25."
        key: "volume_step_percent"
        fallback: 5
        min: 1
        max: 25
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsNumberRow {
        dialog: volumeSection.dialog
        title: "Volume step (dB)"
        description: "The step used instead while volumes show in dB. Stepping below -60 dB goes silent. 1–12."
        key: "volume_step_db"
        fallback: 2
        min: 1
        max: 12
    }
}

import QtQuick
import QtQuick.Layouts

PrefsSection {
    id: generalSection
    property alias recoverySegmented: recoverySegmented
    label: "General"

    PrefsToggleRow {
        dialog: generalSection.dialog
        title: "Start minimized to tray"
        description: "Launch with the window hidden; show it from the tray icon."
        key: "start_minimized"
        fallback: false
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: generalSection.dialog
        title: "Close to tray"
        description: "The window close button hides ZestBay instead of quitting."
        key: "close_to_tray"
        fallback: false
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: generalSection.dialog
        title: "Auto-learn patchbay rules"
        description: "Create or update a rule whenever you connect or disconnect ports by hand."
        key: "auto_learn_rules"
        fallback: true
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
            title: "When a plugin keeps crashing"
            description: "What happens to audio routed into a plugin that crashed twice within 30 seconds and is no longer restarted. Stay silent mutes it until the plugin runs again. Bypass starts the plugin once more with its processing switched off, so audio passes through its node unchanged. Direct leaves it stopped and connects whatever fed it straight to where its output went, following your patchbay rules. Bypass and Direct let unprocessed audio through, which matters for limiters, gates, noise suppression and gain plugins."
        }
        ZbSegmented {
            id: recoverySegmented
            Layout.alignment: Qt.AlignVCenter
            model: ["Stay silent", "Bypass", "Direct"]
            currentIndex: dialog.recoveryIndex()
            onActivated: index => dialog.setRecovery(dialog.recoveryModes[index])
        }
    }
}

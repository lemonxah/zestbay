import QtQuick
import QtQuick.Layouts

PrefsSection {
    id: timingSection
    label: "Timing"
    hint: "Trade responsiveness against reliability."

    PrefsSliderRow {
        dialog: timingSection.dialog
        title: "Rule settle time"
        description: "Wait this long after the graph stops changing before applying rules. Higher is safer on slow hardware."
        key: "rule_settle_ms"
        from: 0
        to: 2000
        stepSize: 50
        fallback: 500
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsSliderRow {
        dialog: timingSection.dialog
        title: "Poll interval"
        description: "How often the UI checks for PipeWire events. Lower is smoother but uses more CPU."
        key: "poll_interval_ms"
        from: 16
        to: 500
        stepSize: 1
        fallback: 100
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsSliderRow {
        dialog: timingSection.dialog
        title: "Parameter save debounce"
        description: "Wait this long after the last parameter change before writing to disk."
        key: "params_persist_ms"
        from: 100
        to: 10000
        stepSize: 100
        fallback: 1000
    }
}

import QtQuick
import QtQuick.Layouts

PrefsSection {
    id: advancedSection
    label: "Advanced"
    hint: "Rarely needed; some take effect after a restart."

    PrefsToggleRow {
        dialog: advancedSection.dialog
        title: "Hide unnamed nodes"
        description: "Leave out nodes that have no name of their own, such as the level-meter streams pavucontrol creates."
        key: "hide_unnamed_nodes"
        fallback: true
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: advancedSection.dialog
        title: "Keep parallel plugins in time"
        description: "Some plugins need a moment to work, which puts their sound slightly behind. When sound splits through plugins and meets again, delay the quicker route so both arrive together. A single chain is never delayed."
        key: "align_latency"
        fallback: true
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: advancedSection.dialog
        title: "Stop devices playing slow and deep"
        description: "Some USB devices in Pro Audio mode slow down and drop in pitch when PipeWire's buffer is too large for them. When one is at risk, limit PipeWire's buffer for all audio, and undo it once the risk is gone."
        key: "guard_quantum"
        fallback: true
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: advancedSection.dialog
        title: "Let idle devices sleep"
        description: "Mark effect plugins as passive, so a mic or output linked only through plugins can suspend when nothing else uses it. Off keeps chains like mic \u2192 effect \u2192 headset running. Applies to plugins added or reloaded afterwards."
        key: "passive_plugins"
        fallback: false
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsSliderRow {
        dialog: advancedSection.dialog
        title: "Link save debounce"
        description: "Wait this long after the last link change before saving plugin connections to disk."
        key: "links_persist_ms"
        from: 100
        to: 10000
        stepSize: 100
        fallback: 2000
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsSliderRow {
        dialog: advancedSection.dialog
        title: "PipeWire tick interval"
        description: "How often the PipeWire thread checks for pending operations. Lower reduces link latency. Requires restart."
        key: "pw_tick_interval_ms"
        from: 1
        to: 200
        stepSize: 1
        fallback: 10
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsSliderRow {
        dialog: advancedSection.dialog
        title: "Plugin operation cooldown"
        description: "Minimum gap between heavy operations (plugin add/remove). Connecting and disconnecting are always instant. Requires restart."
        key: "pw_operation_cooldown_ms"
        from: 10
        to: 1000
        stepSize: 10
        fallback: 50
    }
}

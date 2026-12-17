import QtQuick
import QtQuick.Layouts

PrefsSection {
    id: oscSection
    label: "Remote control (OSC)"
    hint: "Control plugins and volumes over UDP. Links can't be controlled."

    PrefsToggleRow {
        dialog: oscSection.dialog
        title: "Enable OSC"
        description: "Listen for OSC messages. Changes apply immediately."
        key: "osc_enabled"
        fallback: false
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsNumberRow {
        dialog: oscSection.dialog
        title: "UDP port"
        description: "1024\u201365535."
        key: "osc_port"
        fallback: 9000
    }
    ZbDivider { Layout.fillWidth: true }
    PrefsToggleRow {
        dialog: oscSection.dialog
        title: "Accept from other devices"
        description: "Listen on the network instead of only on this computer. There is no password, so anyone who can reach the port can control your plugins."
        key: "osc_listen_all"
        fallback: false
    }
    ZbDivider { Layout.fillWidth: true }
    Text {
        Layout.fillWidth: true
        Layout.leftMargin: Theme.grid * 4
        Layout.rightMargin: Theme.grid * 4
        Layout.topMargin: Theme.grid * 3
        Layout.bottomMargin: Theme.grid * 3
        wrapMode: Text.Wrap
        font.family: Theme.fontMono
        font.pixelSize: Theme.sizeCaption
        color: Theme.textMuted
        text: "/zestbay/plugins\n"
            + "/zestbay/plugin/<name>/enable <1|0>\n"
            + "/zestbay/plugin/<name>/bypass <1|0>\n"
            + "/zestbay/plugin/<name>/toggle\n"
            + "/zestbay/plugin/<name>/param/<param> <value>\n"
            + "/zestbay/plugin/<name>/param/<param>/normalized <0..1>\n"
            + "/zestbay/plugin/<name>/preset <preset name>\n"
            + "/zestbay/plugin/<name>/params\n"
            + "/zestbay/subgraph/<subgraph>/enable <1|0>\n"
            + "/zestbay/subgraph/<subgraph>/bypass <1|0>\n"
            + "/zestbay/ext/<extension>/<action>\n"
            + "/zestbay/nodes\n"
            + "/zestbay/node/<node>/volume <0..1>\n"
            + "/zestbay/node/<node>/mute [1|0]\n"
            + "/zestbay/master/volume <0..1>\n"
            + "/zestbay/master/step <n>\n"
            + "/zestbay/master/up, /zestbay/master/down\n"
            + "/zestbay/master/mute [1|0]\n\n"
            + "<name>: the plugin's name in lowercase, _ for spaces.\n"
            + "<subgraph>: a subgraph's name the same way.\n"
            + "<extension>: an extension's id; <action>: one of its actions.\n"
            + "<node>: a node's name the same way, or its id.\n"
            + "<param>: parameter symbol, name or port index."
    }
}

import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: section
    required property var dialog
    property string label
    property string hint: ""
    property bool filterRows: true
    property bool matched: true
    default property alias rows: rowsColumn.data
    Layout.fillWidth: true
    spacing: Theme.grid * 2
    visible: matched

    function showAllRows() {
        if (!filterRows)
            return;
        const kids = rowsColumn.children;
        for (let i = 0; i < kids.length; i++)
            kids[i].visible = true;
    }

    function applyFilter(words) {
        if (words.length === 0) {
            showAllRows();
            matched = true;
            return true;
        }
        if (dialog.matchesWords(label, words)) {
            showAllRows();
            matched = true;
            return true;
        }
        if (!filterRows) {
            matched = dialog.matchesWords(label + " " + hint + " " + dialog.searchText(rowsColumn), words);
            return matched;
        }
        let any = false;
        let pending = null;
        const kids = rowsColumn.children;
        for (let i = 0; i < kids.length; i++) {
            const kid = kids[i];
            const text = dialog.searchText(kid);
            if (text.trim() === "") {
                kid.visible = false;
                if (any)
                    pending = kid;
                continue;
            }
            const ok = dialog.matchesWords(label + " " + text, words);
            kid.visible = ok;
            if (ok) {
                if (pending)
                    pending.visible = true;
                pending = null;
                any = true;
            }
        }
        matched = any;
        return any;
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: Theme.grid * 2
        ZbSectionLabel {
            Layout.alignment: Qt.AlignBaseline
            text: section.label
        }
        Text {
            Layout.alignment: Qt.AlignBaseline
            Layout.fillWidth: true
            visible: section.hint.length > 0
            text: section.hint
            font.family: Theme.fontSans
            font.pixelSize: Theme.sizeCaption
            color: Theme.textMuted
            elide: Text.ElideRight
        }
    }

    ZbCard {
        Layout.fillWidth: true
        implicitHeight: rowsColumn.implicitHeight + 2
        ColumnLayout {
            id: rowsColumn
            x: 1
            y: 1
            width: parent.width - 2
            spacing: 0
        }
    }
}

// Confirmation of an action that can't be undone (issue, correct, batch…). Works the same whether
// the person asks (button) or the agent proposes it (agent: true → ✦ and "Your agent proposes…").
// Field-by-field diff: before struck through → after in bold. ↵ confirms (focus on the button), Esc cancels.
import QtQuick
import Factum

Panel {
    id: d
    property bool agent: false
    property string title: ""
    property string intro: ""
    property var rows: []
    property string warning: ""
    property var fix: null               // {label, view, ident}: a button next to the warning that goes to fix it
    property string cmd: ""
    property string confirmLabel: Core.t("Confirm")
    property string cancelLabel: Core.t("Cancel")
    signal yes()
    signal no()
    signal fixIt()
    implicitHeight: col.implicitHeight + 32
    Column {
        id: col; x: 18; y: 16; width: parent.width - 36; spacing: 12
        Row { spacing: 8; width: parent.width
            Text { visible: d.agent; text: "✦"; color: Theme.accentText; font.pixelSize: 14; anchors.verticalCenter: parent.verticalCenter }
            Txt { width: parent.width - (d.agent ? 22 : 0); text: d.title; font.pixelSize: Theme.fsTitle - 1; font.weight: Font.DemiBold; color: Theme.strong; wrapMode: Text.WordWrap } }
        Txt { visible: d.intro !== ""; width: parent.width; wrapMode: Text.WordWrap; text: d.intro; font.pixelSize: Theme.fsSmall; color: Theme.text2; lineHeight: 1.25 }
        Rectangle {
            visible: d.rows.length > 0
            width: parent.width; height: diff.implicitHeight + 12; color: "transparent"; border.width: 1; border.color: Theme.line; radius: Theme.radiusSmall
            Column { id: diff; x: 12; y: 6; width: parent.width - 24
                Repeater { model: d.rows
                    Row { required property var modelData; readonly property bool ch: modelData[1] !== modelData[2]; height: 24; spacing: 0
                        Txt { width: 84; text: modelData[0]; font.pixelSize: Theme.fsSmall; color: Theme.text2; anchors.verticalCenter: parent.verticalCenter }
                        Mono { width: 130; text: modelData[1]; font.pixelSize: Theme.fsSmall; color: Theme.text2; font.strikeout: parent.ch && modelData[1] !== "—"; anchors.verticalCenter: parent.verticalCenter }
                        Txt { width: 26; text: parent.ch ? "→" : ""; color: Theme.text2; font.pixelSize: Theme.fsSmall; anchors.verticalCenter: parent.verticalCenter }
                        Mono { text: modelData[2]; font.pixelSize: Theme.fsSmall; font.weight: parent.ch ? Font.DemiBold : Font.Normal
                            color: parent.ch ? Theme.strong : Theme.text2; anchors.verticalCenter: parent.verticalCenter } } } } }
        Row { visible: d.warning !== ""; spacing: 8; width: parent.width
            StatusIcon { kind: "warn"; color: Theme.strong; anchors.top: parent.top; anchors.topMargin: 1 }
            Column { width: parent.width - 22; spacing: 6
                Txt { width: parent.width; wrapMode: Text.WordWrap; text: d.warning; font.pixelSize: Theme.fsSmall; color: Theme.strong }
                ActionButton { visible: !!d.fix; kind: "secondary"; label: d.fix ? d.fix.label : ""; onClicked: d.fixIt() } } }
        Item { width: parent.width; height: 28
            CliHint { visible: d.cmd !== ""; cmd: d.cmd; anchors.verticalCenter: parent.verticalCenter }
            Row { anchors.right: parent.right; spacing: 8
                ActionButton { kind: "ghost"; label: d.cancelLabel; keys: "Esc"; onClicked: d.no() }
                ActionButton { kind: "primary"; label: d.confirmLabel; keys: "↵"; focusRing: true; onClicked: d.yes() } } }
    }
}

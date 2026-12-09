// Field: label on top and a 30 px box with a 1 px border. You type into it (TextInput), unless
// it is a selector (`chevron`: ↵, space or click open the list → `activated`) or `readOnly`.
// Focus = 2 px accent border; error = alert border + message with !.
// On leaving the field or on ↵, if the text changed, emits `committed(text)`: the user runs the
// factum command. `value` is what factum says; it isn't overwritten while typing.
import QtQuick
import Factum

FocusScope {
    id: f
    property string label
    property string value
    property string placeholder
    property string error: ""
    property bool mono: false
    property bool chevron: false
    property bool readOnly: false
    property string suffix: ""
    property string note: ""
    property string hint: ""
    property bool agent: false     // filled in by the agent: ✦ next to the label
    property bool passEnter: false // ↵ also reaches the container (dialogs: save)
    property bool resync: true     // on leave, show what factum says (not for standalone fields: new line, dialogs)
    property int boxH: 30
    property int align: Text.AlignLeft
    property alias text: input.text
    property alias input: input
    readonly property bool bad: error !== ""
    signal committed(string text)
    signal activated()
    width: 200
    implicitHeight: col.implicitHeight
    activeFocusOnTab: true

    function commit() {
        if (!f.chevron && !f.readOnly && input.text !== f.value)
            f.committed(input.text)
    }
    onValueChanged: if (!input.activeFocus) input.text = value

    Column {
        id: col; width: f.width; spacing: 4
        Item {
            visible: f.label !== ""
            width: f.width; height: lbl.implicitHeight
            Row { spacing: 5
                Txt { id: lbl; text: f.label; font.pixelSize: Theme.fsSmall; color: Theme.text2 }
                Text { visible: f.agent; text: "✦"; font.pixelSize: Theme.fsMonoSmall; color: Theme.accentText; anchors.verticalCenter: lbl.verticalCenter } }
            Txt { anchors.right: parent.right; visible: f.note !== ""; text: f.note; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 }
        }
        Rectangle {
            width: f.width; height: f.boxH; radius: Theme.radiusSmall
            color: f.readOnly ? "transparent" : Theme.fillHover
            border.width: input.activeFocus || f.bad ? 2 : 1
            border.color: f.bad ? Theme.alert : input.activeFocus ? Theme.accent : Theme.lineStrong
            opacity: f.readOnly ? 0.6 : 1
            TextInput {
                id: input
                x: 10; width: parent.width - 20 - (f.chevron ? 14 : 0) - (f.suffix ? sfx.implicitWidth + 8 : 0)
                anchors.verticalCenter: parent.verticalCenter
                focus: true
                text: f.value
                readOnly: f.readOnly || f.chevron
                cursorVisible: activeFocus && !readOnly
                selectByMouse: true; clip: true
                // A long text not being edited shows its beginning ("Payments API…"), not its end.
                autoScroll: activeFocus
                horizontalAlignment: f.align
                font.family: f.mono ? Theme.mono : Theme.sans; font.pixelSize: Theme.fsBody
                color: Theme.strong; selectionColor: Theme.accentFill; selectedTextColor: Theme.onAccent
                onActiveFocusChanged: {
                    if (activeFocus) { if (!readOnly) selectAll() }
                    else {
                        f.commit()
                        cursorPosition = 0
                        // Then show what factum says (normalized, or the previous value if it rejected it).
                        if (f.resync) Qt.callLater(() => { if (!input.activeFocus && !f.bad) input.text = f.value })
                    }
                }
                function enter(e) {
                    if (e.modifiers & Qt.ControlModifier) { e.accepted = false; return }
                    if (f.chevron) f.activated(); else f.commit()
                    if (f.passEnter) e.accepted = false
                }
                Keys.onReturnPressed: (e) => enter(e)
                Keys.onEnterPressed: (e) => enter(e)
                Keys.onSpacePressed: (e) => { if (f.chevron) f.activated(); else e.accepted = false }
                Keys.onEscapePressed: (e) => {
                    // A field that shows a saved value: the first Esc undoes the typing, the next goes
                    // to the view. A field of a form being filled (a dialog, the new line): Esc goes
                    // straight on (closes the dialog), it does not wipe what you typed.
                    if (f.resync && input.text !== f.value) { input.text = f.value; return }
                    e.accepted = false
                }
            }
            Text {
                visible: input.text === "" && f.placeholder !== ""
                x: 10; width: input.width; anchors.verticalCenter: parent.verticalCenter
                horizontalAlignment: f.align; elide: Text.ElideRight
                text: f.placeholder; font.family: f.mono ? Theme.mono : Theme.sans; font.pixelSize: Theme.fsBody; color: Theme.text3
            }
            Text { id: sfx; visible: f.suffix !== ""; anchors.right: parent.right; anchors.rightMargin: f.chevron ? 26 : 10; anchors.verticalCenter: parent.verticalCenter
                text: f.suffix; font.family: Theme.mono; font.pixelSize: Theme.fsMonoSmall; color: Theme.text2 }
            Text { visible: f.chevron; anchors.right: parent.right; anchors.rightMargin: 10; anchors.verticalCenter: parent.verticalCenter
                text: "▾"; color: Theme.text2; font.pixelSize: 11 }
            MouseArea {
                anchors.fill: parent; enabled: f.chevron || f.readOnly; cursorShape: f.chevron ? Qt.PointingHandCursor : Qt.ArrowCursor
                onClicked: { input.forceActiveFocus(); if (f.chevron) f.activated() }
            }
        }
        Row {
            visible: f.bad; spacing: 6; width: f.width
            StatusIcon { kind: "overdue"; color: Theme.alert; knockout: Theme.bg; strongShape: !Theme.alertHasColor; scale: 0.86 }
            Txt { width: parent.width - 20; text: f.error; font.pixelSize: Theme.fsSmall; color: Theme.alertText; wrapMode: Text.WordWrap }
        }
        Txt { visible: f.hint !== "" && !f.bad; width: f.width; text: f.hint; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2; wrapMode: Text.WordWrap }
    }
}

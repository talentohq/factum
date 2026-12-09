// The confirmation dialog (ConfirmDialog) over a scrim. `win.act` opens it when factum
// answers `needs_confirmation`: issue, correct, delete, batches. ↵ yes, Esc no.
import QtQuick
import Factum

Rectangle {
    id: o
    property var onYes: null
    property Item back: null
    property alias dialog: d
    visible: false
    color: Theme.scrim
    anchors.fill: parent

    function open(spec, yes) {
        back = Window.activeFocusItem
        d.agent = !!spec.agent
        d.title = spec.title || ""; d.intro = spec.intro || ""; d.rows = spec.rows || []
        d.warning = spec.warning || ""; d.cmd = spec.cmd || ""; d.fix = spec.fix || null
        d.confirmLabel = spec.confirmLabel || F.t("Confirm")
        onYes = yes
        visible = true
        keys.forceActiveFocus()
    }
    function close() { visible = false; if (back) back.forceActiveFocus() }
    function accept() { const y = o.onYes; o.close(); if (y) y() }

    MouseArea { anchors.fill: parent; onClicked: o.close() }
    ConfirmDialog {
        id: d
        anchors.centerIn: parent; width: Math.min(520, parent.width - 64)
        height: implicitHeight
        MouseArea { anchors.fill: parent; z: -1 }
        onYes: o.accept()
        onNo: o.close()
        onFixIt: { const f = d.fix; o.visible = false; win.go(f.view, f.ident) }
    }
    Item {
        id: keys
        Keys.onReturnPressed: o.accept()
        Keys.onEnterPressed: o.accept()
        Keys.onEscapePressed: o.close()
    }
}

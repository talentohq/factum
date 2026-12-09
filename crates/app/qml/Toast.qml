// Brief notice at the bottom right: one sentence (or two). No color except for errors.
import QtQuick

Panel {
    id: t
    property string message: ""; property bool error: false
    implicitWidth: Math.min(r.implicitWidth, 560) + 28; implicitHeight: Math.max(36, msg.implicitHeight + 18)
    height: implicitHeight
    border.color: error ? Theme.alert : Theme.lineStrong
    Row { id: r; x: 14; anchors.verticalCenter: parent.verticalCenter; spacing: 12
        StatusIcon { visible: t.error; kind: "overdue"; color: Theme.alert; knockout: Theme.bg; strongShape: !Theme.alertHasColor; anchors.verticalCenter: parent.verticalCenter }
        Text { id: msg; text: t.message; width: Math.min(implicitWidth, 500); wrapMode: Text.WordWrap
            font.family: Theme.sans; font.pixelSize: Theme.fsSmall; color: Theme.strong; anchors.verticalCenter: parent.verticalCenter }
    }
}

// A key in a 1 px box, in monospace. `onFill`: on top of the primary button.
import QtQuick

Rectangle {
    property string keys: ""
    property bool onFill: false
    implicitWidth: lbl.implicitWidth + 8; implicitHeight: 16
    radius: Theme.radiusSmall
    color: "transparent"
    border.width: 1
    border.color: onFill ? Qt.alpha(Theme.onAccent, 0.45) : Theme.lineStrong
    Text {
        id: lbl; anchors.centerIn: parent; text: parent.keys
        font.family: Theme.mono; font.pixelSize: Theme.fsMonoSmall
        color: parent.onFill ? Theme.onAccent : Theme.text2
    }
}

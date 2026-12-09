// Bottom shortcut bar: the view's shortcuts on the left, status on the right. When the window
// is narrow, the shortcuts that do not fit are left out (? lists them all), then the status.
import QtQuick

Rectangle {
    id: bar
    property var keys: []
    property string status: ""
    height: 28; color: Theme.surface; clip: true
    Rectangle { width: parent.width; height: 1; color: Theme.line }
    readonly property bool roomForStatus: keysRow.implicitWidth + statusText.implicitWidth + 60 < width
    Row { id: keysRow; x: 14; anchors.verticalCenter: parent.verticalCenter; spacing: 16
        Repeater { model: bar.keys
            Row { required property var modelData; required property int index; spacing: 6
                // The last one is "? shortcuts": always shown.
                visible: index === bar.keys.length - 1 || x + implicitWidth + 140 < bar.width
                KeyCap { keys: modelData[0] }
                Text { text: modelData[1]; font.family: Theme.mono; font.pixelSize: Theme.fsMonoSmall; color: Theme.text2; anchors.verticalCenter: parent.verticalCenter } } } }
    Text { id: statusText; visible: bar.roomForStatus; anchors.right: parent.right; anchors.rightMargin: 14; anchors.verticalCenter: parent.verticalCenter
        text: bar.status; font.family: Theme.mono; font.pixelSize: Theme.fsMonoSmall; color: Theme.text2 }
}

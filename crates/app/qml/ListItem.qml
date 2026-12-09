// Menu/popup row (28 px): optional status icon, text, mono detail and shortcut.
// `check` = the selected option (✓ on the left); `tag` = small label ("suggested").
import QtQuick

Rectangle {
    id: it
    property string label; property string detail: ""; property string keys: ""; property bool current: false
    property bool check: false
    property string tag: ""
    property string sub: ""
    width: parent ? parent.width : 200; height: sub !== "" ? 40 : 28
    color: current ? Theme.fillCursor : "transparent"
    radius: Theme.radiusSmall
    Rectangle { visible: it.current; width: 2; height: parent.height; color: Theme.accent }
    Text { visible: it.check; x: 10; anchors.verticalCenter: parent.verticalCenter; text: "✓"; font.pixelSize: Theme.fsSmall; color: Theme.strong }
    Column {
        x: 28; anchors.verticalCenter: parent.verticalCenter; spacing: 1
        Row { spacing: 8
            Text {
                textFormat: Text.StyledText
                text: it.label
                font.family: Theme.sans; font.pixelSize: Theme.fsBody; color: it.current || it.check ? Theme.strong : Theme.text
                font.weight: it.check ? Font.DemiBold : Font.Normal
            }
            Rectangle { visible: it.tag !== ""; height: 16; width: tg.implicitWidth + 10; radius: Theme.radiusSmall; color: "transparent"; border.width: 1; border.color: Qt.alpha(Theme.accent, 0.6); anchors.verticalCenter: parent.verticalCenter
                Text { id: tg; anchors.centerIn: parent; text: it.tag; font.family: Theme.sans; font.pixelSize: 10; color: Theme.accentText } }
        }
        Text { visible: it.sub !== ""; text: it.sub; font.family: Theme.sans; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 }
    }
    Row {
        anchors.right: parent.right; anchors.rightMargin: 10; anchors.verticalCenter: parent.verticalCenter; spacing: 8
        Text { visible: it.detail !== ""; text: it.detail; font.family: Theme.mono; font.pixelSize: Theme.fsMonoSmall; color: Theme.text2; anchors.verticalCenter: parent.verticalCenter }
        KeyCap { visible: it.keys !== ""; keys: it.keys; anchors.verticalCenter: parent.verticalCenter }
    }
}

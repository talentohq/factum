// Status filter pill, with a mono counter and a number shortcut. Active = 0.18 fill.
import QtQuick

Rectangle {
    id: c
    property string label: ""
    property string count: ""
    property string keys: ""
    property bool active: false
    property string kind: ""          // optional status icon
    signal clicked()
    implicitWidth: r.implicitWidth + 16; implicitHeight: 24
    radius: Theme.radiusSmall
    color: active ? Theme.fillSelected : "transparent"
    border.width: 1; border.color: active ? "transparent" : Theme.line
    Row {
        id: r; anchors.centerIn: parent; spacing: 6
        StatusIcon { visible: c.kind !== ""; kind: c.kind; anchors.verticalCenter: parent.verticalCenter
            color: c.kind === "overdue" ? Theme.alert : Theme.text2; knockout: Theme.bg
            strongShape: c.kind === "overdue" && !Theme.alertHasColor; scale: 0.86 }
        Text { text: c.label; font.family: Theme.sans; font.pixelSize: Theme.fsSmall
            font.weight: c.active ? Font.DemiBold : Font.Normal
            color: c.active ? Theme.strong : Theme.text; anchors.verticalCenter: parent.verticalCenter }
        Text { visible: c.count !== ""; text: c.count; font.family: Theme.mono; font.pixelSize: Theme.fsMonoSmall
            color: Theme.text2; anchors.verticalCenter: parent.verticalCenter }
    }
    HoverHandler { cursorShape: Qt.PointingHandCursor }
    TapHandler { onTapped: c.clicked() }
}

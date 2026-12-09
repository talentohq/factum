// Button with a shortcut. kind: primary | secondary | ghost | danger. `available: false` shows it
// disabled (with its reason alongside, never hidden); `focusRing` shows the focus ring without focus.
import QtQuick

Rectangle {
    id: b
    property string kind: "secondary"
    property string label: ""
    property string keys: ""
    property bool available: true
    property bool focusRing: false
    readonly property bool hot: hov.hovered
    readonly property bool down: tap.pressed
    readonly property bool focused: focusRing || activeFocus
    readonly property bool off: !available
    readonly property bool primary: kind === "primary"
    signal clicked()

    implicitWidth: row.implicitWidth + 20; implicitHeight: Theme.controlH
    radius: Theme.radiusSmall
    opacity: off ? 0.45 : 1
    color: primary ? (down ? Qt.darker(Theme.accentFill, 1.12) : hot ? Qt.lighter(Theme.accentFill, 1.06) : Theme.accentFill)
         : kind === "ghost" ? (down ? Theme.fillPressed : hot ? Theme.fillCursor : "transparent")
         : (down ? Theme.fillPressed : hot ? Theme.fillCursor : Theme.fillHover)
    border.width: primary || kind === "ghost" ? 0 : 1
    border.color: kind === "danger" ? Theme.alert : hot ? Qt.alpha(Theme.text, 0.45) : Theme.lineStrong

    // Keyboard focus: 2 px accent ring, 2 px apart (visible on the primary button too).
    Rectangle {
        visible: b.focused && !b.off
        anchors.fill: parent; anchors.margins: -3
        radius: b.radius > 0 ? b.radius + 3 : 0
        color: "transparent"; border.width: 2; border.color: Theme.accent
    }
    Row {
        id: row; anchors.centerIn: parent; spacing: 8
        Text {
            anchors.verticalCenter: parent.verticalCenter
            text: b.label; font.family: Theme.sans; font.pixelSize: Theme.fsSmall; font.weight: Font.Medium
            color: b.primary ? Theme.onAccent : b.kind === "danger" ? Theme.alertText : Theme.strong
        }
        KeyCap { visible: b.keys !== ""; keys: b.keys; onFill: b.primary; anchors.verticalCenter: parent.verticalCenter }
    }
    HoverHandler { id: hov; cursorShape: b.off ? Qt.ArrowCursor : Qt.PointingHandCursor }
    TapHandler { id: tap; onTapped: if (!b.off) b.clicked() }
}

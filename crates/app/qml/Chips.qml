// Choices as small buttons in a row: options [[value, label]…], the current one filled.
// Click (or `chosen`) picks one.
import QtQuick
import Factum

Flow {
    id: ch
    property var options: []
    property string current: ""
    signal chosen(string value)
    spacing: 6
    Repeater { model: ch.options
        Rectangle { required property var modelData
            readonly property bool on: ch.current === String(modelData[0])
            width: cl.implicitWidth + 20; height: 28; radius: Theme.radiusSmall
            color: on ? Theme.accentFill : hh.hovered ? Theme.fillHover : "transparent"; border.width: on ? 0 : 1; border.color: Theme.lineStrong
            Txt { id: cl; anchors.centerIn: parent; text: modelData[1]; font.pixelSize: Theme.fsSmall; color: parent.on ? Theme.onAccent : Theme.text }
            HoverHandler { id: hh; cursorShape: Qt.PointingHandCursor }
            TapHandler { onTapped: ch.chosen(String(modelData[0])) } } }
}

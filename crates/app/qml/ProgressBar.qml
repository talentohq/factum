// Thin progress bar (paid over total). No color: text-color fill.
import QtQuick
Rectangle {
    property real value: 0
    implicitHeight: 4; color: Theme.fillSelected; radius: Math.min(2, Theme.radius)
    Rectangle { width: parent.width * Math.max(0, Math.min(1, parent.value)); height: parent.height; color: Theme.text; radius: parent.radius }
}

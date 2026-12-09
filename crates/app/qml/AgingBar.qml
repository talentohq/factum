// Debt aging bar: not yet due (muted text) and three overdue buckets.
// Color only for overdue; the older, the stronger. With no red in the theme: `strong` fills
// with more opacity, and the label says it anyway.
import QtQuick
Item {
    id: b
    property var parts: []           // [[label, cents, level 0..3], …]
    property real total: 1
    implicitHeight: 52
    Row { width: parent.width; height: 12; spacing: 2
        Repeater { model: b.parts
            // An empty bucket takes no room (no slivers of red when nothing is overdue).
            Rectangle { required property var modelData
                visible: modelData[1] > 0
                width: Math.max(4, (b.width - 2 * (b.parts.filter(p => p[1] > 0).length - 1)) * modelData[1] / b.total); height: 12
                radius: Math.min(2, Theme.radius)
                color: modelData[2] === 0 ? Theme.fillSelected : Qt.alpha(Theme.alert, [0, 0.45, 0.72, 1][modelData[2]]) } } }
    Row { y: 22; width: parent.width; spacing: 24
        Repeater { model: b.parts
            Row { required property var modelData; spacing: 8
                Rectangle { width: 10; height: 10; y: 2; radius: Math.min(2, Theme.radius)
                    color: modelData[2] === 0 ? Theme.fillSelected : Qt.alpha(Theme.alert, [0, 0.45, 0.72, 1][modelData[2]]) }
                Column { spacing: 2
                    Caps { text: modelData[0]; color: modelData[2] > 0 ? Theme.alertText : Theme.text2 }
                    Mono { text: modelData[3]; font.pixelSize: Theme.fsSmall; color: modelData[2] > 0 ? Theme.strong : Theme.text } } } } }
}

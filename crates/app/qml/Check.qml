// Checklist box. state: done (✓ filled with text color), todo (empty box), warn (triangle).
import QtQuick
Item {
    property string state: "todo"
    width: 14; height: 14
    Rectangle { visible: parent.state !== "warn"; anchors.fill: parent; radius: Math.min(2, Theme.radius)
        color: parent.state === "done" ? Theme.text2 : "transparent"; border.width: parent.state === "done" ? 0 : 1.5; border.color: Theme.text2 }
    Canvas { visible: parent.state === "done"; anchors.fill: parent
        onPaint: { const g = getContext("2d"); g.reset(); g.strokeStyle = Theme.bg; g.lineWidth = 1.7
            g.beginPath(); g.moveTo(3.5, 7.2); g.lineTo(6, 9.6); g.lineTo(10.6, 4.6); g.stroke() } }
    StatusIcon { visible: parent.state === "warn"; kind: "warn"; color: Theme.strong; knockout: Theme.bg }
}

// Status by shape (not by color):
//   draft = dotted circle · sent = half full · partial = quarter empty (◔ → still owed)
//   paid / accepted = full with ✓ · overdue / warn = triangle with ! · void / rejected = struck through
//   expired = dotted and struck through · converted = full with →
// `strongShape` fills the triangle (theme with no usable red). `warn` is the same triangle
// but drawn in text color: a warning is not an overdue invoice.
import QtQuick

Canvas {
    id: c
    property string kind: "draft"
    property color color: Theme.text2
    property color knockout: Theme.bg
    property bool strongShape: false
    width: 14; height: 14
    onKindChanged: requestPaint(); onColorChanged: requestPaint(); onStrongShapeChanged: requestPaint()
    onPaint: {
        const g = getContext("2d"); g.reset()
        g.strokeStyle = color; g.fillStyle = color; g.lineWidth = 1.5
        const cx = 7, cy = 7, r = 5.25
        const ring = () => { g.beginPath(); g.arc(cx, cy, r, 0, Math.PI * 2); g.stroke() }
        if (kind === "draft" || kind === "expired") {
            g.setLineDash([1.6, 1.6]); ring(); g.setLineDash([])
            if (kind === "expired") { g.beginPath(); g.moveTo(3.3, 10.7); g.lineTo(10.7, 3.3); g.stroke() }
        } else if (kind === "sent") {
            ring(); g.beginPath(); g.moveTo(cx, cy - r); g.arc(cx, cy, r, -Math.PI / 2, Math.PI / 2); g.closePath(); g.fill()
        } else if (kind === "partial") {
            ring(); g.beginPath(); g.moveTo(cx, cy); g.arc(cx, cy, r, -Math.PI / 2, Math.PI); g.closePath(); g.fill()
        } else if (kind === "paid" || kind === "accepted") {
            g.beginPath(); g.arc(cx, cy, 6, 0, Math.PI * 2); g.fill()
            g.strokeStyle = knockout; g.lineWidth = 1.6
            g.beginPath(); g.moveTo(4.3, 7.2); g.lineTo(6.2, 9); g.lineTo(9.8, 5.2); g.stroke()
        } else if (kind === "converted") {
            g.beginPath(); g.arc(cx, cy, 6, 0, Math.PI * 2); g.fill()
            g.strokeStyle = knockout; g.lineWidth = 1.5
            g.beginPath(); g.moveTo(3.8, 7); g.lineTo(9.8, 7); g.moveTo(7.4, 4.6); g.lineTo(9.9, 7); g.lineTo(7.4, 9.4); g.stroke()
        } else if (kind === "void" || kind === "rejected") {
            ring(); g.beginPath(); g.moveTo(3.3, 10.7); g.lineTo(10.7, 3.3); g.stroke()
        } else if (kind === "overdue" || kind === "warn") {
            g.beginPath(); g.moveTo(7, 1.2); g.lineTo(13.2, 12.6); g.lineTo(0.8, 12.6); g.closePath()
            if (strongShape) { g.fill(); g.strokeStyle = knockout } else g.stroke()
            g.lineWidth = 1.6
            g.beginPath(); g.moveTo(7, 5.2); g.lineTo(7, 8.6); g.moveTo(7, 10); g.lineTo(7, 11.1); g.stroke()
        }
    }
}

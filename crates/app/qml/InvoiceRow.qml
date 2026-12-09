// Invoice row, 30 px. No per-cell borders. Status: shape icon + relative text.
// Only "overdue" gets color; paid ones fade to secondary text.
import QtQuick

Item {
    id: row
    property string number; property string client; property string country
    property string rel; property string status; property string amount; property string currency: "€"
    property bool cursor: false       // current keyboard row
    property bool hovered: false
    property bool agent: false        // touched by the agent: ✦ glyph
    property int numberWidth: 70
    readonly property bool overdue: status === "overdue"
    readonly property bool paid: status === "paid"
    implicitHeight: Theme.rowH
    Rectangle { anchors.fill: parent; color: row.cursor ? Theme.fillCursor : row.hovered ? Theme.fillHover : "transparent" }
    Rectangle { visible: row.cursor; width: 2; height: parent.height; color: Theme.accent }
    Row {
        anchors.fill: parent; anchors.leftMargin: Theme.gutter; anchors.rightMargin: Theme.gutter; spacing: 12
        StatusIcon {
            anchors.verticalCenter: parent.verticalCenter; kind: row.status === "issued" ? "sent" : row.status; knockout: Theme.bg
            color: row.overdue ? Theme.alert : row.status === "sent" ? Theme.text : Theme.text2
            strongShape: row.overdue && !Theme.alertHasColor
        }
        Text { width: row.numberWidth; anchors.verticalCenter: parent.verticalCenter; text: row.number; elide: Text.ElideRight
            font.family: Theme.mono; font.pixelSize: Theme.fsSmall; color: Theme.text2 }
        Row {
            width: parent.width - 14 - row.numberWidth - 160 - 100 - 34 - 12 * 5; anchors.verticalCenter: parent.verticalCenter; spacing: 6
            Text { text: row.client; font.family: Theme.sans; font.pixelSize: Theme.fsBody; elide: Text.ElideRight
                color: row.paid ? Theme.text2 : Theme.strong }
            Text { text: row.country; font.family: Theme.mono; font.pixelSize: Theme.fsMonoSmall; color: Theme.text2; anchors.baseline: parent.children[0].baseline }
            Text { visible: row.agent; text: "✦"; font.pixelSize: Theme.fsMonoSmall; color: Theme.accentText; anchors.baseline: parent.children[0].baseline }
        }
        // With no red in the theme, "overdue" is inverted (a negative label): it reads as fast
        // as a color and doesn't invent a hue the theme lacks.
        Item { width: 160; height: parent.height
            readonly property bool inverted: row.overdue && !Theme.alertHasColor
            Rectangle { visible: parent.inverted; anchors.verticalCenter: parent.verticalCenter; x: -6
                width: relText.implicitWidth + 12; height: 20; radius: Theme.radiusSmall; color: Theme.strong }
            Text { id: relText; anchors.verticalCenter: parent.verticalCenter; text: row.rel
                font.family: Theme.sans; font.pixelSize: Theme.fsSmall
                font.weight: row.overdue ? Font.DemiBold : Font.Normal
                color: parent.inverted ? Theme.bg : row.overdue ? Theme.alertText : Theme.text2 } }
        Text { width: 100; anchors.verticalCenter: parent.verticalCenter; horizontalAlignment: Text.AlignRight
            text: row.amount; font.family: Theme.mono; font.pixelSize: Theme.fsBody
            font.weight: row.overdue && !Theme.alertHasColor ? Font.Bold : Font.Normal
            color: row.paid ? Theme.text2 : Theme.strong }
        Text { width: 34; anchors.verticalCenter: parent.verticalCenter; text: row.currency
            font.family: Theme.mono; font.pixelSize: Theme.fsMonoSmall; color: Theme.text2 }
    }
}

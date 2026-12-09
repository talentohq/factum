// Amounts table row (28 px): label (+ subtitle) and right-aligned numeric columns.
// cols: [[text, width], …] from the right. `total` = total row (line above, bold).
import QtQuick
Item {
    id: r
    property string label: ""
    property string sub: ""
    property var cols: []
    property bool total: false
    property int pad: 0
    implicitHeight: sub !== "" ? 38 : 28
    Hr { visible: r.total; width: parent.width; strong: true }
    Row { x: r.pad; anchors.verticalCenter: parent.verticalCenter; spacing: 6
        Column { spacing: 1; anchors.verticalCenter: parent.verticalCenter
            Txt { text: r.label; color: r.total ? Theme.strong : Theme.text; font.weight: r.total ? Font.DemiBold : Font.Normal }
            Txt { visible: r.sub !== ""; text: r.sub; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 } } }
    Row { anchors.right: parent.right; anchors.rightMargin: r.pad; anchors.verticalCenter: parent.verticalCenter; spacing: 12; layoutDirection: Qt.RightToLeft
        Repeater { model: r.cols
            Mono { required property var modelData; width: modelData[1]; horizontalAlignment: Text.AlignRight; text: modelData[0]
                color: r.total ? Theme.strong : modelData[0] === "—" ? Theme.text2 : Theme.text; font.weight: r.total ? Font.DemiBold : Font.Normal } } }
    Hr { visible: !r.total; anchors.bottom: parent.bottom; width: parent.width; color: Qt.alpha(Theme.text, 0.07) }
}

// History entry: time in mono, actor (✦ your agent / you), sentence and, optionally, the command.
// A vertical line joins the entries; the dot is the actor's glyph.
import QtQuick
import Factum
Item {
    id: e
    property string time: ""
    property bool agent: false
    property string text: ""
    property string cmd: ""
    property bool last: false
    property bool undo: false        // can be undone (draft/record class)
    width: parent ? parent.width : 300
    implicitHeight: col.implicitHeight + 14
    Rectangle { visible: !e.last; x: 6; y: 16; width: 1; height: parent.height - 12; color: Theme.line }
    Item { x: 0; y: 3; width: 13; height: 13
        Rectangle { visible: !e.agent; anchors.centerIn: parent; width: 7; height: 7; radius: Theme.radius > 0 ? 4 : 0; color: Theme.text2 }
        Text { visible: e.agent; anchors.centerIn: parent; text: "✦"; color: Theme.accentText; font.pixelSize: 12 } }
    Column { id: col; x: 22; width: parent.width - 22; spacing: 3
        Item { width: parent.width; height: msg.implicitHeight
            Txt { id: msg; width: parent.width; wrapMode: Text.WordWrap; textFormat: Text.StyledText
                text: "<b>" + (e.agent ? Core.t("Your agent") : Core.t("You")) + "</b> " + e.text; font.pixelSize: Theme.fsSmall; color: Theme.text }
        }
        Row { spacing: 8
            Mono { text: e.time; font.pixelSize: Theme.fsMonoSmall; color: Theme.text2; anchors.verticalCenter: parent.verticalCenter }
            Mono { visible: e.cmd !== ""; text: e.cmd; font.pixelSize: Theme.fsMonoSmall; color: Theme.text2; anchors.verticalCenter: parent.verticalCenter; elide: Text.ElideRight; width: Math.min(implicitWidth, col.width - 110) }
            Txt { visible: e.undo; text: "· " + Core.t("undo"); font.pixelSize: Theme.fsSmall - 1; color: Theme.accentText; anchors.verticalCenter: parent.verticalCenter } }
    }
}

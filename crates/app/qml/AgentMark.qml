// Actor mark. agent=true: "✦ your agent" in accent; otherwise "you" in secondary text.
// `compact` keeps only the glyph (for dense rows).
import QtQuick
import Factum
Row {
    property bool agent: true
    property bool compact: false
    property string verb: ""
    spacing: 4
    Text { visible: parent.agent; text: "✦"; font.pixelSize: Theme.fsMonoSmall; color: Theme.accentText; anchors.verticalCenter: parent.verticalCenter }
    Text { visible: !parent.compact; text: (parent.agent ? Core.t("your agent") : Core.t("you")) + (parent.verb ? " " + parent.verb : "")
        font.family: Theme.sans; font.pixelSize: Theme.fsSmall; color: parent.agent ? Theme.accentText : Theme.text2; anchors.verticalCenter: parent.verticalCenter }
}

// The equivalent command for the agent, in mono on a soft fill. Shows the person (and
// their agent) that everything on screen also exists in the CLI. Click: copied.
import QtQuick
import Factum
Rectangle {
    id: h
    property string cmd: ""
    property bool elideCmd: false
    implicitWidth: row.implicitWidth + 16; implicitHeight: 24
    radius: Theme.radiusSmall; color: Theme.fillHover
    border.width: 1; border.color: Theme.line
    Row { id: row; x: 8; anchors.verticalCenter: parent.verticalCenter; spacing: 6
        Text { text: "$"; font.family: Theme.mono; font.pixelSize: Theme.fsMonoSmall; color: Theme.text2 }
        Text { text: h.cmd; font.family: Theme.mono; font.pixelSize: Theme.fsMonoSmall; color: Theme.text
            width: h.elideCmd ? Math.min(implicitWidth, h.width - 30 - (hov.hovered ? 50 : 0)) : implicitWidth; elide: Text.ElideRight }
        KeyCap { visible: hov.hovered; keys: Core.t("copy"); anchors.verticalCenter: parent.verticalCenter }
    }
    TextEdit { id: buf; visible: false }
    HoverHandler { id: hov; cursorShape: Qt.PointingHandCursor }
    TapHandler {
        onTapped: {
            buf.text = h.cmd.indexOf("…") >= 0 ? h.cmd.replace(/\s*….*$/, " ") : h.cmd
            buf.selectAll(); buf.copy()
            win.notify(Core.t("Copied: paste it in a terminal, or give it to your agent."))
        }
    }
}

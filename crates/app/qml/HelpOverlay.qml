// "?": the view's shortcuts and the global ones, in columns.
import QtQuick
import Factum

Panel {
    property var groups: []
    implicitHeight: col.implicitHeight + 28
    height: implicitHeight
    Column { id: col; x: 16; y: 14; width: parent.width - 32; spacing: 12
        Row { width: parent.width
            Text { text: F.t("Shortcuts"); font.family: Theme.sans; font.pixelSize: Theme.fsTitle - 1; font.weight: Font.DemiBold; color: Theme.strong; width: parent.width - 40 }
            KeyCap { keys: "?" } }
        Flow { width: parent.width; spacing: 16
            Repeater { model: groups
                Column { required property var modelData; spacing: 6; width: 180
                    Caps { text: modelData[0] }
                    Repeater { model: modelData[1]
                        Row { required property var modelData; spacing: 8
                            Item { width: 64; height: 18; KeyCap { keys: modelData[0]; anchors.right: parent.right } }
                            Text { width: 108; wrapMode: Text.WordWrap; text: modelData[1]; font.family: Theme.sans; font.pixelSize: Theme.fsSmall; color: Theme.text; anchors.verticalCenter: parent.verticalCenter }
                        } } } } }
    }
}

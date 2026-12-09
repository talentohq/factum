// Big figure (mono 24, weight 500). `alert`: alert color; without one, a 2 px underline.
import QtQuick

Column {
    property string label; property string value; property bool alert: false; property string hint: ""
    spacing: 2
    Caps { text: parent.label }
    // The currency sits apart, smaller and muted: the number is what gets read.
    property string currency: "€"
    Row { spacing: 6
    Text {
        id: v; text: parent.parent.value; font.family: Theme.mono; font.pixelSize: Theme.fsDisplay; font.weight: Font.Medium
        color: parent.parent.alert ? Theme.alert : Theme.strong
        Rectangle { visible: parent.parent.parent.alert && !Theme.alertHasColor; anchors.top: parent.bottom; width: parent.width; height: 2; color: Theme.alert }
    }
    Text { anchors.baseline: v.baseline; text: parent.parent.currency; font.family: Theme.mono; font.pixelSize: Theme.fsTitle
        color: parent.parent.alert ? Theme.alertText : Theme.text2 }
    }
    Text { visible: parent.hint !== ""; text: parent.hint; topPadding: 2; font.family: Theme.sans; font.pixelSize: Theme.fsSmall
        color: parent.alert ? Theme.alertText : Theme.text2 }
}

// View header (56 px): small-caps breadcrumb + title; actions on the right.
import QtQuick

Item {
    id: h
    property string crumb: ""
    property string title: ""
    property string sub: ""
    default property alias actions: act.data
    property alias titleExtra: extra.data
    width: parent ? parent.width : 800; height: 56
    Column { x: Theme.gutter; anchors.verticalCenter: parent.verticalCenter; spacing: 3
        Caps { visible: h.crumb !== ""; text: h.crumb }
        Row { spacing: 10
            Txt { text: h.title; font.pixelSize: Theme.fsTitle; font.weight: Font.DemiBold; color: Theme.strong }
            Row { id: extra; spacing: 8; anchors.verticalCenter: parent.verticalCenter }
            Txt { visible: h.sub !== ""; text: h.sub; font.pixelSize: Theme.fsSmall; color: Theme.text2; anchors.baseline: parent.children[0].baseline } }
    }
    Row { id: act; anchors.right: parent.right; anchors.rightMargin: Theme.gutter; anchors.verticalCenter: parent.verticalCenter; spacing: 8 }
    Hr { anchors.bottom: parent.bottom; width: parent.width }
}

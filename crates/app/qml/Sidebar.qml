// Sidebar (184 px): icon-free navigation with keys, counters in mono, your agent's
// "Activity" set apart and, at the bottom, Settings, About and who is invoicing with the next number.
// The "factum" name at the top opens About too.
import QtQuick
import Factum

Rectangle {
    id: side
    property string current: "invoices"
    property int invoiceCount: 0
    property string issuerName: ""
    property string nextNumber: ""
    property var counts: ({})
    property string quarter: ""
    signal navigate(string view)
    width: 184; color: Theme.surface
    Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: Theme.line }
    readonly property var nav: [
        ["invoices", F.t("Invoices"), side.invoiceCount > 0 ? String(side.invoiceCount) : "", "1"],
        ["quotes", F.t("Quotes"), side.counts.quotes ? String(side.counts.quotes) : "", "2"],
        ["clients", F.t("Clients"), side.counts.clients ? String(side.counts.clients) : "", "3"],
        ["owed", F.t("Who owes me"), side.counts.overdue ? String(side.counts.overdue) : "", "4"],
        ["expenses", F.t("Expenses"), side.counts.expenses ? String(side.counts.expenses) : "", "5"],
        ["hours", F.t("Hours"), side.counts.unbilled ? String(side.counts.unbilled) : "", "6"],
        ["quarter", F.t("Quarter"), side.quarter.slice(5), "7"]]
    readonly property bool onInvoices: ["invoices", "editor", "invoice"].indexOf(current) >= 0

    component NavItem: Rectangle {
        id: ni
        property string view
        property string label
        property string count
        property string keys
        readonly property bool on: side.current === view || (view === "invoices" && side.onInvoices)
        width: parent.width; height: 28; radius: Theme.radiusSmall
        color: on ? Theme.fillSelected : hov.hovered ? Theme.fillHover : "transparent"
        Txt { x: 8; anchors.verticalCenter: parent.verticalCenter; text: ni.label
            font.weight: ni.on ? Font.DemiBold : Font.Normal; color: ni.on ? Theme.strong : Theme.text }
        Row { anchors.right: parent.right; anchors.rightMargin: 8; anchors.verticalCenter: parent.verticalCenter; spacing: 8
            StatusIcon { visible: ni.view === "owed" && ni.count !== ""; kind: "overdue"; color: Theme.alert; knockout: Theme.surface
                strongShape: !Theme.alertHasColor; scale: 0.78; anchors.verticalCenter: parent.verticalCenter }
            Mono { text: ni.count; font.pixelSize: Theme.fsMonoSmall; color: ni.view === "owed" ? Theme.alertText : Theme.text2; anchors.verticalCenter: parent.verticalCenter }
            KeyCap { visible: hov.hovered && ni.keys !== ""; keys: ni.keys; anchors.verticalCenter: parent.verticalCenter } }
        HoverHandler { id: hov; cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: side.navigate(ni.view) }
    }

    Column {
        x: 8; y: 14; width: parent.width - 16; spacing: 1
        Item { width: parent.width; height: 30
            Row { x: 8; spacing: 7; anchors.verticalCenter: parent.verticalCenter
                Rectangle { width: 9; height: 9; color: Theme.accent; anchors.verticalCenter: parent.verticalCenter; radius: Math.min(2, Theme.radius) }
                Mono { text: "factum"; font.pixelSize: Theme.fsBody; font.weight: Font.DemiBold; color: Theme.strong } }
            HoverHandler { cursorShape: Qt.PointingHandCursor }
            TapHandler { onTapped: side.navigate("about") } }
        Repeater {
            model: side.nav
            NavItem { required property var modelData; view: modelData[0]; label: modelData[1]; count: modelData[2]; keys: modelData[3] }
        }
        Item { width: 1; height: 14 }
        Caps { leftPadding: 8; bottomPadding: 6; text: F.t("Your agent") }
        NavItem { view: "activity"; label: "✦ " + F.t("Activity"); keys: "8"
            Rectangle { visible: !!side.counts.proposals; anchors.right: parent.right; anchors.rightMargin: 26; anchors.verticalCenter: parent.verticalCenter
                width: 18; height: 16; radius: Theme.radiusSmall; color: Theme.accentFill
                Mono { anchors.centerIn: parent; text: String(side.counts.proposals || 0); font.pixelSize: Theme.fsMonoSmall; font.weight: Font.Bold; color: Theme.onAccent } } }
    }
    Column {
        x: 8; width: parent.width - 16; anchors.bottom: parent.bottom; anchors.bottomMargin: 12; spacing: 10
        Column { width: parent.width; spacing: 1
            NavItem { view: "settings"; label: F.t("Settings"); keys: "Ctrl ," }
            NavItem { view: "about"; label: F.t("About factum"); keys: "" } }
        Hr { width: parent.width }
        Column { x: 8; spacing: 3; width: parent.width - 16
            Caps { text: side.issuerName; color: Theme.text; width: parent.width; elide: Text.ElideRight }
            Mono { visible: side.nextNumber !== ""; text: F.tf("Next: %1", side.nextNumber); font.pixelSize: Theme.fsMonoSmall; color: Theme.text2 } }
    }
}

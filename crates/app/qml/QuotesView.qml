// Quotes: the same row and the same PDF as invoices, in their own series.
// On the right, the quote on paper and "Convert to invoice" (a 1:1 draft).
// Keys: ↑↓ move · ↵ open · N new · A accepted · R rejected · F convert to invoice.
import QtQuick
import Factum

FocusScope {
    id: qv
    property var items: []
    property int cursor: 0
    property string png: ""
    property int pngRev: 0
    readonly property var current: items.length ? items[Math.min(cursor, items.length - 1)] : null
    readonly property bool isDraft: !!current && current.status === "draft"
    readonly property bool open: !!current && ["issued", "sent", "expired"].indexOf(current.status) >= 0
    readonly property var keys: items.length === 0 ? [["N", F.t("new quote")]] : [["↑↓", F.t("move")], ["↵", F.t("open")], ["N", F.t("new")], ["A", F.t("accepted")], ["R", F.t("rejected")], ["F", F.t("convert")]]
    readonly property var help: [[F.t("Quotes"), [["↑↓ J K", F.t("move")], ["↵", F.t("open")], ["N", F.t("new quote")], ["A", F.t("the client accepted")],
                                                 ["R", F.t("the client said no")], ["F", F.t("convert into an invoice")]]]]
    readonly property string status: F.tn(items.length, "%1 quote", "%1 quotes")
    function probe() { return { count: items.length, current: current ? current.id : "", status: current ? current.status : "" } }

    function load() {
        const r = F.run(["quote", "list"])
        items = r.ok ? r.data.items : []
        if (win.ident) { const i = items.findIndex(q => q.id === win.ident); if (i >= 0) cursor = i }
        paint()
    }
    function paint() {
        if (!current) { png = ""; return }
        const p = F.run(["quote", "pdf", current.id, "--png"])
        if (p.ok) { png = p.data.path; pngRev++ }
    }
    onCurrentChanged: paint()
    Timer { id: reload; interval: 120; onTriggered: { const id = qv.current ? qv.current.id : ""; qv.load(); const i = qv.items.findIndex(q => q.id === id); if (i >= 0) qv.cursor = i } }
    Connections { target: Core; function onRevisionChanged() { reload.restart() } }
    Component.onCompleted: load()

    function move(d) { cursor = Math.max(0, Math.min(items.length - 1, cursor + d)) }
    function newQuote() {
        const env = F.run(["client", "list"])
        if (!env.ok) return
        const make = slug => win.act(["quote", "new", "--client", slug], null, e => win.go("editor", e.data.id))
        win.pick({ title: F.t("New quote · for whom?"), options: env.data.items.filter(c => !c.archived).map(c => ({ value: c.slug, label: c.name, detail: c.country })),
                   create: win.createClient(make) }, make)
    }
    function answer(yes) {
        if (!open) { win.notify(F.t("Only issued quotes are accepted or rejected."), true); return }
        win.act(["quote", yes ? "accept" : "reject", current.id], null, () => win.notify(F.tf(yes ? "%1 accepted" : "%1 rejected", current.id)))
    }
    function convert() {
        if (!current) return
        win.act(["quote", "convert", current.id], null, e => { win.notify(F.tf("Draft invoice %1, the same as %2", e.data.id, current.id)); win.go("editor", e.data.id) })
    }

    Shortcut { sequences: ["Down", "J"]; enabled: !win.modal; onActivated: qv.move(1) }
    Shortcut { sequences: ["Up", "K"]; enabled: !win.modal; onActivated: qv.move(-1) }
    Shortcut { sequences: ["Return", "Enter"]; enabled: !win.modal && !!qv.current; onActivated: win.open(qv.current.id) }
    Shortcut { sequence: "N"; enabled: !win.modal; onActivated: qv.newQuote() }
    Shortcut { sequence: "A"; enabled: !win.modal && !!qv.current; onActivated: qv.answer(true) }
    Shortcut { sequence: "R"; enabled: !win.modal && !!qv.current; onActivated: qv.answer(false) }
    Shortcut { sequence: "F"; enabled: !win.modal && !!qv.current; onActivated: qv.convert() }

    Item {
        id: main
        width: parent.width - aside.width; height: parent.height
        ViewHeader { id: header; title: F.t("Quotes"); sub: String(qv.items.length)
            ActionButton { kind: "secondary"; label: F.t("New quote"); keys: "N"; onClicked: qv.newQuote() } }
        TableHead { id: head; anchors.top: header.bottom; width: parent.width; visible: qv.items.length > 0
            cols: [["", 14], [F.t("No."), 96], [F.t("Client"), -1], [F.t("Status"), 150], [F.t("Amount"), 100, "r"], ["", 34]] }
        ListView {
            anchors { top: head.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            clip: true; model: qv.items; currentIndex: qv.cursor; highlightMoveDuration: 0; boundsBehavior: Flickable.StopAtBounds
            delegate: InvoiceRow {
                required property var modelData
                required property int index
                width: ListView.view.width
                numberWidth: 96
                number: modelData.id; client: modelData.client.name; country: modelData.client.country
                status: ({ accepted: "paid", converted: "paid", rejected: "void", expired: "overdue" })[modelData.status] || modelData.status
                rel: F.quoteStatusLabel(modelData.status) + (modelData.status === "sent" || modelData.status === "issued" ? " · " + F.tf("valid until %1", F.date(modelData.due_date)) : "")
                amount: F.amount(modelData.payable); currency: F.symbol(modelData.currency)
                cursor: index === qv.cursor
                TapHandler { onTapped: qv.cursor = parent.index; onDoubleTapped: win.open(parent.modelData.id) }
            }
            footer: Item { width: parent ? parent.width : 0; height: 48
                CliHint { x: Theme.gutter; anchors.verticalCenter: parent.verticalCenter; cmd: "factum quote list" } }
        }
        Column {
            visible: qv.items.length === 0
            anchors.centerIn: parent; spacing: 10; width: Math.min(420, qv.width - 64)
            Txt { width: parent.width; horizontalAlignment: Text.AlignHCenter; text: F.t("No quotes yet"); font.weight: Font.DemiBold; color: Theme.strong }
            Txt { width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap; text: F.t("Press N, or ask your agent:"); font.pixelSize: Theme.fsSmall; color: Theme.text2 }
            CliHint { anchors.horizontalCenter: parent.horizontalCenter; cmd: "factum quote new --client …" }
        }
    }

    Rectangle {
        id: aside
        visible: qv.width > 900
        anchors.right: parent.right; width: visible ? Math.min(380, qv.width * 0.34) : 0; height: parent.height; color: Theme.surface
        Rectangle { width: 1; height: parent.height; color: Theme.line }
        Caps { x: 16; height: 56; verticalAlignment: Text.AlignVCenter; text: qv.current ? qv.current.id + " · " + F.quoteStatusLabel(qv.current.status) : "" }
        Rectangle {
            id: sheet
            visible: !!qv.current
            x: 16; y: 56; width: parent.width - 32; height: width * 1.4142
            color: Theme.paper; border.width: Theme.dark ? 0 : 1; border.color: Theme.line
            Image { anchors.fill: parent; anchors.margins: 1; source: qv.png ? "file://" + qv.png + "?" + qv.pngRev : ""
                cache: false; smooth: true; mipmap: true; fillMode: Image.PreserveAspectFit }
        }
        Column {
            visible: !!qv.current
            x: 16; anchors.top: sheet.bottom; anchors.topMargin: 14; width: parent.width - 32; spacing: 8
            Flow { width: parent.width; spacing: 8
                ActionButton { kind: "primary"; label: F.t("Convert into an invoice"); keys: "F"; available: !!qv.current && qv.current.status !== "rejected" && qv.current.status !== "converted" && !qv.isDraft
                    onClicked: qv.convert() }
                ActionButton { kind: "secondary"; label: F.t("Accepted"); keys: "A"; available: qv.open; onClicked: qv.answer(true) }
                ActionButton { kind: "ghost"; label: F.t("Rejected"); keys: "R"; available: qv.open; onClicked: qv.answer(false) } }
            Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                text: !qv.current ? "" : qv.current.status === "converted" ? F.t("Already converted: its invoice keeps its lines.")
                    : qv.current.status === "rejected" ? F.t("A rejected quote is not converted: make a new one.")
                    : F.t("Converting makes a draft invoice with the same lines and terms; you check it and issue it.") }
            CliHint { width: parent.width; elideCmd: true; cmd: qv.current ? "factum quote convert " + qv.current.id : "" }
        }
    }
}

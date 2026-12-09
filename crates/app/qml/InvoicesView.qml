// Invoices: the list, with actions. ↵ opens, N new, E issue a draft,
// P payment, D duplicate. Updates itself when the CLI or your agent changes something.
import QtQuick
import Factum

FocusScope {
    id: v
    // With nothing in the list, only what can be done: a new one.
    readonly property var keys: inv.count === 0 ? [["N", F.t("new invoice")]]
        : [["↑↓", F.t("move")], ["↵", F.t("open")], ["N", F.t("new")], ["E", F.t("issue")], ["P", F.t("payment")], ["D", F.t("duplicate")]]
    readonly property var help: [[F.t("Invoices"), [["↑↓ J K", F.t("move")], ["↵", F.t("open")], ["N", F.t("new invoice")], ["E", F.t("issue the draft")],
                                                  ["P", F.t("record a payment")], ["D", F.t("duplicate")], ["Del", F.t("delete the draft")]]]]
    readonly property string status: inv.count > 0 ? F.tn(inv.count, "%1 invoice", "%1 invoices") : ""
    readonly property string currentIdent: inv.identAt(list.currentIndex)
    function probe() { return { row: list.currentIndex, ident: currentIdent, count: inv.count } }

    function placeCursor(ident) {
        const row = ident ? inv.rowOf(ident) : -1
        list.currentIndex = row >= 0 ? row : Math.min(Math.max(list.currentIndex, 0), inv.count - 1)
        if (list.currentIndex >= 0) list.positionViewAtIndex(list.currentIndex, ListView.Contain)
    }
    // Until the cursor is placed on its invoice, the row 0 the list sets on creation doesn't count.
    property bool ready: false
    Component.onCompleted: { win.listView = list; placeCursor(win.cursorIdent); ready = true; list.forceActiveFocus() }
    Component.onDestruction: if (win.listView === list) win.listView = null
    // After a full reload, the cursor returns to its invoice (once the view has the rows).
    Timer { id: replace; interval: 0; onTriggered: v.placeCursor(win.cursorIdent) }
    Connections { target: inv; function onModelReset() { replace.restart() } }

    function newInvoice() {
        const env = F.run(["client", "list"])
        if (!env.ok) { win.notify(F.err(env), true); return }
        const opts = env.data.items.filter(c => !c.archived).map(c => ({
            value: c.slug, label: c.name, detail: c.country, sub: F.treatment(c.treatment_in_effect) }))
        const make = slug => win.act(["invoice", "new", "--client", slug], null, e => win.go("editor", e.data.id))
        win.pick({ title: F.t("New invoice · for whom?"), options: opts, create: win.createClient(make) }, make)
    }
    function issue(id) {
        if (!id.startsWith("D-")) { win.notify(F.tf("%1 is already issued.", id)); return }
        win.act(["invoice", "issue", id], Dialogs.issue, e => { win.cursorIdent = e.data.number; win.notify(F.tf("Issued as %1", e.data.number)) })
    }
    function duplicate(id) { win.act(["invoice", "duplicate", id], null, e => win.go("editor", e.data.id)) }
    function remove(id) {
        if (!id.startsWith("D-")) { win.notify(F.t("Issued invoices are not deleted: correct them with a credit note."), true); return }
        win.act(["invoice", "delete", id], Dialogs.remove, () => win.notify(F.tf("Draft %1 deleted", id)))
    }

    Shortcut { sequence: "N"; enabled: !win.modal; onActivated: v.newInvoice() }
    Shortcut { sequence: "E"; enabled: !win.modal && v.currentIdent !== ""; onActivated: v.issue(v.currentIdent) }
    Shortcut { sequence: "P"; enabled: !win.modal && v.currentIdent !== ""; onActivated: win.recordPayment(v.currentIdent) }
    Shortcut { sequence: "D"; enabled: !win.modal && v.currentIdent !== ""; onActivated: v.duplicate(v.currentIdent) }
    Shortcut { sequence: "Del"; enabled: !win.modal && v.currentIdent !== ""; onActivated: v.remove(v.currentIdent) }

    Shortcut { sequence: "/"; enabled: !win.modal && search.visible; onActivated: search.input.forceActiveFocus() }
    ViewHeader {
        id: header
        title: F.t("Invoices")
        sub: inv.filter !== "" ? F.tf("%1 of %2", inv.count, inv.total) : inv.count > 0 ? String(inv.count) : ""
        // Search as you type: number, client, amount or status ("/" to get here, Esc to clear).
        FieldInput { id: search; visible: inv.total > 0 && v.width > 620; width: 200; boxH: 28; resync: false; label: ""
            // Hidden (narrow window): no filter left on that nobody can see.
            onVisibleChanged: if (!visible && inv.filter !== "") { search.text = ""; inv.setFilterText("") }
            placeholder: F.t("Search  /"); value: inv.filter
            input.onTextChanged: inv.setFilterText(search.text)
            input.Keys.onEscapePressed: { search.text = ""; list.forceActiveFocus() }
            input.Keys.onDownPressed: list.forceActiveFocus()
            input.Keys.onReturnPressed: list.forceActiveFocus() }
        ActionButton { kind: "secondary"; label: F.t("New invoice"); keys: "N"; onClicked: v.newInvoice() }
    }
    TableHead {
        id: head
        anchors.top: header.bottom
        width: parent.width
        visible: inv.count > 0
        cols: [["", 14], [F.t("No."), 70], [F.t("Client"), -1], [F.t("Status"), 160], [F.t("Amount"), 100, "r"], ["", 34]]
    }
    ListView {
        id: list
        objectName: "invoiceList"
        anchors { top: head.bottom; bottom: parent.bottom; left: parent.left; right: parent.right }
        clip: true
        model: inv
        focus: true
        keyNavigationEnabled: true
        highlightMoveDuration: 0
        boundsBehavior: Flickable.StopAtBounds
        onCurrentIndexChanged: if (v.ready && currentIndex >= 0) win.cursorIdent = inv.identAt(currentIndex)
        Keys.onPressed: (e) => {
            if (e.key === Qt.Key_J) { incrementCurrentIndex(); e.accepted = true }
            else if (e.key === Qt.Key_K) { decrementCurrentIndex(); e.accepted = true }
            else if ((e.key === Qt.Key_Return || e.key === Qt.Key_Enter) && v.currentIdent !== "") { win.open(v.currentIdent); e.accepted = true }
        }
        delegate: InvoiceRow {
            required property int index
            required property string ident
            required client
            required country
            required rel
            required amount
            required currency
            required status
            width: ListView.view.width
            number: ident
            cursor: ListView.isCurrentItem
            hovered: mouse.containsMouse
            MouseArea { id: mouse; anchors.fill: parent; hoverEnabled: true
                onClicked: list.currentIndex = parent.index
                onDoubleClicked: win.open(parent.ident) }
        }
    }

    // Empty or error, explained, with the command that fixes it.
    Column {
        visible: inv.count === 0
        anchors.centerIn: list
        spacing: 10
        width: Math.min(460, v.width - 64)
        StatusIcon { kind: "draft"; color: Theme.text3; scale: 1.6; anchors.horizontalCenter: parent.horizontalCenter }
        Txt {
            width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.Wrap
            font.pixelSize: Theme.fsBody + 1; font.weight: Font.DemiBold; color: Theme.strong
            text: inv.errorCode !== "" && inv.errorCode !== "no_database" ? F.t("Could not read the database") : inv.filter !== "" ? F.t("Nothing matches the search") : F.t("No invoices yet")
        }
        Txt {
            width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.Wrap
            font.pixelSize: Theme.fsSmall; color: Theme.text2
            text: inv.errorCode !== "" && inv.errorCode !== "no_database" ? F.msg(inv.error)
                : inv.filter !== "" ? F.t("Esc in the search box shows them all again.")
                : F.t("Press N for the first one (the client can be created right there), or ask your agent: \"invoice Acme 10 hours at 60\".")
        }
        ActionButton { visible: inv.filter === "" && (inv.errorCode === "" || inv.errorCode === "no_database"); anchors.horizontalCenter: parent.horizontalCenter
            kind: "primary"; label: F.t("New invoice"); keys: "N"; onClicked: v.newInvoice() }
    }
}

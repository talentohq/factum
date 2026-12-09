// The factum window. The frame: sidebar, current view, shortcut bar at the bottom and, on top,
// the dialogs (pick, confirm, payment, shortcuts) and notices.
//
// Everything it does goes through `F.run([...])`: the same commands as the CLI and the agent,
// in-process. The window computes nothing. `Core.revision` goes up when the database changes
// (whoever changed it) and the views ask again.
import QtQuick
import QtQuick.Controls.Basic
import Factum

ApplicationWindow {
    id: win
    width: 1280
    height: 800
    minimumWidth: 900
    minimumHeight: 560
    visible: true
    title: "factum"
    color: Theme.bg

    // The view: invoices, editor (draft), invoice (issued), firstrun… `ident` is its invoice.
    property string view: ""
    property string ident: ""
    readonly property var page: loader.item
    readonly property bool modal: picker.visible || confirm.visible || payment.visible || help.visible || clientDialog.visible
    readonly property var views: ({
        invoices: "InvoicesView.qml", editor: "EditorView.qml", invoice: "InvoiceView.qml", firstrun: "FirstRunView.qml",
        quotes: "QuotesView.qml", clients: "ClientsView.qml", owed: "OwedView.qml", expenses: "ExpensesView.qml",
        hours: "HoursView.qml", quarter: "QuarterView.qml", activity: "ActivityView.qml", settings: "SettingsView.qml", about: "AboutView.qml" })

    // What the screenshot harness inspects (the invoice list).
    property var listView: null
    readonly property int currentRow: listView ? listView.currentIndex : -1
    readonly property string currentIdent: listView ? inv.identAt(listView.currentIndex) : ""
    readonly property string currentStatus: listView && listView.currentItem ? listView.currentItem.status : ""
    readonly property int resets: inv.resets
    readonly property int updates: inv.updates
    function externalPayment() { return inv.testExternalPayment(currentIdent) }
    function probe() {
        const fi = activeFocusItem
        return JSON.stringify({ view: view, ident: ident, toast: toast.shown ? toast.message : "", toastError: toast.error,
                                confirm: confirm.visible ? confirm.dialog.title : "", picker: picker.visible ? picker.title : "",
                                payment: payment.visible, help: help.visible,
                                focus: fi ? String(fi.objectName || fi) : "", page: page && page.probe ? page.probe() : null,
                                overflow: overflowTexts() })
    }
    // Visible texts that don't fit: elided with "…" or wider than their space (long languages).
    // `path` is the position in the item tree: the same screen in another language gives the
    // same path, so it can be compared with English.
    function overflowTexts() {
        const out = []
        function walk(it, path) {
            if (!it || !it.visible || it.opacity === 0) return
            if (it.elide !== undefined && it.contentWidth !== undefined && typeof it.text === "string" && it.text.length > 0) {
                const wide = it.wrapMode === Text.NoWrap && it.width > 0 && it.contentWidth > it.width + 1
                if (it.truncated || wide) out.push({ path: path, text: it.text.slice(0, 80), cut: it.truncated })
            }
            const kids = it.children || []
            for (let i = 0; i < kids.length; ++i) walk(kids[i], path + "/" + i)
        }
        walk(contentItem, "")
        return out
    }

    // The invoice list (with row-by-row updates) lives here so it isn't lost when switching views.
    Invoices { id: inv }
    Connections { target: Core; function onRevisionChanged() { inv.refresh(); win.loadSide() } }

    // ── Navigation
    property string cursorIdent: ""
    function go(v, id) {
        if (toast.error) toast.shown = false   // an error belongs to the screen it came from
        if (view === "firstrun" && v !== "firstrun") Core.ensureDatabase()
        if (v === "invoices" && id) cursorIdent = id
        view = v
        ident = id || ""
        loader.source = ""
        loader.source = Qt.resolvedUrl(views[v] || "InvoicesView.qml")
    }
    // Opens an invoice in the right place: a draft in the editor; an issued one in its detail view.
    function open(id) { go(id.startsWith("D-") ? "editor" : "invoice", id) }

    // ── Doing things
    // Runs a command. If factum asks for confirmation (issue, correct, delete, batches), shows its
    // preview with `dialog(preview, warnings)` and, on yes, reruns it with --confirm.
    // `done(env)` gets the final response on success; errors show as a notice.
    function act(args, dialog, done) {
        const env = F.run(args)
        if (env.status === "needs_confirmation") {
            const spec = dialog ? dialog(env.data.preview, env.warnings || []) : { title: env.data.command }
            spec.cmd = spec.cmd || ("factum " + args.join(" "))
            confirm.open(spec, () => finish(F.run(args.concat(["--confirm", env.data.confirm])), done))
            return env
        }
        return finish(env, done)
    }
    function finish(env, done) {
        if (!env.ok) toast.show(F.err(env), true)
        else if (done) done(env)
        return env
    }
    function pick(spec, chosen) { picker.open(spec, chosen) }
    function notify(msg, isError) { toast.show(msg, !!isError) }
    function recordPayment(id) { payment.open(id) }

    // Who is invoicing and what number is next (sidebar).
    property var issuer: null
    property string lastUnit: ""   // the unit of the last line added: the next one starts with it
    property string nextNumber: ""
    property var counts: ({})
    readonly property string quarter: Core.today.slice(0, 4) + "-Q" + Math.ceil(Number(Core.today.slice(5, 7)) / 3)
    function loadSide() {
        if (!Core.hasDatabase) { issuer = null; nextNumber = ""; counts = ({}); return }
        const a = F.run(["report", "aging"]), c = F.run(["client", "list"]), e = F.run(["expense", "list", "--period", quarter])
        const q = F.run(["quote", "list"]), t = F.run(["time", "list", "--unbilled"]), pr = F.run(["proposal", "list"])
        counts = { overdue: a.ok ? a.data.invoices.filter(i => i.days_overdue > 0).length : 0,
                   quotes: q.ok ? q.data.items.filter(x => ["issued", "sent"].indexOf(x.status) >= 0).length : 0,
                   unbilled: t.ok ? t.data.items.length : 0,
                   proposals: pr.ok ? pr.data.items.length : 0,
                   clients: c.ok ? c.data.items.filter(x => !x.archived).length : 0,
                   expenses: e.ok ? e.data.items.length : 0 }
        const i = F.run(["issuer", "show"])
        issuer = i.ok ? i.data.issuer : null
        const s = F.run(["series", "list"])
        const inv1 = s.ok ? s.data.items.find(x => x.series === "invoice") : null
        nextNumber = inv1 ? inv1.next : ""
    }

    Component.onCompleted: {
        loadSide()
        const a = Qt.application.arguments, i = a.indexOf("--select")
        if (!Core.hasDatabase || !issuer) go("firstrun")
        else if (i >= 0 && i + 1 < a.length) open(a[i + 1])
        else go("invoices")
    }

    // ── Window-wide shortcuts (each view's own live in the view)
    Shortcut { sequence: "Ctrl+Q"; onActivated: Qt.quit() }
    Shortcut { sequence: "?"; enabled: !picker.visible && !confirm.visible && !payment.visible; onActivated: help.visible = !help.visible }
    Shortcut { sequence: "Esc"; enabled: help.visible; onActivated: help.visible = false }
    Repeater {
        model: ["invoices", "quotes", "clients", "owed", "expenses", "hours", "quarter", "activity"]
        Item { required property string modelData; required property int index
            Shortcut { sequence: String(index + 1); enabled: !win.modal && win.view !== "firstrun"; onActivated: win.go(modelData) } }
    }
    Shortcut { sequence: "Ctrl+,"; enabled: !win.modal; onActivated: win.go("settings") }
    // Command palette: go anywhere or do the most common things by typing.
    Shortcut { sequence: "Ctrl+K"; enabled: !win.modal && win.view !== "firstrun"; onActivated: win.palette() }
    function palette() {
        // `also`: the same words in every language, so typing "cliente" finds it with the window in English.
        const ev = en => Core.everyLanguage(en)
        const to = (v, label, en, keys) => ({ value: "go:" + v, label: label, detail: keys, also: ev(en) })
        pick({ title: F.t("Go to or do"), options: [
                 { value: "new-invoice", label: F.t("New invoice"), detail: "1 · N", also: ev("New invoice") },
                 { value: "new-quote", label: F.t("New quote"), detail: "2 · N", also: ev("New quote") },
                 { value: "new-client", label: F.t("New client"), detail: "3 · C", also: ev("New client") },
                 { value: "hours", label: F.t("Log hours"), detail: "6 · H", also: ev("Log hours") },
                 { value: "export", label: F.t("Export the quarter for your adviser"), detail: "7 · X", also: ev("Export the quarter for your adviser") },
                 to("invoices", F.t("Invoices"), "Invoices", "1"), to("quotes", F.t("Quotes"), "Quotes", "2"), to("clients", F.t("Clients"), "Clients", "3"),
                 to("owed", F.t("Who owes me"), "Who owes me", "4"), to("expenses", F.t("Expenses"), "Expenses", "5"), to("hours", F.t("Hours"), "Hours", "6"),
                 to("quarter", F.t("Quarter"), "Quarter", "7"), to("activity", F.t("Activity"), "Activity", "8"), to("settings", F.t("Settings"), "Settings", "Ctrl ,"),
                 to("about", F.t("About factum"), "About factum", "")],
               hint: F.t("Everything here is also a factum command: your agent can do the same.") }, v => {
            if (v.startsWith("go:")) { go(v.slice(3)); return }
            if (v === "new-invoice") { go("invoices"); Qt.callLater(() => page.newInvoice()) }
            else if (v === "new-quote") { go("quotes"); Qt.callLater(() => page.newQuote()) }
            else if (v === "new-client") newClient("", c => go("clients", c.slug))
            else if (v === "hours") { go("hours") }
            else if (v === "export") { go("quarter"); Qt.callLater(() => page.exportZip()) }
        })
    }
    // New client over whatever you are doing; `done(client)` when it was added.
    function newClient(name, done) { clientDialog.open(name, done) }
    // The `create` entry of a client picker: a new client, then `then(slug)`.
    function createClient(then) { return { label: F.t("New client…"), run: text => newClient(text, c => then(c.slug)) } }

    // ── Frame
    // Narrow window (three windows side by side, a vertical monitor): the sidebar hides and the
    // ☰ button (bottom left) shows it on top. Number keys and Ctrl K still go everywhere.
    readonly property bool compact: width < 800
    property bool menuOpen: false
    onCompactChanged: menuOpen = false
    onViewChanged: menuOpen = false
    Rectangle { visible: win.compact && win.menuOpen; anchors.fill: parent; color: Theme.scrim; z: 5
        MouseArea { anchors.fill: parent; onClicked: win.menuOpen = false } }
    Sidebar {
        id: side
        z: 6
        visible: !win.compact || win.menuOpen
        height: parent.height - bar.height
        current: (win.view === "editor" || win.view === "invoice") && loader.item && loader.item.quote ? "quotes" : win.view
        invoiceCount: inv.total
        counts: win.counts
        quarter: win.quarter
        issuerName: win.issuer ? win.issuer.name : ""
        nextNumber: win.nextNumber
        onNavigate: (v) => win.go(v)
    }
    Item {
        id: content
        anchors { left: win.compact ? parent.left : side.right; right: parent.right; top: parent.top; bottom: bar.top }
        clip: true
        Loader {
            id: loader
            anchors.fill: parent
            focus: true
            onLoaded: item.forceActiveFocus()
            onStatusChanged: if (status === Loader.Error) console.error("factum-app: could not load", source)
        }
        // Sample data: so nobody mistakes it for their own.
        Rectangle {
            visible: Core.demo
            anchors.right: parent.right; anchors.bottom: parent.bottom; anchors.margins: 10
            width: demoText.implicitWidth + 16; height: 22; radius: Theme.radiusSmall
            color: Theme.fillSelected
            Caps { id: demoText; anchors.centerIn: parent; text: F.t("Sample data"); color: Theme.strong }
        }
    }
    ShortcutBar {
        id: bar
        anchors.bottom: parent.bottom
        anchors.left: menuButton.visible ? menuButton.right : parent.left
        width: parent.width - (menuButton.visible ? menuButton.width : 0)
        keys: page && page.keys ? page.keys.concat([["?", F.t("shortcuts")]]) : [["?", F.t("shortcuts")], ["Ctrl Q", F.t("quit")]]
        status: page && page.status ? page.status : ""
    }

    Rectangle {
        id: menuButton
        visible: win.compact
        anchors { left: parent.left; bottom: parent.bottom }
        width: 40; height: bar.height; color: mh.hovered ? Theme.fillHover : Theme.surface
        Txt { anchors.centerIn: parent; text: "☰"; color: Theme.strong }
        HoverHandler { id: mh; cursorShape: Qt.PointingHandCursor }
        TapHandler { onTapped: win.menuOpen = !win.menuOpen }
    }

    // ── On top
    Rectangle {
        id: help
        visible: false
        anchors.fill: parent; color: Theme.scrim
        MouseArea { anchors.fill: parent; onClicked: help.visible = false }
        HelpOverlay {
            anchors.centerIn: parent; width: Math.min(640, parent.width - 64)
            groups: (win.page && win.page.help ? win.page.help : []).concat([[F.t("Everywhere"), [
                ["1–8", F.t("go to a section")], ["Ctrl K", F.t("go to or do anything")], ["Ctrl ,", F.t("settings")], ["?", F.t("this help")], ["Ctrl Q", F.t("quit")]]]])
        }
    }
    PaymentDialog { id: payment }
    ClientDialog { id: clientDialog }
    Picker { id: picker }
    ConfirmOverlay { id: confirm }
    Toast {
        id: toast
        property bool shown: false
        function show(msg, isError) { message = msg; error = isError; shown = true; timer.restart() }
        anchors.right: parent.right; anchors.bottom: parent.bottom; anchors.margins: 16; anchors.bottomMargin: bar.height + 12
        width: Math.min(implicitWidth, parent.width - 220)
        visible: shown
        Timer { id: timer; interval: 4500; onTriggered: toast.shown = false }
    }
}

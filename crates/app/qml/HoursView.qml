// Hours. At the top, log hours in one line (H). The month's list with its status (unbilled,
// in a draft, on an invoice). On the right, "Invoice the hours for <month>" with what it would
// produce (`invoice new --from-time … --dry-run`): F does it for real.
// Invoiced hours stay linked to their invoice and are never billed twice.
// Keys: H log · ↑↓ move · F invoice · G group · [ ] month · Del delete.
import QtQuick
import Factum

FocusScope {
    id: hv
    property string month: Core.today.slice(0, 7)
    property var items: []
    property int cursor: 0
    property var clients: []
    property string clientSlug: ""
    property string groupBy: "project"
    property var preview: null
    property string previewError: ""
    property var errors: ({})
    readonly property var current: items.length ? items[Math.min(cursor, items.length - 1)] : null
    readonly property string billClient: current ? current.client : ""
    readonly property bool typing: !!(Window.activeFocusItem && String(Window.activeFocusItem).indexOf("TextInput") >= 0)
    readonly property var keys: [["H", F.t("log hours")], ["↑↓", F.t("move")], ["F", F.t("invoice")], ["G", F.t("group")], ["[ ]", F.t("month")]]
    readonly property var help: [[F.t("Hours"), [["H", F.t("log hours")], ["↵", F.t("save the hours")], ["↑↓ J K", F.t("move")], ["F", F.t("invoice the client's unbilled hours")],
                                                ["G", F.t("one line per project / per week")], ["[ ]", F.t("previous / next month")], ["Del", F.t("delete the entry")]]]]
    readonly property string status: F.tf("%1 · %2", month, F.tn(items.length, "%1 entry", "%1 entries"))
    function probe() { return { month: month, count: items.length, current: current ? current.id : "", net: preview ? preview.totals.net : "", error: previewError, errors: errors } }

    function load() {
        const r = F.run(["time", "list", "--period", month])
        const keep = current ? current.id : ""
        items = r.ok ? r.data.items : []
        // On entry, the cursor goes to the first unbilled entry: that's what needs invoicing.
        const k = items.findIndex(t => t.id === keep)
        cursor = k >= 0 ? k : Math.max(0, items.findIndex(t => !t.invoice))
        loadPreview()
    }
    function loadPreview() {
        if (!billClient) { preview = null; previewError = ""; return }
        const r = F.run(["invoice", "new", "--client", billClient, "--from-time", month, "--group-by", groupBy, "--dry-run"])
        preview = r.ok ? r.data : null
        previewError = r.ok ? "" : F.err(r)
    }
    onBillClientChanged: loadPreview()
    function shift(d) {
        let y = Number(month.slice(0, 4)), m = Number(month.slice(5, 7)) + d
        if (m < 1) { m = 12; y-- } else if (m > 12) { m = 1; y++ }
        month = y + "-" + String(m).padStart(2, "0"); cursor = 0; load()
    }
    Timer { id: reload; interval: 120; onTriggered: hv.load() }
    Connections { target: Core; function onRevisionChanged() { if (!hv.typing) reload.restart() } }
    Component.onCompleted: {
        const c = F.run(["client", "list"]); clients = c.ok ? c.data.items.filter(x => !x.archived) : []
        // Open on the month with hours to invoice, if this one has none (the sidebar counts them all).
        const u = F.run(["time", "list", "--unbilled"])
        if (u.ok && u.data.items.length > 0 && !u.data.items.some(t => t.date.slice(0, 7) === month))
            month = u.data.items.map(t => t.date.slice(0, 7)).sort().pop()
        load()
    }

    function move(d) { cursor = Math.max(0, Math.min(items.length - 1, cursor + d)) }
    function chooseClient() {
        const pick = s => {
            const c = F.run(["client", "list"]); if (c.ok) clients = c.data.items.filter(x => !x.archived)
            clientSlug = s; cClient.value = (clients.find(c => c.slug === s) || {}).name || s; cProject.forceActiveFocus()
        }
        win.pick({ title: F.t("Client"), current: clientSlug, options: clients.map(c => ({ value: c.slug, label: c.name, detail: c.country })),
                   create: win.createClient(pick) }, pick)
    }
    function save() {
        sink.forceActiveFocus()
        const args = ["time", "add", "--client", clientSlug, "--hours", Num.parse(cHours.text)]
        if (cDate.text.trim()) args.push("--date", F.parseDate(cDate.text))
        if (cProject.text.trim()) args.push("--project", cProject.text.trim())
        if (cRate.text.trim()) args.push("--rate", Num.parse(cRate.text))
        const env = F.run(args)
        if (!env.ok) { const e = {}; e[env.error.field || "hours"] = F.err(env); errors = e; win.notify(F.err(env), true); return }
        errors = ({})
        // Show the month the hours went to.
        const d = args.indexOf("--date") >= 0 ? args[args.indexOf("--date") + 1] : Core.today
        if (d.slice(0, 7) !== month) { month = d.slice(0, 7); load() }
        win.notify(F.tf("%1 h logged", F.dec(Num.parse(cHours.text))))
        cHours.text = ""
        cHours.forceActiveFocus()
    }
    function invoice() {
        if (!billClient) return
        win.act(["invoice", "new", "--client", billClient, "--from-time", month, "--group-by", groupBy], null, e => win.go("editor", e.data.id))
    }
    function remove() {
        if (!current) return
        win.act(["time", "delete", current.id], (p, w) => ({ title: F.tf("Delete entry %1?", current.id),
            intro: F.tf("%1 h · %2 · %3", F.dec(current.hours), current.client_name, F.date(current.date)), confirmLabel: F.t("Delete") }),
            () => win.notify(F.t("Entry deleted")))
    }

    Item { id: sink }
    Shortcut { sequence: "H"; enabled: !win.modal; onActivated: cClient.forceActiveFocus() }
    Shortcut { sequences: ["Down", "J"]; enabled: !win.modal && !hv.typing; onActivated: hv.move(1) }
    Shortcut { sequences: ["Up", "K"]; enabled: !win.modal && !hv.typing; onActivated: hv.move(-1) }
    Shortcut { sequence: "F"; enabled: !win.modal; onActivated: hv.invoice() }
    Shortcut { sequence: "G"; enabled: !win.modal; onActivated: { hv.groupBy = hv.groupBy === "project" ? "week" : "project"; hv.loadPreview() } }
    Shortcut { sequence: "["; enabled: !win.modal; onActivated: hv.shift(-1) }
    Shortcut { sequence: "]"; enabled: !win.modal; onActivated: hv.shift(1) }
    Shortcut { sequence: "Del"; enabled: !win.modal && !hv.typing; onActivated: hv.remove() }
    Keys.onEscapePressed: { if (hv.typing) sink.forceActiveFocus(); else win.go("invoices") }

    Item {
        id: main
        width: parent.width - aside.width; height: parent.height
        ViewHeader {
            id: header
            crumb: F.t("Hours")
            title: hv.month
            Row { spacing: 6; anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                FilterChip { label: "‹"; onClicked: hv.shift(-1) } FilterChip { label: "›"; onClicked: hv.shift(1) } }
        }
        // Log in one line.
        Item {
            id: entry
            anchors.top: header.bottom; width: parent.width; height: 70
            Row {
                x: Theme.gutter; y: 10; spacing: 10
                FieldInput { id: cClient; objectName: "timeClient"; width: 170; label: F.t("Client"); chevron: true; placeholder: F.t("choose"); onActivated: hv.chooseClient() }
                FieldInput { id: cProject; width: main.width - 2 * Theme.gutter - 170 - 110 - 70 - 80 - 40; label: F.t("Project"); placeholder: "Payments API"; resync: false; passEnter: true }
                FieldInput { id: cDate; width: 110; label: F.t("Date"); mono: true; value: F.date(Core.today); resync: false; passEnter: true }
                FieldInput { id: cHours; objectName: "timeHours"; width: 70; label: F.t("Hours"); mono: true; align: Text.AlignRight; placeholder: F.dec("2.5"); resync: false; passEnter: true
                    error: hv.errors.hours ? " " : "" }
                FieldInput { id: cRate; width: 80; label: F.t("Rate"); mono: true; align: Text.AlignRight; placeholder: F.t("auto"); resync: false; passEnter: true }
            }
            Keys.onReturnPressed: hv.save()
            Keys.onEnterPressed: hv.save()
            Hr { anchors.bottom: parent.bottom; width: parent.width }
        }
        TableHead { id: head; anchors.top: entry.bottom; width: parent.width
            cols: [[F.t("Date"), 86], [F.t("Client · project"), -1], [F.t("Hours"), 56, "r"], [F.t("Rate"), 70, "r"], [F.t("Status"), 130]] }
        ListView {
            anchors { top: head.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            clip: true; model: hv.items; currentIndex: hv.cursor; highlightMoveDuration: 0; boundsBehavior: Flickable.StopAtBounds
            delegate: Item {
                id: tr
                required property var modelData
                required property int index
                width: ListView.view.width; height: 40
                Rectangle { anchors.fill: parent; color: tr.index === hv.cursor ? Theme.fillCursor : hov.hovered ? Theme.fillHover : "transparent" }
                Rectangle { visible: tr.index === hv.cursor; width: 2; height: parent.height; color: Theme.accent }
                Mono { x: Theme.gutter; width: 86; anchors.verticalCenter: parent.verticalCenter; text: F.date(tr.modelData.date); font.pixelSize: Theme.fsSmall; color: Theme.text2 }
                Column { x: Theme.gutter + 98; width: parent.width - x - 56 - 70 - 130 - 36 - Theme.gutter; anchors.verticalCenter: parent.verticalCenter; spacing: 1
                    Row { spacing: 6
                        Txt { text: tr.modelData.client_name; color: Theme.strong }
                        Text { visible: !!tr.modelData.source; text: "✦"; color: Theme.accentText; font.pixelSize: Theme.fsMonoSmall; anchors.verticalCenter: parent.verticalCenter } }
                    Txt { width: parent.width; elide: Text.ElideRight; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                        text: (tr.modelData.project || "—") + (tr.modelData.note ? " · " + tr.modelData.note : "") + (tr.modelData.source ? " · " + F.tf("from %1", tr.modelData.source) : "") } }
                Row { anchors.right: parent.right; anchors.rightMargin: Theme.gutter; anchors.verticalCenter: parent.verticalCenter; spacing: 12; layoutDirection: Qt.RightToLeft
                    Txt { width: 130; elide: Text.ElideRight; font.pixelSize: Theme.fsSmall; font.weight: tr.modelData.invoice ? Font.Normal : Font.DemiBold
                        color: tr.modelData.invoice ? Theme.text2 : Theme.strong
                        text: !tr.modelData.invoice ? F.t("unbilled") : tr.modelData.invoice.startsWith("D-") ? F.tf("in draft %1", tr.modelData.invoice) : F.tf("in %1", tr.modelData.invoice) }
                    Mono { width: 70; horizontalAlignment: Text.AlignRight; text: tr.modelData.rate ? F.amount(tr.modelData.rate) : "—"; color: Theme.text2 }
                    Mono { width: 56; horizontalAlignment: Text.AlignRight; text: F.dec(tr.modelData.hours); color: Theme.strong } }
                Hr { anchors.bottom: parent.bottom; width: parent.width }
                HoverHandler { id: hov }
                TapHandler { onTapped: { hv.cursor = tr.index; sink.forceActiveFocus() } }
            }
            footer: Item { width: parent ? parent.width : 0; height: 48
                Txt { x: Theme.gutter; anchors.verticalCenter: parent.verticalCenter; visible: hv.items.length === 0; text: F.t("No hours this month."); color: Theme.text2 }
                CliHint { x: Theme.gutter; anchors.verticalCenter: parent.verticalCenter; visible: hv.items.length > 0; cmd: "factum time list --period " + hv.month } }
        }
    }

    // ── Invoice the hours
    Rectangle {
        id: aside
        visible: hv.width > 900
        anchors.right: parent.right; width: visible ? Math.min(360, hv.width * 0.33) : 0; height: parent.height; color: Theme.surface
        Rectangle { width: 1; height: parent.height; color: Theme.line }
        Column {
            x: 18; y: 16; width: parent.width - 36; spacing: 10
            Caps { text: F.tf("Invoice the hours of %1", hv.month) }
            Txt { text: hv.current ? hv.current.client_name : F.t("Choose an entry"); font.pixelSize: Theme.fsTitle - 1; font.weight: Font.DemiBold; color: Theme.strong }
            Row { spacing: 6
                FilterChip { label: F.t("By project"); active: hv.groupBy === "project"; onClicked: { hv.groupBy = "project"; hv.loadPreview() } }
                FilterChip { label: F.t("By week"); active: hv.groupBy === "week"; onClicked: { hv.groupBy = "week"; hv.loadPreview() } } }
            Txt { visible: hv.previewError !== ""; width: parent.width; wrapMode: Text.WordWrap; text: hv.previewError; font.pixelSize: Theme.fsSmall; color: Theme.text2 }
            Column {
                visible: !!hv.preview; width: parent.width; spacing: 0
                Repeater { model: hv.preview ? hv.preview.lines : []
                    Item { required property var modelData; width: parent.width; height: 40
                        Column { width: parent.width - 90; anchors.verticalCenter: parent.verticalCenter; spacing: 1
                            Txt { width: parent.width; elide: Text.ElideRight; text: modelData.name; font.pixelSize: Theme.fsSmall; color: Theme.strong }
                            Mono { text: F.dec(modelData.quantity) + " h × " + F.amount(modelData.unit_price); font.pixelSize: Theme.fsMonoSmall; color: Theme.text2 } }
                        Mono { anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; text: F.amount(modelData.net); color: Theme.strong }
                        Hr { anchors.bottom: parent.bottom; width: parent.width } } }
                Item { width: parent.width; height: 36
                    Txt { anchors.verticalCenter: parent.verticalCenter; text: F.t("Net"); font.weight: Font.DemiBold; color: Theme.strong }
                    Mono { anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; text: hv.preview ? F.money(hv.preview.totals.net, hv.preview.currency) : ""
                        font.pixelSize: Theme.fsTitle; font.weight: Font.DemiBold; color: Theme.strong } }
            }
            ActionButton { visible: !!hv.preview; kind: "primary"; label: F.t("Make the draft invoice"); keys: "F"; onClicked: hv.invoice() }
            Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                text: F.t("The hours stay linked to the draft and are not billed twice. If the draft is deleted, they go back to unbilled. Hours from Toggl or Harvest: ask your agent to import them.") }
            CliHint { width: parent.width; elideCmd: true; cmd: "factum invoice new --client " + (hv.billClient || "…") + " --from-time " + hv.month }
        }
    }
}

// Expenses. The quarter's list and, on the right, quick entry: drop the PDF, supplier, date,
// category and the receipt total; factum works out the net and VAT and flags anything that
// doesn't add up (`expense add`). Usually your agent records them by reading the PDF.
// Keys: ↑↓ move · N quick entry · A attach the receipt · Del delete · [ ] quarter.
import QtQuick
import QtQuick.Dialogs
import Factum

FocusScope {
    id: ex
    property string period: Core.today.slice(0, 4) + "-Q" + Math.ceil(Number(Core.today.slice(5, 7)) / 3)
    property bool onlyMissing: false
    property var items: []
    property var rep: null
    property var cats: []
    property int cursor: 0
    property var errors: ({})
    property string attach: ""
    property string catKey: ""
    readonly property var current: items.length ? items[Math.min(cursor, items.length - 1)] : null
    readonly property var keys: items.length === 0 ? [["N", F.t("new")], ["[ ]", F.t("quarter")]]
        : [["↑↓", F.t("move")], ["N", F.t("new")], ["A", F.t("attach")], ["[ ]", F.t("quarter")]]
    readonly property var help: [[F.t("Expenses"), [["↑↓ J K", F.t("move")], ["N", F.t("quick entry")], ["A", F.t("attach the receipt")], ["Del", F.t("delete the expense")],
                                                   ["[ ]", F.t("previous / next quarter")], ["Ctrl ↵", F.t("save the new expense")]]]]
    readonly property string status: rep ? F.tf("%1 · %2 · deductible VAT %3", period, F.tn(items.length, "%1 expense", "%1 expenses"), F.money(rep.purchases.deductible_tax, rep.currency)) : ""
    function probe() { return { period: period, count: items.length, current: current ? current.id : "", missing: items.filter(i => !i.attachment).length, errors: errors } }

    function load() {
        const args = ["expense", "list", "--period", period]
        if (onlyMissing) args.push("--no-attachment")
        const r = F.run(args)
        items = r.ok ? r.data.items : []
        const p = F.run(["report", "period", period])
        rep = p.ok ? p.data : null
        if (win.ident) { const i = items.findIndex(e => e.id === win.ident); if (i >= 0) cursor = i }
    }
    function shift(d) {
        let y = Number(period.slice(0, 4)), q = Number(period.slice(6)) + d
        if (q < 1) { q = 4; y-- } else if (q > 4) { q = 1; y++ }
        period = y + "-Q" + q; cursor = 0; load()
    }
    function catName(k) { const c = cats.find(x => x.key === k); return c ? c.name : (k || "") }
    Timer { id: reload; interval: 120; onTriggered: ex.load() }
    Connections { target: Core; function onRevisionChanged() { reload.restart() } }
    Component.onCompleted: {
        const c = F.run(["expense", "categories"]); cats = c.ok ? c.data.items : []
        load()
    }

    function move(d) { cursor = Math.max(0, Math.min(items.length - 1, cursor + d)) }
    function save() {
        sink.forceActiveFocus()
        const args = ["expense", "add", "--supplier", supplier.text.trim(), "--total", Num.parse(total.text)]
        if (date.text.trim()) args.push("--date", F.parseDate(date.text))
        if (catKey) args.push("--category", catKey)
        if (sCountry.text.trim()) args.push("--country", sCountry.text.trim())
        if (sVat.text.trim()) args.push("--vat-id", sVat.text.trim())
        if (attach) args.push("--attach", attach)
        const env = F.run(args)
        if (!env.ok) { const e = {}; e[env.error.field || "total"] = F.err(env); errors = e; win.notify(F.err(env), true); return }
        errors = ({})
        const e = env.data.expense || env.data
        win.notify(F.tf("Saved: %1 · net %2 + VAT %3", e.supplier, F.amount(e.base), F.amount(e.tax)) + ((env.warnings || []).length ? " · " + F.msg(env.warnings[0].message) : ""))
        supplier.text = ""; total.text = ""; sCountry.text = ""; sVat.text = ""; attach = ""; date.text = F.date(Core.today)
        supplier.forceActiveFocus()
    }
    function chooseCategory() {
        win.pick({ title: F.t("Category"), current: ex.catKey, options: cats.map(c => ({ value: c.key, label: c.name, detail: c.key })),
                   hint: F.t("The list is a text file: ~/.config/factum/expense-categories.toml") }, k => { ex.catKey = k; category.value = ex.catName(k) })
    }
    function attachTo(path) {
        if (!current || !path) return
        win.act(["expense", "attach", current.id, path], null, () => win.notify(F.tf("Receipt attached to %1", current.id)))
    }
    function remove() {
        if (!current) return
        win.act(["expense", "delete", current.id], (p, w) => ({ title: F.tf("Delete expense %1?", current.id),
            intro: F.tf("%1 · %2 · %3. Its receipt stays in the store.", current.supplier, F.date(current.date), F.money(current.payable, current.currency)), confirmLabel: F.t("Delete") }),
            () => win.notify(F.t("Expense deleted")))
    }
    FileDialog { id: picker; title: F.t("The receipt"); nameFilters: [F.t("Receipts") + " (*.pdf *.png *.jpg *.jpeg)"]
        property bool forNew: true
        onAccepted: { const p = String(selectedFile).replace(/^file:\/\//, ""); if (forNew) ex.attach = decodeURIComponent(p); else ex.attachTo(decodeURIComponent(p)) } }

    Item { id: sink }
    Shortcut { sequences: ["Down", "J"]; enabled: !win.modal && !ex.typing; onActivated: ex.move(1) }
    Shortcut { sequences: ["Up", "K"]; enabled: !win.modal && !ex.typing; onActivated: ex.move(-1) }
    Shortcut { sequence: "N"; enabled: !win.modal; onActivated: supplier.forceActiveFocus() }
    Shortcut { sequence: "A"; enabled: !win.modal && !!ex.current; onActivated: { picker.forNew = false; picker.open() } }
    Shortcut { sequence: "Del"; enabled: !win.modal && !ex.typing && !!ex.current; onActivated: ex.remove() }
    Shortcut { sequence: "["; enabled: !win.modal; onActivated: ex.shift(-1) }
    Shortcut { sequence: "]"; enabled: !win.modal; onActivated: ex.shift(1) }
    Shortcut { sequences: ["Ctrl+Return", "Ctrl+Enter"]; enabled: !win.modal; onActivated: ex.save() }
    readonly property bool typing: !!(Window.activeFocusItem && String(Window.activeFocusItem).indexOf("TextInput") >= 0)
    Keys.onEscapePressed: { if (typing) sink.forceActiveFocus(); else win.go("invoices") }

    Item {
        id: main
        width: parent.width - aside.width; height: parent.height
        ViewHeader {
            id: header
            crumb: ex.period
            title: F.t("Expenses")
            Row { spacing: 6; anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                FilterChip { label: F.t("All"); active: !ex.onlyMissing; onClicked: { ex.onlyMissing = false; ex.load() } }
                FilterChip { label: F.t("No receipt"); kind: "warn"; count: ex.rep ? String(ex.rep.purchases.without_attachment) : ""; active: ex.onlyMissing
                    onClicked: { ex.onlyMissing = true; ex.cursor = 0; ex.load() } }
                FilterChip { label: "‹"; onClicked: ex.shift(-1) } FilterChip { label: "›"; onClicked: ex.shift(1) } }
        }
        TableHead { id: head; anchors.top: header.bottom; width: parent.width
            cols: [[F.t("Date"), 86], [F.t("Supplier"), -1], [F.t("Net"), 108, "r"], [F.t("VAT"), 64, "r"], [F.t("Total"), 78, "r"], [F.t("Receipt"), 64]] }
        ListView {
            id: list
            anchors { top: head.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            clip: true; model: ex.items; currentIndex: ex.cursor; highlightMoveDuration: 0; boundsBehavior: Flickable.StopAtBounds
            delegate: Item {
                id: er
                required property var modelData
                required property int index
                readonly property bool cur: index === ex.cursor
                width: ListView.view.width; height: 42
                Rectangle { anchors.fill: parent; color: er.cur ? Theme.fillCursor : hov.hovered ? Theme.fillHover : "transparent" }
                Rectangle { visible: er.cur; width: 2; height: parent.height; color: Theme.accent }
                Mono { x: Theme.gutter; width: 86; anchors.verticalCenter: parent.verticalCenter; text: F.date(er.modelData.date); font.pixelSize: Theme.fsSmall; color: Theme.text2; elide: Text.ElideRight }
                Column { x: Theme.gutter + 86 + 12; width: parent.width - x - 74 - 64 - 78 - 64 - 4 * 12 - Theme.gutter; anchors.verticalCenter: parent.verticalCenter; spacing: 1
                    Row { spacing: 6
                        Txt { text: er.modelData.supplier; color: Theme.strong; elide: Text.ElideRight }
                        Mono { text: er.modelData.country || ""; font.pixelSize: Theme.fsMonoSmall; color: Theme.text2; anchors.baseline: parent.children[0].baseline } }
                    Txt { width: parent.width; elide: Text.ElideRight; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                        text: ex.catName(er.modelData.category)
                              + (er.modelData.reverse_charge ? " · " + F.t("self-assessed") : "")
                              + (er.modelData.taxes.length ? " · " + F.tf("VAT %1", er.modelData.taxes.map(t => F.pct(t.rate)).join(" + ")) : "")
                              + (er.modelData.withholding_rate ? " · " + F.tf("withholding %1", F.pct(er.modelData.withholding_rate)) : "") } }
                Row { anchors.right: parent.right; anchors.rightMargin: Theme.gutter; anchors.verticalCenter: parent.verticalCenter; spacing: 12; layoutDirection: Qt.RightToLeft
                    Item { width: 64; height: 16
                        Row { visible: !!er.modelData.attachment; spacing: 5; anchors.verticalCenter: parent.verticalCenter
                            Check { state: "done"; scale: 0.85 } Txt { text: "PDF"; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 } }
                        Row { visible: !er.modelData.attachment; spacing: 5; anchors.verticalCenter: parent.verticalCenter
                            StatusIcon { kind: "warn"; color: Theme.strong; knockout: Theme.bg } Txt { text: F.t("missing"); font.pixelSize: Theme.fsSmall; font.weight: Font.DemiBold; color: Theme.strong } } }
                    Column { width: 78; anchors.verticalCenter: parent.verticalCenter
                        Mono { width: 78; horizontalAlignment: Text.AlignRight; text: F.amount(er.modelData.payable); color: Theme.strong }
                        Mono { visible: er.modelData.withheld !== "0.00"; width: 78; horizontalAlignment: Text.AlignRight; text: "−" + F.amount(er.modelData.withheld); font.pixelSize: Theme.fsMonoSmall - 1; color: Theme.text2 } }
                    Mono { width: 64; horizontalAlignment: Text.AlignRight; text: F.amount(er.modelData.tax); color: er.modelData.reverse_charge ? Theme.text2 : Theme.text; anchors.verticalCenter: parent.verticalCenter }
                    Mono { width: 74; horizontalAlignment: Text.AlignRight; text: F.amount(er.modelData.base); anchors.verticalCenter: parent.verticalCenter } }
                Hr { anchors.bottom: parent.bottom; width: parent.width }
                HoverHandler { id: hov }
                TapHandler { onTapped: { ex.cursor = er.index; sink.forceActiveFocus() } }
            }
            footer: Item { width: list.width; height: 44
                Txt { x: Theme.gutter; anchors.verticalCenter: parent.verticalCenter; visible: ex.items.length === 0
                    text: ex.onlyMissing ? F.t("Every expense has its receipt.") : F.t("No expenses in this quarter."); color: Theme.text2 }
                CliHint { x: Theme.gutter; anchors.verticalCenter: parent.verticalCenter; visible: ex.items.length > 0; cmd: "factum expense list --period " + ex.period } }
        }
    }

    // ── Quick entry
    Rectangle {
        id: aside
        visible: ex.width > 900
        anchors.right: parent.right; width: visible ? Math.min(360, ex.width * 0.33) : 0; height: parent.height; color: Theme.surface
        Rectangle { width: 1; height: parent.height; color: Theme.line }
        Column {
            x: 18; y: 16; width: parent.width - 36; spacing: 12
            Caps { text: F.t("Quick entry") }
            Rectangle {
                id: drop
                width: parent.width; height: 74; radius: Theme.radiusSmall; color: dropArea.containsDrag ? Theme.fillSelected : "transparent"
                border.width: 1; border.color: Theme.lineStrong
                Column { anchors.centerIn: parent; spacing: 4; width: parent.width - 24
                    Txt { width: parent.width; horizontalAlignment: Text.AlignHCenter; elide: Text.ElideMiddle; font.pixelSize: Theme.fsSmall
                        text: ex.attach ? ex.attach.replace(/^.*\//, "") : F.t("Drop the PDF or photo here"); color: ex.attach ? Theme.strong : Theme.text }
                    Txt { width: parent.width; horizontalAlignment: Text.AlignHCenter; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                        text: ex.attach ? F.t("it is copied into factum's store") : F.t("or click to choose it") } }
                DropArea { id: dropArea; anchors.fill: parent
                    onDropped: (d) => { if (d.hasUrls) ex.attach = decodeURIComponent(String(d.urls[0]).replace(/^file:\/\//, "")) } }
                TapHandler { onTapped: { picker.forNew = true; picker.open() } }
            }
            FieldInput { id: supplier; objectName: "supplier"; width: parent.width; label: F.t("Supplier"); placeholder: "Nordhost GmbH"; resync: false
                error: ex.errors.supplier || "" }
            Row { spacing: 12; width: parent.width
                FieldInput { id: sCountry; width: 110; label: F.t("Their country"); mono: true; placeholder: win.issuer && win.issuer.country ? win.issuer.country : ""; resync: false
                    error: ex.errors.country || "" }
                FieldInput { id: sVat; width: parent.width - 122; label: F.t("Their VAT number"); mono: true; placeholder: F.t("on the invoice"); resync: false
                    error: ex.errors.vat_id || "" } }
            Row { spacing: 12; width: parent.width
                FieldInput { id: date; width: 130; label: F.t("Date"); mono: true; value: F.date(Core.today); resync: false; error: ex.errors.date || "" }
                FieldInput { id: category; width: parent.width - 142; label: F.t("Category"); chevron: true; placeholder: F.t("choose")
                    onActivated: ex.chooseCategory() }
            }
            FieldInput { id: total; objectName: "total"; width: parent.width; label: F.t("Receipt total, VAT included"); mono: true; align: Text.AlignRight; resync: false; passEnter: true
                error: ex.errors.total || ex.errors.base || "" }
            Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                text: F.t("factum works out the net and the VAT from the supplier's country, suggests self-assessment for EU suppliers and warns if it looks repeated.") }
            ActionButton { kind: "primary"; label: F.t("Save expense"); keys: "Ctrl ↵"; onClicked: ex.save() }
            CliHint { width: parent.width; elideCmd: true; cmd: "factum expense add --supplier … --total … --attach …" }
        }
        Keys.onReturnPressed: ex.save()
        Keys.onEnterPressed: ex.save()
    }
}

// This quarter. Read-only: what `report period` says (sales by tax situation, expenses,
// indicative VAT and the EC sales list) and "what's missing" before sending it to the
// accountant. X builds the ZIP (`export period`). The app doesn't file tax returns.
// Keys: [ ] previous / next quarter · X export.
import QtQuick
import Factum

FocusScope {
    id: qv
    property string period: Core.today.slice(0, 4) + "-Q" + Math.ceil(Number(Core.today.slice(5, 7)) / 3)
    property var rep: null
    property var drafts: []
    property var noReceipt: []
    property string exported: ""
    readonly property string cur: rep ? rep.currency : "EUR"
    readonly property var keys: [["[ ]", F.t("previous / next")], ["X", F.t("export")]]
    readonly property var help: [[F.t("Quarter"), [["[", F.t("previous quarter")], ["]", F.t("next quarter")], ["X", F.t("export for your adviser")]]]]
    readonly property string status: rep ? F.tf("%1 · VAT result %2 · %3", period, F.money(rep.vat.result, cur), F.tn((rep.warnings || []).length, "%1 warning", "%1 warnings")) : ""
    function probe() { return { period: period, result: rep ? rep.vat.result : "", ecsl: rep ? rep.ecsl.length : 0, matches: rep ? rep.ecsl_matches_sales : null, warnings: rep ? rep.warnings.length : 0, exported: exported } }

    function load() {
        const r = F.run(["report", "period", period])
        rep = r.ok ? r.data : null
        if (!r.ok) win.notify(F.err(r), true)
        const d = F.run(["invoice", "list", "--status", "draft"])
        drafts = d.ok ? d.data.items : []
        const e = F.run(["expense", "list", "--period", period, "--no-attachment"])
        noReceipt = e.ok ? e.data.items : []
    }
    function shift(d) {
        let y = Number(period.slice(0, 4)), q = Number(period.slice(6)) + d
        if (q < 1) { q = 4; y-- } else if (q > 4) { q = 1; y++ }
        period = y + "-Q" + q
        exported = ""
        load()
    }
    function exportZip() {
        win.act(["export", "period", period], null, e => {
            exported = e.data.path || e.data.zip || ""
            win.notify(F.tf("Ready for your adviser: %1", exported.replace(/^\/home\/[^/]+/, "~")))
        })
    }
    Timer { id: reload; interval: 120; onTriggered: qv.load() }
    Connections { target: Core; function onRevisionChanged() { reload.restart() } }
    Component.onCompleted: load()
    Shortcut { sequence: "["; enabled: !win.modal; onActivated: qv.shift(-1) }
    Shortcut { sequence: "]"; enabled: !win.modal; onActivated: qv.shift(1) }
    Shortcut { sequence: "X"; enabled: !win.modal; onActivated: qv.exportZip() }

    readonly property var sales: rep ? rep.sales.by_treatment : ({})
    function sale(t) { return sales[t] || { count: 0, base: "0.00", tax: "0.00" } }

    Item {
        id: main
        width: parent.width - aside.width; height: parent.height
        ViewHeader {
            id: header
            crumb: rep ? F.date(rep.period.start) + " – " + F.date(rep.period.end) : ""
            title: qv.period
            sub: F.t("read only: factum does not file returns")
            Row { spacing: 6; anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                FilterChip { label: "‹ " + F.t("previous"); onClicked: qv.shift(-1) }
                FilterChip { label: F.t("next") + " ›"; onClicked: qv.shift(1) } }
        }
        Flickable {
            anchors { top: header.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            contentHeight: body.implicitHeight + 32; clip: true; boundsBehavior: Flickable.StopAtBounds
            Column {
                id: body; x: Theme.gutter; y: 16; width: parent.width - 2 * Theme.gutter; spacing: 0
                Flow {
                    width: parent.width; spacing: 36
                    BigFigure { label: F.t("Output VAT"); value: qv.rep ? F.amount(qv.rep.vat.output) : "—"; currency: F.symbol(qv.cur)
                        hint: F.t("sales + self-assessed") }
                    BigFigure { label: F.t("Input VAT"); value: qv.rep ? F.amount(qv.rep.vat.input) : "—"; currency: F.symbol(qv.cur)
                        hint: F.t("deductible on expenses") }
                    BigFigure { label: F.t("To pay · indicative"); value: qv.rep ? F.amount(qv.rep.vat.result) : "—"; currency: F.symbol(qv.cur)
                        hint: F.t("if nothing changes before the end") }
                }
                Item { width: 1; height: 18 }
                TableHead { width: parent.width; pad: 0; cols: [[F.t("Sales by tax situation"), -1], [F.t("Inv."), 44, "r"], [F.t("Net"), 124, "r"], [F.t("VAT"), 84, "r"]] }
                Repeater {
                    model: ["domestic", "eu-b2b-services", "eu-b2b-goods", "export", "outside-scope", "small-business"].filter(t => !!qv.sales[t])
                    SumRow { required property string modelData; width: body.width; label: F.treatment(modelData)
                        cols: [[qv.sale(modelData).tax === "0.00" ? "—" : F.amount(qv.sale(modelData).tax), 84], [F.amount(qv.sale(modelData).base), 104], [String(qv.sale(modelData).count), 44]] }
                }
                SumRow { width: body.width; total: true; label: F.t("Total sales")
                    cols: [[qv.rep ? F.amount(qv.rep.vat.output) : "", 84], [qv.rep ? F.amount(qv.rep.sales.total_base) : "", 104], ["", 44]] }
                Item { width: 1; height: 14 }
                TableHead { width: parent.width; pad: 0; cols: [[F.t("Expenses"), -1], [F.t("Inv."), 44, "r"], [F.t("Net"), 124, "r"], [F.t("VAT"), 84, "r"]] }
                SumRow { width: body.width; label: F.t("Domestic · deductible VAT")
                    cols: qv.rep ? [[F.amount(qv.rep.purchases.domestic.tax), 84], [F.amount(qv.rep.purchases.domestic.base), 104], [String(qv.rep.purchases.domestic.count), 44]] : [] }
                SumRow { width: body.width; label: F.t("Self-assessed · EU suppliers"); sub: F.t("charged and deducted at once: neutral")
                    cols: qv.rep ? [[F.amount(qv.rep.purchases.reverse_charge.tax), 84], [F.amount(qv.rep.purchases.reverse_charge.base), 104], [String(qv.rep.purchases.reverse_charge.count), 44]] : [] }
                SumRow { visible: !!qv.rep && qv.rep.purchases.withholding !== "0.00"; width: body.width; label: F.t("Withholding you applied")
                    sub: F.t("you pay it to the tax office (Spain: form 111)")
                    cols: qv.rep ? [[F.amount(qv.rep.purchases.withholding), 84], [F.amount(qv.rep.purchases.withholding_base), 104], ["", 44]] : [] }
                Item { width: 1; height: 14 }
                TableHead { visible: !!qv.rep && qv.rep.ecsl.length > 0; width: parent.width; pad: 0
                    cols: [[F.t("EU sales list (Spain: form 349)"), -1], [F.t("VAT number"), 150, "r"], [F.t("Net"), 124, "r"]] }
                Repeater {
                    model: qv.rep ? qv.rep.ecsl : []
                    SumRow { required property var modelData; width: body.width; label: modelData.client
                        sub: modelData.kind === "services" ? F.t("services") : F.t("goods")
                        cols: [[F.amount(modelData.amount), 104], [modelData.vat_id, 150]] }
                }
                SumRow { visible: !!qv.rep && qv.rep.ecsl.length > 0; width: body.width; total: true; label: F.t("Matches EU B2B sales")
                    cols: [[qv.rep && qv.rep.ecsl_matches_sales ? "✓" : "✗", 104], ["", 150]] }
                Item { width: 1; height: 12 }
                CliHint { cmd: "factum report period " + qv.period }
            }
        }
    }

    Rectangle {
        id: aside
        visible: qv.width > 900
        anchors.right: parent.right; width: visible ? Math.min(380, qv.width * 0.34) : 0; height: parent.height; color: Theme.surface
        Rectangle { width: 1; height: parent.height; color: Theme.line }
        Flickable {
            anchors.fill: parent; contentHeight: side.implicitHeight + 32; clip: true; boundsBehavior: Flickable.StopAtBounds
            Column {
                id: side; x: 18; y: 18; width: aside.width - 36; spacing: 10
                Caps { text: F.tf("What is missing · %1", qv.rep ? qv.rep.warnings.length : 0) }
                Repeater {
                    model: qv.rep ? qv.rep.warnings : []
                    Row { required property var modelData; spacing: 10; width: side.width
                        StatusIcon { kind: "warn"; color: Theme.strong; knockout: Theme.bg }
                        Txt { width: parent.width - 24; wrapMode: Text.WordWrap; text: F.msg(modelData.message); font.pixelSize: Theme.fsSmall; color: Theme.strong } }
                }
                // What can be fixed from here.
                Repeater {
                    model: qv.noReceipt
                    Item { required property var modelData; width: side.width; height: 26
                        Txt { x: 24; width: parent.width - 120; elide: Text.ElideRight; anchors.verticalCenter: parent.verticalCenter
                            text: modelData.supplier + " · " + F.date(modelData.date); font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 }
                        ActionButton { anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; height: 24; kind: "secondary"; label: F.t("Attach")
                            onClicked: win.go("expenses", modelData.id) } }
                }
                Repeater {
                    model: qv.drafts
                    Item { required property var modelData; width: side.width; height: 26
                        Txt { x: 24; width: parent.width - 120; elide: Text.ElideRight; anchors.verticalCenter: parent.verticalCenter
                            text: modelData.id + " · " + modelData.client.name; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 }
                        ActionButton { anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; height: 24; kind: "secondary"; label: F.t("Open")
                            onClicked: win.open(modelData.id) } }
                }
                Row { visible: !!qv.rep && qv.rep.warnings.length === 0; spacing: 10
                    Check { state: "done" } Txt { text: F.t("Nothing missing"); font.pixelSize: Theme.fsSmall; color: Theme.text2 } }
                Item { width: 1; height: 4 }
                Caps { text: F.t("Checked") }
                Repeater {
                    model: qv.rep ? [F.t("Numbering without gaps (issuing never leaves any)"),
                                     qv.rep.ecsl_matches_sales ? F.t("EU sales list = EU B2B sales") : "",
                                     F.t("Expenses counted by their date")].filter(x => x !== "") : []
                    Row { required property string modelData; spacing: 10; width: side.width
                        Check { state: "done" }
                        Txt { width: parent.width - 24; wrapMode: Text.WordWrap; text: modelData; font.pixelSize: Theme.fsSmall; color: Theme.text2 } }
                }
                // Information, not a check: no box (an empty one read as a check that failed).
                Row { spacing: 10; width: side.width
                    Item { width: 14; height: 14 }
                    Txt { width: parent.width - 24; wrapMode: Text.WordWrap; text: qv.rep ? F.tf("Collected in the quarter: %1 (it does not change VAT)", F.money(qv.rep.collected, qv.cur)) : ""; font.pixelSize: Theme.fsSmall; color: Theme.text2 } }
                Item { width: 1; height: 8 }
                Hr { width: parent.width }
                Caps { text: F.t("For your adviser") }
                Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                    text: F.t("A ZIP with the summary, issued and received invoices (CSV and JSON), payments, PDFs and receipts.") }
                ActionButton { width: parent.width; kind: "primary"; label: F.t("Export for your adviser"); keys: "X"; onClicked: qv.exportZip() }
                Mono { visible: qv.exported !== ""; width: parent.width; wrapMode: Text.WrapAnywhere; text: qv.exported.replace(/^\/home\/[^/]+/, "~"); font.pixelSize: Theme.fsSmall - 1; color: Theme.strong }
                Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                    text: F.t("It can be exported with warnings: they are written down in summary.json.") }
                CliHint { cmd: "factum export period " + qv.period }
            }
        }
    }
}

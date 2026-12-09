// Draft editor, with the live PDF on the right.
// Each field is saved on leaving it (`factum invoice edit …`, `edit-line`, `add-line`): there's no
// "save" to forget. Totals, taxes, warnings and number come from factum, never from here.
// Keys: Ctrl ↵ issue · Ctrl L new line · Ctrl ⌫ remove line · V preview · Esc back.
import QtQuick
import Factum

FocusScope {
    id: ed
    readonly property string id: win.ident
    property var doc: null
    property var check: null           // `invoice issue --dry-run`: the number it will get and the warnings
    property string png: ""
    property int pngRev: 0
    property var errors: ({})
    property var made: null            // who created it (history)
    property bool preview: true
    property int focusLine: -1
    readonly property bool quote: doc ? doc.kind === "quote" : false
    readonly property bool credit: doc ? doc.kind === "credit_note" : false
    readonly property string cmdKind: quote ? "quote" : "invoice"
    readonly property var keys: [["Ctrl ↵", F.t("issue")], ["Ctrl L", F.t("line")], ["Tab", F.t("field")], ["V", F.t("preview")], ["Esc", F.t("back")]]
    readonly property var help: [[F.t("Draft"), [["Ctrl ↵", F.t("issue…")], ["Ctrl L", F.t("new line")], ["Ctrl ⌫", F.t("remove the line")],
                                                ["Tab", F.t("next field")], ["↵ / Space", F.t("open a list")], ["V", F.t("show or hide the preview")],
                                                ["Ctrl Del", F.t("delete the draft")], ["Esc", F.t("leave the field, then back")]]]]
    readonly property string status: doc ? F.tf("draft %1 · saved · %2", doc.id, F.money(doc.totals.payable, doc.currency)) : ""
    function probe() {
        return { id: id, lines: doc ? doc.lines.length : 0, payable: doc ? doc.totals.payable : "", client: doc && doc.buyer ? doc.buyer.slug : "",
                 next: check && check.ok ? check.data.number : "", warnings: check ? (check.warnings || []).length : 0, errors: errors, png: png }
    }

    // ── Data
    function load() {
        const env = F.run([cmdKindOf(id), "show", id])
        if (!env.ok) { win.notify(F.err(env), true); win.go("invoices"); return }
        if (env.data.status !== "draft") { win.go("invoice", env.data.id); return }
        doc = env.data
        check = F.run([cmdKind, "issue", id, "--dry-run"])
        const p = F.run([cmdKind, "pdf", id, "--png"])
        if (p.ok) { png = p.data.path; pngRev++ }
        if (made === null) {
            const log = F.run(["log", "--invoice", id, "--limit", "200"])
            const c = log.ok ? log.data.items.filter(x => x.action.endsWith(".create") || x.action.endsWith("duplicate") || x.action === "time.invoice").pop() : null
            made = c || {}
        }
    }
    function cmdKindOf(x) { return x.startsWith("P-") ? "quote" : "invoice" }
    Timer { id: reload; interval: 120; onTriggered: ed.load() }
    Connections { target: Core; function onRevisionChanged() { reload.restart() } }
    Component.onCompleted: { load(); idle() }

    // Makes a change and leaves the error next to the field if factum rejects it.
    function change(key, args) {
        const env = F.run(args)
        const e = Object.assign({}, errors)
        if (env.ok) delete e[key]
        else e[key] = F.err(env)
        errors = e
        if (!env.ok) win.notify(F.err(env), true)
        return env.ok
    }
    function edit(key, flag, value) { change(key, [cmdKind, "edit", id, flag, value]) }
    function editLine(n, key, flag, value) { change("l" + n + key, [cmdKind, "edit-line", id, String(n), flag, value]) }

    function chooseClient() {
        const env = F.run(["client", "list"])
        if (!env.ok) return
        win.pick({ title: F.t("Client"), current: doc && doc.buyer ? doc.buyer.slug : "",
                   options: env.data.items.filter(c => !c.archived).map(c => ({ value: c.slug, label: c.name, detail: c.country + (c.vat_id ? " · " + c.vat_id : ""),
                                                                                sub: F.treatment(c.treatment_in_effect) })),
                   create: win.createClient(s => edit("client", "--client", s)) },
                 s => edit("client", "--client", s))
    }
    readonly property var treatments: ["domestic", "eu-b2b-services", "eu-b2b-goods", "export", "outside-scope", "small-business"]
    function chooseTreatment() {
        const opts = [{ value: "auto", label: F.t("As the client's"), sub: F.t("factum suggests it from the country and VAT number") }]
            .concat(treatments.map(t => ({ value: t, label: F.treatment(t) })))
        win.pick({ title: F.t("Tax situation"), current: doc ? doc.treatment : "", options: opts,
                   hint: F.t("Mixing \"outside the scope\" with other categories is not allowed (EN 16931). More situations: ~/.config/factum/taxes.d/") },
                 t => edit("treatment", "--treatment", t))
    }
    function chooseLanguage() {
        win.pick({ title: F.t("Language of the PDF"), current: doc ? doc.language : "",
                   options: ["en", "es", "de", "fr", "it", "pt", "nl", "pl"].map(l => ({ value: l, label: F.language(l), detail: l })) },
                 l => edit("language", "--language", l))
    }
    function chooseLineTax(n) {
        const opts = [
            { value: "auto", label: F.t("As the invoice"), sub: doc ? F.treatment(doc.treatment) : "" },
            { value: "general", label: F.t("Standard VAT rate") },
            { value: "reduced", label: F.t("Reduced VAT rate") },
            { value: "super_reduced", label: F.t("Super-reduced VAT rate") },
            { value: "E", label: F.t("Exempt"), detail: "E" },
            { value: "O", label: F.t("Outside the scope of VAT"), detail: "O" }]
        win.pick({ title: F.tf("Tax of line %1", n), options: opts,
                   hint: F.t("Rates are your country's (to change them: ~/.config/factum/taxes.d/). Mixing \"outside the scope\" with other categories is not allowed (EN 16931).") }, v => {
            if (v === "auto") change("l" + n + "tax", [cmdKind, "edit-line", id, String(n), "--category", "auto"])
            else if (v === "E" || v === "O") change("l" + n + "tax", [cmdKind, "edit-line", id, String(n), "--category", v])
            else change("l" + n + "tax", [cmdKind, "edit-line", id, String(n), "--category", "S", "--rate", v])
        })
    }
    // Units a person picks in the window (UN/ECE codes; others, from an item or the terminal, show their code).
    readonly property var units: [["C62", F.t("unit|unit")], ["HUR", F.t("unit|hour")], ["DAY", F.t("unit|day")], ["MON", F.t("unit|month")]]
    function unitName(code) {
        const u = units.find(x => x[0] === (code || "C62"))
        return u ? u[1] : code
    }
    // The new line's unit: the one you chose for it, else the last one you chose or added, else the
    // last line's.
    property string newUnit: ""
    readonly property string nextUnit: newUnit || win.lastUnit || (doc && doc.lines.length ? (doc.lines[doc.lines.length - 1].unit || "C62") : "C62")
    function chooseUnit(current, chosen) {
        win.pick({ title: F.t("Unit"), current: current || "C62", options: units.map(u => ({ value: u[0], label: u[1], detail: u[0] })),
                   hint: F.t("On the PDF in the invoice's language. Other units: --unit in the terminal (UN/ECE codes).") }, chosen)
    }
    function addLine() {
        if (newName.text.trim() === "" && newPrice.text.trim() === "") return
        const args = [cmdKind, "add-line", id, "--name", newName.text.trim(), "--quantity", Num.parse(newQty.text || "1"), "--unit", nextUnit, "--price", Num.parse(newPrice.text)]
        if (change("new", args)) {
            win.lastUnit = nextUnit; newUnit = ""
            newName.text = ""; newQty.text = ""; newPrice.text = ""
            newName.forceActiveFocus()
        }
    }
    function removeLine(n) {
        if (n < 1) return
        if (change("l" + n, [cmdKind, "remove-line", id, String(n)])) win.notify(F.tf("Line %1 removed", n))
    }
    function issue() {
        idle()   // whatever is being typed gets saved first
        win.act([cmdKind, "issue", id], Dialogs.issue, e => {
            win.notify(F.tf("Issued as %1", e.data.number))
            win.go("invoice", e.data.number)
        })
    }
    function remove() { win.act([cmdKind, "delete", id], Dialogs.remove, () => { win.notify(F.tf("Draft %1 deleted", id)); win.go("invoices") }) }

    Shortcut { sequences: ["Ctrl+Return", "Ctrl+Enter"]; enabled: !win.modal; onActivated: ed.issue() }
    Shortcut { sequence: "Ctrl+L"; enabled: !win.modal; onActivated: newName.forceActiveFocus() }
    Shortcut { sequence: "Ctrl+S"; enabled: !win.modal; onActivated: { ed.idle(); win.notify(F.t("Saved: every field is saved when you leave it.")) } }
    Shortcut { sequence: "Ctrl+Backspace"; enabled: !win.modal && ed.focusLine > 0; onActivated: ed.removeLine(ed.focusLine) }
    Shortcut { sequence: "Ctrl+Del"; enabled: !win.modal; onActivated: ed.remove() }
    Shortcut { sequence: "V"; enabled: !win.modal; onActivated: ed.preview = !ed.preview }
    // Where focus goes when a field is released (Esc, before issuing): this saves what was typed.
    Item { id: sink; objectName: "editorIdle"; activeFocusOnTab: false }
    function idle() { sink.forceActiveFocus() }
    Keys.onEscapePressed: {
        if (sink.activeFocus) win.go(ed.quote ? "quotes" : "invoices", ed.id)
        else idle()
    }

    // ── Form
    Item {
        id: main
        width: parent.width - (aside.visible ? aside.width : 0); height: parent.height
        ViewHeader {
            id: header
            crumb: (ed.quote ? F.t("Quotes") : F.t("Invoices")) + "  /  " + F.tf(ed.credit ? "credit note draft %1" : "draft %1", ed.id)
            title: ed.doc && ed.doc.buyer ? ed.doc.buyer.name : F.t("New invoice")
            titleExtra: [
                Row { spacing: 5; anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                    StatusIcon { kind: "draft"; anchors.verticalCenter: parent.verticalCenter }
                    Txt { text: F.t("Draft"); font.pixelSize: Theme.fsSmall; color: Theme.text2 } } ]
            ActionButton { kind: "ghost"; label: F.t("Delete"); keys: "Ctrl Del"; onClicked: ed.remove() }
            ActionButton { kind: "primary"; label: ed.quote ? F.t("Issue quote…") : F.t("Issue…"); keys: "Ctrl ↵"; onClicked: ed.issue() }
        }
        Flickable {
            id: flick
            anchors { top: header.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            contentHeight: form.implicitHeight + 28
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            Column {
                id: form; x: Theme.gutter; y: 12; width: flick.width - 2 * Theme.gutter; spacing: 12
                // Who prepared it.
                Row {
                    visible: !!(ed.made && ed.made.actor)
                    spacing: 6; height: 16
                    AgentMark { agent: ed.made && ed.made.actor === "agent"; verb: ed.made && ed.made.at ? F.tf("prepared it on %1", F.date(ed.made.at.slice(0, 10))) : "" }
                    Txt { text: ed.made && ed.made.actor === "agent" && ed.made.summary ? "· " + F.msg(ed.made.summary) : ""; font.pixelSize: Theme.fsSmall; color: Theme.text2; elide: Text.ElideRight; width: form.width - 260 }
                }
                Row { spacing: 12; width: parent.width
                    FieldInput { id: clientField; objectName: "client"; width: Math.min(320, parent.width * 0.45); label: F.t("Client"); chevron: true
                        value: ed.doc && ed.doc.buyer ? ed.doc.buyer.name : ""; placeholder: F.t("Choose a client")
                        suffix: ed.doc && ed.doc.buyer ? ed.doc.buyer.address.country : ""; error: ed.errors.client || ""
                        onActivated: ed.chooseClient() }
                    FieldInput { objectName: "treatment"; width: parent.width - clientField.width - 12; label: F.t("Tax situation"); chevron: true
                        note: F.t("from the client unless you change it")
                        value: ed.doc ? F.treatment(ed.doc.treatment) : ""; error: ed.errors.treatment || ""
                        onActivated: ed.chooseTreatment() }
                }
                Row { spacing: 12; width: parent.width
                    FieldInput { width: 146; label: F.t("Date"); readOnly: true; value: F.t("on issue · today") }
                    FieldInput { objectName: "due"; width: 120; label: ed.quote ? F.t("Valid until") : F.t("Due"); mono: true
                        value: ed.doc && ed.doc.due_date ? ed.doc.due_date : ""; placeholder: F.t("by terms"); error: ed.errors.due || ""
                        onCommitted: (t) => ed.edit("due", "--due-date", t.trim()) }
                    FieldInput { objectName: "currency"; width: 70; label: F.t("Currency"); mono: true; value: ed.doc ? ed.doc.currency : ""
                        error: ed.errors.currency || ""; onCommitted: (t) => ed.edit("currency", "--currency", t.trim().toUpperCase()) }
                    FieldInput { objectName: "language"; width: 120; label: F.t("PDF language"); chevron: true; value: ed.doc ? F.language(ed.doc.language) : ""
                        error: ed.errors.language || ""; onActivated: ed.chooseLanguage() }
                    FieldInput { objectName: "reference"; width: parent.width - 146 - 120 - 70 - 120 - 48; label: F.t("Their reference"); mono: true
                        value: ed.doc && ed.doc.reference ? ed.doc.reference : ""; placeholder: F.t("PO, order…"); error: ed.errors.reference || ""
                        onCommitted: (t) => ed.edit("reference", "--reference", t.trim()) }
                }
                // Lines
                Column {
                    width: parent.width; spacing: 0
                    readonly property int wQty: 64
                    readonly property int wUnit: 84
                    readonly property int wPrice: 92
                    readonly property int wTax: 112
                    readonly property int wNet: 92
                    readonly property int wName: width - wQty - wUnit - wPrice - wTax - wNet - 5 * 10
                    TableHead { width: parent.width; pad: 0
                        cols: [[F.t("Description"), -1], [F.t("Qty"), parent.wQty, "r"], [F.t("Unit"), parent.wUnit], [F.t("Price"), parent.wPrice, "r"], [F.t("Tax"), parent.wTax], [F.t("Amount"), parent.wNet, "r"]] }
                    Repeater {
                        model: ed.doc ? ed.doc.lines : []
                        FocusScope {
                            id: ln
                            required property var modelData
                            required property int index
                            readonly property int n: index + 1
                            readonly property bool cur: activeFocus
                            onActiveFocusChanged: if (activeFocus) ed.focusLine = n; else if (ed.focusLine === n) ed.focusLine = -1
                            width: parent.width; height: 38
                            Rectangle { x: -Theme.gutter; width: parent.width + 2 * Theme.gutter; height: parent.height; color: ln.cur ? Theme.fillCursor : "transparent" }
                            Rectangle { visible: ln.cur; x: -Theme.gutter; width: 2; height: parent.height; color: Theme.accent }
                            Row {
                                anchors.verticalCenter: parent.verticalCenter; spacing: 10
                                FieldInput { width: ln.parent.wName; boxH: 28; value: ln.modelData.name; error: ed.errors["l" + ln.n + "name"] ? " " : ""
                                    onCommitted: (t) => ed.editLine(ln.n, "name", "--name", t) }
                                FieldInput { width: ln.parent.wQty; boxH: 28; mono: true; align: Text.AlignRight; value: F.dec(ln.modelData.quantity)
                                    error: ed.errors["l" + ln.n + "qty"] ? " " : ""; onCommitted: (t) => ed.editLine(ln.n, "qty", "--quantity", Num.parse(t)) }
                                FieldInput { objectName: "unit" + ln.n; width: ln.parent.wUnit; boxH: 28; chevron: true; value: ed.unitName(ln.modelData.unit)
                                    error: ed.errors["l" + ln.n + "unit"] ? " " : ""
                                    onActivated: ed.chooseUnit(ln.modelData.unit, u => { win.lastUnit = u; ed.editLine(ln.n, "unit", "--unit", u) }) }
                                FieldInput { width: ln.parent.wPrice; boxH: 28; mono: true; align: Text.AlignRight; value: F.amount(ln.modelData.unit_price)
                                    error: ed.errors["l" + ln.n + "price"] ? " " : ""; onCommitted: (t) => ed.editLine(ln.n, "price", "--price", Num.parse(t)) }
                                FieldInput { width: ln.parent.wTax; boxH: 28; chevron: true
                                    value: F.vatShort(ln.modelData.vat.category, ln.modelData.vat.rate); onActivated: ed.chooseLineTax(ln.n) }
                                Mono { width: ln.parent.wNet; height: 28; verticalAlignment: Text.AlignVCenter; horizontalAlignment: Text.AlignRight
                                    text: F.amount(ln.modelData.net); color: Theme.strong }
                            }
                            Hr { anchors.bottom: parent.bottom; width: parent.width }
                        }
                    }
                    // New line: type and ↵.
                    Item {
                        id: newRow
                        width: parent.width; height: 40
                        Row {
                            anchors.verticalCenter: parent.verticalCenter; spacing: 10
                            FieldInput { id: newName; objectName: "newName"; width: newRow.parent.wName; boxH: 28; passEnter: true; resync: false
                                placeholder: "+  " + F.t("New line: description (Ctrl L)") }
                            FieldInput { id: newQty; width: newRow.parent.wQty; boxH: 28; mono: true; align: Text.AlignRight; placeholder: "1"; passEnter: true; resync: false }
                            // Out of the Tab order: quantity → Tab → price stays as fast as before; the unit is remembered.
                            FieldInput { objectName: "newUnit"; width: newRow.parent.wUnit; boxH: 28; chevron: true; value: ed.unitName(ed.nextUnit); activeFocusOnTab: false
                                onActivated: ed.chooseUnit(ed.nextUnit, u => ed.newUnit = u) }
                            FieldInput { id: newPrice; width: newRow.parent.wPrice; boxH: 28; mono: true; align: Text.AlignRight; placeholder: F.t("price"); passEnter: true; resync: false }
                            Txt { width: newRow.parent.wTax; height: 28; verticalAlignment: Text.AlignVCenter; text: F.t("↵ adds it"); font.pixelSize: Theme.fsSmall; color: Theme.text2 }
                        }
                        Keys.onReturnPressed: ed.addLine()
                        Keys.onEnterPressed: ed.addLine()
                    }
                    Txt { visible: !!ed.errors["new"]; width: parent.width; wrapMode: Text.WordWrap; text: ed.errors["new"] || ""; font.pixelSize: Theme.fsSmall; color: Theme.alertText }
                }
                // Notes and withholding | totals
                Row {
                    width: parent.width; spacing: 28
                    Column {
                        width: parent.width - 290 - 28; spacing: 10
                        // Withholding on this invoice (Spain: IRPF). Comes from your details; changed here for this one.
                        readonly property bool spain: !!win.issuer && win.issuer.country === "ES"
                        Row { visible: parent.spain && !ed.quote; spacing: 10
                            Txt { text: F.t("Withholding"); font.pixelSize: Theme.fsSmall; color: Theme.text2; anchors.verticalCenter: parent.verticalCenter }
                            Chips { current: ed.doc && ed.doc.withholding ? ed.doc.withholding.code : ""
                                options: [["", F.t("None")], ["IRPF:pro", F.t("IRPF 15 %")], ["IRPF:pro_start", F.t("IRPF 7 %")]]
                                onChosen: (v) => ed.edit("wh", "--withholding", v) } }
                        Txt { visible: !parent.spain; width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.text2
                            text: ed.doc && ed.doc.withholding ? F.tf("Withholding %1 · %2 applies (from your details and the client).", ed.doc.withholding.code, F.pct(ed.doc.withholding.rate))
                                                              : F.t("No withholding on this invoice.") }
                        FieldInput { objectName: "notes"; width: parent.width; label: F.t("Notes on the PDF"); value: ed.doc && ed.doc.notes ? ed.doc.notes : ""
                            placeholder: F.t("Thank you!"); error: ed.errors.notes || ""; onCommitted: (t) => ed.edit("notes", "--notes", t) }
                    }
                    Column {
                        width: 290; spacing: 6
                        SumLine { label: F.t("Net"); value: ed.doc ? F.amount(ed.doc.totals.net) : "" }
                        Repeater {
                            model: ed.doc ? ed.doc.tax_breakdown : []
                            SumLine { required property var modelData
                                label: modelData.category === "S" ? F.tf("VAT %1", F.pct(modelData.rate)) : F.vat(modelData.category, modelData.rate); value: F.amount(modelData.amount) }
                        }
                        SumLine { visible: !!(ed.doc && ed.doc.withholding); label: F.t("Withholding"); value: ed.doc ? "−" + F.amount(ed.doc.totals.withheld) : "" }
                        Hr { width: parent.width; strong: true }
                        Item { width: parent.width; height: 34
                            Txt { text: ed.doc && ed.doc.kind === "credit_note" ? F.t("Amount corrected") : F.t("Total payable"); font.weight: Font.DemiBold; color: Theme.strong; anchors.verticalCenter: parent.verticalCenter }
                            Row { anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; spacing: 5
                                Mono { id: big; objectName: "total"; text: ed.doc ? F.amount(ed.doc.totals.payable) : ""; font.pixelSize: Theme.fsDisplay; font.weight: Font.Medium; color: Theme.strong }
                                Mono { anchors.baseline: big.baseline; text: ed.doc ? F.symbol(ed.doc.currency) : ""; font.pixelSize: Theme.fsTitle; color: Theme.text2 } } }
                        Txt { anchors.right: parent.right; text: F.t("computed by factum, not by your agent"); font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 }
                    }
                }
                CliHint { cmd: "factum " + ed.cmdKind + " issue " + ed.id }
            }
        }
    }

    component SumLine: Item {
        property string label; property string value
        width: parent ? parent.width : 290; height: 18
        Txt { text: parent.label; font.pixelSize: Theme.fsSmall; color: Theme.text2; anchors.verticalCenter: parent.verticalCenter }
        Mono { anchors.right: parent.right; anchors.rightMargin: 18; text: parent.value; color: Theme.text; anchors.verticalCenter: parent.verticalCenter }
    }

    // ── Preview and "before issuing"
    Rectangle {
        id: aside
        visible: ed.preview && ed.width > 900
        anchors.right: parent.right; width: Math.min(420, ed.width * 0.38); height: parent.height; color: Theme.surface
        Rectangle { width: 1; height: parent.height; color: Theme.line }
        Item { x: 16; width: parent.width - 32; height: 56
            Caps { anchors.verticalCenter: parent.verticalCenter; text: F.tf("Preview · %1 · live", ed.doc ? F.language(ed.doc.language) : "") }
            Row { anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; spacing: 6
                KeyCap { keys: "V" } Txt { text: F.t("hide"); font.pixelSize: Theme.fsSmall; color: Theme.text2 } } }
        Rectangle {
            id: paper
            x: 16; y: 56; width: parent.width - 32; height: width * 1.4142
            color: Theme.paper; border.width: Theme.dark ? 0 : 1; border.color: Theme.line
            Image {
                anchors.fill: parent; anchors.margins: 1
                source: ed.png ? "file://" + ed.png + "?" + ed.pngRev : ""
                cache: false; asynchronous: false; smooth: true; mipmap: true
                fillMode: Image.PreserveAspectFit
            }
        }
        Column {
            x: 16; anchors.top: paper.bottom; anchors.topMargin: 14; width: parent.width - 32; spacing: 7
            Caps { text: F.t("Before issuing · factum check") }
            Row { visible: !!(ed.check && ed.check.ok); spacing: 8; width: parent.width
                Check { state: "done"; anchors.verticalCenter: parent.verticalCenter }
                Txt { text: ed.check && ed.check.ok ? F.tf("Number %1, no gaps in the series", ed.check.data.number) : ""; font.pixelSize: Theme.fsSmall; color: Theme.text2 } }
            Row { visible: !!(ed.check && !ed.check.ok); spacing: 8; width: parent.width
                StatusIcon { kind: "overdue"; color: Theme.alert; knockout: Theme.bg; strongShape: !Theme.alertHasColor; anchors.verticalCenter: parent.verticalCenter }
                Txt { width: parent.width - 24; wrapMode: Text.WordWrap; text: ed.check && !ed.check.ok ? F.err(ed.check) : ""; font.pixelSize: Theme.fsSmall; color: Theme.alertText } }
            // Where to fix it, in the window (the English message names the command for agents).
            Flow { visible: !!(ed.check && !ed.check.ok); width: parent.width; spacing: 6
                readonly property string raw: ed.check && ed.check.error ? ed.check.error.message : ""
                ActionButton { visible: parent.raw.indexOf("factum client edit") >= 0; kind: "secondary"; label: F.t("Complete the client")
                    onClicked: win.go("clients", ed.doc && ed.doc.buyer ? ed.doc.buyer.slug : "") }
                ActionButton { visible: parent.raw.indexOf("factum issuer set") >= 0; kind: "secondary"; label: F.t("Your details")
                    onClicked: win.go("settings") }
                ActionButton { visible: parent.raw.indexOf("factum invoice add-line") >= 0 || parent.raw.indexOf("factum quote add-line") >= 0; kind: "secondary"; label: F.t("Add a line")
                    keys: "Ctrl L"; onClicked: newName.forceActiveFocus() } }
            Repeater {
                model: ed.check ? (ed.check.warnings || []) : []
                Row { required property var modelData; spacing: 8; width: parent.width
                    readonly property var fix: F.fixFor(modelData)
                    Check { state: "warn"; anchors.top: parent.top; anchors.topMargin: 1 }
                    Column { width: parent.width - 24; spacing: 6
                        Txt { width: parent.width; wrapMode: Text.WordWrap; maximumLineCount: 3; elide: Text.ElideRight
                            text: F.msg(modelData.message); font.pixelSize: Theme.fsSmall; color: Theme.strong }
                        ActionButton { visible: !!parent.parent.fix; kind: "secondary"; label: parent.parent.fix ? parent.parent.fix.label : ""
                            onClicked: win.go(parent.parent.fix.view, parent.parent.fix.ident) } } }
            }
            Row { visible: !!(ed.check && ed.check.ok && !(ed.check.warnings || []).length); spacing: 8
                Check { state: "done"; anchors.verticalCenter: parent.verticalCenter }
                Txt { text: F.t("Nothing to warn about"); font.pixelSize: Theme.fsSmall; color: Theme.text2 } }
        }
    }
}

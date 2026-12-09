// Clients: the list with what each one owes and, beside it, their detail: figures
// (`client show`: what they owe, invoiced this year, how long they take to pay), tax details
// edited on leaving the field (`client edit`), how they're invoiced and why, their invoices
// and their history. C new client (`client add`), N new invoice for them.
import QtQuick
import Factum

FocusScope {
    id: cv
    property var clients: []
    property var owed: ({})          // slug → row from `report aging`
    property int cursor: 0
    property var detail: null
    property var summary: null
    property var invoices: []
    property var log: []
    property var errors: ({})
    readonly property var current: clients.length ? clients[Math.min(cursor, clients.length - 1)] : null
    readonly property bool typing: !!(Window.activeFocusItem && String(Window.activeFocusItem).indexOf("TextInput") >= 0)
    readonly property var keys: clients.length === 0 ? [["C", F.t("new client")]] : [["↑↓", F.t("move")], ["N", F.t("new invoice")], ["C", F.t("new client")], ["E", F.t("edit")]]
    readonly property var help: [[F.t("Clients"), [["↑↓ J K", F.t("move")], ["N", F.t("new invoice for this client")], ["C", F.t("new client")],
                                                  ["E", F.t("edit the details")], ["Esc", F.t("leave the field")]]]]
    readonly property string status: F.tn(clients.length, "%1 client", "%1 clients")
    function probe() { return { count: clients.length, current: current ? current.slug : "", owes: summary ? summary.outstanding : "", avg: summary ? summary.average_days_to_pay : null,
                                invoices: invoices.length, errors: errors } }

    property var allClients: []
    property string filter: ""
    onFilterChanged: applyFilter()
    function fold(t) { return String(t).toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "") }
    function applyFilter() {
        const words = fold(filter).split(/\s+/).filter(w => w)
        clients = allClients.filter(c => { const hay = fold([c.name, c.country, c.vat_id || "", c.slug].join(" ")); return words.every(w => hay.indexOf(w) >= 0) })
        cursor = Math.min(cursor, Math.max(0, clients.length - 1))
    }
    function load() {
        const c = F.run(["client", "list"])
        allClients = c.ok ? c.data.items.filter(x => !x.archived) : []
        applyFilter()
        const a = F.run(["report", "aging"])
        const o = {}
        if (a.ok) a.data.clients.forEach(r => o[r.slug] = r)
        owed = o
        if (win.ident) { const i = clients.findIndex(x => x.slug === win.ident); if (i >= 0) cursor = i }
        loadDetail()
    }
    function loadDetail() {
        if (!current) { detail = null; return }
        const s = F.run(["client", "show", current.slug])
        detail = s.ok ? s.data.client : null
        summary = s.ok ? s.data.summary : null
        const i = F.run(["invoice", "list", "--client", current.slug, "--limit", "8"])
        invoices = i.ok ? i.data.items : []
        const l = F.run(["log", "--client", current.slug, "--limit", "8"])
        log = l.ok ? l.data.items : []
        errors = ({})
    }
    onCurrentChanged: loadDetail()
    Timer { id: reload; interval: 120; onTriggered: { const s = cv.current ? cv.current.slug : ""; cv.load(); const i = cv.clients.findIndex(x => x.slug === s); if (i >= 0) cv.cursor = i } }
    Connections { target: Core; function onRevisionChanged() { if (!cv.typing) reload.restart() } }
    Component.onCompleted: load()

    function move(d) { cursor = Math.max(0, Math.min(clients.length - 1, cursor + d)) }
    function edit(key, flag, value) {
        const env = F.run(["client", "edit", current.slug, flag, value])
        const e = Object.assign({}, errors)
        if (env.ok) delete e[key]; else { e[key] = F.err(env); win.notify(F.err(env), true) }
        errors = e
        if (env.ok && (env.warnings || []).length) win.notify(F.msg(env.warnings[0].message))
    }
    function chooseTreatment() {
        const opts = [{ value: "auto", label: F.t("Suggested by factum"), sub: F.t("from the country and VAT number") }]
            .concat(["domestic", "eu-b2b-services", "eu-b2b-goods", "export", "outside-scope", "small-business"].map(t => ({ value: t, label: F.treatment(t) })))
        win.pick({ title: F.t("How they are invoiced"), current: detail && detail.treatment ? detail.treatment : "auto", options: opts }, t => edit("treatment", "--treatment", t))
    }
    function chooseLanguage() {
        win.pick({ title: F.t("Language of their documents"), current: detail ? detail.language : "",
                   options: ["en", "es", "de", "fr", "it", "pt", "nl", "pl"].map(l => ({ value: l, label: F.language(l), detail: l })) }, l => edit("language", "--language", l))
    }
    function why(t) {
        return ({ "domestic": F.t("Same country as you: VAT is charged as usual."),
                  "eu-b2b-services": F.t("A business in another EU country with a VAT number: they self-assess the VAT (reverse charge), and it goes in the EU sales list."),
                  "eu-b2b-goods": F.t("Goods to a business in another EU country: intra-EU supply, without VAT."),
                  "export": F.t("Goods leaving the EU: export, without VAT."),
                  "outside-scope": F.t("Services to a client outside the EU: outside the scope of VAT."),
                  "small-business": F.t("You are a small business exempt from VAT.") })[t] || ""
    }
    function openAdder() { win.newClient("", c => { win.ident = c.slug; cv.load() }) }
    function newInvoice() { if (current) win.act(["invoice", "new", "--client", current.slug], null, e => win.go("editor", e.data.id)) }

    Item { id: sink }
    Shortcut { sequences: ["Down", "J"]; enabled: !win.modal && !cv.typing; onActivated: cv.move(1) }
    Shortcut { sequences: ["Up", "K"]; enabled: !win.modal && !cv.typing; onActivated: cv.move(-1) }
    Shortcut { sequence: "N"; enabled: !win.modal; onActivated: cv.newInvoice() }
    Shortcut { sequence: "/"; enabled: !win.modal; onActivated: csearch.input.forceActiveFocus() }
    Shortcut { sequence: "C"; enabled: !win.modal; onActivated: cv.openAdder() }
    Shortcut { sequence: "E"; enabled: !win.modal; onActivated: nameField.forceActiveFocus() }
    Keys.onEscapePressed: { if (cv.typing) sink.forceActiveFocus(); else win.go("invoices") }

    // ── List
    Rectangle {
        id: listPane
        width: Math.min(340, cv.width * 0.34); height: parent.height; color: "transparent"
        ViewHeader { id: header; title: F.t("Clients"); sub: cv.filter !== "" ? F.tf("%1 of %2", cv.clients.length, cv.allClients.length) : String(cv.clients.length)
            FieldInput { id: csearch; visible: cv.allClients.length > 3; width: 120; boxH: 28; resync: false; label: ""; placeholder: F.t("Search  /")
                input.onTextChanged: cv.filter = csearch.text
                input.Keys.onEscapePressed: { csearch.text = ""; sink.forceActiveFocus() }
                input.Keys.onReturnPressed: sink.forceActiveFocus() }
            ActionButton { kind: "secondary"; label: F.t("New"); keys: "C"; onClicked: cv.openAdder() } }
        Column {
            visible: cv.allClients.length === 0
            anchors.centerIn: parent; width: parent.width - 48; spacing: 10
            Txt { width: parent.width; horizontalAlignment: Text.AlignHCenter; text: F.t("No clients yet"); font.weight: Font.DemiBold; color: Theme.strong }
            Txt { width: parent.width; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.text2
                text: F.t("Add your first one here, or straight from a new invoice.") }
            ActionButton { anchors.horizontalCenter: parent.horizontalCenter; kind: "primary"; label: F.t("New client"); keys: "C"; onClicked: cv.openAdder() }
        }
        ListView {
            anchors { top: header.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            clip: true; model: cv.clients; currentIndex: cv.cursor; highlightMoveDuration: 0; boundsBehavior: Flickable.StopAtBounds
            delegate: Item {
                id: cr
                required property var modelData
                required property int index
                readonly property var o: cv.owed[modelData.slug]
                readonly property bool late: !!o && o.overdue !== "0.00"
                width: ListView.view.width; height: 44
                Rectangle { anchors.fill: parent; color: cr.index === cv.cursor ? Theme.fillCursor : hov.hovered ? Theme.fillHover : "transparent" }
                Rectangle { visible: cr.index === cv.cursor; width: 2; height: parent.height; color: Theme.accent }
                Column { x: Theme.gutter; width: parent.width - 2 * Theme.gutter - 96; anchors.verticalCenter: parent.verticalCenter; spacing: 1
                    Row { spacing: 6
                        Txt { text: cr.modelData.name; color: Theme.strong; elide: Text.ElideRight; width: Math.min(implicitWidth, cr.width - 150) }
                        Mono { text: cr.modelData.country; font.pixelSize: Theme.fsMonoSmall; color: Theme.text2; anchors.baseline: parent.children[0].baseline } }
                    Txt { width: parent.width; elide: Text.ElideRight; text: F.treatment(cr.modelData.treatment_in_effect).split(" · ")[0]; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 } }
                Column { anchors.right: parent.right; anchors.rightMargin: Theme.gutter; anchors.verticalCenter: parent.verticalCenter
                    Mono { anchors.right: parent.right; text: cr.o ? F.amount(cr.o.outstanding) : ""; color: Theme.strong }
                    Txt { anchors.right: parent.right; visible: cr.late; text: F.t("overdue"); font.pixelSize: Theme.fsSmall - 1; font.weight: Font.DemiBold; color: Theme.alertText } }
                Hr { anchors.bottom: parent.bottom; width: parent.width }
                HoverHandler { id: hov }
                TapHandler { onTapped: { cv.cursor = cr.index; sink.forceActiveFocus() } }
            }
        }
        Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: Theme.line }
    }

    // ── Detail
    Flickable {
        anchors { left: listPane.right; right: parent.right; top: parent.top; bottom: parent.bottom }
        contentHeight: card.implicitHeight + 32; clip: true; boundsBehavior: Flickable.StopAtBounds
        Column {
            id: card; x: 20; y: 16; width: parent.width - 40; spacing: 16
            visible: !!cv.detail
            Item { width: parent.width; height: 34
                Txt { text: cv.detail ? cv.detail.name : ""; font.pixelSize: Theme.fsTitle; font.weight: Font.DemiBold; color: Theme.strong; anchors.verticalCenter: parent.verticalCenter }
                ActionButton { anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; kind: "primary"; label: F.t("New invoice"); keys: "N"; onClicked: cv.newInvoice() } }
            Flow { width: parent.width; spacing: 32
                BigFigure { label: F.t("Owes you"); value: cv.summary ? F.amount(cv.summary.outstanding) : "—"; currency: F.symbol(cv.summary ? cv.summary.currency : "EUR")
                    alert: !!cv.summary && cv.summary.overdue !== "0.00"; hint: cv.summary && cv.summary.overdue !== "0.00" ? F.tf("%1 overdue", F.amount(cv.summary.overdue)) : "" }
                BigFigure { label: cv.summary ? F.tf("Invoiced in %1", cv.summary.year) : ""; value: cv.summary ? F.amount(cv.summary.invoiced_year) : "—"; currency: F.symbol(cv.summary ? cv.summary.currency : "EUR")
                    hint: cv.summary ? F.tn(cv.summary.invoices_year, "%1 invoice", "%1 invoices") : "" }
                BigFigure { label: F.t("Pays on average"); value: cv.summary && cv.summary.average_days_to_pay !== null ? String(cv.summary.average_days_to_pay) : "—"; currency: F.t("days")
                    hint: cv.summary && cv.summary.average_days_to_pay === null ? F.t("no invoice paid in full yet") : F.t("from the invoice to the last payment") }
            }
            Caps { text: F.t("Tax details") }
            Row { spacing: 12; width: parent.width
                FieldInput { id: nameField; width: parent.width * 0.6 - 6; label: F.t("Legal name"); value: cv.detail ? cv.detail.name : ""; error: cv.errors.name || ""
                    onCommitted: (t) => cv.edit("name", "--name", t.trim()) }
                FieldInput { width: parent.width * 0.4 - 6; label: F.t("VAT number"); mono: true; value: cv.detail && cv.detail.vat_id ? cv.detail.vat_id : ""; error: cv.errors.vat || ""
                    onCommitted: (t) => cv.edit("vat", "--vat-id", t.trim()) } }
            FieldInput { width: parent.width; label: F.t("Address"); value: cv.detail && cv.detail.address ? cv.detail.address : ""; error: cv.errors.address || ""
                onCommitted: (t) => cv.edit("address", "--address", t.trim()) }
            Row { spacing: 12; width: parent.width
                FieldInput { width: 100; label: F.t("Postcode"); mono: true; value: cv.detail && cv.detail.postcode ? cv.detail.postcode : ""; onCommitted: (t) => cv.edit("postcode", "--postcode", t.trim()) }
                FieldInput { width: 150; label: F.t("City"); value: cv.detail && cv.detail.city ? cv.detail.city : ""; onCommitted: (t) => cv.edit("city", "--city", t.trim()) }
                FieldInput { width: 70; label: F.t("Country"); mono: true; value: cv.detail ? cv.detail.country : ""; error: cv.errors.country || ""
                    onCommitted: (t) => cv.edit("country", "--country", t.trim().toUpperCase()) }
                FieldInput { width: parent.width - 100 - 150 - 70 - 36; label: F.t("Email"); value: cv.detail && cv.detail.email ? cv.detail.email : ""; onCommitted: (t) => cv.edit("email", "--email", t.trim()) } }
            Caps { text: F.t("How they are invoiced") }
            Row { spacing: 12; width: parent.width
                FieldInput { width: parent.width - 120 - 80 - 90 - 36; label: F.t("Tax situation"); chevron: true
                    note: cv.detail && cv.detail.treatment ? F.t("set by hand") : F.t("suggested")
                    value: cv.detail ? F.treatment(cv.detail.treatment_in_effect) : ""; onActivated: cv.chooseTreatment() }
                FieldInput { width: 120; label: F.t("PDF language"); chevron: true; value: cv.detail && cv.detail.language ? F.language(cv.detail.language) : F.t("yours"); onActivated: cv.chooseLanguage() }
                FieldInput { width: 80; label: F.t("Currency"); mono: true; value: cv.detail ? cv.detail.currency : ""; onCommitted: (t) => cv.edit("currency", "--currency", t.trim().toUpperCase()) }
                FieldInput { width: 90; label: F.t("Pays in"); mono: true; suffix: F.t("days"); value: cv.detail && cv.detail.payment_days !== null && cv.detail.payment_days !== undefined ? String(cv.detail.payment_days) : ""; placeholder: F.t("default"); error: cv.errors.days || ""
                    onCommitted: (t) => cv.edit("days", "--payment-days", t.trim()) } }
            Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.text2; text: cv.detail ? cv.why(cv.detail.treatment_in_effect) : "" }
            Caps { text: F.t("Latest invoices") }
            Column { width: parent.width
                Repeater { model: cv.invoices
                    InvoiceRow { required property var modelData; width: card.width + 2 * Theme.gutter - 8; x: -Theme.gutter
                        number: modelData.id; client: F.date(modelData.issue_date || ""); country: ""; rel: F.statusLabel(modelData.status); status: modelData.status
                        amount: F.amount(modelData.payable); currency: F.symbol(modelData.currency)
                        TapHandler { onTapped: win.open(parent.modelData.id) } } }
                Txt { visible: cv.invoices.length === 0; text: F.t("No invoices yet."); font.pixelSize: Theme.fsSmall; color: Theme.text2 } }
            Caps { visible: cv.log.length > 0; text: F.t("History") }
            Repeater { model: cv.log
                TimelineItem { required property var modelData; required property int index; width: card.width; agent: modelData.actor === "agent"; text: F.msg(modelData.summary)
                    time: F.date(F.local(modelData.at).slice(0, 10)); last: index === cv.log.length - 1 } }
            CliHint { cmd: cv.current ? "factum client show " + cv.current.slug : "" }
        }
    }


}

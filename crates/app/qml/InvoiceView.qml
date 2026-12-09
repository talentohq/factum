// Issued invoice: what's left, its payments, its history and what can be done.
// Unavailable actions show disabled with the reason factum gives (dry-running the command
// with --dry-run), never hidden. On the right, the PDF as issued.
// Keys: P payment · M sent · D duplicate · C correct · ⇧R reopen · O open the PDF · Esc back.
import QtQuick
import Factum

FocusScope {
    id: iv
    readonly property string id: win.ident
    property var doc: null
    property var log: []
    property string png: ""
    property int pngRev: 0
    property string pdf: ""
    property var can: ({})      // action → "" (allowed) or factum's reason
    readonly property bool quote: doc ? doc.kind === "quote" : false
    readonly property string k: quote ? "quote" : "invoice"
    readonly property bool paidOff: doc ? doc.totals.due === "0.00" || doc.totals.due === "-0.00" : false
    readonly property var keys: quote ? [["F", F.t("convert")], ["A", F.t("accepted")], ["R", F.t("rejected")], ["D", F.t("duplicate")], ["O", F.t("PDF")], ["Esc", F.t("back")]]
                                      : [["P", F.t("payment")], ["M", F.t("sent")], ["D", F.t("duplicate")], ["C", F.t("correct")], ["O", F.t("PDF")], ["Esc", F.t("back")]]
    readonly property var help: [[F.t("Invoice"), [["P", F.t("record a payment")], ["M", F.t("mark as sent (or not)")], ["D", F.t("duplicate as a new draft")],
                                                  ["C", F.t("correct with a credit note")], ["⇧R", F.t("reopen")], ["O", F.t("open the PDF")], ["Esc", F.t("back to the list")]]]]
    readonly property string status: doc ? F.tf("%1 · %2 · %3", doc.id, (quote ? F.quoteStatusLabel(doc.status) : F.statusLabel(doc.status)), F.money(doc.totals.payable, doc.currency)) : ""
    function probe() { return { id: id, status: doc ? doc.status : "", due: doc ? doc.totals.due : "", payments: doc ? doc.payments.length : 0, can: can, history: log.length } }

    function load() {
        const env = F.run([iv.id.startsWith("P-") ? "quote" : "invoice", "show", iv.id])
        if (!env.ok) { win.notify(F.err(env), true); win.go("invoices"); return }
        if (env.data.status === "draft") { win.go("editor", env.data.id); return }
        doc = env.data
        const l = F.run(["log", "--invoice", iv.id, "--limit", "50"])
        log = l.ok ? l.data.items : []
        const p = F.run([k, "pdf", iv.id, "--png"])
        if (p.ok) { png = p.data.path; pngRev++ }
        // What can be done, by asking factum.
        const why = args => { const e = F.run(args.concat(["--dry-run"])); return e.ok ? "" : F.err(e) }
        can = {
            payment: quote ? F.t("Quotes are not paid.") : paidOff ? F.t("Paid in full.") : "",
            sent: why(["invoice", "mark-sent", iv.id].concat(doc.sent_at ? ["--undo"] : [])),
            correct: quote ? F.t("Quotes are not corrected: make a new one.") : why(["invoice", "correct", iv.id]),
            reopen: quote ? F.t("Issued quotes are not reopened.") : why(["invoice", "reopen", iv.id])
        }
    }
    Timer { id: reload; interval: 120; onTriggered: iv.load() }
    Connections { target: Core; function onRevisionChanged() { reload.restart() } }
    Component.onCompleted: load()

    readonly property bool quoteOpen: quote && ["issued", "sent", "overdue"].indexOf(doc ? doc.status : "") >= 0
    function convertQuote() {
        win.act(["quote", "convert", id], null, e => { win.notify(F.tf("Draft invoice %1, the same as %2", e.data.id, id)); win.go("editor", e.data.id) })
    }
    function answerQuote(yes) {
        if (!quoteOpen) { win.notify(F.t("Only issued quotes are accepted or rejected."), true); return }
        win.act(["quote", yes ? "accept" : "reject", id], null, () => win.notify(F.tf(yes ? "%1 accepted" : "%1 rejected", id)))
    }
    // A payment entered by mistake: remove it (asks first) and the invoice is due again.
    function removePayment(p) {
        const cur = doc.currency
        win.act(["payment", "remove", p.id], () => ({ title: F.tf("Remove the payment of %1?", F.money(p.amount, cur)),
                                                     intro: F.t("The invoice will be due again for that amount. It stays in the history."),
                                                     confirmLabel: F.t("Remove") }),
                () => win.notify(F.tf("Payment of %1 removed", F.money(p.amount, cur))))
    }
    function payment() { if (can.payment === "") win.recordPayment(id); else win.notify(can.payment) }
    function markSent() {
        if (can.sent !== "") { win.notify(can.sent, true); return }
        win.act(["invoice", "mark-sent", id].concat(doc.sent_at ? ["--undo"] : []), null,
                () => win.notify(doc.sent_at ? F.tf("%1 is no longer marked as sent", id) : F.tf("%1 marked as sent today", id)))
    }
    function duplicate() { win.act([k, "duplicate", id], null, e => win.go("editor", e.data.id)) }
    // A credit note says why (in Spain it is required): the usual reasons, or yours.
    function correct() {
        if (can.correct !== "") { win.notify(can.correct, true); return }
        const go = reason => win.act(["invoice", "correct", id, "--reason", reason], Dialogs.correct, e => win.go("editor", e.data.id))
        const reasons = [F.t("Wrong amount or quantity"), F.t("Wrong client details"), F.t("Discount or refund after issuing"),
                         F.t("Invoice cancelled: the work was not done"), F.t("Issued twice by mistake")]
        win.pick({ title: F.tf("Correct %1 · why?", id), options: reasons.map(r => ({ value: r, label: r })),
                   create: { label: F.t("Another reason…"), typed: F.t("+ Reason: «%1»"), run: text => { if (text) go(text) } },
                   hint: F.t("It goes on the credit note. Type your own and press ↵.") }, go)
    }
    function reopen() {
        if (can.reopen !== "") { win.notify(can.reopen, true); return }
        win.act(["invoice", "reopen", id], Dialogs.reopen, e => win.go("editor", e.data.id))
    }
    function openPdf() {
        const p = F.run([k, "pdf", id])
        if (p.ok) F.open(p.data.path); else win.notify(F.err(p), true)
    }
    // The folder with the PDF, to attach it or drag it somewhere.
    function openFolder() {
        const p = F.run([k, "pdf", id])
        if (p.ok) F.open(p.data.path.replace(/\/[^/]+$/, "")); else win.notify(F.err(p), true)
    }
    // Your email program with the client, the subject and the text in their language (Settings →
    // Reminders → "sending"). factum does not send it: you attach the PDF (its folder opens too).
    function writeEmail() {
        const r = F.run(["reminder", "template", id, "--level", "0"])
        if (!r.ok) { win.notify(F.err(r), true); return }
        const m = r.data.reminder
        F.open("mailto:" + encodeURIComponent(m.to || "") + "?subject=" + encodeURIComponent(m.subject) + "&body=" + encodeURIComponent(m.body))
        openFolder()
        win.notify(F.t("Your email is ready: attach the PDF from the folder that opened. Then mark it as sent (M)."))
    }

    Shortcut { sequence: "P"; enabled: !win.modal && !iv.quote; onActivated: iv.payment() }
    Shortcut { sequence: "F"; enabled: !win.modal && iv.quote; onActivated: iv.convertQuote() }
    Shortcut { sequence: "A"; enabled: !win.modal && iv.quote; onActivated: iv.answerQuote(true) }
    Shortcut { sequence: "R"; enabled: !win.modal && iv.quote; onActivated: iv.answerQuote(false) }
    Shortcut { sequence: "M"; enabled: !win.modal && !iv.quote; onActivated: iv.markSent() }
    Shortcut { sequence: "D"; enabled: !win.modal; onActivated: iv.duplicate() }
    Shortcut { sequence: "C"; enabled: !win.modal && !iv.quote; onActivated: iv.correct() }
    Shortcut { sequence: "Shift+R"; enabled: !win.modal && !iv.quote; onActivated: iv.reopen() }
    Shortcut { sequence: "O"; enabled: !win.modal; onActivated: iv.openPdf() }
    Shortcut { sequence: "Shift+O"; enabled: !win.modal; onActivated: iv.openFolder() }
    Shortcut { sequence: "W"; enabled: !win.modal && !iv.quote; onActivated: iv.writeEmail() }
    Keys.onEscapePressed: win.go(iv.quote ? "quotes" : "invoices", iv.id)

    Item {
        id: main
        width: parent.width - aside.width; height: parent.height
        ViewHeader {
            id: header
            crumb: (iv.quote ? F.t("Quotes") : F.t("Invoices")) + "  /  " + iv.id
            title: iv.doc && iv.doc.buyer ? iv.doc.buyer.name : ""
            titleExtra: [
                Row { spacing: 5; anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                    StatusIcon { kind: iv.doc ? (iv.doc.status === "issued" ? "sent" : iv.doc.status) : "sent"; knockout: Theme.bg
                        color: iv.doc && iv.doc.status === "overdue" ? Theme.alert : Theme.text; anchors.verticalCenter: parent.verticalCenter }
                    Txt { text: iv.doc ? (iv.quote ? F.quoteStatusLabel(iv.doc.status) : F.statusLabel(iv.doc.status)) : ""; font.pixelSize: Theme.fsSmall
                        color: iv.doc && iv.doc.status === "overdue" ? Theme.alertText : Theme.text2 } } ]
            ActionButton { kind: "secondary"; label: F.t("Open PDF"); keys: "O"; onClicked: iv.openPdf() }
            ActionButton { visible: !iv.quote; kind: iv.can.payment === "" ? "primary" : "secondary"; available: iv.can.payment === ""; label: F.t("Record payment"); keys: "P"; onClicked: iv.payment() }
            ActionButton { visible: iv.quote; kind: "primary"; label: F.t("Convert into an invoice"); keys: "F"; onClicked: iv.convertQuote() }
        }
        Flickable {
            anchors { top: header.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            contentHeight: body.implicitHeight + 32; clip: true; boundsBehavior: Flickable.StopAtBounds
            Row {
                id: body; x: Theme.gutter; y: 16; width: parent.width - 2 * Theme.gutter; spacing: 24
                Column {
                    id: leftCol; width: parent.width - actions.width - 24; spacing: 18
                    // Three figures and the bar.
                    Flow {
                        width: leftCol.width; spacing: 22
                        BigFigure { label: iv.quote ? F.t("Total") : F.t("Still due"); value: iv.doc ? F.amount(iv.quote ? iv.doc.totals.payable : iv.doc.totals.due) : ""
                            currency: iv.doc ? F.symbol(iv.doc.currency) : ""; alert: !!(iv.doc && iv.doc.status === "overdue")
                            hint: iv.doc && iv.doc.status === "overdue" ? F.tf("overdue since %1", F.date(iv.doc.due_date)) : iv.doc && iv.doc.due_date && !iv.paidOff ? F.tf("due %1", F.date(iv.doc.due_date)) : "" }
                        BigFigure { visible: !iv.quote; label: F.t("Paid"); value: iv.doc ? F.amount(iv.doc.totals.paid) : ""; currency: iv.doc ? F.symbol(iv.doc.currency) : "" }
                        BigFigure { visible: !iv.quote; label: F.t("Total"); value: iv.doc ? F.amount(iv.doc.totals.payable) : ""; currency: iv.doc ? F.symbol(iv.doc.currency) : "" }
                    }
                    ProgressBar { visible: !iv.quote; width: leftCol.width
                        value: iv.doc && Number(iv.doc.totals.payable) > 0 ? Number(iv.doc.totals.paid) / Number(iv.doc.totals.payable) : 0 }
                    // Details.
                    Grid {
                        columns: 2; columnSpacing: 18; rowSpacing: 6
                        Repeater {
                            model: iv.doc ? [
                                [F.t("Issued"), F.date(iv.doc.issue_date)],
                                [iv.quote ? F.t("Valid until") : F.t("Due"), F.date(iv.doc.due_date)],
                                [F.t("Sent"), iv.doc.sent_at ? F.date(iv.doc.sent_at.slice(0, 10)) : F.t("not yet")],
                                [F.t("Language"), F.language(iv.doc.language)],
                                [F.t("Client VAT"), iv.doc.buyer && iv.doc.buyer.vat_id ? iv.doc.buyer.vat_id : "—"],
                                [F.t("Tax situation"), F.treatment(iv.doc.treatment)],
                                [F.t("Their reference"), iv.doc.reference || "—"]].concat(iv.doc.corrects ? [[F.t("Corrects"), iv.doc.corrects]] : []).reduce((a, p) => a.concat(p), [])
                              : []
                            Txt { required property var modelData; required property int index
                                text: modelData; font.pixelSize: Theme.fsSmall; color: index % 2 === 0 ? Theme.text2 : Theme.strong }
                        }
                    }
                    // Payments.
                    Column {
                        visible: !iv.quote
                        width: leftCol.width; spacing: 0
                        Caps { text: F.t("Payments"); bottomPadding: 6 }
                        Repeater {
                            model: iv.doc ? iv.doc.payments : []
                            Item { id: prow; required property var modelData; width: leftCol.width; height: 28
                                Mono { text: F.date(modelData.date); width: 110; anchors.verticalCenter: parent.verticalCenter; color: Theme.text2 }
                                Txt { x: 120; width: parent.width - 330; elide: Text.ElideRight; text: modelData.reference || "—"; anchors.verticalCenter: parent.verticalCenter }
                                Txt { visible: prh.hovered && !!prow.modelData.id; anchors.right: pamt.left; anchors.rightMargin: 16; anchors.verticalCenter: parent.verticalCenter
                                    text: F.t("Remove"); font.pixelSize: Theme.fsSmall; color: Theme.accentText
                                    TapHandler { onTapped: iv.removePayment(prow.modelData) } }
                                Mono { id: pamt; anchors.right: parent.right; text: F.money(modelData.amount, iv.doc.currency); anchors.verticalCenter: parent.verticalCenter; color: Theme.strong }
                                HoverHandler { id: prh }
                                Hr { anchors.bottom: parent.bottom; width: parent.width } }
                        }
                        Txt { visible: iv.doc && iv.doc.payments.length === 0; text: F.t("No payments yet."); font.pixelSize: Theme.fsSmall; color: Theme.text2; topPadding: 4 }
                    }
                    // History.
                    Column {
                        width: leftCol.width; spacing: 2
                        Caps { text: F.t("History"); bottomPadding: 6 }
                        Repeater {
                            model: iv.log
                            TimelineItem { required property var modelData; required property int index
                                width: leftCol.width; agent: modelData.actor === "agent"; text: F.msg(modelData.summary)
                                time: F.date(F.local(modelData.at).slice(0, 10)) + " " + F.local(modelData.at).slice(11, 16); last: index === iv.log.length - 1 }
                        }
                        Txt { visible: iv.log.length === 0; text: F.t("Nothing recorded yet."); font.pixelSize: Theme.fsSmall; color: Theme.text2 }
                    }
                }
                // Actions with their key and reason.
                Column {
                    id: actions; width: 204; spacing: 4
                    Caps { text: F.t("What you can do"); bottomPadding: 4 }
                    Repeater {
                        model: iv.quote ? [
                            ["F", F.t("Convert into an invoice"), "", () => iv.convertQuote()],
                            ["A", F.t("Accepted"), iv.quoteOpen ? "" : F.t("Only issued quotes are accepted or rejected."), () => iv.answerQuote(true)],
                            ["R", F.t("Rejected"), iv.quoteOpen ? "" : F.t("Only issued quotes are accepted or rejected."), () => iv.answerQuote(false)],
                            ["D", F.t("Duplicate as a new draft"), "", () => iv.duplicate()],
                            ["O", F.t("Open the PDF"), "", () => iv.openPdf()]] : [
                            ["P", F.t("Record a payment"), iv.can.payment, () => iv.payment()],
                            ["M", iv.doc && iv.doc.sent_at ? F.t("Unmark as sent") : F.t("Mark as sent"), iv.can.sent, () => iv.markSent()],
                            ["D", F.t("Duplicate as a new draft"), "", () => iv.duplicate()],
                            ["C", F.t("Correct with a credit note"), iv.can.correct, () => iv.correct()],
                            ["⇧R", F.t("Reopen"), iv.can.reopen, () => iv.reopen()],
                            ["O", F.t("Open the PDF"), "", () => iv.openPdf()],
                            ["W", F.t("Write the email"), iv.doc && iv.doc.totals.due !== "0.00" ? "" : F.t("Paid in full."), () => iv.writeEmail()],
                            ["⇧O", F.t("Open its folder"), "", () => iv.openFolder()]]
                        Rectangle {
                            required property var modelData
                            readonly property bool off: modelData[2] !== undefined && modelData[2] !== ""
                            width: actions.width; height: col.implicitHeight + 10; radius: Theme.radiusSmall
                            color: hov.hovered && !off ? Theme.fillHover : "transparent"
                            Column { id: col; x: 8; y: 5; width: parent.width - 16; spacing: 2
                                Row { spacing: 8
                                    KeyCap { keys: modelData[0]; opacity: parent.parent.parent.off ? 0.5 : 1 }
                                    Txt { width: actions.width - 44; wrapMode: Text.WordWrap; text: modelData[1]; color: parent.parent.parent.off ? Theme.text2 : Theme.strong; anchors.verticalCenter: parent.verticalCenter } }
                                Txt { visible: parent.parent.off; width: parent.width; wrapMode: Text.WordWrap; text: modelData[2] || ""; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 } }
                            HoverHandler { id: hov }
                            TapHandler { onTapped: parent.modelData[3]() }
                        }
                    }
                    Item { width: 1; height: 8 }
                    CliHint { cmd: "factum log --invoice " + iv.id; width: actions.width; elideCmd: true }
                }
            }
        }
    }

    Rectangle {
        id: aside
        visible: iv.width > 900
        anchors.right: parent.right; width: visible ? Math.min(360, iv.width * 0.33) : 0; height: parent.height; color: Theme.surface
        Rectangle { width: 1; height: parent.height; color: Theme.line }
        Caps { x: 16; height: 56; verticalAlignment: Text.AlignVCenter
            text: F.tf("The PDF · %1", iv.doc ? F.language(iv.doc.language) : "") }
        Rectangle {
            x: 16; y: 56; width: parent.width - 32; height: width * 1.4142
            color: Theme.paper; border.width: Theme.dark ? 0 : 1; border.color: Theme.line
            Image { anchors.fill: parent; anchors.margins: 1; source: iv.png ? "file://" + iv.png + "?" + iv.pngRev : ""
                cache: false; smooth: true; mipmap: true; fillMode: Image.PreserveAspectFit }
        }
    }
}

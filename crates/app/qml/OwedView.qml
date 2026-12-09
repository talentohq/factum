// Who owes me: how much, since when, and the reminder ready in the client's language.
// The window never sends: you copy the text or ask your agent, and log it (`reminder log`).
// Everything comes from `report aging` and `reminder template`.
// Keys: ↑↓ move · Tab by client / by invoice · ↵ open · P payment · L level · Ctrl C copy · M log as sent.
import QtQuick
import Factum

FocusScope {
    id: ow
    property var aging: null
    property string collected: ""
    property bool byInvoice: false
    property int cursor: 0
    property var reminder: null
    property var reminderWarnings: []
    property int level: 0               // 0 = the one that's due
    readonly property var total: aging && aging.totals.length ? aging.totals[0] : null
    readonly property string quarter: Core.today.slice(0, 4) + "-Q" + Math.ceil(Number(Core.today.slice(5, 7)) / 3)
    readonly property var rows: !aging ? [] : byInvoice ? aging.invoices : aging.clients
    readonly property var current: rows.length ? rows[Math.min(cursor, rows.length - 1)] : null
    // The reminder's invoice: the selected one or, by client, their oldest overdue one.
    readonly property var target: {
        if (!current || !aging) return null
        if (byInvoice) return current
        const own = aging.invoices.filter(i => i.client === current.slug)
        return own.filter(i => i.days_overdue > 0).sort((a, b) => b.days_overdue - a.days_overdue)[0] || own[0] || null
    }
    readonly property var keys: [["↑↓", F.t("move")], ["Tab", byInvoice ? F.t("by client") : F.t("by invoice")], ["↵", F.t("open")], ["P", F.t("payment")], ["L", F.t("level")], ["Ctrl C", F.t("copy")]]
    readonly property var help: [[F.t("Who owes me"), [["↑↓ J K", F.t("move")], ["Tab", F.t("by client / by invoice")], ["↵", F.t("open the invoice")],
                                                      ["P", F.t("record a payment")], ["L", F.t("reminder level")], ["Ctrl C", F.t("copy the reminder")], ["M", F.t("note it was sent")]]]]
    readonly property string status: total ? F.tf("%1 owed · %2 overdue", F.money(total.outstanding, total.currency), F.money(total.overdue, total.currency)) : ""
    function probe() { return { rows: rows.length, cursor: cursor, target: target ? target.id : "", level: reminder ? reminder.level : 0, outstanding: total ? total.outstanding : "" } }

    function load() {
        const a = F.run(["report", "aging"])
        aging = a.ok ? a.data : null
        const p = F.run(["report", "period", quarter])
        collected = p.ok ? p.data.collected : ""
        loadReminder()
    }
    // Not due yet: the reminder texts speak of a date that has passed, so there is none until then.
    readonly property bool early: !!target && !(target.days_overdue > 0)
    function loadReminder() {
        if (!target || early) { reminder = null; reminderWarnings = []; return }
        const args = ["reminder", "template", target.id]
        if (level > 0) args.push("--level", String(level))
        const r = F.run(args)
        reminder = r.ok ? r.data.reminder : null
        reminderWarnings = r.ok ? (r.warnings || []) : []
    }
    onTargetChanged: { level = 0; loadReminder() }
    Timer { id: reload; interval: 120; onTriggered: ow.load() }
    Connections { target: Core; function onRevisionChanged() { reload.restart() } }
    Component.onCompleted: load()

    function move(d) { cursor = Math.max(0, Math.min(rows.length - 1, cursor + d)) }
    function copy() {
        if (!reminder) return
        clip.text = reminder.subject + "\n\n" + reminder.body
        clip.selectAll(); clip.copy()
        win.notify(F.t("Reminder copied: paste it in your email, or ask your agent to send it."))
    }
    function markSent() {
        if (!reminder) return
        win.act(["reminder", "log", reminder.invoice, "--level", String(reminder.level)], null,
                () => win.notify(F.tf("Noted: level %1 reminder sent for %2", reminder.level, reminder.invoice)))
    }
    TextEdit { id: clip; visible: false }

    Shortcut { sequence: "Tab"; enabled: !win.modal; onActivated: { ow.byInvoice = !ow.byInvoice; ow.cursor = 0 } }
    Shortcut { sequences: ["Down", "J"]; enabled: !win.modal; onActivated: ow.move(1) }
    Shortcut { sequences: ["Up", "K"]; enabled: !win.modal; onActivated: ow.move(-1) }
    Shortcut { sequences: ["Return", "Enter"]; enabled: !win.modal && !!ow.target; onActivated: win.open(ow.target.id) }
    Shortcut { sequence: "P"; enabled: !win.modal && !!ow.target; onActivated: win.recordPayment(ow.target.id) }
    Shortcut { sequence: "L"; enabled: !win.modal && !!ow.reminder; onActivated: { ow.level = ow.reminder.level % 3 + 1; ow.loadReminder() } }
    Shortcut { sequence: "Ctrl+C"; enabled: !win.modal; onActivated: ow.copy() }
    Shortcut { sequence: "M"; enabled: !win.modal; onActivated: ow.markSent() }

    Item {
        id: main
        width: parent.width - aside.width; height: parent.height
        ViewHeader {
            id: header
            title: F.t("Who owes me")
            sub: F.tf("as of %1", F.date(Core.today))
            Row { spacing: 6; anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                FilterChip { label: F.t("By client"); active: !ow.byInvoice; onClicked: { ow.byInvoice = false; ow.cursor = 0 } }
                FilterChip { label: F.t("By invoice"); count: ow.aging ? String(ow.aging.invoices.length) : ""; active: ow.byInvoice; onClicked: { ow.byInvoice = true; ow.cursor = 0 } } }
        }
        Flickable {
            anchors { top: header.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            contentHeight: body.implicitHeight + 24; clip: true; boundsBehavior: Flickable.StopAtBounds
            Column {
                id: body; width: parent.width; spacing: 16; topPadding: 16
                Flow {
                    x: Theme.gutter; width: parent.width - 2 * Theme.gutter; spacing: 36
                    BigFigure { label: F.t("Owed to you"); value: ow.total ? F.amount(ow.total.outstanding) : F.amount("0"); currency: F.symbol(ow.total ? ow.total.currency : "EUR")
                        hint: ow.total ? F.tn(ow.total.invoices, "%1 invoice", "%1 invoices") : "" }
                    BigFigure { label: F.t("Overdue"); value: ow.total ? F.amount(ow.total.overdue) : F.amount("0"); currency: F.symbol(ow.total ? ow.total.currency : "EUR")
                        alert: !!(ow.total && ow.total.overdue !== "0.00")
                        hint: ow.aging && ow.aging.invoices.length && ow.aging.invoices[0].days_overdue > 0
                              ? F.tn(Math.max.apply(null, ow.aging.invoices.map(i => i.days_overdue)), "the oldest, %1 day", "the oldest, %1 days") : "" }
                    BigFigure { label: F.tf("Collected in %1", ow.quarter); value: ow.collected ? F.amount(ow.collected) : "—"; currency: F.symbol(ow.total ? ow.total.currency : "EUR") }
                }
                AgingBar {
                    visible: !!ow.total
                    x: Theme.gutter; width: parent.width - 2 * Theme.gutter
                    total: ow.total ? Math.max(0.01, Number(ow.total.outstanding)) : 1
                    parts: ow.total ? [[F.t("Not due"), Number(ow.total.buckets.not_due), 0, F.amount(ow.total.buckets.not_due)],
                                       [F.t("1–30 days"), Number(ow.total.buckets["1-30"]), 1, F.amount(ow.total.buckets["1-30"])],
                                       [F.t("31–60"), Number(ow.total.buckets["31-60"]), 2, F.amount(ow.total.buckets["31-60"])],
                                       [F.t("over 60"), Number(ow.total.buckets["60+"]), 3, F.amount(ow.total.buckets["60+"])]] : []
                }
                Column {
                    width: parent.width
                    TableHead { width: parent.width
                        cols: [[ow.byInvoice ? F.t("Invoice") : F.t("Client"), -1], [F.t("Not due"), 104, "r"], ["1–30", 70, "r"], ["31–60", 70, "r"], ["> 60", 70, "r"], [F.t("Total"), 84, "r"]] }
                    Repeater {
                        model: ow.rows
                        Item {
                            id: r
                            required property var modelData
                            required property int index
                            readonly property bool cur: index === ow.cursor
                            readonly property var b: ow.byInvoice ? null : modelData.buckets
                            readonly property bool late: ow.byInvoice ? modelData.days_overdue > 0 : modelData.overdue !== "0.00"
                            function cell(key) {
                                if (ow.byInvoice) return modelData.bucket === key ? F.amount(modelData.outstanding) : ""
                                return b[key] === "0.00" ? "·" : F.amount(b[key])
                            }
                            width: parent.width; height: 40
                            Rectangle { anchors.fill: parent; color: r.cur ? Theme.fillCursor : hov.hovered ? Theme.fillHover : "transparent" }
                            Rectangle { visible: r.cur; width: 2; height: parent.height; color: Theme.accent }
                            Row { x: Theme.gutter; anchors.verticalCenter: parent.verticalCenter; spacing: 10
                                StatusIcon { kind: r.late ? "overdue" : "sent"; color: r.late ? Theme.alert : Theme.text; knockout: Theme.bg
                                    strongShape: r.late && !Theme.alertHasColor; anchors.verticalCenter: parent.verticalCenter }
                                Column { spacing: 1; width: r.width - 2 * Theme.gutter - 26 - (84 + 70 * 3 + 78 + 12 * 5)
                                    Row { spacing: 6
                                        Mono { visible: ow.byInvoice; text: ow.byInvoice ? r.modelData.id : ""; font.pixelSize: Theme.fsSmall; color: Theme.text2 }
                                        Txt { text: ow.byInvoice ? r.modelData.client_name : r.modelData.name; color: Theme.strong } }
                                    Txt { width: parent.width; elide: Text.ElideRight; font.pixelSize: Theme.fsSmall - 1; color: r.late ? Theme.alertText : Theme.text2
                                        text: ow.byInvoice
                                              ? (r.modelData.days_overdue > 0 ? F.tn(r.modelData.days_overdue, "%1 day overdue", "%1 days overdue") : F.tf("due %1", F.date(r.modelData.due_date)))
                                                + (r.modelData.reminders_sent ? " · " + F.tn(r.modelData.reminders_sent, "%1 reminder", "%1 reminders") : "")
                                              : (r.modelData.oldest_days_overdue > 0 ? F.tn(r.modelData.invoices, "%1 invoice", "%1 invoices") + " · " + F.tn(r.modelData.oldest_days_overdue, "%1 day overdue", "%1 days overdue")
                                                                                     : F.tn(r.modelData.invoices, "%1 invoice", "%1 invoices") + " · " + F.t("up to date")) } } }
                            Row { anchors.right: parent.right; anchors.rightMargin: Theme.gutter; anchors.verticalCenter: parent.verticalCenter; spacing: 12; layoutDirection: Qt.RightToLeft
                                Mono { width: 84; horizontalAlignment: Text.AlignRight; text: F.amount(r.modelData.outstanding); color: Theme.strong; font.weight: Font.DemiBold }
                                Mono { width: 70; horizontalAlignment: Text.AlignRight; text: r.cell("60+"); color: Theme.alertText; font.weight: Theme.alertHasColor ? Font.Normal : Font.Bold }
                                Mono { width: 70; horizontalAlignment: Text.AlignRight; text: r.cell("31-60"); color: Theme.alertText; font.weight: Theme.alertHasColor ? Font.Normal : Font.Bold }
                                Mono { width: 70; horizontalAlignment: Text.AlignRight; text: r.cell("1-30"); color: Theme.alertText; font.weight: Theme.alertHasColor ? Font.Normal : Font.Bold }
                                Mono { width: 78; horizontalAlignment: Text.AlignRight; text: r.cell("not_due"); color: Theme.text } }
                            Hr { anchors.bottom: parent.bottom; width: parent.width }
                            HoverHandler { id: hov }
                            TapHandler { onTapped: ow.cursor = r.index; onDoubleTapped: if (ow.target) win.open(ow.target.id) }
                        }
                    }
                    Txt { visible: ow.rows.length === 0; x: Theme.gutter; topPadding: 16; text: F.t("Nobody owes you anything. Enjoy it."); color: Theme.text2 }
                }
                CliHint { x: Theme.gutter; cmd: "factum report aging" }
            }
        }
    }

    // ── The reminder, ready
    Rectangle {
        id: aside
        visible: ow.width > 900
        anchors.right: parent.right; width: visible ? Math.min(400, ow.width * 0.36) : 0; height: parent.height; color: Theme.surface
        Rectangle { width: 1; height: parent.height; color: Theme.line }
        Flickable {
            anchors.fill: parent; contentHeight: rem.implicitHeight + 32; clip: true; boundsBehavior: Flickable.StopAtBounds
            Column {
                id: rem; x: 18; y: 16; width: aside.width - 36; spacing: 10
                Caps { text: F.t("Reminder, ready") }
                Txt { visible: !ow.reminder; width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.text2
                    text: ow.early ? F.tf("%1 is due on %2: the reminder is ready from the day after.", ow.target.id, F.date(ow.target.due_date))
                                   : F.t("Choose an invoice that is due or overdue.") }
                Txt { visible: !!ow.reminder; text: ow.reminder ? ow.reminder.invoice + " · " + (ow.target ? ow.target.client_name : "") : ""
                    font.pixelSize: Theme.fsTitle - 1; font.weight: Font.DemiBold; color: Theme.strong; width: parent.width; elide: Text.ElideRight }
                Row { visible: !!ow.reminder; spacing: 6
                    Repeater { model: [[1, F.t("1 · friendly")], [2, F.t("2 · firm")], [3, F.t("3 · final notice")]]
                        FilterChip { required property var modelData; label: modelData[1]; active: ow.reminder && ow.reminder.level === modelData[0]
                            onClicked: { ow.level = modelData[0]; ow.loadReminder() } } } }
                Grid { visible: !!ow.reminder; columns: 2; columnSpacing: 10; rowSpacing: 4
                    Txt { text: F.t("To"); font.pixelSize: Theme.fsSmall; color: Theme.text2 } Mono { text: ow.reminder ? ow.reminder.to || "—" : ""; font.pixelSize: Theme.fsSmall }
                    Txt { text: F.t("Language"); font.pixelSize: Theme.fsSmall; color: Theme.text2 } Txt { text: ow.reminder ? F.language(ow.reminder.language) : ""; font.pixelSize: Theme.fsSmall }
                    Txt { text: F.t("Attachment"); font.pixelSize: Theme.fsSmall; color: Theme.text2 } Mono { text: ow.reminder ? ow.reminder.invoice + ".pdf" : ""; font.pixelSize: Theme.fsSmall } }
                Rectangle {
                    visible: !!ow.reminder
                    width: parent.width; height: msg.implicitHeight + 24; color: Theme.bg; border.width: 1; border.color: Theme.lineStrong; radius: Theme.radiusSmall
                    Column { id: msg; x: 12; y: 12; width: parent.width - 24; spacing: 8
                        Txt { width: parent.width; wrapMode: Text.WordWrap; text: ow.reminder ? ow.reminder.subject : ""; font.pixelSize: Theme.fsSmall; font.weight: Font.DemiBold; color: Theme.strong }
                        Txt { width: parent.width; wrapMode: Text.WordWrap; text: ow.reminder ? ow.reminder.body : ""; font.pixelSize: Theme.fsSmall; color: Theme.text; lineHeight: 1.25 } }
                }
                Repeater { model: ow.reminderWarnings
                    Row { required property var modelData; spacing: 8; width: rem.width
                        Check { state: "warn" } Txt { width: parent.width - 22; wrapMode: Text.WordWrap; text: F.msg(modelData.message); font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 } } }
                Row { visible: !!ow.reminder; spacing: 8
                    ActionButton { kind: "primary"; label: F.t("Copy"); keys: "Ctrl C"; onClicked: ow.copy() }
                    ActionButton { kind: "secondary"; label: F.t("Note it was sent"); keys: "M"; onClicked: ow.markSent() } }
                Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2; lineHeight: 1.2
                    text: F.t("factum never sends email: you or your agent send it from your account, and then it is noted in the history.") }
                CliHint { visible: !!ow.reminder; width: parent.width; elideCmd: true; cmd: ow.reminder ? "factum reminder template " + ow.reminder.invoice + " --level " + ow.reminder.level : "" }
            }
        }
    }
}

// Settings: everything a person changes by hand is here (your details, invoicing, the PDF,
// numbering, language, your agent, expense categories, reminder texts). Each change is a
// factum command (`issuer set`, `config set`, `config put`…), so the files in ~/.config/factum
// stay the truth and your AI can change the same things. What is almost programming (your own
// Typst template, hooks, exporters, your own taxes and legal mentions) stays in files, with a
// button to open them.
import QtQuick
import QtQuick.Dialogs
import Factum

FocusScope {
    id: sv
    property var issuer: null
    property var series: []
    property var config: null
    property var agent: null
    property string language: ""
    property var paths: null
    property var skill: []
    property var check: null
    property var template: null
    property var hooks: []
    property var cats: []
    property string png: ""
    property int pngRev: 0
    property var errors: ({})
    // Reminders: which level and language is being edited, and its text.
    property int remLevel: 1
    property string remLang: ""
    property string remFrom: ""
    readonly property bool typing: !!(Window.activeFocusItem && (String(Window.activeFocusItem).indexOf("TextInput") >= 0 || String(Window.activeFocusItem).indexOf("TextEdit") >= 0))
    readonly property string configDir: paths ? paths.user.path.replace(/\/[^/]+$/, "") : ""
    readonly property var keys: [["Tab", F.t("field")], ["O", F.t("open the folder")], ["Esc", F.t("back")]]
    readonly property var help: [[F.t("Settings"), [["Tab", F.t("next field")], ["O", F.t("open ~/.config/factum")], ["Esc", F.t("leave the field, then back")]]]]
    readonly property string status: check ? F.tf("factum check: %1 · %2", F.tn(check.errors, "%1 error", "%1 errors"), F.tn(check.warnings, "%1 warning", "%1 warnings")) : ""
    readonly property bool skillOk: skill.length > 0 && skill.every(s => s.state === "linked")
    function probe() { return { issuer: issuer ? issuer.name : "", series: series.length, check: check ? check.problems.length : -1, skill: skill.map(s => s.state).join(","),
                                template: template ? template.in_use : "", hooks: hooks.length, cats: cats.length, errors: errors } }

    property string ibanWarn: ""   // a saved IBAN that does not add up stays marked, not only when typed
    function load() {
        const i = F.run(["issuer", "show"]); issuer = i.ok ? i.data.issuer : null
        ibanWarn = F.ibanWarning(i)
        const s = F.run(["series", "list"]); series = s.ok ? s.data.items : []
        const c = F.run(["config", "show"])
        config = c.ok ? c.data.config : null; agent = c.ok ? c.data.agent : null; language = c.ok ? c.data.language_in_effect : ""
        if (remLang === "") remLang = language || "en"
        const p = F.run(["config", "path"]); paths = p.ok ? p.data : null
        const k = F.run(["skill", "status"]); skill = k.ok ? k.data.targets : []
        const ch = F.run(["check"]); check = ch.ok ? ch.data : null
        const tp = F.run(["template", "path"]); template = tp.ok ? tp.data : null
        const hl = F.run(["hook", "list"])
        hooks = hl.ok ? hl.data.events.reduce((all, e) => all.concat(e.scripts.map(x => ({ event: e.event, path: x.path, executable: x.executable }))), []) : []
        const ec = F.run(["expense", "categories"]); cats = ec.ok ? ec.data.items : []
        loadReminder()
        if (issuer) { const pv = F.run(["issuer", "preview"]); if (pv.ok) { png = pv.data.path; pngRev++ } }
    }
    // texts/send.<lang>.md (the email with the invoice) or texts/reminder-<level>.<lang>.md.
    function remFile() { return remLevel === 0 ? "texts/send." + remLang + ".md" : "texts/reminder-" + remLevel + "." + remLang + ".md" }
    function loadReminder() {
        const r = F.run(["config", "get", remFile()])
        remText.text = r.ok ? r.data.text : ""
        remFrom = r.ok ? r.data.from : ""
    }
    Timer { id: reload; interval: 150; onTriggered: sv.load() }
    Connections { target: Core; function onRevisionChanged() { if (!sv.typing) reload.restart() } }
    // Coming from a warning ("Fix my VAT number"): straight to that field.
    Component.onCompleted: { load(); if (win.ident === "vat") Qt.callLater(() => vatField.forceActiveFocus()) }

    // Writes and shows the error next to the field (key) if there is one.
    function run(key, args, done) {
        const env = F.run(args)
        const e = Object.assign({}, errors)
        if (env.ok) {
            delete e[key]
            const w = (env.warnings || []).find(w => w.code === "iban_check")
            if (w && key === "iban") e.iban = F.msg(w.message)
            if (done) done(env)
            load()
        } else { e[key] = F.err(env) }
        errors = e
        return env.ok
    }
    function save(key, flag, value) { return run(key, ["issuer", "set", flag, value]) }
    function set(key, value) { return run(key, ["config", "set", key, String(value)], () => win.notify(F.t("Saved"))) }
    function unset(key) { return run(key, ["config", "set", key, "--unset"]) }
    function setAgent(cls, mode) { return run("agent-" + cls, ["config", "set", "confirm." + cls, mode, "--file", "agent.toml"]) }
    function setNext(name, text) {
        const n = parseInt(String(text).replace(/\D+/g, ""), 10)
        if (!n) return
        run("s-" + name, ["series", "set", name, "--next", String(n)], env => win.notify(F.tf("The next in %1 is %2", seriesName(name), env.data.next)))
    }
    function seriesName(s) { return ({ invoice: F.t("Invoices"), quote: F.t("Quotes"), credit_note: F.t("Credit notes") })[s] || s }
    // An example of a numbering pattern: {year}-{n:03} → 2026-001.
    function example(pattern) {
        const y = Core.today.slice(0, 4)
        return String(pattern).replace("{year}", y).replace("{yy}", y.slice(2)).replace(/\{n(?::0?(\d+))?\}/, (m, w) => "1".padStart(Number(w || 1), "0"))
    }
    function pick(title, current, options, chosen) { win.pick({ title: title, current: current, options: options }, chosen) }
    function slug(t) {
        return String(t).toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "category"
    }

    Item { id: sink }
    Shortcut { sequence: "O"; enabled: !win.modal && !sv.typing && sv.configDir !== ""; onActivated: F.open(sv.configDir) }
    Keys.onEscapePressed: { if (sv.typing) sink.forceActiveFocus(); else win.go("invoices") }
    FileDialog { id: logoPicker; title: F.t("Your logo"); nameFilters: [F.t("Images") + " (*.svg *.png *.jpg *.jpeg)"]
        // When the dialog closes, focus goes nowhere: otherwise a field gets it with its text selected.
        onAccepted: { sink.forceActiveFocus(); sv.save("logo", "--logo", decodeURIComponent(String(selectedFile).replace(/^file:\/\//, ""))) }
        onRejected: sink.forceActiveFocus() }

    // A section title, and a label + control row.
    component Section: Column {
        property string title
        property string sub: ""
        width: body.width; spacing: 12
        Item { width: 1; height: 10 }
        Txt { text: title; font.pixelSize: Theme.fsTitle; font.weight: Font.DemiBold; color: Theme.strong }
        Txt { visible: sub !== ""; width: parent.width; wrapMode: Text.WordWrap; text: sub; font.pixelSize: Theme.fsSmall; color: Theme.text2 }
    }
    component Labeled: Row {
        property string label
        default property alias content: slot.data
        spacing: 12; width: body.width
        Txt { width: 190; text: parent.label; font.pixelSize: Theme.fsSmall; color: Theme.text2; anchors.verticalCenter: parent.verticalCenter; wrapMode: Text.WordWrap }
        Item { id: slot; width: parent.width - 202; height: childrenRect.height }
    }

    ViewHeader { id: header; title: F.t("Settings"); sub: F.t("everything you can change by hand") }

    // Index on the left: jumps to each section.
    Column {
        id: index
        anchors { top: header.bottom; left: parent.left; topMargin: 16 }
        width: 170; spacing: 2
        Repeater {
            model: [[F.t("Your details"), you], [F.t("Invoicing"), invoicing], [F.t("The PDF"), pdfSec], [F.t("Numbering"), numbering],
                    [F.t("Language"), lang], [F.t("Your agent"), agentSec], [F.t("Expense categories"), catSec], [F.t("Emails"), remSec],
                    [F.t("Advanced"), advanced]]
            Rectangle { required property var modelData
                width: index.width - 16; x: 8; height: 26; radius: Theme.radiusSmall; color: ih.hovered ? Theme.fillHover : "transparent"
                Txt { x: 8; anchors.verticalCenter: parent.verticalCenter; text: modelData[0]; font.pixelSize: Theme.fsSmall; color: Theme.text }
                HoverHandler { id: ih; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: flick.contentY = Math.min(modelData[1].y, Math.max(0, flick.contentHeight - flick.height)) } } }
    }

    Flickable {
        id: flick
        anchors { top: header.bottom; left: index.right; right: preview.visible ? preview.left : parent.right; bottom: parent.bottom }
        contentHeight: body.implicitHeight + 48; clip: true; boundsBehavior: Flickable.StopAtBounds
        Column {
            id: body; x: 8; y: 4; width: Math.min(640, flick.width - 32); spacing: 12

            // ── Your details
            Section { id: you; title: F.t("Your details"); sub: F.t("As they go on every invoice.") }
            Row { spacing: 12; width: body.width
                FieldInput { width: parent.width * 0.6 - 6; label: F.t("Legal name"); value: sv.issuer ? sv.issuer.name : ""; error: sv.errors.name || ""
                    onCommitted: (t) => sv.save("name", "--name", t.trim()) }
                FieldInput { id: vatField; width: parent.width * 0.4 - 6; label: F.t("VAT number"); mono: true; value: sv.issuer && sv.issuer.vat_id ? sv.issuer.vat_id : ""
                    error: sv.errors.vat || ""; onCommitted: (t) => sv.save("vat", "--vat-id", t.trim()) } }
            FieldInput { width: body.width; label: F.t("Address"); value: sv.issuer && sv.issuer.address ? sv.issuer.address : ""; onCommitted: (t) => sv.save("address", "--address", t.trim()) }
            Row { spacing: 12; width: body.width
                FieldInput { width: 100; label: F.t("Postcode"); mono: true; value: sv.issuer && sv.issuer.postcode ? sv.issuer.postcode : ""; onCommitted: (t) => sv.save("postcode", "--postcode", t.trim()) }
                FieldInput { width: parent.width - 100 - 130 - 24; label: F.t("City"); value: sv.issuer && sv.issuer.city ? sv.issuer.city : ""; onCommitted: (t) => sv.save("city", "--city", t.trim()) }
                FieldInput { width: 130; label: F.t("Country"); mono: true; value: sv.issuer ? sv.issuer.country : ""; error: sv.errors.country || ""
                    onCommitted: (t) => sv.save("country", "--country", t.trim()) } }
            Row { spacing: 12; width: body.width
                FieldInput { width: parent.width * 0.45 - 6; label: F.t("Email"); value: sv.issuer && sv.issuer.email ? sv.issuer.email : ""; onCommitted: (t) => sv.save("email", "--email", t.trim()) }
                FieldInput { width: parent.width * 0.55 - 6; label: "IBAN"; mono: true; value: sv.issuer && sv.issuer.iban ? sv.issuer.iban : ""; error: sv.errors.iban || sv.ibanWarn
                    onCommitted: (t) => sv.save("iban", "--iban", t.trim()) } }
            Labeled { label: F.t("Withholding on your invoices")
                Chips { width: parent.width; current: sv.issuer && sv.issuer.withholding ? sv.issuer.withholding : ""
                    options: sv.issuer && sv.issuer.country === "ES"
                             ? [["", F.t("None")], ["IRPF:pro", F.t("IRPF 15 %")], ["IRPF:pro_start", F.t("IRPF 7 % (first years)")]]
                             : [["", F.t("None")]]
                    onChosen: (v) => sv.save("wh", "--withholding", v) } }
            Txt { visible: !!sv.issuer && sv.issuer.country === "ES"; width: body.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                text: F.t("Freelancers in Spain withhold IRPF on invoices to businesses: 15 %, or 7 % in your first three years. It can be changed on each invoice.") }
            Txt { visible: !!sv.errors.wh; width: body.width; wrapMode: Text.WordWrap; text: sv.errors.wh || ""; font.pixelSize: Theme.fsSmall; color: Theme.alertText }
            Labeled { label: F.t("Logo")
                Row { spacing: 8
                    ActionButton { kind: "secondary"; label: sv.issuer && sv.issuer.logo ? F.t("Change the logo…") : F.t("Choose a logo…"); onClicked: logoPicker.open() }
                    ActionButton { visible: !!sv.issuer && !!sv.issuer.logo; kind: "ghost"; label: F.t("Remove"); onClicked: sv.save("logo", "--logo", "") } } }
            Txt { visible: !!sv.errors.logo; width: body.width; wrapMode: Text.WordWrap; text: sv.errors.logo || ""; font.pixelSize: Theme.fsSmall; color: Theme.alertText }
            Labeled { label: F.t("Brand colour")
                Row { spacing: 8
                    Repeater { model: ["#2a6f97", "#1f7a5c", "#8a3b12", "#6b3fa0", "#b3263e", "#222222"]
                        Rectangle { required property string modelData; width: 24; height: 24; radius: 12; color: modelData
                            border.width: sv.issuer && sv.issuer.brand_color === modelData ? 3 : 0; border.color: Theme.strong
                            TapHandler { onTapped: sv.save("brand", "--brand-color", parent.modelData) }
                            HoverHandler { cursorShape: Qt.PointingHandCursor } } }
                    FieldInput { width: 110; boxH: 26; mono: true; placeholder: "#2a6f97"; value: sv.issuer && sv.issuer.brand_color ? sv.issuer.brand_color : ""
                        error: sv.errors.brand || ""; onCommitted: (t) => sv.save("brand", "--brand-color", t.trim()) } } }

            // ── Invoicing
            Section { id: invoicing; title: F.t("Invoicing") }
            Labeled { label: F.t("Payment terms")
                Row { spacing: 8
                    FieldInput { width: 90; boxH: 28; mono: true; suffix: F.t("days"); value: sv.config ? String(sv.config.invoice.payment_days) : ""; error: sv.errors["invoice.payment_days"] || ""
                        onCommitted: (t) => { const n = parseInt(t, 10); if (isNaN(n)) sv.unset("invoice.payment_days"); else sv.set("invoice.payment_days", n) } }
                    Txt { anchors.verticalCenter: parent.verticalCenter; text: F.t("from the issue date; a client can have their own"); font.pixelSize: Theme.fsSmall; color: Theme.text2 } } }
            Labeled { label: F.t("Quotes valid for")
                FieldInput { width: 90; boxH: 28; mono: true; suffix: F.t("days"); value: sv.config ? String(sv.config.invoice.quote_days) : ""; error: sv.errors["invoice.quote_days"] || ""
                    onCommitted: (t) => { const n = parseInt(t, 10); if (isNaN(n)) sv.unset("invoice.quote_days"); else sv.set("invoice.quote_days", n) } } }
            Labeled { label: F.t("Usual currency")
                FieldInput { width: 90; boxH: 28; mono: true; value: sv.config ? sv.config.invoice.currency : ""; error: sv.errors["invoice.currency"] || ""
                    onCommitted: (t) => { if (t.trim()) sv.set("invoice.currency", JSON.stringify(t.trim().toUpperCase())) } } }
            Labeled { label: F.t("Reminders, days after the due date")
                Row { spacing: 8
                    Repeater { model: 3
                        FieldInput { required property int index; width: 70; boxH: 28; mono: true; label: ""; value: sv.config ? String(sv.config.reminders.levels[index]) : ""
                            error: index === 0 ? (sv.errors["reminders.levels"] || "") : ""
                            onCommitted: (t) => { const n = parseInt(t, 10); if (isNaN(n)) return; const l = sv.config.reminders.levels.slice(); l[index] = n; sv.set("reminders.levels", "[" + l.join(", ") + "]") } } }
                    Txt { anchors.verticalCenter: parent.verticalCenter; text: F.t("friendly · firm · final"); font.pixelSize: Theme.fsSmall; color: Theme.text2 } } }

            // ── The PDF
            Section { id: pdfSec; title: F.t("The PDF"); sub: F.t("How your invoices look. The preview on the right changes as you choose.") }
            Labeled { label: F.t("Logo position")
                Chips { current: sv.config ? sv.config.pdf.logo_position : ""; options: [["left", F.t("Left")], ["right", F.t("Right")]]
                    onChosen: (v) => sv.set("pdf.logo_position", v) } }
            Labeled { label: F.t("Colour of headings")
                Chips { current: sv.config ? sv.config.pdf.accent : ""; options: [["auto", F.t("Your brand colour")], ["none", F.t("Black")]]
                    onChosen: (v) => sv.set("pdf.accent", v) } }
            Labeled { label: F.t("Text font")
                Chips { current: sv.config ? String(sv.config.pdf.font[0]) : ""
                    options: [["Inter", "Inter"], ["Libertinus Serif", "Libertinus Serif"], ["New Computer Modern", "Computer Modern"]]
                    onChosen: (v) => sv.set("pdf.font", "[\"" + v + "\", \"Libertinus Serif\"]") } }
            Labeled { label: F.t("Title font")
                Chips { current: sv.config ? String(sv.config.pdf.display_font[0]) : ""
                    options: [["Libertinus Serif", "Libertinus Serif"], ["Inter", "Inter"], ["New Computer Modern", "Computer Modern"]]
                    onChosen: (v) => sv.set("pdf.display_font", "[\"" + v + "\"]") } }
            Labeled { label: F.t("Text size")
                Chips { current: sv.config ? sv.config.pdf.size : ""; options: [["9pt", "9"], ["9.5pt", F.dec("9.5")], ["10pt", "10"], ["11pt", "11"]]
                    onChosen: (v) => sv.set("pdf.size", "\"" + v + "\"") } }
            Labeled { label: F.t("Paper")
                Chips { current: sv.config ? sv.config.pdf.paper : ""; options: [["a4", "A4"], ["us-letter", F.t("Letter")]]
                    onChosen: (v) => sv.set("pdf.paper", v) } }
            Labeled { label: F.t("Payment QR code")
                Chips { current: sv.config ? String(sv.config.pdf.show_qr) : ""; options: [["true", F.t("Show")], ["false", F.t("Hide")]]
                    onChosen: (v) => sv.set("pdf.show_qr", v) } }
            Labeled { label: F.t("Footer")
                FieldInput { width: parent.width; boxH: 28; placeholder: F.t("your name, address and numbers (automatic)")
                    value: sv.config && sv.config.pdf.footer !== "auto" ? sv.config.pdf.footer : ""
                    onCommitted: (t) => { if (t.trim()) sv.set("pdf.footer", JSON.stringify(t.trim())); else sv.unset("pdf.footer") } } }
            Txt { width: body.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                text: F.t("The words on the PDF and a template of your own: in files (Advanced, below), or ask your agent.") }

            // ── Numbering
            Section { id: numbering; title: F.t("Numbering"); sub: F.t("Without gaps: numbers never go back. Change the next one to carry on from your old tool.") }
            Repeater {
                model: sv.series
                Column { required property var modelData; spacing: 6; width: body.width
                    Row { spacing: 12; width: body.width
                        Txt { width: 150; elide: Text.ElideRight; text: sv.seriesName(modelData.series); anchors.verticalCenter: parent.verticalCenter; color: Theme.strong }
                        FieldInput { width: 160; boxH: 28; mono: true; label: ""; value: modelData.pattern; error: sv.errors["series." + modelData.series + ".pattern"] || ""
                            onCommitted: (t) => { if (t.trim()) sv.set("series." + modelData.series + ".pattern", JSON.stringify(t.trim())) } }
                        Txt { width: 120; anchors.verticalCenter: parent.verticalCenter; text: F.tf("e.g. %1", sv.example(modelData.pattern)); font.pixelSize: Theme.fsSmall; color: Theme.text2 }
                        Txt { anchors.verticalCenter: parent.verticalCenter; text: F.t("next"); font.pixelSize: Theme.fsSmall; color: Theme.text2 }
                        FieldInput { width: 120; boxH: 28; mono: true; value: modelData.next; error: sv.errors["s-" + modelData.series] || ""
                            onCommitted: (t) => sv.setNext(modelData.series, t) } }
                    Chips { x: 142; width: body.width - 142; current: sv.config && sv.config.series[modelData.series] ? sv.config.series[modelData.series].reset : "yearly"
                        options: [["yearly", F.t("Starts again every year")], ["never", F.t("Keeps counting")]]
                        onChosen: (v) => sv.set("series." + modelData.series + ".reset", v) } }
            }
            Txt { width: body.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                text: F.t("In the format, {year} is the year and {n:03} the number with three digits (001). France and Italy require the year when it starts again every year.") }

            // ── Language
            Section { id: lang; title: F.t("Language"); sub: F.t("Of this window. Each client's documents go in their own language (in Clients).") }
            Chips { width: body.width; current: sv.config ? sv.config.general.language : "auto"
                options: [["auto", F.t("Like Omarchy")], ["en", "English"], ["es", "Español"], ["de", "Deutsch"], ["fr", "Français"], ["it", "Italiano"], ["pt", "Português"], ["nl", "Nederlands"], ["pl", "Polski"]]
                onChosen: (v) => { if (sv.set("general.language", v)) win.notify(F.t("Saved. It applies when you open factum again.")) } }

            // ── Your agent
            Section { id: agentSec; title: F.t("Your agent")
                sub: sv.skillOk ? F.t("Installed: Claude Code, Codex and other agents know how to use factum.")
                                : F.t("Not installed yet: your AI agent (Claude Code, Codex…) learns to use factum with one click.") }
            Row { spacing: 8
                ActionButton { kind: sv.skillOk ? "secondary" : "primary"; label: sv.skillOk ? F.t("Install again") : F.t("Install the guide for your agent")
                    onClicked: sv.run("skill", ["skill", "install"], () => win.notify(F.t("Done: ask your agent things like \"invoice Acme for October\".")) ) }
                CliHint { cmd: "factum skill install"; anchors.verticalCenter: parent.verticalCenter } }
            Txt { visible: !!sv.errors.skill; width: body.width; wrapMode: Text.WordWrap; text: sv.errors.skill || ""; font.pixelSize: Theme.fsSmall; color: Theme.alertText }
            Txt { width: body.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.text2
                text: F.t("What your agent does alone and what it asks you first:") }
            Repeater {
                model: [["draft", F.t("Drafts")], ["record", F.t("Payments, expenses and clients")], ["issue", F.t("Issuing and reopening")],
                        ["delete", F.t("Deleting")], ["batch", F.t("Several at once (imports)")], ["config", F.t("Your settings")], ["send", F.t("Sending emails")]]
                Labeled { required property var modelData; label: modelData[1]
                    Chips { current: sv.agent ? sv.agent[modelData[0]] : ""; options: [["ask", F.t("Asks you first")], ["tell", F.t("Does it and tells you")]]
                        onChosen: (v) => sv.setAgent(modelData[0], v) } } }
            Txt { visible: !!sv.agent && sv.agent.issue === "tell"; width: body.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.alertText
                text: F.t("Your agent will issue invoices without asking you. Issued invoices cannot be deleted, only corrected.") }

            // ── Expense categories
            Section { id: catSec; title: F.t("Expense categories"); sub: F.t("To sort your expenses. The name is in your language.") }
            Repeater { model: sv.cats
                Row { required property var modelData; spacing: 8; width: body.width
                    FieldInput { width: parent.width - 100; boxH: 28; value: modelData.name; error: sv.errors["cat-" + modelData.key] || ""
                        onCommitted: (t) => { if (t.trim()) sv.run("cat-" + modelData.key, ["config", "set", modelData.key + "." + sv.language, t.trim(), "--file", "expense-categories.toml"]) } }
                    ActionButton { kind: "ghost"; label: F.t("Remove"); anchors.verticalCenter: parent.verticalCenter
                        onClicked: sv.run("cat-" + modelData.key, ["config", "set", modelData.key, "--unset", "--file", "expense-categories.toml"]) } } }
            FieldInput { width: body.width - 100; boxH: 28; placeholder: F.t("New category, and ↵"); resync: false; error: sv.errors.newcat || ""
                onCommitted: (t) => { if (t.trim()) { sv.run("newcat", ["config", "set", sv.slug(t) + "." + sv.language, t.trim(), "--file", "expense-categories.toml"]); text = "" } } }

            // ── Reminders
            Section { id: remSec; title: F.t("Emails"); sub: F.t("The email that goes with each invoice, and the reminders for those not paid. factum never sends them: your email program or your agent does.") }
            Chips { width: body.width; current: String(sv.remLevel); options: [["0", F.t("Sending the invoice")], ["1", F.t("1 · friendly")], ["2", F.t("2 · firm")], ["3", F.t("3 · final notice")]]
                onChosen: (v) => { sv.remLevel = Number(v); sv.loadReminder() } }
            Chips { width: body.width; current: sv.remLang; options: [["en", "English"], ["es", "Español"], ["de", "Deutsch"], ["fr", "Français"], ["it", "Italiano"], ["pt", "Português"], ["nl", "Nederlands"], ["pl", "Polski"]]
                onChosen: (v) => { sv.remLang = v; sv.loadReminder() } }
            Rectangle { width: body.width; height: 260; radius: Theme.radiusSmall; color: Theme.fillHover; border.width: remText.activeFocus ? 2 : 1
                border.color: remText.activeFocus ? Theme.accent : Theme.line
                Flickable { id: remFlick; anchors.fill: parent; anchors.margins: 10; contentHeight: remText.implicitHeight; clip: true
                    TextEdit { id: remText; width: remFlick.width; wrapMode: TextEdit.Wrap; font.family: Theme.mono; font.pixelSize: Theme.fsSmall; color: Theme.strong
                        selectByMouse: true; selectionColor: Theme.accent } } }
            Row { spacing: 8
                ActionButton { kind: "primary"; label: F.t("Save the text")
                    onClicked: sv.run("rem", ["config", "put", sv.remFile(), "--text", remText.text], () => win.notify(F.t("Saved"))) }
                ActionButton { visible: sv.remFrom === "yours"; kind: "ghost"; label: F.t("Back to factum's text")
                    onClicked: sv.run("rem", ["config", "put", sv.remFile(), "--reset"]) }
                Txt { anchors.verticalCenter: parent.verticalCenter; font.pixelSize: Theme.fsSmall; color: Theme.text2
                    text: sv.remFrom === "yours" ? F.t("yours") : sv.remFrom === "english" ? F.t("no text in this language yet: English") : F.t("factum's") } }
            Txt { visible: !!sv.errors.rem; width: body.width; wrapMode: Text.WordWrap; text: sv.errors.rem || ""; font.pixelSize: Theme.fsSmall; color: Theme.alertText }
            Txt { width: body.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                text: F.t("The first line is the subject. The words in braces are filled in for each invoice: {client}, {number}, {issue_date}, {due_date}, {days}, {amount}, {iban}, {seller}, {reference}. Lines starting with # are notes, not sent.") }

            // ── Advanced
            Section { id: advanced; title: F.t("Advanced"); sub: F.t("Almost programming: in text files, for you or your AI. The rest of ~/.config/factum is what this page writes.") }
            Repeater {
                model: [["template/", F.t("the words on the PDF, and your own template (Typst)")], ["taxes.d/", F.t("your own tax rates and legal mentions")],
                        ["hooks/", F.t("your scripts after issuing, a payment…")], ["exporters/", F.t("your adviser's format")], ["formats.toml", F.t("how numbers and dates are written")]]
                Row { required property var modelData; spacing: 10; width: body.width
                    Mono { width: 160; text: modelData[0]; font.pixelSize: Theme.fsSmall; color: Theme.strong }
                    Txt { width: parent.width - 170; wrapMode: Text.WordWrap; text: modelData[1]; font.pixelSize: Theme.fsSmall; color: Theme.text2 } }
            }
            Row { spacing: 10; width: body.width
                Txt { width: 160; text: F.t("PDF template"); font.pixelSize: Theme.fsSmall; font.weight: Font.DemiBold; color: Theme.strong }
                Txt { width: parent.width - 170; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.text2
                    text: sv.template && sv.template.in_use === "yours" ? F.t("yours (template/invoice.typ)") : F.t("factum's") } }
            Row { spacing: 10; width: body.width
                Txt { width: 160; text: F.t("Hooks"); font.pixelSize: Theme.fsSmall; font.weight: Font.DemiBold; color: Theme.strong }
                Txt { width: parent.width - 170; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.text2
                    text: sv.hooks.length === 0 ? F.t("none yet") : sv.hooks.map(h => h.event + " · " + h.path.replace(/^.*\//, "") + (h.executable ? "" : " (" + F.t("not executable") + ")")).join("\n") } }
            Row { spacing: 8
                ActionButton { kind: "secondary"; label: F.t("Open the folder"); keys: "O"; onClicked: F.open(sv.configDir) }
                CliHint { cmd: "factum config sample"; anchors.verticalCenter: parent.verticalCenter } }
            Mono { text: sv.configDir.replace(/^\/home\/[^/]+/, "~"); font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 }
            Item { width: 1; height: 6 }
            Caps { text: "factum check" }
            Row { visible: !!sv.check && sv.check.problems.length === 0; spacing: 8
                Check { state: "done" } Txt { text: F.t("All good."); font.pixelSize: Theme.fsSmall; color: Theme.text2 } }
            Repeater { model: sv.check ? sv.check.problems : []
                Row { required property var modelData; spacing: 8; width: body.width
                    StatusIcon { kind: modelData.severity === "error" ? "overdue" : "warn"; color: modelData.severity === "error" ? Theme.alert : Theme.strong; knockout: Theme.bg }
                    Txt { width: parent.width - 24; wrapMode: Text.WordWrap; text: F.msg(modelData.message); font.pixelSize: Theme.fsSmall; color: Theme.text } } }
        }
    }

    // What your invoices look like now (your details + the PDF settings).
    Rectangle {
        id: preview
        visible: sv.width > 1000 && sv.png !== ""
        anchors { top: header.bottom; right: parent.right; bottom: parent.bottom }
        // On a big screen the sheet grows until it fills the height.
        width: visible ? Math.max(Math.min(320, sv.width * 0.27), Math.min(sv.width * 0.45, sv.width - 170 - 680, (height - 60) / 1.4142 + 32)) : 0; color: Theme.surface
        Rectangle { width: 1; height: parent.height; color: Theme.line }
        Caps { x: 16; height: 44; verticalAlignment: Text.AlignVCenter; text: F.t("What your clients will see") }
        Rectangle { x: 16; y: 44; width: parent.width - 32; height: width * 1.4142; color: Theme.paper; border.width: Theme.dark ? 0 : 1; border.color: Theme.line
            Image { anchors.fill: parent; anchors.margins: 1; source: sv.png ? "file://" + sv.png + "?" + sv.pngRev : ""; cache: false; smooth: true; mipmap: true; fillMode: Image.PreserveAspectFit } }
    }
}

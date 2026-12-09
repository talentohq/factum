// First run: a single page with three steps and, on the right, the invoice your clients will
// see, re-rendered as each field is saved (`factum issuer preview`).
// 1. Your details (`issuer set`). 2. "Already invoicing this year?" (`series set invoice --next`).
// 3. Your agent (`factum skill install`). Ctrl ↵ start · Esc fill it in later.
import QtQuick
import Factum

FocusScope {
    id: fr
    property var issuer: null
    property var errors: ({})
    property string png: ""
    property int pngRev: 0
    property string next: ""
    property string country: ""
    readonly property var keys: [["Tab", F.t("next field")], ["Ctrl ↵", F.t("start")], ["Esc", F.t("fill it in later")]]
    readonly property var help: [[F.t("First run"), [["Tab", F.t("next field")], ["↵", F.t("save the field")], ["Ctrl ↵", F.t("start invoicing")], ["Esc", F.t("fill it in later")]]]]
    readonly property string status: Core.hasDatabase ? F.t("saved as you type") : F.t("nothing saved yet")
    readonly property var countries: ["ES", "DE", "FR", "IT", "PT", "NL", "PL", "BE", "AT", "IE"]
    // Examples in the fields, from your country (or none): [name, VAT, address, IBAN].
    readonly property var examples: ({
        ES: ["Mi Estudio SL", "ESB12345678", "Calle del Pez 27, 2º", "ES91 2100 0418 4502 0005 1332"],
        DE: ["Studio Nord GmbH", "DE123456789", "Speicherstadt 14", "DE89 3704 0044 0532 0130 00"],
        FR: ["Atelier Brume SARL", "FR53812345670", "12 rue des Lilas", "FR76 3000 6000 0112 3456 7890 189"],
        IT: ["Studio Rossi SRL", "IT12345678901", "Via Roma 12", "IT60 X054 2811 1010 0000 0123 456"],
        PT: ["Estúdio Lima Lda", "PT123456789", "Rua das Flores 10", "PT50 0002 0123 1234 5678 9015 4"],
        NL: ["Studio Polder BV", "NL123456789B01", "Keizersgracht 100", "NL91 ABNA 0417 1643 00"],
        PL: ["Studio Wisła sp. z o.o.", "PL1234567890", "ul. Długa 5", "PL61 1090 1014 0000 0712 1981 2874"],
        BE: ["Studio Brussel BV", "BE0123456789", "Rue Royale 20", "BE68 5390 0754 7034"],
        AT: ["Studio Wien GmbH", "ATU12345678", "Mariahilfer Straße 10", "AT61 1904 3002 3457 3201"],
        IE: ["Studio Liffey Ltd", "IE1234567T", "12 Grafton Street", "IE29 AIBK 9311 5212 3456 78"] })
    function ex(i) { const e = examples[country]; return e ? e[i] : "" }
    function probe() { return { issuer: issuer ? issuer.name : "", country: country, next: next, errors: errors, png: png } }

    property string ibanWarn: ""
    function load() {
        if (!Core.hasDatabase) { issuer = null; return }
        const env = F.run(["issuer", "show"])
        issuer = env.ok ? env.data.issuer : null
        ibanWarn = F.ibanWarning(env)
        if (issuer) country = issuer.country
        const s = F.run(["series", "list"])
        const i = s.ok ? s.data.items.find(x => x.series === "invoice") : null
        next = i ? i.next : ""
        if (issuer) {
            const p = F.run(["issuer", "preview"])
            if (p.ok) { png = p.data.path; pngRev++ }
        }
    }
    Component.onCompleted: { load(); nameField.forceActiveFocus() }

    // Each field is saved on leaving it. The first time, name and country are required: until
    // both are there, everything is saved together as soon as they are.
    property var pending: ({})
    // What a field shows: what factum saved, or — before the first save, which needs your name
    // and country together — what you typed, so it does not seem to vanish.
    function shown(flag, field) {
        if (issuer && issuer[field]) return issuer[field]
        return pending[flag] || ""
    }
    property bool skillDone: false
    function save(flag, value) {
        const p = Object.assign({}, pending); p[flag] = value; pending = p
        if (!issuer && (!pending["--name"] || !(pending["--country"] || country))) return
        if (!issuer && !pending["--country"]) p["--country"] = country
        const args = ["issuer", "set"]
        for (const k in p) args.push(k, p[k])
        const env = F.run(args)
        const e = {}
        if (!env.ok) { e[env.error.field || flag] = F.err(env); errors = e; return }
        errors = e; pending = ({})
        load()
    }
    function setNext(text) {
        const n = parseInt(String(text).replace(/\D+/g, ""), 10)
        if (!n) return
        const env = F.run(["series", "set", "invoice", "--next", String(n)])
        if (!env.ok) { const e = Object.assign({}, errors); e.next = F.err(env); errors = e; return }
        const e = Object.assign({}, errors); delete e.next; errors = e
        load()
    }
    Item { id: sink }
    function start() {
        sink.forceActiveFocus()
        if (!issuer) {
            const e = {}
            if (!pending["--name"] && !nameField.text.trim()) e.name = F.t("Needed: it goes on every invoice.")
            if (!country) e.country = F.t("Choose your country.")
            errors = e
            win.notify(F.t("Your name and country first: they go on every invoice."), true); nameField.forceActiveFocus(); return
        }
        win.loadSide()
        win.go("invoices")
    }

    Shortcut { sequences: ["Ctrl+Return", "Ctrl+Enter"]; enabled: !win.modal; onActivated: fr.start() }
    Keys.onEscapePressed: { Core.ensureDatabase(); win.loadSide(); win.go("invoices") }

    Item {
        id: main
        width: parent.width - aside.width; height: parent.height
        ViewHeader {
            id: header
            crumb: F.t("Welcome")
            title: F.t("Let's get your invoices ready")
            sub: F.t("three steps, all on this page")
            ActionButton { kind: "primary"; label: F.t("Start"); keys: "Ctrl ↵"; onClicked: fr.start() }
        }
        Flickable {
            anchors { top: header.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
            contentHeight: form.implicitHeight + 32; clip: true; boundsBehavior: Flickable.StopAtBounds
            Column {
                id: form; x: Theme.gutter; y: 16; width: Math.min(820, parent.width - 2 * Theme.gutter); spacing: 22

                // 1 · Your details
                Column {
                    width: parent.width; spacing: 10
                    Step { n: "1"; title: F.t("Your details, as they go on every invoice"); done: !!fr.issuer }
                    Row { spacing: 12; width: parent.width
                        FieldInput { id: nameField; objectName: "issuerName"; width: (parent.width - 12) * 0.6; label: F.t("Legal name"); placeholder: fr.ex(0)
                            value: fr.shown("--name", "name"); error: fr.errors.name || ""
                            note: !fr.issuer && !!fr.pending["--name"] && !fr.country ? F.t("Now choose your country: then it is saved.") : ""; onCommitted: (t) => fr.save("--name", t.trim()) }
                        FieldInput { objectName: "vatId"; width: (parent.width - 12) * 0.4; label: F.t("VAT number"); mono: true; placeholder: fr.ex(1)
                            value: fr.shown("--vat-id", "vat_id"); error: fr.errors.vat_id || ""; onCommitted: (t) => fr.save("--vat-id", t.trim()) }
                    }
                    Column { spacing: 4
                        Txt { text: F.t("Country: it decides your VAT rates and the legal texts"); font.pixelSize: Theme.fsSmall; color: Theme.text2 }
                        Flow { width: form.width; spacing: 6
                            Repeater {
                                model: fr.countries
                                Rectangle {
                                    required property string modelData
                                    readonly property bool on: fr.country === modelData
                                    width: cc.implicitWidth + 18; height: 26; radius: Theme.radiusSmall
                                    color: on ? Theme.accentFill : hov.hovered ? Theme.fillHover : "transparent"
                                    border.width: on ? 0 : 1; border.color: Theme.lineStrong
                                    Mono { id: cc; anchors.centerIn: parent; text: modelData + "  " + F.country(modelData); font.pixelSize: Theme.fsSmall
                                        color: parent.on ? Theme.onAccent : Theme.text }
                                    HoverHandler { id: hov; cursorShape: Qt.PointingHandCursor }
                                    // The field being typed in is saved first (fields save on leaving them).
                                    TapHandler { onTapped: { fr.country = modelData; sink.forceActiveFocus(); fr.save("--country", modelData) } }
                                }
                            }
                            FieldInput { objectName: "country"; width: 90; boxH: 26; mono: true; placeholder: F.t("other")
                                value: fr.countries.indexOf(fr.country) < 0 ? fr.country : ""; error: fr.errors.country || ""
                                onCommitted: (t) => { fr.save("--country", t.trim()); if (fr.issuer) fr.country = fr.issuer.country } }
                        }
                    }
                    Column { visible: fr.country === "ES"; spacing: 4; width: parent.width
                        Txt { text: F.t("Do you withhold IRPF? (freelancers invoicing businesses)"); font.pixelSize: Theme.fsSmall; color: Theme.text2 }
                        Chips { width: parent.width; current: fr.issuer && fr.issuer.withholding ? fr.issuer.withholding : ""
                            options: [["", F.t("No")], ["IRPF:pro", F.t("Yes, 15 %")], ["IRPF:pro_start", F.t("Yes, 7 % (first three years)")]]
                            onChosen: (v) => fr.save("--withholding", v) } }
                    FieldInput { width: parent.width; label: F.t("Address"); value: fr.shown("--address", "address")
                        placeholder: fr.ex(2); error: fr.errors.address || ""; onCommitted: (t) => fr.save("--address", t.trim()) }
                    Row { spacing: 12; width: parent.width
                        FieldInput { width: 110; label: F.t("Postcode"); mono: true; value: fr.shown("--postcode", "postcode")
                            error: fr.errors.postcode || ""; onCommitted: (t) => fr.save("--postcode", t.trim()) }
                        FieldInput { width: 200; label: F.t("City"); value: fr.shown("--city", "city")
                            error: fr.errors.city || ""; onCommitted: (t) => fr.save("--city", t.trim()) }
                        FieldInput { width: parent.width - 110 - 200 - 24; label: F.t("Email"); value: fr.shown("--email", "email")
                            error: fr.errors.email || ""; onCommitted: (t) => fr.save("--email", t.trim()) }
                    }
                    FieldInput { width: parent.width; label: F.t("IBAN, for the payment QR code"); mono: true; value: fr.shown("--iban", "iban")
                        placeholder: fr.ex(3); error: fr.errors.iban || fr.ibanWarn; onCommitted: (t) => fr.save("--iban", t.trim()) }
                }

                // 2 · Already invoicing?
                Column {
                    width: parent.width; spacing: 10
                    Step { n: "2"; title: F.t("Were you already invoicing this year?") }
                    Row { spacing: 12
                        FieldInput { objectName: "next"; width: 150; label: F.t("Next invoice number"); mono: true
                            value: fr.next; error: fr.errors.next || ""; onCommitted: (t) => fr.setNext(t) }
                        Txt { width: form.width - 170; anchors.bottom: parent.bottom; anchors.bottomMargin: 6; wrapMode: Text.WordWrap
                            font.pixelSize: Theme.fsSmall; color: Theme.text2
                            text: F.tf("Type the number that comes next (15, or %1): the numbering goes on with no gaps. Numbers never go back.", fr.next || Core.today.slice(0, 4) + "-015") }
                    }
                    Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.text2
                        text: F.t("To bring the old ones too, ask your agent: \"Import my invoices from this spreadsheet and carry on from the next one\".") }
                    CliHint { cmd: "factum help import" }
                }

                // 3 · Your agent
                Column {
                    width: parent.width; spacing: 10
                    Step { n: "3"; title: F.t("Your AI agent (optional)") }
                    Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.text2
                        text: F.t("This gives Claude Code, Codex and other agents the guide to work with factum. Then ask them things like \"Invoice Fjord for October's hours\". Anything that issues or deletes waits for your yes.") }
                    Row { spacing: 8
                        ActionButton { kind: "secondary"; label: fr.skillDone ? F.t("Installed ✓") : F.t("Install the guide for your agent")
                            onClicked: { const r = F.run(["skill", "install"]); if (r.ok) { fr.skillDone = true; win.notify(F.t("Done: ask your agent things like \"invoice Acme for October\".")) } else win.notify(F.err(r), true) } }
                        CliHint { cmd: "factum skill install"; anchors.verticalCenter: parent.verticalCenter } }
                }
            }
        }
    }

    component Step: Row {
        property string n; property string title; property bool done: false
        spacing: 10
        Rectangle { width: 22; height: 22; radius: Theme.radius > 0 ? 11 : 0; color: parent.done ? Theme.accentFill : "transparent"
            border.width: parent.done ? 0 : 1; border.color: Theme.lineStrong
            Mono { anchors.centerIn: parent; text: parent.parent.done ? "✓" : parent.parent.n; font.pixelSize: Theme.fsSmall
                color: parent.parent.done ? Theme.onAccent : Theme.text } }
        Txt { text: parent.title; font.weight: Font.DemiBold; color: Theme.strong; anchors.verticalCenter: parent.verticalCenter }
    }

    Rectangle {
        id: aside
        visible: fr.width > 900
        // On a big screen the sheet grows until it fills the height (half the window at most).
        anchors.right: parent.right; height: parent.height; color: Theme.surface
        width: visible ? Math.max(Math.min(400, fr.width * 0.36), Math.min(fr.width * 0.5, fr.width - 760, (height - 120) / 1.4142 + 32)) : 0
        Rectangle { width: 1; height: parent.height; color: Theme.line }
        Caps { x: 16; height: 56; verticalAlignment: Text.AlignVCenter; text: F.t("What your clients will see") }
        Rectangle {
            id: sheet
            x: 16; y: 56; width: parent.width - 32; height: width * 1.4142
            color: Theme.paper; border.width: Theme.dark ? 0 : 1; border.color: Theme.line
            Image { anchors.fill: parent; anchors.margins: 1; visible: fr.png !== ""; source: fr.png ? "file://" + fr.png + "?" + fr.pngRev : ""
                cache: false; smooth: true; mipmap: true; fillMode: Image.PreserveAspectFit }
            Text { visible: fr.png === ""; anchors.centerIn: parent; width: parent.width - 60; horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
                text: F.t("Your invoice appears here as soon as you give your name and country."); font.family: Theme.sans; font.pixelSize: Theme.fsSmall; color: Theme.paperInk; opacity: 0.6 }
        }
        Txt { x: 16; anchors.top: sheet.bottom; anchors.topMargin: 10; width: parent.width - 32; wrapMode: Text.WordWrap
            font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
            text: F.t("An example with your details. The template, colours and logo can be changed later (ask your agent).") }
    }
}

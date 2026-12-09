// Shortcuts for talking to the core from QML: `F.run([...])` runs a factum command (the same
// as the CLI) and returns the parsed envelope; `F.t` translates; the rest format values.
pragma Singleton
import QtQuick
import Factum

QtObject {
    function run(args) { return JSON.parse(Core.run(JSON.stringify(args))) }
    // A date as people type it → ISO: "25/11/2026", "25.11.26", "2026-11-25", or the way factum
    // shows it in your language ("25 Nov 2026"). Unknown text goes through, for factum to reject.
    function parseDate(text) {
        const t = String(text).trim()
        if (/^\d{4}-\d{2}-\d{2}$/.test(t)) return t
        const m = t.match(/^(\d{1,2})[./-](\d{1,2})[./-](\d{2}|\d{4})$/)
        const p = n => String(n).padStart(2, "0")
        if (m) return (m[3].length === 2 ? "20" + m[3] : m[3]) + "-" + p(m[2]) + "-" + p(m[1])
        const today = new Date(Core.today + "T12:00:00")
        for (let i = -60; i < 800; ++i) {
            const d = new Date(today.getTime() - i * 86400000)
            const iso = d.getFullYear() + "-" + p(d.getMonth() + 1) + "-" + p(d.getDate())
            if (Core.date(iso) === t) return iso
        }
        return t
    }
    // A UTC timestamp ("2026-11-25T15:21:00Z") in local time: "2026-11-25T16:21". factum stores UTC.
    function local(iso) {
        const d = new Date(iso)
        if (isNaN(d.getTime())) return iso
        const p = n => String(n).padStart(2, "0")
        return d.getFullYear() + "-" + p(d.getMonth() + 1) + "-" + p(d.getDate()) + "T" + p(d.getHours()) + ":" + p(d.getMinutes())
    }
    function t(s) { return Core.t(s) }
    // "%1 of %2" with its values.
    function tf(s) { let r = Core.t(s); for (let i = 1; i < arguments.length; ++i) r = r.split("%" + i).join(arguments[i]); return r }
    // Singular or plural per language: tn(5, "%1 invoice", "%1 invoices") → "5 faktur".
    function tn(n, one, many) { return Core.tn(n, one, many) }
    function money(d, cur) { return d === null || d === undefined ? "—" : Core.money(d, cur || "EUR") }
    function amount(d) { return d === null || d === undefined ? "—" : Core.amount(d) }
    // Opens a path or a mailto: link the way the desktop does (xdg-open); Qt only if that fails.
    function open(target) { if (!Core.openExternal(target)) Qt.openUrlExternally(target.startsWith("/") ? "file://" + target : target) }
    // Where a warning gets fixed in the window: {label, view, ident} for `win.go`, or null.
    function fixFor(w) {
        if (w && w.code === "seller_vat_prefix") return { label: Core.t("Fix my VAT number"), view: "settings", ident: "vat" }
        return null
    }
    // The "IBAN does not add up" warning of an `issuer show`, in the window's language, or "".
    function ibanWarning(env) { const w = env && env.ok ? (env.warnings || []).find(w => w.code === "iban_check") : null; return w ? msg(w.message) : "" }
    function dec(d) { return d === null || d === undefined ? "" : Core.decimal(d) }
    function date(d) { return d ? Core.date(d) : "—" }
    function pct(r) { return Core.percent(r) }
    function symbol(cur) { return ({ EUR: "€", GBP: "£", USD: "$", CHF: "CHF", PLN: "zł", SEK: "kr", DKK: "kr", NOK: "kr", CZK: "Kč" })[cur] || cur }
    // The first error in an envelope, for display.
    function err(env) {
        if (!env || !env.error) return ""
        // A number factum could not read: say how to write it, in your language.
        const howto = ["bad_price", "bad_amount", "bad_quantity"].indexOf(env.error.code) >= 0 ? " " + Core.t("Write a number: 85, 1200.50 or 1.200,50.") : ""
        return Core.msg(env.error.message) + howto
    }
    // One of factum's messages (warning, history entry) in your language, without terminal commands.
    function msg(text) { return text ? Core.msg(text) : "" }
    // Country name in the interface language (the most common ones; the rest show the code).
    function country(cc) {
        const n = { ES: Core.t("Spain"), DE: Core.t("Germany"), FR: Core.t("France"), IT: Core.t("Italy"), PT: Core.t("Portugal"), NL: Core.t("Netherlands"), PL: Core.t("Poland"),
                    BE: Core.t("Belgium"), AT: Core.t("Austria"), IE: Core.t("Ireland"), SE: Core.t("Sweden"), DK: Core.t("Denmark"), FI: Core.t("Finland"), GB: Core.t("United Kingdom"),
                    US: Core.t("United States"), CH: Core.t("Switzerland"), NO: Core.t("Norway") }[cc]
        return n || cc
    }
    // What the agent proposes, in words: "factum invoice issue → 2026-048 · Nordlicht GmbH · 3200.00 EUR"
    // → "Issue 2026-048 to Nordlicht GmbH · 3.200,00 €".
    function proposal(summary) {
        const m = String(summary).match(/^factum (\S+ \S+)(?: → (\S+) · (.*?) · (\S+) (\S+))?(?: (\S+))?$/)
        if (!m) return msg(summary)
        const what = { "invoice issue": Core.t("Issue"), "quote issue": Core.t("Issue the quote"), "invoice reopen": Core.t("Reopen"),
                       "invoice delete": Core.t("Delete the draft"), "quote delete": Core.t("Delete the draft"), "payment remove": Core.t("Remove the payment"),
                       "expense delete": Core.t("Delete the expense"), "expense import": Core.t("Import expenses"), "import invoices": Core.t("Import invoices") }[m[1]] || m[1]
        if (m[2]) return tf("%1 %2 · %3 · %4", what, m[2], m[3], money(m[4], m[5]))
        return what + (m[6] ? " " + m[6] : "")
    }
    // A line's VAT, in words: "21 %", "Reverse charge", "Exempt"… (the code, S/AE/E…, is for agents).
    function vat(category, rate) {
        return ({ S: pct(rate), AE: Core.t("Reverse charge"), E: Core.t("Exempt"), Z: Core.t("0 % rate"), K: Core.t("Intra-EU supply"),
                  G: Core.t("Export"), O: Core.t("Not subject") })[category] || (category + " " + pct(rate))
    }
    // The same, short, for a line's tax cell: "21 %", "0 %", "Exempt".
    function vatShort(category, rate) {
        return ({ S: pct(rate), AE: pct("0"), K: pct("0"), G: pct("0"), Z: pct("0"), E: Core.t("Exempt"), O: Core.t("Not subject") })[category] || (category + " " + pct(rate))
    }
    function language(code) {
        const n = { en: Core.t("English"), es: Core.t("Spanish"), de: Core.t("German"), fr: Core.t("French"), it: Core.t("Italian"), pt: Core.t("Portuguese"), nl: Core.t("Dutch"), pl: Core.t("Polish") }[code]
        return n || code
    }
    // The tax situation, in words, and its short code.
    function treatment(t) {
        return ({ "domestic": Core.t("Domestic · VAT"), "eu-b2b-services": Core.t("EU B2B services · reverse charge"),
                  "eu-b2b-goods": Core.t("EU B2B goods · intra-EU supply"), "export": Core.t("Export outside the EU"),
                  "outside-scope": Core.t("Outside the scope of VAT"), "small-business": Core.t("Small business · VAT exempt") })[t] || t
    }
    // Quote statuses: in many languages "quote" doesn't have the grammatical gender of "invoice".
    function quoteStatusLabel(s) {
        return ({ draft: Core.t("quote|Draft"), issued: Core.t("quote|Issued"), sent: Core.t("quote|Sent") })[s] || statusLabel(s)
    }
    function statusLabel(s) {
        return ({ draft: Core.t("Draft"), issued: Core.t("Issued"), sent: Core.t("Sent"), paid: Core.t("Paid"), overdue: Core.t("Overdue"),
                  void: Core.t("Void"), partial: Core.t("Partly paid"), accepted: Core.t("Accepted"), rejected: Core.t("Rejected"),
                  expired: Core.t("Expired"), converted: Core.t("Converted") })[s] || s
    }
}

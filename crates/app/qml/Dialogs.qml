// What each confirmation dialog says, built from factum's preview (what would happen,
// rehearsed on a copy of the database): number, dates and total come from there, not the window.
pragma Singleton
import QtQuick
import Factum

QtObject {
    function first(warnings) { return warnings && warnings.length ? F.msg(warnings[0].message) : "" }
    // A warning the person can fix in the window: that one is shown, with a button that goes there.
    function fixable(warnings) { return (warnings || []).find(w => !!F.fixFor(w)) }

    function issue(p, warnings) {
        const quote = p.kind === "quote"
        return {
            title: F.tf(quote ? "Issue the quote to %1?" : "Issue the invoice to %1?", p.buyer ? p.buyer.name : ""),
            intro: quote ? F.t("It gets its number in the quote series and can no longer be edited.")
                         : F.t("It gets its number and can no longer be edited. You can reopen it while it is not marked as sent and has no payments."),
            rows: [[F.t("Number"), "—", p.number || "—"],
                   [F.t("Date"), "—", F.date(p.issue_date)],
                   [quote ? F.t("Valid until") : F.t("Due"), "—", F.date(p.due_date)],
                   [F.t("Total"), F.money(p.totals.payable, p.currency), F.money(p.totals.payable, p.currency)]],
            warning: fixable(warnings) ? F.msg(fixable(warnings).message) : first(warnings),
            fix: fixable(warnings) ? F.fixFor(fixable(warnings)) : null,
            confirmLabel: F.tf("Issue %1", p.number || "")
        }
    }
    function remove(p, warnings) {
        return {
            title: F.tf("Delete draft %1?", p.deleted || ""),
            intro: F.t("A draft has no number yet, so nothing is lost in the numbering. Hours on it go back to unbilled."),
            warning: first(warnings),
            confirmLabel: F.t("Delete")
        }
    }
    function correct(p, warnings) {
        return {
            title: F.tf("Correct %1 with a credit note?", p.corrects || ""),
            intro: F.t("factum prepares a credit note draft that cancels it. You check it and issue it; the original keeps its number."),
            rows: [[F.t("Corrects"), "—", p.corrects || ""], [F.t("Credit note"), "—", F.money(p.totals.payable, p.currency)]],
            warning: first(warnings),
            confirmLabel: F.t("Prepare the credit note")
        }
    }
    function reopen(p, warnings) {
        return {
            title: F.tf("Reopen %1?", p.number || p.id),
            intro: F.t("It goes back to draft and keeps its number. It stays in the history. Once sent or paid, it is corrected with a credit note instead."),
            rows: [[F.t("Status"), F.t("Issued"), F.t("Draft")]],
            warning: first(warnings),
            confirmLabel: F.t("Reopen")
        }
    }

    // The right dialog for any command (agent proposals, undo).
    function forCommand(args, fromAgent) {
        const path = args.slice(0, 2).join(" ")
        const base = path.endsWith(" issue") ? issue : path.endsWith(" delete") && (args[2] || "").startsWith("D-") ? remove
                   : path === "invoice correct" ? correct : path === "invoice reopen" ? reopen : null
        return (p, w) => {
            const spec = base ? base(p, w) : { title: F.tf("Do it? %1", "factum " + args.join(" ")), intro: F.t("This is what factum would do; nothing has changed yet."),
                                                warning: first(w), confirmLabel: F.t("Do it") }
            if (fromAgent) { spec.agent = true; spec.title = F.t("Your agent proposes:") + " " + spec.title }
            return spec
        }
    }
}

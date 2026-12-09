// Record a payment (P): amount (defaults to what's left), date (today) and the bank
// reference. It's `factum payment add`; factum says where the invoice stands.
import QtQuick
import Factum

Rectangle {
    id: o
    property string invoice: ""
    property var doc: null
    property Item back: null
    visible: false
    color: Theme.scrim
    anchors.fill: parent

    function open(id) {
        const env = F.run(["invoice", "show", id])
        if (!env.ok) { win.notify(F.err(env), true); return }
        back = Window.activeFocusItem
        invoice = id; doc = env.data
        amount.value = F.amount(doc.totals.due); amount.text = amount.value; amount.error = ""
        date.value = F.date(Core.today); date.text = date.value; date.error = ""
        ref.value = ""; ref.text = ""
        visible = true
        amount.forceActiveFocus()
    }
    function close() { visible = false; if (back) back.forceActiveFocus() }
    function save() {
        const args = ["payment", "add", invoice, "--amount", Num.parse(amount.text), "--date", F.parseDate(date.text)]
        if (ref.text.trim() !== "") args.push("--ref", ref.text.trim())
        const env = F.run(args)
        if (!env.ok) {
            const e = env.error
            if (e.field === "date") date.error = F.msg(e.message)
            else amount.error = F.msg(e.message)
            return
        }
        close()
        const d = env.data.invoice
        win.notify(d.status === "paid" ? F.tf("Payment recorded · %1 is paid", d.id)
                                       : F.tf("Payment recorded · %1 still due on %2", F.money(d.totals.due, d.currency), d.id))
    }

    MouseArea { anchors.fill: parent; onClicked: o.close() }
    Panel {
        anchors.centerIn: parent; width: 420; height: col.implicitHeight + 32
        MouseArea { anchors.fill: parent }
        Column {
            id: col; x: 18; y: 16; width: parent.width - 36; spacing: 12
            Txt { text: o.doc ? F.tf("Payment for %1", o.doc.id) : ""; font.pixelSize: Theme.fsTitle - 1; font.weight: Font.DemiBold; color: Theme.strong }
            Txt { text: o.doc ? F.tf("%1 · due %2", o.doc.buyer.name, F.money(o.doc.totals.due, o.doc.currency)) : ""; font.pixelSize: Theme.fsSmall; color: Theme.text2 }
            Row { spacing: 12
                FieldInput { id: amount; width: 150; label: F.t("Amount"); mono: true; passEnter: true; resync: false; align: Text.AlignRight; suffix: o.doc ? o.doc.currency : ""
                    KeyNavigation.tab: date; onCommitted: {} }
                FieldInput { id: date; width: 130; label: F.t("Date"); mono: true; passEnter: true; resync: false; KeyNavigation.tab: ref }
            }
            Txt { visible: o.doc !== null && Number(Num.parse(amount.text)) > Number(o.doc.totals.due) + 0.004
                text: o.doc ? F.tf("That is more than what is due (%1). Check the amount.", F.money(o.doc.totals.due, o.doc.currency)) : ""
                width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.alertText }
            FieldInput { id: ref; width: parent.width; label: F.t("Bank reference"); placeholder: F.t("optional"); mono: true; passEnter: true; resync: false; KeyNavigation.tab: amount }
            CliHint { cmd: "factum payment add " + o.invoice }
            Item { width: parent.width; height: 28
                Row { anchors.right: parent.right; spacing: 8
                    ActionButton { kind: "ghost"; label: F.t("Cancel"); keys: "Esc"; onClicked: o.close() }
                    ActionButton { kind: "primary"; label: F.t("Record"); keys: "↵"; onClicked: o.save() } } }
        }
        Keys.onReturnPressed: o.save()
        Keys.onEnterPressed: o.save()
        Keys.onEscapePressed: o.close()
    }
}

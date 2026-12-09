// New client, over whatever you are doing (C in Clients, "Create «…»" when choosing a client for
// an invoice, a quote or hours, the palette). `open(name, done)`: `name` prefills the field,
// `done(client)` runs after adding it, and you are back where you were.
// Country: your own by default; the code or the name ("Sweden", "Suecia") both work.
import QtQuick
import Factum

Rectangle {
    id: d
    visible: false
    anchors.fill: parent; color: Theme.scrim
    property string err: ""
    property var done: null
    property Item back: null

    function open(name, cb) {
        back = Window.activeFocusItem
        err = ""; done = cb || null
        nName.text = name || ""; nVat.text = ""; nAddress.text = ""; nPostcode.text = ""; nCity.text = ""; nEmail.text = ""
        nCountry.text = win.issuer && win.issuer.country ? win.issuer.country : ""
        visible = true
        nName.forceActiveFocus()
    }
    function close() { visible = false; if (back) back.forceActiveFocus() }
    function save() {
        const args = ["client", "add", "--name", nName.text.trim(), "--country", nCountry.text.trim()]
        const opt = [["--vat-id", nVat], ["--address", nAddress], ["--postcode", nPostcode], ["--city", nCity], ["--email", nEmail]]
        for (const [flag, f] of opt) if (f.text.trim()) args.push(flag, f.text.trim())
        const env = F.run(args)
        if (!env.ok) { err = F.err(env); return }
        const c = env.data.client
        const cb = done
        close()
        win.notify(F.tf("%1 added · %2", c.name, F.treatment(c.treatment_in_effect)))
        if (cb) cb(c)
    }

    MouseArea { anchors.fill: parent; onClicked: d.close() }
    Panel {
        anchors.centerIn: parent; width: Math.min(480, parent.width - 48); height: ac.implicitHeight + 32
        MouseArea { anchors.fill: parent }
        Column { id: ac; x: 18; y: 16; width: parent.width - 36; spacing: 12
            Txt { text: F.t("New client"); font.pixelSize: Theme.fsTitle - 1; font.weight: Font.DemiBold; color: Theme.strong }
            FieldInput { id: nName; objectName: "clientName"; width: parent.width; label: F.t("Legal name"); resync: false; passEnter: true
                KeyNavigation.tab: nCountry }
            Row { spacing: 12
                FieldInput { id: nCountry; width: 120; label: F.t("Country"); mono: true; resync: false; passEnter: true; KeyNavigation.tab: nVat }
                FieldInput { id: nVat; width: ac.width - 132; label: F.t("VAT number"); mono: true; placeholder: F.t("if they have one"); resync: false; passEnter: true
                    KeyNavigation.tab: nAddress } }
            FieldInput { id: nAddress; width: parent.width; label: F.t("Address"); resync: false; passEnter: true; KeyNavigation.tab: nPostcode }
            Row { spacing: 12
                FieldInput { id: nPostcode; width: 100; label: F.t("Postcode"); resync: false; passEnter: true; KeyNavigation.tab: nCity }
                FieldInput { id: nCity; width: ac.width - 112; label: F.t("City"); resync: false; passEnter: true; KeyNavigation.tab: nEmail } }
            FieldInput { id: nEmail; width: parent.width; label: F.t("Email"); placeholder: F.t("for reminders"); resync: false; passEnter: true
                KeyNavigation.tab: nName }
            Txt { visible: d.err !== ""; width: parent.width; wrapMode: Text.WordWrap; text: d.err; font.pixelSize: Theme.fsSmall; color: Theme.alertText }
            Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                text: F.t("factum suggests how to invoice them from the country and the VAT number. The address goes on the invoice; the rest can wait.") }
            Item { width: parent.width; height: 28
                Row { anchors.right: parent.right; spacing: 8
                    ActionButton { kind: "ghost"; label: F.t("Cancel"); keys: "Esc"; onClicked: d.close() }
                    ActionButton { kind: "primary"; label: F.t("Add"); keys: "↵"; onClicked: d.save() } } }
        }
        Keys.onReturnPressed: d.save()
        Keys.onEnterPressed: d.save()
        Keys.onEscapePressed: d.close()
    }
}

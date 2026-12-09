// About factum: the version, who makes it (TalentoHQ), the licence and where the code lives,
// where your data is, and what factum is built on. Opened from the bottom of the sidebar, the
// "factum" name at the top of it, or Ctrl K.
// Keys: T talentohq.com · G the code · R report a problem · L third-party licences.
import QtQuick
import Factum

FocusScope {
    id: ab
    readonly property string repo: "https://github.com/talentohq/factum"
    property string version: ""
    property string database: ""
    readonly property var links: ({ t: "https://talentohq.com", g: repo, r: repo + "/issues", l: repo + "/blob/main/THIRD-PARTY.md" })
    readonly property var keys: [["T", "talentohq.com"], ["G", F.t("the code")], ["R", F.t("report a problem")], ["L", F.t("licences")]]
    readonly property var help: [[F.t("About factum"), [["T", F.t("open talentohq.com")], ["G", F.t("open the code on GitHub")],
                                                       ["R", F.t("report a problem or suggest something")], ["L", F.t("third-party licences")]]]]
    function probe() { return { version: version, database: database } }

    Component.onCompleted: {
        const v = F.run(["version"]); version = v.ok ? v.data.factum : ""
        const p = F.run(["config", "path"]); database = p.ok ? p.data.database.path : ""
    }
    Shortcut { sequence: "T"; enabled: !win.modal; onActivated: F.open(ab.links.t) }
    Shortcut { sequence: "G"; enabled: !win.modal; onActivated: F.open(ab.links.g) }
    Shortcut { sequence: "R"; enabled: !win.modal; onActivated: F.open(ab.links.r) }
    Shortcut { sequence: "L"; enabled: !win.modal; onActivated: F.open(ab.links.l) }

    component Section: Column {
        property string title
        property string body
        width: col.width; spacing: 8
        Item { width: 1; height: 14 }
        Txt { text: parent.title; font.pixelSize: Theme.fsTitle; font.weight: Font.DemiBold; color: Theme.strong }
        Txt { width: parent.width; wrapMode: Text.WordWrap; text: parent.body; color: Theme.text; lineHeight: 1.15 }
    }

    ViewHeader { id: header; title: F.t("About factum") }

    Flickable {
        id: flick
        anchors { top: header.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
        contentHeight: col.implicitHeight + 64; clip: true; boundsBehavior: Flickable.StopAtBounds
        Column {
            id: col; x: Theme.gutter; y: 28; width: Math.min(600, flick.width - 2 * Theme.gutter); spacing: 10

            Row { spacing: 12
                Rectangle { width: 16; height: 16; color: Theme.accent; radius: Math.min(3, Theme.radius); anchors.verticalCenter: parent.verticalCenter }
                Mono { text: "factum"; font.pixelSize: Theme.fsTitle + 10; font.weight: Font.DemiBold; color: Theme.strong; anchors.verticalCenter: parent.verticalCenter }
                Mono { text: ab.version; font.pixelSize: Theme.fsBody; color: Theme.text2; anchors.verticalCenter: parent.verticalCenter } }
            Txt { width: parent.width; wrapMode: Text.WordWrap; color: Theme.text2
                text: F.t("The invoicing app your AI runs for you, connects to your tools and reshapes to fit the way you work.") }

            Section { title: F.t("Made by TalentoHQ")
                body: F.t("TalentoHQ makes business management software for small companies: HR, time tracking, invoicing, CRM and projects in one place. factum is the free, open side of the same idea: a small tool that lives on your computer and that your AI can run and adapt.") }
            ActionButton { kind: "primary"; label: "talentohq.com"; keys: "T"; onClicked: F.open(ab.links.t) }

            Section { title: F.t("Free and open")
                body: F.t("MIT licence: use it, change it and share it. The code is on GitHub, and that is also the place to report a problem or suggest something.") }
            Row { spacing: 8
                ActionButton { label: F.t("The code"); keys: "G"; onClicked: F.open(ab.links.g) }
                ActionButton { label: F.t("Report a problem"); keys: "R"; onClicked: F.open(ab.links.r) } }

            Section { title: F.t("Your data")
                body: F.t("It stays on this computer, in one file. No account, no cloud, no tracking.") }
            Mono { visible: ab.database !== ""; width: parent.width; elide: Text.ElideMiddle; font.pixelSize: Theme.fsSmall; color: Theme.text2
                text: ab.database.replace(/^\/home\/[^/]+/, "~") }

            Section { title: F.t("Built on")
                body: F.t("Qt, Typst, SQLite, Rust and many other open projects. Thank you to everyone who makes them.") }
            ActionButton { label: F.t("Third-party licences"); keys: "L"; onClicked: F.open(ab.links.l) }
        }
    }
}

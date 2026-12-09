// Your agent's activity. The policy in one line (agent.toml), what's waiting for your yes
// (proposals left by the CLI) and the history, with "undo" where there's an opposite command.
// It's a convenience, not a security barrier: the safety net is the history, the backups and
// the fact that issued invoices can't be deleted.
// Keys: ↵ confirm the proposal · Del discard it · ↑↓ history · Ctrl Z undo · F filter.
import QtQuick
import Factum

FocusScope {
    id: av
    property var policy: ({})
    property var proposals: []
    property var log: []
    property string who: ""          // "", "agent", "human"
    property int cursor: 0
    readonly property var current: log.length ? log[Math.min(cursor, log.length - 1)] : null
    readonly property var first: proposals.length ? proposals[0] : null
    readonly property var keys: [["↵", F.t("confirm")], ["Del", F.t("dismiss")], ["↑↓", F.t("history")], ["Ctrl Z", F.t("undo")], ["F", F.t("filter")]]
    readonly property var help: [[F.t("Activity"), [["↵", F.t("confirm what your agent proposed")], ["Del", F.t("dismiss it")], ["↑↓ J K", F.t("move in the history")],
                                                   ["Ctrl Z", F.t("undo that entry, if possible")], ["F", F.t("all / your agent / you")], ["O", F.t("open what it touched")]]]]
    readonly property string status: F.tn(proposals.length, "%1 waits for your yes", "%1 wait for your yes")
    function probe() { return { proposals: proposals.length, log: log.length, cursor: cursor, undo: current && current.undo ? current.undo.join(" ") : "", who: who } }

    function load() {
        const c = F.run(["config", "show"])
        policy = c.ok ? c.data.agent : ({})
        const p = F.run(["proposal", "list"])
        proposals = p.ok ? p.data.items : []
        const args = ["log", "--limit", "100"]
        if (who) args.push("--actor", who)
        const l = F.run(args)
        // Filling in your details field by field is one change: consecutive edits of them by the
        // same person on the same day show as one line (the newest). `factum log` keeps them all.
        const mine = e => e.action === "issuer.edit" || e.action === "issuer.create"
        log = l.ok ? l.data.items.filter(e => e.actor !== "system")
                     .filter((e, i, xs) => !(i > 0 && mine(e) && mine(xs[i - 1]) && xs[i - 1].actor === e.actor
                                              && F.local(xs[i - 1].at).slice(0, 10) === F.local(e.at).slice(0, 10))) : []
    }
    Timer { id: reload; interval: 120; onTriggered: av.load() }
    Connections { target: Core; function onRevisionChanged() { reload.restart() } }
    Component.onCompleted: load()

    readonly property var classNames: ({ draft: F.t("drafts"), record: F.t("payments, expenses and clients"), issue: F.t("issuing and reopening"),
                                         delete: F.t("deleting"), batch: F.t("batches"), config: F.t("your settings"), send: F.t("sending emails") })
    function classes(mode) { return Object.keys(policy).filter(k => policy[k] === mode).map(k => classNames[k] || k).join(" · ") }
    function argsOf(p) {
        const out = []
        for (let i = 0; i < p.command.length; ++i) {
            const a = p.command[i]
            if (a === "--demo" || a === "--json") continue
            if (a === "--db") { ++i; continue }
            out.push(a)
        }
        return out
    }
    function confirmProposal(p) {
        if (!p) return
        // The window asks factum again: the preview reflects now, not back then.
        win.act(argsOf(p), Dialogs.forCommand(argsOf(p), true), () => win.notify(F.t("Done, as your agent proposed")))
    }
    function dismiss(p) { if (p) win.act(["proposal", "dismiss", p.code], null, () => win.notify(F.t("Dismissed: your agent will see it is no longer pending"))) }
    function undo(e) {
        if (!e || !e.undo) { win.notify(F.t("That one cannot be undone here (issued invoices are corrected with a credit note)."), true); return }
        win.act(e.undo, Dialogs.forCommand(e.undo, false), () => win.notify(F.tf("Undone: %1", F.msg(e.summary))))
    }
    function openEntry(e) {
        if (!e || e.entity !== "invoice" || !e.entity_id) return
        const r = F.run(["invoice", "show", "D-" + e.entity_id])
        if (r.ok) win.open(r.data.id)
    }
    function move(d) { cursor = Math.max(0, Math.min(log.length - 1, cursor + d)) }

    Shortcut { sequences: ["Return", "Enter"]; enabled: !win.modal && !!av.first; onActivated: av.confirmProposal(av.first) }
    Shortcut { sequences: ["Del", "Backspace"]; enabled: !win.modal && !!av.first; onActivated: av.dismiss(av.first) }
    Shortcut { sequences: ["Down", "J"]; enabled: !win.modal; onActivated: av.move(1) }
    Shortcut { sequences: ["Up", "K"]; enabled: !win.modal; onActivated: av.move(-1) }
    Shortcut { sequence: "Ctrl+Z"; enabled: !win.modal; onActivated: av.undo(av.current) }
    Shortcut { sequence: "O"; enabled: !win.modal; onActivated: av.openEntry(av.current) }
    Shortcut { sequence: "F"; enabled: !win.modal; onActivated: { av.who = av.who === "" ? "agent" : av.who === "agent" ? "human" : ""; av.cursor = 0; av.load() } }

    ViewHeader {
        id: header
        crumb: F.t("Your agent")
        title: "✦ " + F.t("Activity")
        Row { spacing: 6; anchors.verticalCenter: parent ? parent.verticalCenter : undefined
            FilterChip { label: F.t("All"); active: av.who === ""; onClicked: { av.who = ""; av.load() } }
            FilterChip { label: "✦ " + F.t("Your agent"); active: av.who === "agent"; onClicked: { av.who = "agent"; av.load() } }
            FilterChip { label: F.t("You"); active: av.who === "human"; onClicked: { av.who = "human"; av.load() } } }
    }
    Flickable {
        anchors { top: header.bottom; left: parent.left; right: parent.right; bottom: parent.bottom }
        contentHeight: body.implicitHeight + 32; clip: true; boundsBehavior: Flickable.StopAtBounds
        Column {
            id: body; x: Theme.gutter; y: 14; width: Math.min(760, parent.width - 2 * Theme.gutter); spacing: 14
            // The policy, in one line.
            Rectangle {
                width: parent.width; height: pol.implicitHeight + 20; radius: Theme.radiusSmall; color: Theme.fillHover; border.width: 1; border.color: Theme.line
                Column { id: pol; x: 12; y: 10; width: parent.width - 24; spacing: 4
                    Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.strong
                        text: F.tf("It asks you before: %1", av.classes("ask")) }
                    Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall; color: Theme.text
                        text: F.tf("It does it and tells you: %1", av.classes("tell")) }
                    Txt { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                        text: F.t("Change it in ~/.config/factum/agent.toml (or ask your agent).") } }
            }
            // What's waiting for your yes.
            Caps { text: F.tf("Waiting for your yes · %1", av.proposals.length) }
            Repeater {
                model: av.proposals
                Panel {
                    required property var modelData
                    required property int index
                    width: body.width; height: card.implicitHeight + 24
                    border.color: index === 0 ? Theme.accent : Theme.lineStrong; border.width: index === 0 ? 2 : 1
                    Column { id: card; x: 14; y: 12; width: parent.width - 28; spacing: 8
                        Row { spacing: 8; width: parent.width
                            Text { text: "✦"; color: Theme.accentText; font.pixelSize: 14 }
                            Txt { width: parent.width - 22; wrapMode: Text.WordWrap; text: F.proposal(modelData.summary); font.weight: Font.DemiBold; color: Theme.strong } }
                        Mono { text: F.date(F.local(modelData.created_at).slice(0, 10)) + " " + F.local(modelData.created_at).slice(11, 16) + " · factum " + av.argsOf(modelData).join(" ")
                            font.pixelSize: Theme.fsMonoSmall; color: Theme.text2; width: parent.width; elide: Text.ElideRight }
                        Row { spacing: 8
                            ActionButton { kind: "primary"; label: F.t("Review and confirm"); keys: index === 0 ? "↵" : ""; onClicked: av.confirmProposal(modelData) }
                            ActionButton { kind: "ghost"; label: F.t("Dismiss"); keys: index === 0 ? "Del" : ""; onClicked: av.dismiss(modelData) } }
                    }
                }
            }
            Txt { visible: av.proposals.length === 0; text: F.t("Nothing waits for your yes."); font.pixelSize: Theme.fsSmall; color: Theme.text2 }
            // History.
            Caps { text: F.t("History"); topPadding: 6 }
            Repeater {
                model: av.log
                Item {
                    id: hi
                    required property var modelData
                    required property int index
                    readonly property bool newDay: index === 0 || F.local(av.log[index - 1].at).slice(0, 10) !== F.local(modelData.at).slice(0, 10)
                    width: body.width; height: (newDay ? 26 : 0) + ti.implicitHeight + 6
                    Caps { visible: hi.newDay; y: 6; text: F.date(F.local(hi.modelData.at).slice(0, 10)); color: Theme.text2 }
                    Rectangle { y: hi.newDay ? 26 : 0; x: -8; width: parent.width + 16; height: ti.implicitHeight + 4; radius: Theme.radiusSmall
                        color: hi.index === av.cursor ? Theme.fillCursor : "transparent" }
                    TimelineItem {
                        id: ti
                        y: (hi.newDay ? 26 : 0) + 4; width: parent.width
                        agent: hi.modelData.actor === "agent"; text: F.msg(hi.modelData.summary)
                        time: F.local(hi.modelData.at).slice(11, 16)
                        undo: !!hi.modelData.undo; last: hi.index === av.log.length - 1
                    }
                    TapHandler { onTapped: av.cursor = hi.index; onDoubleTapped: av.openEntry(hi.modelData) }
                }
            }
            Txt { width: parent.width; wrapMode: Text.WordWrap; topPadding: 8; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2
                text: F.t("Asking first is a convenience, not a security barrier: the safety net is this history, the backups and that nothing issued is ever deleted.") }
            CliHint { cmd: "factum log --actor agent" }
        }
    }
}

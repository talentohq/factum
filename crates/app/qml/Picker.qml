// A list to choose from (client, tax situation, language…), over a scrim. Typing filters;
// ↑↓ move, ↵ picks, Esc closes. `open({title, options: [{value, label, detail, sub, tag, also}],
// current, hint, create}, picked)`. `create: {label, run}` adds a last entry, "Create «what you
// typed»" (or `label` with nothing typed), that calls `run(text)`. `also`: more words that match
// (not shown). On close, focus returns.
import QtQuick
import Factum

Rectangle {
    id: p
    property string title: ""
    property string hint: ""
    property var options: []
    property string current: ""
    property var onChosen: null
    property var create: null
    property Item back: null
    readonly property var shown: options.filter(o => filter.text === ""
        || (o.label + " " + (o.detail || "") + " " + (o.sub || "") + " " + (o.also || "")).toLowerCase().indexOf(filter.text.toLowerCase()) >= 0)
        .concat(create ? [{ value: "\u0000create", label: filter.text.trim() ? (create.typed ? create.typed.split("%1").join(filter.text.trim()) : F.tf("+ Create «%1»", filter.text.trim())) : "+ " + create.label, tag: "" }] : [])
    visible: false
    color: Theme.scrim
    anchors.fill: parent

    function open(spec, chosen) {
        back = Window.activeFocusItem
        title = spec.title || ""; hint = spec.hint || ""; options = spec.options || []; current = spec.current || ""
        create = spec.create || null
        onChosen = chosen
        filter.text = ""
        visible = true
        const i = shown.findIndex(o => o.value === current)
        list.currentIndex = i >= 0 ? i : 0
        filter.forceActiveFocus()
    }
    function close() { visible = false; if (back) back.forceActiveFocus() }
    function choose(i) {
        const o = shown[i]
        if (!o) return
        const cb = onChosen
        const mk = create, text = filter.text.trim()
        close()
        if (o.value === "\u0000create") mk.run(text)
        else if (cb) cb(o.value)
    }

    MouseArea { anchors.fill: parent; onClicked: p.close() }
    Panel {
        anchors.horizontalCenter: parent.horizontalCenter; y: Math.max(40, parent.height * 0.16)
        width: Math.min(460, parent.width - 64)
        height: col.implicitHeight + 16
        MouseArea { anchors.fill: parent }
        Column {
            id: col; x: 8; y: 8; width: parent.width - 16; spacing: 6
            Caps { leftPadding: 10; topPadding: 4; text: p.title }
            Rectangle {
                width: parent.width; height: 30; radius: Theme.radiusSmall; color: Theme.fillHover
                border.width: 2; border.color: Theme.accent
                TextInput {
                    id: filter
                    x: 10; width: parent.width - 20; anchors.verticalCenter: parent.verticalCenter
                    font.family: Theme.sans; font.pixelSize: Theme.fsBody; color: Theme.strong
                    onTextChanged: list.currentIndex = 0
                    Keys.onDownPressed: list.currentIndex = Math.min(list.currentIndex + 1, list.count - 1)
                    Keys.onUpPressed: list.currentIndex = Math.max(list.currentIndex - 1, 0)
                    Keys.onReturnPressed: p.choose(list.currentIndex)
                    Keys.onEnterPressed: p.choose(list.currentIndex)
                    Keys.onEscapePressed: p.close()
                    Keys.onTabPressed: list.currentIndex = Math.min(list.currentIndex + 1, list.count - 1)
                }
                Text { visible: filter.text === ""; x: 10; anchors.verticalCenter: parent.verticalCenter
                    text: F.t("Type to filter"); font.family: Theme.sans; font.pixelSize: Theme.fsBody; color: Theme.text3 }
            }
            ListView {
                id: list
                width: parent.width; height: Math.min(contentHeight, 320); clip: true
                model: p.shown
                highlightMoveDuration: 0
                boundsBehavior: Flickable.StopAtBounds
                delegate: ListItem {
                    required property var modelData
                    required property int index
                    width: ListView.view.width
                    label: modelData.label; detail: modelData.detail || ""; sub: modelData.sub || ""; tag: modelData.tag || ""
                    check: modelData.value === p.current
                    current: ListView.isCurrentItem
                    MouseArea { anchors.fill: parent; onClicked: p.choose(parent.index) }
                }
            }
            Txt { visible: list.count === 0 || (p.create !== null && list.count === 1); leftPadding: 10
                text: p.create !== null && p.options.length === 0 ? F.t("No clients yet: type the name and press ↵ to add it.") : F.t("Nothing matches.")
                font.pixelSize: Theme.fsSmall; color: Theme.text2 }
            Txt { visible: p.hint !== ""; width: parent.width; leftPadding: 10; rightPadding: 10; bottomPadding: 4
                wrapMode: Text.WordWrap; text: p.hint; font.pixelSize: Theme.fsSmall - 1; color: Theme.text2 }
        }
    }
}

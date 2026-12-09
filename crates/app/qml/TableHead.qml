// Small-caps table header. cols: [[text, width, "r"|"l"], …]; width -1 = remaining space.
import QtQuick
Item {
    id: th
    property var cols: []
    property int pad: Theme.gutter
    property int gap: 12
    implicitHeight: 28
    function flexW() { let used = 0, flex = 0; cols.forEach(c => { if (c[1] < 0) flex++; else used += c[1] }); return (width - 2 * pad - gap * (cols.length - 1) - used) / Math.max(1, flex) }
    Row { x: th.pad; height: parent.height; spacing: th.gap
        Repeater { model: th.cols
            Caps { required property var modelData; width: modelData[1] < 0 ? th.flexW() : modelData[1]; height: th.height
                verticalAlignment: Text.AlignVCenter; text: modelData[0]; horizontalAlignment: modelData[2] === "r" ? Text.AlignRight : Text.AlignLeft } } }
    Hr { anchors.bottom: parent.bottom; width: parent.width }
}

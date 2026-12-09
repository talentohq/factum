// Floating surface (popover, palette, dialog): theme background, strong 1 px border, no shadow.
import QtQuick

Rectangle {
    color: Theme.bg; radius: Theme.radius
    border.width: 1; border.color: Theme.lineStrong
}

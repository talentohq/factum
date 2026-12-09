// 1 px separator (line). `strong` for control borders.
import QtQuick
Rectangle { property bool strong: false; implicitHeight: 1; implicitWidth: 1; color: strong ? Theme.lineStrong : Theme.line }

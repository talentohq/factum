// Letter-spaced small-caps header (mono uppercase 10 px, +0.14 em).
import QtQuick

Text {
    font.family: Theme.mono; font.pixelSize: Theme.fsCaps
    font.letterSpacing: Theme.capsSpacing; font.capitalization: Font.AllUppercase
    color: Theme.text2
}

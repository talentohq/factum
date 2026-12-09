// Interface tokens. Colors come from Rust (`Palette`, computed by factum-core from the
// Omarchy theme and reloaded live); typography and spacing are added here.
pragma Singleton
import QtQuick
import Factum

QtObject {
    // Colors
    readonly property bool dark: Palette.dark
    readonly property string name: Palette.name
    readonly property color bg: Palette.bg
    readonly property color surface: Palette.surface
    readonly property color text: Palette.text
    readonly property color strong: Palette.strong
    readonly property color text2: Palette.text2
    readonly property color text3: Palette.text3
    readonly property color line: Palette.line
    readonly property color lineStrong: Palette.lineStrong
    readonly property color fillHover: Palette.fillHover
    readonly property color fillCursor: Palette.fillCursor
    readonly property color fillSelected: Palette.fillSelected
    readonly property color fillPressed: Palette.fillPressed
    readonly property color accent: Palette.accent
    readonly property color accentText: Palette.accentText
    readonly property color accentFill: Palette.accentFill
    readonly property color onAccent: Palette.onAccent
    readonly property color alert: Palette.alert
    readonly property color alertText: Palette.alertText
    readonly property bool alertHasColor: Palette.alertHasColor
    readonly property color alertFill: Palette.alertFill
    readonly property color scrim: Palette.scrim
    readonly property color paper: Palette.paper
    readonly property color paperInk: Palette.paperInk

    // Shape: Hyprland's rounding (0 by default on Omarchy)
    readonly property int radius: Palette.radius
    readonly property int radiusSmall: Palette.radiusSmall

    // Typography: proportional = Adwaita Sans (derived from Inter, already installed on Omarchy);
    // mono = fontconfig's "monospace", which `omarchy font set` changes.
    readonly property string sans: "Adwaita Sans"
    readonly property string mono: "monospace"
    readonly property real k: 1.0
    readonly property int fsCaps: Math.round(10 * k)
    readonly property int fsMonoSmall: Math.round(11 * k)
    readonly property int fsSmall: Math.round(12 * k)
    readonly property int fsBody: Math.round(13 * k)
    readonly property int fsTitle: Math.round(16 * k)
    readonly property int fsDisplay: Math.round(24 * k)
    readonly property real capsSpacing: 1.4

    readonly property int rowH: 30
    readonly property int controlH: 28
    readonly property int gutter: 16
}

// Converts what the person types ("1.200,50", "12,5") into what factum understands ("1200.50",
// "12.5"). The core decides (formats.rs, with tests): the separators when they are clear, the
// interface language only for "1,234". Only changes the format; computes nothing.
pragma Singleton
import QtQuick
import Factum

QtObject {
    function parse(text) { return Core.readNumber(String(text)) }
}

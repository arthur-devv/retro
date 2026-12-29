import QtQuick
import QtQuick.Window
import "../js/Theme.js" as T

// A line icon in any colour. The names are in Icons.cpp.
Image {
    id: root

    property string name: ""
    property color color: T.color.text
    property real size: 16

    width: size
    height: size
    // Drawn at whole pixels, and once: it is not redrawn as it animates.
    readonly property int pixels: Math.ceil(size * Screen.devicePixelRatio)
    sourceSize: Qt.size(pixels, pixels)
    source: name === "" ? "" : "image://icons/" + name + "/" + String(color).slice(-6)
    smooth: true
}

import QtQuick
import "../js/Theme.js" as T

// The name of a part of a page, with an aside after it.
Item {
    id: root

    property real scale_: 1.0
    property string text: ""
    property string note: ""

    implicitWidth: title.implicitWidth + 12 * scale_ + aside.implicitWidth
    implicitHeight: 26 * scale_

    Text {
        id: title
        anchors.verticalCenter: parent.verticalCenter
        text: root.text
        font.family: T.font.display
        font.pixelSize: T.size.large * root.scale_
        font.weight: Font.Bold
        font.letterSpacing: -0.2 * root.scale_
        color: T.color.text
    }
    Text {
        id: aside
        anchors.left: title.right
        anchors.leftMargin: 12 * root.scale_
        anchors.baseline: title.baseline
        text: root.note
        font.family: T.font.ui
        font.features: T.tabular
        font.pixelSize: T.size.small * root.scale_
        color: T.color.textDim
    }
}

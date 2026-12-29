import QtQuick
import "../js/Theme.js" as T

// One action. "selected" is where the keyboard or controller is.
Rectangle {
    id: root

    property real scale_: 1.0
    property string text: ""
    property bool primary: false
    property bool selected: false

    signal activated()

    implicitWidth: label.implicitWidth + 26 * scale_
    implicitHeight: 32 * scale_
    radius: T.metric.radius * scale_
    opacity: enabled ? 1 : 0.45
    color: primary ? T.color.accent : mouse.containsMouse ? T.color.surfaceUp : "transparent"
    border.width: primary && selected ? 2 : 1
    border.color: primary ? (selected ? T.color.text : T.color.accent)
                : selected || mouse.containsMouse ? T.color.accent : T.color.line
    scale: mouse.pressed ? 0.96 : 1
    Behavior on scale { NumberAnimation { duration: T.anim.fast } }
    Behavior on color { ColorAnimation { duration: T.anim.fast } }

    Accessible.role: Accessible.Button
    Accessible.name: text

    Text {
        id: label
        anchors.centerIn: parent
        textFormat: Text.PlainText
        text: root.text
        font.family: T.font.ui
        font.pixelSize: T.size.small * root.scale_
        font.weight: root.primary ? Font.DemiBold : Font.Normal
        color: root.primary ? T.color.groundDeep
             : root.selected || mouse.containsMouse ? T.color.text : T.color.textMid
    }
    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.activated()
    }
}

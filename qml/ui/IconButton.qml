import QtQuick
import "../js/Theme.js" as T

// A round button that is only an icon, and says what it does when you
// rest on it.
Item {
    id: root

    property real scale_: 1.0
    property string icon: ""
    property string text: ""
    property bool spinning: false
    readonly property alias hovered: mouse.containsMouse

    signal activated()

    width: T.metric.pillH * scale_
    height: width
    Accessible.role: Accessible.Button
    Accessible.name: text
    Accessible.onPressAction: activated()

    Rectangle {
        anchors.fill: parent
        radius: height / 2
        color: mouse.containsMouse ? T.color.glassPress : T.color.glassSoft
        border.width: 1
        border.color: T.color.stroke
        scale: mouse.pressed ? 0.94 : 1
        Behavior on color { ColorAnimation { duration: T.anim.fast } }
        Behavior on scale { NumberAnimation { duration: T.anim.fast } }

        Icon {
            id: glyph
            anchors.centerIn: parent
            name: root.icon
            size: 17 * root.scale_
            color: mouse.containsMouse || root.spinning ? T.color.text : T.color.textMid
            RotationAnimation on rotation {
                running: root.spinning
                loops: Animation.Infinite
                from: 0; to: 360
                duration: 900
                onRunningChanged: if (!running) glyph.rotation = 0
            }
        }
    }

    Rectangle {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.bottom
        anchors.topMargin: 8 * root.scale_
        width: tip.implicitWidth + 18 * root.scale_
        height: 26 * root.scale_
        radius: 8 * root.scale_
        color: T.color.surfaceUp
        opacity: rest.shown && mouse.containsMouse ? 1 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: T.anim.fast } }
        Text {
            id: tip
            anchors.centerIn: parent
            text: root.text
            font.family: T.font.ui
            font.pixelSize: T.size.small * root.scale_
            color: T.color.text
        }
    }
    Timer {
        id: rest
        property bool shown: false
        interval: 450
        running: mouse.containsMouse
        onTriggered: shown = true
        onRunningChanged: if (running) shown = false
    }
    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.activated()
    }
}

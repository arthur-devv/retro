import QtQuick
import "../js/Theme.js" as T

// A cover you can point at: it rises a little under the pointer, and wears
// a ring where the keyboard or controller is. Marks placed inside it move
// with the cover.
Item {
    id: root

    property real scale_: 1.0
    property alias art: poster.art
    property alias title: poster.title
    property alias detail: poster.detail
    property alias dimmed: poster.dimmed
    property bool selected: false
    property bool hovered: false
    default property alias marks: overlay.data

    readonly property bool lifted: selected || hovered
    readonly property real radius: poster.radius

    height: poster.height
    z: lifted ? 2 : 0

    Item {
        id: frame
        anchors.fill: parent
        scale: root.lifted ? 1.03 : 1
        Behavior on scale {
            NumberAnimation { duration: T.anim.normal; easing.type: Easing.OutCubic }
        }

        SoftShadow {
            opacity: root.lifted ? 0.95 : 0.5
            Behavior on opacity { NumberAnimation { duration: T.anim.normal } }
        }

        PosterArt {
            id: poster
            width: parent.width
            scale_: root.scale_
        }

        // Light catching the top of the cover.
        Rectangle {
            anchors.fill: parent
            radius: root.radius
            opacity: root.lifted ? 1 : 0
            visible: opacity > 0
            Behavior on opacity { NumberAnimation { duration: T.anim.normal } }
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.rgba(1, 1, 1, 0.13) }
                GradientStop { position: 0.45; color: Qt.rgba(1, 1, 1, 0) }
            }
        }

        Item { id: overlay; anchors.fill: parent }

        Rectangle {
            readonly property real reach: 4 * root.scale_
            anchors.fill: parent
            anchors.margins: -reach
            radius: root.radius + reach
            color: "transparent"
            border.width: Math.max(2, Math.round(2.5 * root.scale_))
            border.color: T.color.accent
            opacity: root.selected ? 1 : 0
            visible: opacity > 0
            Behavior on opacity { NumberAnimation { duration: T.anim.fast } }
        }
    }
}

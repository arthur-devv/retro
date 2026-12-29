import QtQuick
import "../js/Theme.js" as T

// The places in the app, as a row of large tabs across the top bar.
// `tabs` is a list of { key, label }; the one matching `current` is lit.
Item {
    id: root

    property real scale_: 1.0
    property var tabs: []
    property string current: ""
    readonly property Item active: repeater.count > 0
        ? repeater.itemAt(tabs.findIndex(tab => tab.key === current)) : null

    signal selected(string key)

    implicitWidth: row.width

    Row {
        id: row
        height: parent.height
        spacing: 6 * root.scale_

        Repeater {
            id: repeater
            model: root.tabs

            delegate: Item {
                id: tab
                readonly property bool active: modelData.key === root.current
                readonly property real textWidth: label.implicitWidth

                width: textWidth + 24 * root.scale_
                height: row.height

                Text {
                    id: label
                    anchors.centerIn: parent
                    textFormat: Text.PlainText
                    text: modelData.label
                    font.family: T.font.display
                    font.pixelSize: 17 * root.scale_
                    font.weight: Font.Bold
                    font.letterSpacing: 0.4 * root.scale_
                    color: tab.active || mouse.containsMouse ? T.color.text : T.color.textDim
                    Behavior on color { ColorAnimation { duration: T.anim.fast } }
                }
                MouseArea {
                    id: mouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.selected(modelData.key)
                }
            }
        }
    }

    // One line that slides from tab to tab, on the edge of the bar.
    Rectangle {
        anchors.bottom: parent.bottom
        x: root.active ? root.active.x + (root.active.width - width) / 2 : 0
        width: root.active ? root.active.textWidth : 0
        height: 3 * root.scale_
        radius: height / 2
        color: T.color.accent
        visible: width > 0
        Behavior on x { NumberAnimation { duration: T.anim.normal; easing.type: Easing.OutCubic } }
        Behavior on width { NumberAnimation { duration: T.anim.normal; easing.type: Easing.OutCubic } }
    }
}

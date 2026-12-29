import QtQuick
import "../js/Theme.js" as T

// How far you are with a game, as one small round mark: a white ring for
// not started, a blue dot for playing, a green tick for beaten and a
// ringed purple tick for completed.
Rectangle {
    id: root

    property string status: "unplayed"

    readonly property bool done: status === "beaten" || status === "completed"
    readonly property color tint: status === "completed" ? T.color.purple
        : status === "beaten" ? T.color.good
        : status === "playing" ? T.color.accent : T.color.text

    width: 14
    height: width
    radius: width / 2
    color: done ? tint : T.color.groundDeep
    border.width: Math.max(1, width * 0.09)
    border.color: tint

    // The purple one keeps a dark gap inside its ring.
    Rectangle {
        anchors.fill: parent
        anchors.margins: root.border.width
        visible: root.status === "completed"
        radius: width / 2
        color: "transparent"
        border.width: root.border.width
        border.color: T.color.groundDeep
    }
    Rectangle {
        anchors.centerIn: parent
        visible: root.status === "playing"
        width: root.width * 0.5
        height: width
        radius: width / 2
        color: root.tint
    }
    Text {
        anchors.centerIn: parent
        visible: root.done
        text: "✓"
        font.family: T.font.ui
        font.pixelSize: Math.max(1, root.width * 0.56)
        font.weight: Font.Bold
        color: T.color.groundDeep
    }
}

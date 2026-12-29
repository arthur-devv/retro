import QtQuick
import "../js/Theme.js" as T

// A question over whatever is on screen: a title, what it means, and
// the possible answers. The first answer is the suggested one.
FocusScope {
    id: root

    property real scale_: 1.0
    property string title: ""
    property string body: ""
    // [{ text, run }]
    property var actions: []
    property int current: 0
    default property alias content: extra.data

    signal cancelled()

    onVisibleChanged: if (visible) { current = 0; bodyView.contentY = 0; appear.restart() }
    ParallelAnimation {
        id: appear
        NumberAnimation { target: root; property: "opacity"; from: 0; to: 1; duration: T.anim.fast }
        NumberAnimation { target: card; property: "scale"; from: 0.95; to: 1; duration: T.anim.normal; easing.type: Easing.OutCubic }
    }
    onActionsChanged: current = Math.max(0, Math.min(current, actions.length - 1))

    Keys.onPressed: function(event) {
        event.accepted = true
        if (api.keys.isCancel(event)) {
            if (!event.isAutoRepeat)
                root.cancelled()
        } else if (event.key === Qt.Key_Left) {
            current = Math.max(0, current - 1)
        } else if (event.key === Qt.Key_Right) {
            current = Math.min(actions.length - 1, current + 1)
        } else if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
            const step = (event.key === Qt.Key_Down ? 40 : -40) * scale_
            bodyView.contentY = Math.max(0, Math.min(bodyView.contentY + step,
                                                     bodyView.contentHeight - bodyView.height))
        } else if (api.keys.isAccept(event) && !event.isAutoRepeat && actions[current]) {
            actions[current].run()
        }
    }

    Rectangle {
        anchors.fill: parent
        color: "#C80B1119"
        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            onClicked: root.cancelled()
            onWheel: function(wheel) { wheel.accepted = true }
        }
    }

    Rectangle {
        id: card
        anchors.centerIn: parent
        width: Math.min(parent.width - 60 * root.scale_, 560 * root.scale_)
        height: column.height + 48 * root.scale_
        radius: T.metric.panelRadius * root.scale_
        color: T.color.surface
        border.width: 1
        border.color: T.color.stroke

        SoftShadow { z: -1; drop: 12 }
        MouseArea { anchors.fill: parent }

        Column {
            id: column
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.margins: 24 * root.scale_
            spacing: 14 * root.scale_

            Text {
                width: parent.width
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                text: root.title
                font.family: T.font.display
                font.pixelSize: T.size.large * root.scale_
                font.weight: Font.Bold
                color: T.color.text
            }
            Flickable {
                id: bodyView
                width: parent.width
                height: Math.min(contentHeight, root.height * 0.5)
                contentHeight: bodyText.height
                visible: root.body !== ""
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                Glide { flick: bodyView }
                Text {
                    id: bodyText
                    width: parent.width
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    lineHeight: 1.25
                    text: root.body
                    font.family: T.font.ui
                    font.pixelSize: T.size.body * root.scale_
                    color: T.color.textMid
                }
            }
            Column {
                id: extra
                width: parent.width
                spacing: 8 * root.scale_
                visible: children.length > 0
            }
            Flow {
                width: parent.width
                spacing: 9 * root.scale_
                Repeater {
                    model: root.actions.length
                    delegate: PillButton {
                        scale_: root.scale_
                        text: root.actions[index] ? root.actions[index].text : ""
                        primary: index === 0 && root.actions.length > 1
                        selected: root.current === index
                        onActivated: root.actions[index].run()
                    }
                }
            }
        }
    }
}

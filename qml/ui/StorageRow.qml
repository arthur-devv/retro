import QtQuick
import "../js/Theme.js" as T

// A folder with its size: a name, where it is, and a remark if there is one.
Rectangle {
    id: root

    property real scale_: 1.0
    property string title: ""
    property string note: ""
    property string detail: ""
    property string value: ""
    property string valueNote: ""
    // "on" or "off" shows a tick box.
    property string tick: ""
    property bool faded: false
    property bool current: false    // its details are shown
    property bool selected: false   // the keyboard is here

    signal activated()

    implicitHeight: words.height + 18 * scale_
    height: implicitHeight
    radius: T.metric.radius * scale_
    color: current || mouse.containsMouse ? T.color.surfaceUp : "transparent"
    border.width: selected ? 1 : 0
    border.color: T.color.accent
    Behavior on color { ColorAnimation { duration: T.anim.fast } }

    Accessible.role: Accessible.ListItem
    Accessible.name: title + ", " + value

    Rectangle {
        id: box
        visible: root.tick !== ""
        anchors.verticalCenter: parent.verticalCenter
        anchors.left: parent.left
        anchors.leftMargin: visible ? 12 * root.scale_ : 0
        width: visible ? 18 * root.scale_ : 0
        height: 18 * root.scale_
        radius: 5 * root.scale_
        color: root.tick === "on" ? T.color.accent : "transparent"
        border.width: 1
        border.color: root.tick === "on" ? T.color.accent : T.color.line
        Text {
            anchors.centerIn: parent
            visible: root.tick === "on"
            text: "✓"
            font.family: T.font.ui
            font.pixelSize: T.size.small * root.scale_
            font.weight: Font.Bold
            color: T.color.groundDeep
        }
    }
    Column {
        id: words
        opacity: root.faded ? 0.55 : 1
        anchors.verticalCenter: parent.verticalCenter
        anchors.left: box.right
        anchors.leftMargin: 12 * root.scale_
        anchors.right: numbers.left
        anchors.rightMargin: 12 * root.scale_
        spacing: 2 * root.scale_
        Text {
            width: parent.width
            textFormat: Text.PlainText
            text: root.title
            font.family: T.font.ui
            font.pixelSize: T.size.medium * root.scale_
            font.weight: Font.DemiBold
            color: T.color.text
            elide: Text.ElideRight
        }
        Text {
            width: parent.width
            visible: text !== ""
            textFormat: Text.PlainText
            text: root.note
            font.family: T.font.ui
            font.pixelSize: T.size.small * root.scale_
            color: T.color.textDim
            elide: Text.ElideMiddle
        }
        Text {
            width: parent.width
            visible: text !== ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            text: root.detail
            font.family: T.font.ui
            font.pixelSize: T.size.small * root.scale_
            color: T.color.textDim
        }
    }
    Column {
        id: numbers
        anchors.verticalCenter: parent.verticalCenter
        anchors.right: parent.right
        anchors.rightMargin: 14 * root.scale_
        spacing: 2 * root.scale_
        Repeater {
            model: [root.value, root.valueNote].filter(t => t !== "")
            delegate: Text {
                anchors.right: parent.right
                text: modelData
                font.family: T.font.ui
                font.features: T.tabular
                font.pixelSize: (index === 0 ? T.size.body : T.size.micro) * root.scale_
                color: index === 0 ? T.color.text : T.color.textDim
            }
        }
    }
    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.activated()
    }
}

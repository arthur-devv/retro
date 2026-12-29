import QtQuick
import "../js/Theme.js" as T

// A game, shown as its cover.
Item {
    id: root

    property var game: null
    property real scale_: 1.0
    property bool selected: false
    property bool pointed: true       // false while keys are in charge
    property var covers: null         // CoverStore, when one is in play
    // A shelf on Home starts the game; the library opens its page.
    property bool clickPlays: false

    readonly property string status: game ? game.status : "unplayed"
    readonly property bool marked: status !== "unplayed"
    readonly property bool hovered: pointed && pointer.containsMouse

    signal activated()            // launch now
    signal detailsRequested()     // open the detail page
    signal pointerMoved(real x, real y)

    z: frame.z
    implicitHeight: frame.height

    MouseArea {
        id: pointer
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        cursorShape: Qt.PointingHandCursor

        function report() {
            const at = mapToItem(null, mouseX, mouseY)
            root.pointerMoved(at.x, at.y)
        }
        onEntered: report()
        onPositionChanged: report()
        onClicked: function(mouse) {
            if ((mouse.button === Qt.RightButton) !== root.clickPlays)
                root.activated()
            else
                root.detailsRequested()
        }
        onDoubleClicked: if (!root.clickPlays) root.activated()
    }

    PosterFrame {
        id: frame
        width: parent.width
        scale_: root.scale_
        selected: root.selected
        hovered: root.hovered
        art: root.covers ? root.covers.posterFor(root.game) : ""
        title: root.game ? root.game.title : ""
        detail: root.game && root.game.collection ? root.game.collection.name : ""

        // A click starts this one, so say so.
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(parent.width * 0.36, 52 * root.scale_)
            height: width
            radius: width / 2
            color: Qt.rgba(0, 0, 0, 0.62)
            border.width: 1
            border.color: Qt.rgba(1, 1, 1, 0.25)
            opacity: root.clickPlays && root.hovered ? 1 : 0
            visible: opacity > 0
            Behavior on opacity { NumberAnimation { duration: T.anim.fast } }
            Text {
                anchors.centerIn: parent
                anchors.horizontalCenterOffset: parent.width * 0.04
                text: "▶"
                font.pixelSize: parent.width * 0.4
                color: T.color.text
            }
        }

        // ── favourite ────────────────────────────────────────────────
        Rectangle {
            visible: root.game ? root.game.favorite === true : false
            anchors.top: parent.top
            anchors.right: parent.right
            anchors.margins: 7 * root.scale_
            width: 22 * root.scale_
            height: width
            radius: width / 2
            color: Qt.rgba(0, 0, 0, 0.62)
            Text {
                anchors.centerIn: parent
                text: "★"
                font.pixelSize: 12 * root.scale_
                color: T.color.gold
            }
        }

        // ── status ───────────────────────────────────────────────────
        // Most of a library is not started, so that one goes unmarked.
        CompletionMark {
            visible: root.marked
            anchors.bottom: parent.bottom
            anchors.right: parent.right
            anchors.margins: 7 * root.scale_
            width: 22 * root.scale_
            status: root.status
        }

        // ── version ──────────────────────────────────────────────────
        // Only when another game on this console has the same title: two
        // releases of one game would otherwise be two identical covers.
        Rectangle {
            visible: root.game ? (root.game.ambiguous === true && root.game.version !== "") : false
            anchors.bottom: parent.bottom
            anchors.left: parent.left
            anchors.margins: 7 * root.scale_
            width: Math.min(versionText.implicitWidth + 12 * root.scale_,
                            parent.width - (root.marked ? 44 : 14) * root.scale_)
            height: 20 * root.scale_
            radius: height / 2
            color: Qt.rgba(0, 0, 0, 0.72)
            Text {
                id: versionText
                anchors.fill: parent
                anchors.leftMargin: 6 * root.scale_
                anchors.rightMargin: 6 * root.scale_
                verticalAlignment: Text.AlignVCenter
                horizontalAlignment: Text.AlignHCenter
                textFormat: Text.PlainText
                text: root.game ? root.game.version : ""
                font.family: T.font.ui
                font.pixelSize: T.size.micro * root.scale_
                font.weight: Font.DemiBold
                color: T.color.text
                elide: Text.ElideRight
            }
        }
    }
}

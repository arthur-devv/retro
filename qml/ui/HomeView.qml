import QtQuick
import "../js/Theme.js" as T

// The home screen: what the collection is, what you are in the middle
// of, and what is new. Scrolls, because it grows.
Flickable {
    id: root

    property real scale_: 1.0
    property var covers: null
    property real tile: 132
    property real sideMargin: 0       // inside, so a lifted cover is not cut off
    property var currentGame: null     // played, not finished
    property var recentModel: null     // played, newest first
    property var addedModel: null      // every game, newest ROM first

    property int owned: 0
    property int beaten: 0
    property int completed: 0
    property int consoles: 0
    property int playable: 0
    property real playTimeTotal: 0
    property string emptyMessage: ""
    property int selectedRow: -1
    property int selectedColumn: 0

    readonly property var navigation: [recent, actions, added]

    function selectRow(direction) {
        let next = selectedRow
        if (next < 0 && direction < 0)
            next = navigation.length
        do {
            next += direction
            if (next < 0 || next >= navigation.length)
                return
        } while (navigation[next].navCount === 0)
        selectedRow = next
        const row = navigation[next]
        selectedColumn = Math.min(selectedColumn, row.navCount - 1)
        const bottom = row.y + row.height
        if (row.y < contentY)
            contentY = row.y
        else if (bottom > contentY + height)
            contentY = Math.min(bottom - height, Math.max(0, contentHeight - height))
    }

    Keys.onPressed: function(event) {
        if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
            selectRow(event.key === Qt.Key_Down ? 1 : -1)
        } else if (event.key === Qt.Key_Left || event.key === Qt.Key_Right) {
            if (selectedRow < 0)
                selectRow(1)
            else {
                const delta = event.key === Qt.Key_Right ? 1 : -1
                selectedColumn = Math.max(0, Math.min(
                    navigation[selectedRow].navCount - 1, selectedColumn + delta))
            }
        } else if (api.keys.isAccept(event) && !event.isAutoRepeat) {
            if (selectedRow < 0)
                selectRow(1)
            if (selectedRow >= 0 && selectedColumn < navigation[selectedRow].navCount)
                navigation[selectedRow].open(selectedColumn)
        } else if (api.keys.isPageUp(event) || api.keys.isPageDown(event)) {
            const distance = height * 0.85 * (api.keys.isPageUp(event) ? -1 : 1)
            contentY = Math.max(0, Math.min(contentY + distance, contentHeight - height))
        } else {
            return
        }
        event.accepted = true
    }

    signal launchRequested(var game)
    signal detailsRequested(var game)
    signal hovered(var game)
    signal randomRequested()

    contentWidth: width
    contentHeight: column.height + 24 * scale_
    clip: true
    boundsBehavior: Flickable.StopAtBounds
    Glide { flick: root }
    flickDeceleration: 4500

    Column {
        id: column
        x: root.sideMargin
        width: root.width - 2 * x
        spacing: 22 * root.scale_

        Item {
            id: overview
            width: parent.width
            readonly property bool split: recent.hasAny && width >= 1040 * root.scale_
            height: Math.max(recent.height, shuffle.y + shuffle.height)

            HomeShelf {
                id: recent
                selectedIndex: root.activeFocus && root.selectedRow === 0 ? root.selectedColumn : -1
                width: overview.split ? Math.min(parent.width - 400 * root.scale_ - column.spacing,
                                                 5 * root.tile * root.scale_ + 4 * gap) : parent.width
                scale_: root.scale_
                covers: root.covers
                model: root.recentModel
                limit: 5
                tile: root.tile
                title: "Continue playing"
                hint: "Click to resume"
                onLaunchRequested: function(game) { root.launchRequested(game) }
                onDetailsRequested: function(game) { root.detailsRequested(game) }
                onHovered: function(game) { root.hovered(game) }
            }

            HomeStats {
                id: stats
                x: overview.split ? recent.width + column.spacing : 0
                y: overview.split ? recent.top_ : recent.height + (recent.hasAny ? column.spacing : 0)
                width: parent.width - x
                scale_: root.scale_
                owned: root.owned
                beaten: root.beaten
                completed: root.completed
                consoles: root.consoles
                playable: root.playable
                playTimeTotal: root.playTimeTotal
            }

            // For when you have not chosen. Fills what the covers leave.
            Rectangle {
                id: shuffle
                visible: root.owned > 0
                readonly property bool selected: root.activeFocus && root.selectedRow === 1
                                                 && root.selectedColumn === (featured.hasGame ? 1 : 0)
                readonly property bool lit: selected || shuffleMouse.containsMouse
                x: stats.x
                y: stats.y + stats.height + 14 * root.scale_
                width: stats.width
                height: visible ? Math.max(74 * root.scale_, overview.split ? recent.height - y : 0) : 0
                radius: T.metric.panelRadius * root.scale_
                clip: true
                gradient: Gradient {
                    orientation: Gradient.Horizontal
                    GradientStop { position: 0; color: shuffle.lit ? "#3a4f9c" : "#2c3c74" }
                    GradientStop { position: 1; color: shuffle.lit ? "#6a49b0" : "#4b3683" }
                }
                border.width: selected ? 2 : 1
                border.color: selected ? T.color.accent : Qt.rgba(1, 1, 1, 0.12)
                scale: shuffleMouse.pressed ? 0.985 : 1
                Behavior on scale { NumberAnimation { duration: T.anim.fast } }
                Accessible.role: Accessible.Button
                Accessible.name: "Surprise me"

                Icon {
                    anchors.right: parent.right
                    anchors.rightMargin: 14 * root.scale_
                    anchors.verticalCenter: parent.verticalCenter
                    name: "dice"
                    size: Math.min(parent.height * 0.8, 120 * root.scale_)
                    opacity: shuffle.lit ? 0.34 : 0.2
                    rotation: shuffle.lit ? 14 : -8
                    Behavior on rotation { NumberAnimation { duration: T.anim.slow; easing.type: Easing.OutBack } }
                    Behavior on opacity { NumberAnimation { duration: T.anim.normal } }
                }
                Column {
                    anchors.left: parent.left
                    anchors.leftMargin: 20 * root.scale_
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 3 * root.scale_
                    Text {
                        text: "Surprise me"
                        font.family: T.font.display
                        font.pixelSize: T.size.large * root.scale_
                        font.weight: Font.Bold
                        color: "white"
                    }
                    Text {
                        text: "Open a random game"
                        font.family: T.font.ui
                        font.pixelSize: T.size.small * root.scale_
                        color: Qt.rgba(1, 1, 1, 0.75)
                    }
                }
                MouseArea {
                    id: shuffleMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.randomRequested()
                }
            }
        }

        Text {
            width: parent.width
            visible: root.owned === 0
            text: root.emptyMessage || "No games found. Add files to a configured folder and refresh the library."
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            font.family: T.font.ui
            font.pixelSize: T.size.body * root.scale_
            color: T.color.textMid
        }

        // The game you are in the middle of, when the row above has moved on.
        // Its place in the keyboard order also holds the shuffle.
        Item {
            id: actions
            width: parent.width
            height: featured.height
            visible: featured.hasGame
            readonly property int navCount: (featured.hasGame ? 1 : 0) + (root.owned > 0 ? 1 : 0)
            function open(index) {
                if (index === 0 && featured.hasGame)
                    root.detailsRequested(root.currentGame)
                else
                    root.randomRequested()
            }

            FeaturedGame {
                id: featured
                width: parent.width
                selected: root.activeFocus && root.selectedRow === 1 && root.selectedColumn === 0
                scale_: root.scale_
                game: {
                    for (let i = 0; i < recent.shown; ++i)
                        if (root.recentModel.get(i) === root.currentGame)
                            return null
                    return root.currentGame
                }
                covers: root.covers
                onLaunchRequested: function(game) { root.launchRequested(game) }
                onDetailsRequested: function(game) { root.detailsRequested(game) }
                onHovered: function(game) { root.hovered(game) }
            }
        }

        // Sits where the played shelves would be, because that is the
        // part of the page that is missing. Below "new to library" it
        // reads as a verdict on the shelf above it.
        Item {
            width: parent.width
            height: visible ? 78 * root.scale_ : 0
            visible: root.owned > 0 && !recent.hasAny && !featured.hasGame

            Column {
                anchors.centerIn: parent
                spacing: 6 * root.scale_

                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: "Nothing played yet"
                    font.family: T.font.ui
                    font.pixelSize: T.size.large * root.scale_
                    font.weight: Font.DemiBold
                    color: T.color.textMid
                }
                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: "Launch something and it will be waiting here."
                    font.family: T.font.ui
                    font.pixelSize: T.size.body * root.scale_
                    color: T.color.textDim
                }
            }
        }
        HomeShelf {
            id: added
            selectedIndex: root.activeFocus && root.selectedRow === 2 ? root.selectedColumn : -1
            width: parent.width
            scale_: root.scale_
            covers: root.covers
            model: root.addedModel
            tile: root.tile
            title: "New to Library"
            hint: "Newest first"
            onLaunchRequested: function(game) { root.launchRequested(game) }
            onDetailsRequested: function(game) { root.detailsRequested(game) }
            onHovered: function(game) { root.hovered(game) }
        }

    }
}

import QtQuick
import "../js/Theme.js" as T

// The library: rows of covers that fill the width.
FocusScope {
    id: root

    property real scale_: 1.0
    property var model: null
    property var covers: null
    property real tile: 132
    property int rows: T.coverRows[T.coverSizeDefault]
    property real sideMargin: 0       // to the first and last cover
    property alias currentIndex: grid.currentIndex
    readonly property int count: grid.count

    signal launchRequested(var game)
    signal detailsRequested(var game)
    signal hovered(var game)

    // The filter model returns the Game itself.
    function currentGame() {
        if (!root.model || grid.currentIndex < 0 || grid.currentIndex >= grid.count)
            return null
        return root.model.get(grid.currentIndex)
    }

    // A new status can move a game, so go back to where it is now.
    function select(game) {
        const index = root.model ? root.model.indexOf(game) : -1
        if (index >= 0)
            grid.currentIndex = index
    }

    function restart() {
        grid.currentIndex = 0
        scroll.stop()
        grid.contentY = grid.top_
    }

    GridView {
        id: grid
        anchors.top: parent.top
        // Ends with the last whole row, not with a sliver of the next.
        height: Math.min(root.height, topMargin + root.rows * cellHeight)
        // Each cell carries half a gap on either side of its cover, which is
        // also what a raised one at the edge needs.
        x: root.sideMargin - gap / 2
        width: columns * cellWidth
        focus: true
        clip: true
        model: root.model
        boundsBehavior: Flickable.StopAtBounds
        reuseItems: true
        cacheBuffer: cellHeight * 2
        currentIndex: 0

        readonly property int gap: Math.round(T.metric.gap * root.scale_)
        readonly property real room: root.width - 2 * root.sideMargin
        readonly property int columns: T.columnsFor(room, root.tile * root.scale_, gap)
        readonly property int tileW: T.tileFor(room, root.tile * root.scale_, gap)

        cellWidth: tileW + gap
        // Exactly so many rows fill the view, the gap taking what is left.
        cellHeight: Math.max(Math.round(tileW * T.metric.posterRatio) + gap,
                             Math.floor((root.height - topMargin) / root.rows))

        topMargin: Math.round(8 * root.scale_)
        bottomMargin: 0

        flickDeceleration: 4200
        maximumFlickVelocity: 6000

        // Pointing at a cover selects it but must not move the page, which
        // is what following the highlight would do to a row that is only
        // partly in view. So keys scroll, and the pointer does not.
        highlightFollowsCurrentItem: false
        property bool byPointer: false
        property bool byKeys: false
        property real pointerX: -1
        property real pointerY: -1

        readonly property real top_: originY - topMargin
        readonly property real bottom_: Math.max(top_, originY + contentHeight + bottomMargin - height)

        function reveal(animated) {
            if (count === 0 || currentIndex < 0)
                return
            const row = originY + Math.floor(currentIndex / columns) * cellHeight
            const from = scroll.running ? scroll.to : contentY
            let to = from
            if (row - topMargin < from)
                to = row - topMargin
            else if (row + cellHeight > from + height)
                to = row + cellHeight - height
            to = Math.max(top_, Math.min(to, bottom_))
            if (to === from)
                return
            scroll.stop()
            if (animated) {
                scroll.to = to
                scroll.start()
            } else {
                contentY = to
            }
        }
        NumberAnimation {
            id: scroll
            target: grid
            property: "contentY"
            // Close to the gamepad's fastest repeat (see kMove in
            // Gamepad.cpp), so the page keeps up with a held direction.
            duration: 130
            easing.type: Easing.OutQuad
        }
        onMovementStarted: scroll.stop()
        onColumnsChanged: Qt.callLater(reveal, false)
        onCellHeightChanged: Qt.callLater(reveal, false)
        onCurrentIndexChanged: {
            if (!byPointer)
                reveal(true)
            root.hovered(root.currentGame())
        }

        delegate: Item {
            id: cell
            required property var modelData
            required property int index
            width: grid.cellWidth
            height: grid.cellHeight
            z: card.z

            GameCard {
                id: card
                x: grid.gap / 2
                width: grid.tileW
                height: implicitHeight
                game: cell.modelData
                scale_: root.scale_
                selected: cell.GridView.isCurrentItem
                pointed: !grid.byKeys
                covers: root.covers

                onActivated: root.launchRequested(cell.modelData)
                onDetailsRequested: {
                    grid.point(cell.index)
                    root.detailsRequested(cell.modelData)
                }
                onPointerMoved: function(x, y) {
                    // Covers sliding under a resting pointer are not the
                    // pointer moving.
                    if (grid.byKeys && x === grid.pointerX && y === grid.pointerY)
                        return
                    grid.pointerX = x
                    grid.pointerY = y
                    grid.byKeys = false
                    grid.point(cell.index)
                }
            }
        }

        function point(index) {
            byPointer = true
            currentIndex = index
            byPointer = false
        }

        keyNavigationEnabled: true
        keyNavigationWraps: false
        readonly property int page: columns * Math.max(1, Math.floor(height / cellHeight))

        Keys.onPressed: function(event) {
            byKeys = true
            if (api.keys.isAccept(event) && !event.isAutoRepeat) {
                event.accepted = true
                var g = root.currentGame()
                if (g) root.detailsRequested(g)
                return
            }
            if (api.keys.isDetails(event) && !event.isAutoRepeat) {
                event.accepted = true
                var d = root.currentGame()
                if (d) root.detailsRequested(d)
                return
            }
            if (api.keys.isPageUp(event)) {
                event.accepted = true
                grid.currentIndex = Math.max(0, grid.currentIndex - grid.page)
                return
            }
            if (api.keys.isPageDown(event)) {
                event.accepted = true
                grid.currentIndex = Math.min(grid.count - 1, grid.currentIndex + grid.page)
                return
            }
            if (event.key === Qt.Key_Home) {
                event.accepted = true
                grid.currentIndex = 0
                return
            }
            if (event.key === Qt.Key_End) {
                event.accepted = true
                grid.currentIndex = grid.count - 1
                return
            }
        }
    }

    // ── empty state ──────────────────────────────────────────────────
    Column {
        anchors.centerIn: parent
        visible: grid.count === 0
        spacing: 8 * root.scale_
        width: Math.min(parent.width * 0.6, 420 * root.scale_)

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: "Nothing here"
            font.family: T.font.ui
            font.pixelSize: T.size.large * root.scale_
            font.weight: Font.DemiBold
            color: T.color.text
        }
        Text {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            text: "No game matches the current search. Clear it to see the whole collection."
            font.family: T.font.ui
            font.pixelSize: T.size.body * root.scale_
            color: T.color.textMid
            lineHeight: 1.35
        }
    }

    // Where you are in a hundred covers. See ScrollHint.
    ScrollHint {
        flick: grid
        scale_: root.scale_
    }
}

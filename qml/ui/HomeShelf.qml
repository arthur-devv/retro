import QtQuick
import "../js/Theme.js" as T

// A row of games under a heading: continue playing, new to library,
// whatever the home screen wants to put in front of you.
//
// Deliberately different from the grid: a click here LAUNCHES rather
// than opening the game page, because the point of a shelf is getting
// into something in one action. Hover shows the play glyph so that
// difference is stated rather than discovered; right-click opens the
// page, which is the grid's inverse.
//
// Hidden entirely when it has nothing in it, so a new library is not
// topped by a row of empty slots.
Item {
    id: root

    property real scale_: 1.0
    property var model: null
    property int limit: fits
    property var covers: null
    property int selectedIndex: -1

    property string title: "Continue playing"
    property string hint: "click to resume"
    // The same covers in the same columns as the library.
    property real tile: 132
    readonly property int gap: Math.round(T.metric.gap * scale_)
    readonly property int cardWidth: Math.max(1, Math.floor((width + gap) / limit) - gap)
    readonly property int fits: T.columnsFor(width, tile * scale_, gap)
    readonly property int shown:
        model ? Math.max(0, Math.min(limit, model.count)) : 0
    readonly property bool hasAny: shown > 0
    readonly property int navCount: shown
    readonly property real top_: cards.y

    function open(index) {
        const game = model.get(index)
        if (game)
            detailsRequested(game)
    }

    signal launchRequested(var game)
    signal detailsRequested(var game)
    signal hovered(var game)

    visible: hasAny
    height: hasAny ? header.height + cards.anchors.topMargin + cards.height : 0
    implicitHeight: height

    SectionTitle {
        id: header
        scale_: root.scale_
        text: root.title
        note: root.hint
    }

    Row {
        id: cards
        anchors.top: header.bottom
        anchors.topMargin: 11 * root.scale_
        anchors.left: parent.left
        spacing: root.gap

        Repeater {
            model: root.shown

            delegate: GameCard {
                // .modelData is the Game itself; the row alone is a
                // wrapper with the roles but none of its methods.
                game: root.model ? root.model.get(index) : null
                width: root.cardWidth
                height: implicitHeight
                scale_: root.scale_
                covers: root.covers
                selected: index === root.selectedIndex
                clickPlays: true
                onPointerMoved: root.hovered(game)
                onActivated: root.launchRequested(game)
                onDetailsRequested: root.detailsRequested(game)
            }
        }
    }
}

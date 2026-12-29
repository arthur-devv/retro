import QtQuick

// Asks before closing a running game, and offers to end one that did not
// close when asked.
Sheet {
    id: root

    property var game: null
    readonly property bool running: !!game && api.activeGame === game

    signal closed()

    function ask(game_) {
        game = game_
        visible = true
        forceActiveFocus()
    }

    onCancelled: closed()
    // It ended by itself, so there is nothing left to ask.
    onRunningChanged: if (visible && !running) closed()

    title: !game ? "" : api.stopping ? game.title + " is still closing" : "Close " + game.title + "?"
    body: api.stopping
        ? "If the emulator has stopped responding, you can force it to close. Anything not saved is lost."
        : "Save in the game first. Anything not saved may be lost."

    actions: [
        { "text": api.stopping ? "Wait" : "Keep playing", "run": () => root.closed() },
        { "text": api.stopping ? "Force close" : "Close game",
          "run": () => { api.stopGame(root.game); root.closed() } }
    ]
}

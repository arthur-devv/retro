import QtQuick
import "../js/Theme.js" as T

// A game was started that cannot run yet. Says what it needs, gets it
// where Retro can, and then offers the game again.
Sheet {
    id: root

    property var game: null
    property string gameId: ""      // a library refresh replaces the object
    property string emulatorId: ""
    property string what: ""        // "missing", "firmware", "package" or "licence"
    property string message: ""

    signal launchRequested(var game, bool anyway)
    signal emulatorsRequested(string id)
    signal closed()

    readonly property var emulator: emulatorId === "" ? null : api.emulators.find(emulatorId)
    readonly property var plan: emulator && what === "missing" && emulator.status === "missing"
                                ? api.emulators.plan("install", emulatorId) : null

    function ask(what_, emulatorId_, message_, game_) {
        game = game_
        gameId = game_.id
        what = what_
        emulatorId = emulatorId_
        message = message_
        visible = true
        forceActiveFocus()
    }
    function install() {
        if (plan && plan.button)
            api.emulators.run(plan)
        else
            api.emulators.retry(emulatorId)
    }

    onCancelled: closed()

    title: !emulator || !game ? ""
         : what === "firmware" ? emulator.name + " needs firmware"
         : what === "package" ? game.title + " has to be installed first"
         : what === "licence" ? game.title + " needs its licence"
         : emulator.installed ? emulator.name + " is installed"
         : emulator.name + " plays " + game.title
    body: !emulator ? ""
        : what === "firmware" ? message + " Rift cannot download them. Import your own copy under Emulators."
        : what === "package" || what === "licence" ? message
        : emulator.installed ? "Ready to play."
        : emulator.busy ? emulator.detail
        : emulator.status === "failed" || emulator.status === "unsupported" ? emulator.detail
        : plan ? "It is not installed yet.\n\n" + plan.body : ""

    actions: {
        if (!emulator)
            return []
        const later = { "text": "Not now", "run": () => root.closed() }
        const more = { "text": "Open Emulators", "run": () => root.emulatorsRequested(root.emulatorId) }
        if (what === "firmware")
            return [more, { "text": "Play anyway", "run": () => root.launchRequested(root.game, true) }, later]
        if (what === "licence")
            return [{ "text": "Open " + emulator.name, "run": () => api.emulators.open(root.emulatorId) },
                    { "text": "Play anyway", "run": () => root.launchRequested(root.game, true) }, later]
        if (what === "package")
            return [{ "text": emulator.installsPackages ? "Install in " + emulator.name : "Open " + emulator.name,
                      "run": () => api.emulators.installPackage(root.emulatorId, root.game.file) },
                    { "text": "Play", "run": () => root.launchRequested(root.game, false) }, later]
        if (emulator.installed)
            return [{ "text": "Play", "run": () => root.launchRequested(root.game, false) }, later]
        if (emulator.busy) {
            const hide = { "text": "Continue in background", "run": () => root.closed() }
            return emulator.canCancel
                ? [hide, { "text": "Cancel", "run": () => api.emulators.cancel(root.emulatorId) }] : [hide]
        }
        if (emulator.status === "unsupported")
            return [more, later]
        return [{ "text": emulator.status === "failed" ? "Retry" : "Install", "run": () => root.install() },
                more, later]
    }

    Column {
        width: parent ? parent.width : 0
        spacing: 9 * root.scale_
        visible: root.emulator !== null && root.emulator.busy
        StatusMark { scale_: root.scale_; emulator: root.emulator }
        ProgressLine {
            width: parent.width
            scale_: root.scale_
            value: root.emulator ? root.emulator.progress : -1
        }
    }
}

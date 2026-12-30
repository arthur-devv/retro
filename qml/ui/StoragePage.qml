import QtQuick
import "../js/Theme.js" as T
import "../js/Storage.js" as S

// Where games, saves and everything around them are kept, how much space
// they take, and the ways to put them in order.
FocusScope {
    id: root

    property real scale_: 1.0
    signal closed()

    readonly property var storage: api.storage
    readonly property var status: storage.status
    readonly property var usage: storage.usage
    // Folders are known at once, sizes a moment later.
    readonly property var rows: usage.categories || (status.folders || []).map(f =>
        Object.assign({ "bytes": 0, "files": 0, "elsewhere": [], "elsewhereBytes": 0 }, f))
    readonly property var current: rows[list.currentIndex] || null
    readonly property bool ready: status.ready === true
    readonly property bool working: storage.busy && storage.command !== "status" && storage.command !== "usage"
    readonly property var lastMove: (status.history || []).find(h => h.phase === "done") || null
    readonly property bool canMove: ready && rows.some(r => r.elsewhere.some(p => p.movable))

    property string zone: "list"
    property int toolIndex: 0
    property int paneIndex: 0
    // The preview of a move, while it is shown.
    property var preview: null
    property string pickingFor: ""

    onCurrentChanged: { paneIndex = 0; pane.contentY = 0 }

    Component.onCompleted: storage.refresh()

    function short_(path) { return S.place(path, api.home) }

    // ── asking and answering ─────────────────────────────────────────
    function say(title, body, actions) {
        sheet.title = title
        sheet.body = body
        sheet.actions = actions || [{ "text": "Close", "run": () => sheet.close() }]
        sheet.visible = true
        sheet.forceActiveFocus()
    }
    function ask(title, body, button, arguments_) {
        say(title, body, [
            { "text": button, "run": () => { sheet.close(); storage.run(arguments_) } },
            { "text": "Cancel", "run": () => sheet.close() }
        ])
    }
    function pick(what, title, help) {
        pickingFor = what
        picker.title = title
        picker.help = help
        picker.open()
    }
    function picked(path) {
        if (pickingFor === "root") {
            // A folder of its own, unless this already is one.
            const own = /\/rift$/i.test(path)
            const place = own ? path : path.replace(/\/$/, "") + "/Rift"
            ask("Use " + short_(place) + "?",
                "Rift will create its folders there. Files that are in the storage now stay where they are. "
                + "You can move them afterwards.", "Use this folder", ["set-root", place])
        } else if (pickingFor === "scan") {
            scanned = path
            storage.run(["scan", "--", path])
        } else {
            storage.run(["set-location", pickingFor, "--", path])
        }
    }
    property string scanned: ""

    function restoreChoices(backups) {
        if (backups.length === 0) {
            say("No backups yet", "Choose Back up saves to make one. Moving your library makes one too.")
            return
        }
        const shown = backups.slice(0, 5)
        say("Restore which backup?", "Newest first. Rift asks again before it replaces a save.\n\n"
            + shown.map(b => S.when(b.created) + "  ·  " + S.count(b.files, "file", "files") + ", " + S.size(b.bytes)
                        + "  ·  " + b.reason).join("\n"),
            shown.map(b => ({ "text": S.when(b.created),
                              "run": () => { sheet.close(); restoring = b.id; storage.run(["restore", b.id]) } }))
                .concat([{ "text": "Cancel", "run": () => sheet.close() }]))
    }
    property string restoring: ""

    function found(data) {
        const items = data.items, by = s => items.filter(i => i.status === s)
        const fresh = by("new"), lines = []
        if (fresh.length)
            lines.push("New:\n" + S.some(fresh.map(i => i.title + "  →  " + short_(i.files[0][1].replace(/\/[^/]*$/, ""))), 12))
        const add = (list, title) => {
            if (list.length)
                lines.push(title + "\n" + S.some(list.map(i => i.title + (i.note ? ": " + i.note : "")), 8))
        }
        add(by("duplicate"), "Already in your library:")
        add(by("conflict"), "Left out, because the name is taken:")
        add(by("needsConsole"), "Left out. Put these in a folder named after their console:")
        add(by("problem"), "Left out:")
        if (data.known)
            lines.push(S.count(data.known, "file is", "files are") + " in your library already.")
        const bytes = fresh.reduce((sum, i) => sum + i.bytes, 0)
        if (!fresh.length) {
            say("No new games found", lines.join("\n\n") || "Nothing in this folder looks like a game.")
        } else if (!ready) {
            say(S.count(fresh.length, "new game", "new games") + " found",
                "Create the storage folders first to import them.\n\n" + lines.join("\n\n"))
        } else {
            ask(S.count(fresh.length, "new game", "new games") + " found",
                "Rift copies them, " + S.size(bytes) + " in all, and checks every copy. The originals stay.\n\n"
                + lines.join("\n\n"), "Import", ["import", "--", scanned])
        }
    }

    Connections {
        target: root.storage
        function onFinished(command, data) {
            if (command === "status") {
                root.storage.run(["usage"])
            } else if (command === "scan") {
                root.found(data)
            } else if (command === "clean") {
                if (data.length === undefined) {
                    root.say("Cleaned up", S.size(data.bytes) + " freed."
                             + (data.busy.length ? "\n\nDownloads were kept, because " + data.busy.join(", ") + " is using them." : ""))
                    root.storage.refresh()
                } else if (!data.length) {
                    root.say("Nothing to clean up", "There are no unfinished downloads and no caches.")
                } else {
                    const kinds = {}
                    data.forEach(j => kinds[j.kind] = (kinds[j.kind] || 0) + j.bytes)
                    root.ask("Clean up " + S.size(data.reduce((sum, j) => sum + j.bytes, 0)) + "?",
                             Object.keys(kinds).map(k => k + ": " + S.size(kinds[k])).join("\n")
                             + "\n\nRift fetches covers again when it needs them. Games, saves and finished downloads are kept.",
                             "Clean up", ["clean", "--apply"])
                }
            } else if (command === "backups") {
                root.restoreChoices(data)
            } else if (command === "restore") {
                if (data.differ.length && !data.restored) {
                    root.ask("Replace newer saves?", "These files are different now:\n\n"
                             + S.some(data.differ.map(p => root.short_(p)), 12)
                             + "\n\nRift copies them to a new backup first.", "Replace them",
                             ["restore", root.restoring, "--replace"])
                } else {
                    root.say("Backup restored", S.count(data.restored, "file", "files") + " restored, "
                             + data.unchanged + " already the same.")
                    root.storage.refresh()
                }
            } else if (command === "migrate plan") {
                root.preview = data
            } else if (command.indexOf("migrate") === 0) {
                root.preview = null
                const undone = !data || (data.phase || "") === "undone"
                root.say(undone ? "Your files are back where they were" : "Your library has moved",
                         (undone ? "" : "Rift plays your games from the storage now. Your play time, favourites and covers are unchanged.")
                         + (data && data.warnings.length ? "\n\nPlease check:\n" + S.some(data.warnings, 12) : ""))
                root.storage.refresh()
            } else if (command !== "usage") {
                const text = {
                    "import": () => ["Import finished", S.count(data.imported, "game", "games") + " imported."
                        + (data.failed.length ? "\n\nNot imported:\n" + S.some(data.failed.map(f => f[0] + ": " + f[1]), 12) : "")],
                    "backup": () => ["Saves backed up", S.count(data.files, "file", "files") + ", " + S.size(data.bytes)
                        + ", in\n" + root.short_(data.path)],
                    "verify": () => !data.intact && !data.recorded && !data.changed.length && !data.missing.length
                        ? ["Nothing to check yet", "Rift checks games, updates, add-ons and firmware once they are in the storage."] : [data.changed.length || data.missing.length ? "Some files need a look" : "All files are intact",
                        S.count(data.intact, "file matches", "files match") + " the last check. " + data.recorded + " checked for the first time."
                        + (data.changed.length ? "\n\nChanged:\n" + S.some(data.changed, 12) : "")
                        + (data.missing.length ? "\n\nMissing:\n" + S.some(data.missing, 12) : "")],
                    "duplicates": () => [data.length ? S.count(data.length, "game is", "games are") + " stored twice" : "No duplicates",
                        data.length ? S.some(data.map(d => d.files.map(p => root.short_(p)).join("\n") + "\n" + S.size(d.bytes) + " each\n"), 8)
                                      + "\nRift does not delete games. Remove the copy you do not want yourself."
                                    : "Every game in your library is stored once."]
                }[command]
                if (text)
                    root.say(...text())
                root.storage.refresh()
            }
        }
        function onFailed(command, kind, message) {
            if (kind !== "cancelled" || command === "migrate apply")
                root.say(kind === "cancelled" ? "Stopped" : "That did not work", message)
            if (command !== "status" && command !== "usage") {
                if (command === "migrate apply")
                    root.preview = null
                root.storage.refresh()
            }
        }
    }

    // ── what can be done ─────────────────────────────────────────────
    readonly property var tools: {
        const list = []
        if (working) {
            if (storage.canCancel)
                list.push({ "text": "Cancel", "run": () => storage.cancel() })
            return list
        }
        const add = (text, run, primary) => list.push({ "text": text, "run": run, "primary": primary === true })
        if (status.unfinished && !status.working)
            add("Finish the interrupted move", () => storage.run(["migrate", "recover"]), true)
        if (status.offline)
            add("Look again", () => storage.refresh(), true)
        else if (!ready && status.root)
            add("Create folders", () => storage.run(["init"]), true)
        if (canMove && !status.unfinished)
            add("Move library here…", () => storage.run(["migrate", "plan"]), true)
        add("Scan for games…", () => pick("scan", "Scan a folder for games", "Rift looks through the folder you choose. It changes nothing."))
        if (ready) {
            add("Back up saves", () => storage.run(["backup"]))
            add("Restore saves…", () => storage.run(["backups"]))
            add("Check files", () => storage.run(["verify"]))
        }
        add("Find duplicates", () => storage.run(["duplicates"]))
        add("Clean up…", () => storage.run(["clean"]))
        add("Change folder…", () => pick("root", "Choose where Rift keeps your files", "Rift makes a folder of its own inside the one you choose."))
        if (lastMove && !status.unfinished)
            add("Undo the last move…", () => ask("Undo the move of " + S.when(lastMove.created) + "?",
                S.count(lastMove.games, "game", "games") + " and " + S.size(lastMove.bytes)
                + " go back to their old folders, together with saves made since.", "Move them back",
                ["migrate", "undo", lastMove.id]))
        return list
    }
    onToolsChanged: toolIndex = Math.max(0, Math.min(toolIndex, tools.length - 1))

    readonly property var actions: {
        const row = current, list = []
        if (!row)
            return list
        if (row.state === "ready")
            list.push({ "text": "Open folder", "primary": true, "run": () => storage.openFolder(row.path) })
        if (!working && row.key !== "metadata") {
            list.push({ "text": "Keep elsewhere…", "run": () => pick(row.key, "Choose a folder for " + row.label,
                "Rift keeps this category in the folder you choose. Files that are there now stay.") })
            if (row.custom)
                list.push({ "text": "Use the usual folder", "run": () => storage.run(["set-location", row.key]) })
        }
        return list
    }
    readonly property var elsewhere: current ? current.elsewhere : []
    readonly property int paneCount: actions.length + elsewhere.length
    onPaneCountChanged: paneIndex = Math.max(0, Math.min(paneIndex, paneCount - 1))
    function activatePane(i) {
        if (i < actions.length)
            actions[i].run()
        else if (i < paneCount)
            storage.openFolder(elsewhere[i - actions.length].path)
    }
    function reveal(item) {
        const top = item.mapToItem(paneColumn, 0, 0).y
        const limit = Math.max(0, pane.contentHeight - pane.height)
        if (top < pane.contentY + 10)
            pane.contentY = Math.max(0, top - 10)
        else if (top + item.height > pane.contentY + pane.height - 10)
            pane.contentY = Math.min(limit, top + item.height - pane.height + 10)
    }

    Keys.onPressed: function(event) {
        const up = event.key === Qt.Key_Up, down = event.key === Qt.Key_Down
        const left = event.key === Qt.Key_Left, right = event.key === Qt.Key_Right
        const accept = api.keys.isAccept(event)
        if (api.keys.isCancel(event)) {
            if (!event.isAutoRepeat) {
                if (zone === "pane")
                    zone = "list"
                else
                    closed()
            }
        } else if (accept && event.isAutoRepeat) {
            // One press, one action.
        } else if (zone === "tools" && (left || right)) {
            toolIndex = Math.max(0, Math.min(tools.length - 1, toolIndex + (right ? 1 : -1)))
        } else if (zone === "tools" && down) {
            zone = "list"
        } else if (zone === "tools" && accept) {
            if (tools[toolIndex])
                tools[toolIndex].run()
        } else if (zone === "list" && up) {
            if (list.currentIndex > 0)
                list.currentIndex--
            else
                zone = "tools"
        } else if (zone === "list" && down) {
            list.currentIndex = Math.min(list.count - 1, list.currentIndex + 1)
        } else if (zone === "list" && (right || accept)) {
            paneIndex = 0
            zone = "pane"
        } else if (zone === "pane" && left && (paneIndex === 0 || paneIndex >= actions.length)) {
            zone = "list"
        } else if (zone === "pane" && (up || left)) {
            paneIndex = Math.max(0, paneIndex - 1)
        } else if (zone === "pane" && (down || right)) {
            paneIndex = Math.max(0, Math.min(paneCount - 1, paneIndex + 1))
        } else if (zone === "pane" && accept) {
            activatePane(paneIndex)
        } else {
            return
        }
        event.accepted = true
    }

    PageHeader {
        id: head
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        scale_: root.scale_
        title: "Storage"
        subtitle: {
            if (!root.storage.available)
                return "Not part of this build"
            const parts = [root.short_(root.status.root)]
            if (root.status.offline)
                parts.push("not connected")
            else if (root.status.root && !root.ready)
                parts.push("not created yet")
            if (root.usage.categories) {
                parts.push(S.size(root.usage.bytes) + " in the storage")
                parts.push(S.size(root.usage.elsewhereBytes) + " elsewhere")
                parts.push(S.size(root.usage.free) + " free")
            }
            return parts.join("  ·  ")
        }
        onClosed: root.closed()
    }

    Text {
        anchors.centerIn: parent
        visible: !root.storage.available
        text: "This version of Rift was built without storage management."
        font.family: T.font.ui
        font.pixelSize: T.size.body * root.scale_
        color: T.color.textMid
    }

    Column {
        id: top_
        visible: root.storage.available
        anchors.top: head.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.topMargin: 12 * root.scale_
        spacing: 12 * root.scale_

        Flow {
            width: parent.width
            spacing: 8 * root.scale_
            Repeater {
                model: root.tools.length
                delegate: PillButton {
                    scale_: root.scale_
                    text: root.tools[index] ? root.tools[index].text : ""
                    primary: root.tools[index] ? root.tools[index].primary === true : false
                    selected: root.zone === "tools" && root.toolIndex === index
                    onActivated: root.tools[index].run()
                }
            }
        }

        Column {
            width: parent.width
            visible: root.working
            spacing: 7 * root.scale_
            Text {
                width: parent.width
                textFormat: Text.PlainText
                text: root.storage.activity || "Working…"
                font.family: T.font.ui
                font.pixelSize: T.size.small * root.scale_
                color: T.color.textMid
                elide: Text.ElideMiddle
            }
            ProgressLine { width: parent.width; scale_: root.scale_; value: root.storage.progress }
        }

        // The disk the storage is on.
        Column {
            width: parent.width
            visible: !root.working && (root.usage.disk || 0) > 0
            spacing: 8 * root.scale_
            readonly property var parts: {
                const u = root.usage, used = u.disk - u.free
                // What is elsewhere may be on another disk, so it is not told apart.
                return [["In the storage", u.bytes, T.color.accent],
                        ["Everything else on this disk", Math.max(0, used - u.bytes), T.color.textDim], ["Free", u.free, T.color.surfaceUp]]
            }
            id: disk
            Row {
                id: diskBar
                width: parent.width
                height: 8 * root.scale_
                spacing: 2 * root.scale_
                Repeater {
                    id: bars
                    model: disk.parts.filter(p => p[1] > 0)
                    delegate: Rectangle {
                        height: diskBar.height
                        radius: height / 2
                        // Even the smallest part is a dot.
                        width: height + (diskBar.width - (bars.count - 1) * diskBar.spacing - bars.count * height)
                               * modelData[1] / root.usage.disk
                        color: modelData[2]
                    }
                }
            }
            Flow {
                width: parent.width
                spacing: 18 * root.scale_
                Repeater {
                    model: disk.parts
                    delegate: Row {
                        spacing: 7 * root.scale_
                        Rectangle {
                            anchors.verticalCenter: parent.verticalCenter
                            width: 8 * root.scale_
                            height: width
                            radius: width / 2
                            color: modelData[2]
                        }
                        Text {
                            text: modelData[0] + "  " + S.size(modelData[1])
                            font.family: T.font.ui
                            font.features: T.tabular
                            font.pixelSize: T.size.small * root.scale_
                            color: T.color.textMid
                        }
                    }
                }
            }
        }
    }

    ListView {
        id: list
        visible: root.storage.available
        anchors.top: top_.bottom
        anchors.left: parent.left
        anchors.bottom: parent.bottom
        anchors.topMargin: 12 * root.scale_
        width: (parent.width - 24 * root.scale_) * 0.52
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        Glide { flick: list }
        // By number, so that new sizes do not lose your place.
        model: root.rows.length
        delegate: StorageRow {
            readonly property var row: root.rows[index] || ({})
            width: list.width - 10 * root.scale_
            scale_: root.scale_
            title: row.label || ""
            note: S.stateText(row.state) || root.short_(row.path)
            value: !root.usage.categories ? "" : row.bytes > 0 || !row.elsewhereBytes ? S.size(row.bytes) : S.size(row.elsewhereBytes)
            valueNote: !root.usage.categories || !row.elsewhereBytes ? ""
                     : row.bytes > 0 ? "and " + S.size(row.elsewhereBytes) + " elsewhere" : "elsewhere"
            current: ListView.isCurrentItem
            selected: ListView.isCurrentItem && root.zone === "list"
            onActivated: { list.currentIndex = index; root.zone = "list" }
        }
    }
    ScrollHint { flick: list; scale_: root.scale_ }

    Rectangle {
        visible: root.storage.available
        anchors.top: list.top
        anchors.bottom: parent.bottom
        anchors.left: list.right
        anchors.leftMargin: 12 * root.scale_
        width: 1
        color: T.color.strokeSoft
    }

    Flickable {
        id: pane
        visible: root.storage.available && root.current !== null
        anchors.top: list.top
        anchors.left: list.right
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.leftMargin: 34 * root.scale_
        clip: true
        contentHeight: paneColumn.height + 24 * root.scale_
        boundsBehavior: Flickable.StopAtBounds
        Glide { flick: pane }

        Column {
            id: paneColumn
            width: pane.width - 12 * root.scale_
            spacing: 14 * root.scale_
            topPadding: 6 * root.scale_

            Text {
                width: parent.width
                text: root.current ? root.current.label : ""
                font.family: T.font.display
                font.pixelSize: T.size.title * root.scale_
                font.weight: Font.Bold
                color: T.color.text
            }
            Text {
                width: parent.width
                textFormat: Text.PlainText
                wrapMode: Text.WrapAnywhere
                text: root.current ? root.short_(root.current.path) : ""
                font.family: T.font.mono
                font.pixelSize: T.size.small * root.scale_
                color: T.color.textMid
            }
            Text {
                width: parent.width
                visible: root.usage.categories !== undefined
                wrapMode: Text.Wrap
                text: !root.current ? "" : S.stateText(root.current.state)
                    || S.count(root.current.files, "file", "files") + ", " + S.size(root.current.bytes)
                font.family: T.font.ui
                font.features: T.tabular
                font.pixelSize: T.size.body * root.scale_
                color: T.color.textMid
            }
            Flow {
                width: parent.width
                spacing: 8 * root.scale_
                Repeater {
                    model: root.actions.length
                    delegate: PillButton {
                        scale_: root.scale_
                        text: root.actions[index] ? root.actions[index].text : ""
                        primary: root.actions[index] ? root.actions[index].primary === true : false
                        selected: root.zone === "pane" && root.paneIndex === index
                        onSelectedChanged: if (selected) root.reveal(this)
                        onActivated: root.actions[index].run()
                    }
                }
            }
            SectionTitle {
                visible: root.elsewhere.length > 0
                scale_: root.scale_
                text: "Elsewhere"
                note: root.current ? S.size(root.current.elsewhereBytes) : ""
            }
            Column {
                width: parent.width
                spacing: 2 * root.scale_
                Repeater {
                    model: root.elsewhere.length
                    delegate: StorageRow {
                        id: line
                        readonly property var place: root.elsewhere[index] || ({})
                        width: parent.width
                        scale_: root.scale_
                        title: place.label || ""
                        note: root.short_(place.path)
                        detail: place.note || (place.movable ? "Can move into the storage." : "")
                        value: S.size(place.bytes)
                        selected: root.zone === "pane" && root.paneIndex === root.actions.length + index
                        onSelectedChanged: if (selected) root.reveal(line)
                        onActivated: root.storage.openFolder(place.path)
                    }
                }
            }
        }
    }
    ScrollHint { flick: pane; scale_: root.scale_ }

    StorageMove {
        id: move
        anchors.fill: parent
        visible: root.preview !== null && (!root.working || root.storage.command === "migrate plan")
        z: 4
        scale_: root.scale_
        preview: root.preview
        onVisibleChanged: {
            if (visible) {
                forceActiveFocus()
            } else {
                focus = false
                if (!sheet.visible)
                    root.forceActiveFocus()
            }
        }
        onReplan: function(keys) {
            root.storage.run(["migrate", "plan"].concat(...keys.map(k => ["--console", k])))
        }
        onConfirmed: function(id) {
            root.ask("Move " + S.count(preview.games, "game", "games") + "?",
                "Rift backs up your saves and emulator settings first, " + S.size(preview.backupBytes) + ". If anything goes wrong, "
                + "every file goes back.\n\nKeep your emulators and other game launchers closed until it is done.",
                "Move now", ["migrate", "apply", id])
        }
        onClosed: root.preview = null
    }

    Sheet {
        id: sheet
        function close() {
            visible = false
            focus = false
            if (move.visible)
                move.forceActiveFocus()
            else
                root.forceActiveFocus()
        }
        // Over the margin around the page too.
        anchors.fill: parent
        anchors.margins: -20 * root.scale_
        visible: false
        z: 5
        scale_: root.scale_
        onCancelled: close()
    }

    FilePicker {
        id: picker
        folders: true
        function close() { visible = false; focus = false; root.forceActiveFocus() }
        anchors.fill: parent
        anchors.margins: -20 * root.scale_
        visible: false
        z: 5
        scale_: root.scale_
        onCancelled: close()
        onPicked: function(fileUrl) {
            close()
            root.picked(S.localPath(fileUrl))
        }
    }
}

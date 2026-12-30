import QtQuick
import "../js/Theme.js" as T
import "../js/Storage.js" as S

// What moving the library would do, before anything happens. Each console
// can be left out.
FocusScope {
    id: root

    property real scale_: 1.0
    // The answer to "migrate plan". Leaving a console out asks for a new one.
    property var preview: null

    signal replan(var keys)
    signal confirmed(string id)
    signal closed()

    // Everything that could move, from the first preview.
    property var units: []
    property var chosen: ({})
    property string zone: "list"
    property int toolIndex: 0
    readonly property var current: units[list.currentIndex] || null
    readonly property int chosenCount: units.filter(u => chosen[u.key]).length

    onPreviewChanged: {
        if (!preview) {
            units = []
            return
        }
        if (units.length === 0) {
            const all = {}
            preview.units.forEach(u => all[u.key] = !u.blocked)
            chosen = all
            units = preview.units
            zone = "list"
            list.currentIndex = 0
        }
    }
    onCurrentChanged: pane.contentY = 0

    function toggle(index) {
        const unit = units[index]
        if (!unit || unit.blocked || api.storage.busy)
            return
        const next = Object.assign({}, chosen)
        next[unit.key] = !next[unit.key]
        chosen = next
        const keys = units.filter(u => next[u.key]).map(u => u.key)
        if (keys.length > 0)
            replan(keys)
    }

    readonly property var tools: {
        const list = []
        if (preview && !preview.problem && chosenCount > 0 && !api.storage.busy)
            list.push({ "text": "Move " + S.count(preview.games, "game", "games") + "…", "primary": true,
                        "run": () => confirmed(preview.id) })
        list.push({ "text": "Cancel", "run": () => closed() })
        return list
    }
    onToolsChanged: toolIndex = Math.max(0, Math.min(toolIndex, tools.length - 1))

    readonly property var facts: {
        const p = preview
        if (!p)
            return []
        const lines = []
        if (p.library)
            lines.push(S.count(p.library[1], "entry", "entries") + " in " + S.place(p.library[0], api.home)
                       + " will point to the new places. Play time, favourites and covers stay.")
        lines.push(S.count(p.backups.reduce((n, b) => n + b.files, 0), "save and settings file", "save and settings files")
                   + ", " + S.size(p.backupBytes) + ", are copied to Backups first.")
        if (p.units.some(u => u.copy))
            lines.push("The storage is on another disk, so files are copied and compared. The originals are deleted only when every copy is safe.")
        if (p.link)
            lines.push("A link at each old folder keeps other programs working.")
        if (p.mentions.length)
            lines.push("These settings name an old folder, and use the link:\n"
                       + S.some(p.mentions.map(m => S.place(m, api.home)), 6))
        return lines
    }

    Rectangle {
        anchors.fill: parent
        anchors.margins: -20 * root.scale_
        color: T.color.ground
        MouseArea { anchors.fill: parent; hoverEnabled: true; onWheel: function(wheel) { wheel.accepted = true } }
    }

    Keys.onPressed: function(event) {
        const step = 60 * scale_
        if (api.keys.isCancel(event)) {
            if (!event.isAutoRepeat)
                closed()
        } else if (api.keys.isAccept(event)) {
            if (!event.isAutoRepeat) {
                if (zone === "tools")
                    tools[toolIndex].run()
                else
                    toggle(list.currentIndex)
            }
        } else if (event.key === Qt.Key_Up) {
            if (zone === "pane")
                pane.contentY = Math.max(0, pane.contentY - step)
            else if (zone === "list" && list.currentIndex > 0)
                list.currentIndex--
            else
                zone = "tools"
        } else if (event.key === Qt.Key_Down) {
            if (zone === "pane")
                pane.contentY = Math.min(Math.max(0, pane.contentHeight - pane.height), pane.contentY + step)
            else if (zone === "tools")
                zone = "list"
            else
                list.currentIndex = Math.min(list.count - 1, list.currentIndex + 1)
        } else if (event.key === Qt.Key_Left || event.key === Qt.Key_Right) {
            const right = event.key === Qt.Key_Right
            if (zone === "tools")
                toolIndex = Math.max(0, Math.min(tools.length - 1, toolIndex + (right ? 1 : -1)))
            else
                zone = right ? "pane" : "list"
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
        title: "Move your library"
        subtitle: !root.preview ? "" : root.chosenCount === 0 ? "Nothing chosen"
            : S.count(root.preview.games, "game", "games") + "  ·  " + S.count(root.preview.files, "file", "files")
              + "  ·  " + S.size(root.preview.bytes) + "  ·  Nothing has moved yet"
        onClosed: root.closed()
    }
    Flow {
        id: bar
        anchors.top: head.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.topMargin: 12 * root.scale_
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
    Text {
        id: problem
        anchors.top: bar.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.topMargin: visible ? 12 * root.scale_ : 0
        height: visible ? implicitHeight : 0
        visible: text !== ""
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        text: root.preview && root.chosenCount > 0 ? root.preview.problem || "" : ""
        font.family: T.font.ui
        font.pixelSize: T.size.body * root.scale_
        color: T.color.bad
    }

    ListView {
        id: list
        anchors.top: problem.bottom
        anchors.left: parent.left
        anchors.bottom: parent.bottom
        anchors.topMargin: 12 * root.scale_
        width: (parent.width - 24 * root.scale_) * 0.52
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        Glide { flick: list }
        model: root.units.length
        delegate: StorageRow {
            readonly property var unit: root.units[index] || ({})
            width: list.width - 10 * root.scale_
            scale_: root.scale_
            tick: root.chosen[unit.key] ? "on" : "off"
            faded: !root.chosen[unit.key]
            title: unit.name || ""
            note: unit.blocked ? unit.blocked : S.place(unit.source, api.home) + "  →  " + S.place(unit.target, api.home)
            value: S.size(unit.bytes)
            valueNote: S.count(unit.games || 0, "game", "games")
            current: ListView.isCurrentItem
            selected: ListView.isCurrentItem && root.zone === "list"
            onActivated: {
                // A second click on the same one leaves it out.
                if (list.currentIndex === index)
                    root.toggle(index)
                list.currentIndex = index
                root.zone = "list"
            }
        }
    }
    ScrollHint { flick: list; scale_: root.scale_ }
    Rectangle {
        anchors.top: list.top
        anchors.bottom: parent.bottom
        anchors.left: list.right
        anchors.leftMargin: 12 * root.scale_
        width: 1
        color: root.zone === "pane" ? T.color.accent : T.color.strokeSoft
    }
    Flickable {
        id: pane
        anchors.top: list.top
        anchors.left: list.right
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.leftMargin: 34 * root.scale_
        clip: true
        contentHeight: column.height + 24 * root.scale_
        boundsBehavior: Flickable.StopAtBounds
        Glide { flick: pane }
        Column {
            id: column
            width: pane.width - 12 * root.scale_
            topPadding: 6 * root.scale_
            spacing: 9 * root.scale_

            SectionTitle { scale_: root.scale_; text: "What happens" }
            Repeater {
                model: root.facts
                delegate: Text {
                    width: column.width
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    lineHeight: 1.2
                    text: modelData
                    font.family: T.font.ui
                    font.pixelSize: T.size.body * root.scale_
                    color: T.color.textMid
                }
            }
            Item { width: 1; height: 6 * root.scale_ }
            SectionTitle {
                scale_: root.scale_
                visible: root.current !== null
                text: root.current ? root.current.name : ""
                note: root.current ? S.count(root.current.files, "file", "files")
                      + (root.current.saves ? ", with " + S.count(root.current.saves, "save", "saves") : "") : ""
            }
            Repeater {
                model: root.current ? root.current.entries.concat(root.current.sorted) : []
                delegate: Item {
                    width: column.width
                    height: 22 * root.scale_
                    Text {
                        anchors.left: parent.left
                        anchors.right: amount.left
                        anchors.rightMargin: 12 * root.scale_
                        anchors.verticalCenter: parent.verticalCenter
                        textFormat: Text.PlainText
                        text: S.place(modelData.name, api.home) + (modelData.files > 1 ? "/" : "")
                        font.family: T.font.ui
                        font.pixelSize: T.size.small * root.scale_
                        color: T.color.text
                        elide: Text.ElideMiddle
                    }
                    Text {
                        id: amount
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        text: S.size(modelData.bytes)
                        font.family: T.font.ui
                        font.features: T.tabular
                        font.pixelSize: T.size.small * root.scale_
                        color: T.color.textDim
                    }
                }
            }
        }
    }
    ScrollHint { flick: pane; scale_: root.scale_ }
}

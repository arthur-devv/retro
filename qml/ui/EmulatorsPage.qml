import QtQuick
import "../js/Theme.js" as T

// Every emulator Retro manages: what is there, what is missing, and the
// settings of the one that is selected.
FocusScope {
    id: root

    property real scale_: 1.0
    property string startAt: ""
    signal closed()

    readonly property var manager: api.emulators
    readonly property var current: manager.items[list.currentIndex] || null

    // Where the keyboard is: the buttons on top, the list, or the pane
    // with the details.
    property string zone: "list"
    property int toolIndex: 0
    property int paneIndex: 0
    property string chosenSource: ""

    onCurrentChanged: { chosenSource = ""; paneIndex = 0; pane.contentY = 0 }

    Component.onCompleted: {
        for (let i = 0; i < manager.items.length; i++)
            if (manager.items[i].id === startAt)
                list.currentIndex = i
        list.positionViewAtIndex(list.currentIndex, ListView.Contain)
    }

    // Ask first where the plan says so, else do it.
    function act(action, id, source) {
        const plan = manager.plan(action, id || "", source || "")
        if (plan.confirm) {
            confirm.plan = plan
            confirm.visible = true
            confirm.forceActiveFocus()
        } else {
            manager.run(plan)
        }
    }

    readonly property var tools: {
        const list = []
        if (manager.requiredMissingCount > 0)
            list.push({ "text": "Install " + manager.requiredMissingCount + " your library needs",
                        "primary": true, "run": () => act("required") })
        if (manager.installedCount < manager.items.length)
            list.push({ "text": "Install all missing", "run": () => act("missing") })
        if (manager.updateCount > 0)
            list.push({ "text": "Update all  " + manager.updateCount, "run": () => act("updates") })
        list.push({ "text": manager.checking ? "Checking…" : "Check for updates",
                    "run": () => manager.checkForUpdates() })
        list.push({ "text": "Check daily: " + (manager.autoCheck ? "on" : "off"),
                    "run": () => manager.autoCheck = !manager.autoCheck })
        list.push({ "text": "Play fullscreen: " + (manager.fullscreen ? "on" : "off"),
                    "run": () => manager.fullscreen = !manager.fullscreen })
        return list
    }

    readonly property var actions: {
        const e = current, list = []
        if (!e)
            return list
        if (e.busy) {
            if (e.canCancel)
                list.push({ "text": "Cancel", "run": () => manager.cancel(e.id) })
        } else if (e.status === "failed") {
            list.push({ "text": "Retry", "primary": true, "run": () => manager.retry(e.id) })
        } else if (e.status === "missing") {
            list.push({ "text": "Install", "primary": true, "run": () => act("install", e.id, chosenSource) })
        } else if (e.status === "updateAvailable") {
            list.push({ "text": "Update", "primary": true, "run": () => act("update", e.id) })
        }
        if (e.installed && !e.busy)
            list.push({ "text": "Open " + e.name, "run": () => manager.open(e.id) })
        list.push({ "text": "Website", "run": () => manager.openWebsite(e.id) })
        if (e.canUninstall && !e.busy)
            list.push({ "text": "Uninstall", "run": () => act("uninstall", e.id) })
        return list
    }
    readonly property var choices: current && !current.installed && !current.busy
                                   ? current.sources.filter(s => s.available) : []
    readonly property var firmware: current ? current.firmware : []
    readonly property var folders: current ? current.folders : []

    // The pane is one list to the keyboard: actions, then sources, then
    // firmware, then folders.
    readonly property int choicesAt: actions.length
    readonly property int firmwareAt: choicesAt + choices.length
    readonly property int foldersAt: firmwareAt + firmware.length
    readonly property int paneCount: foldersAt + folders.length
    onPaneCountChanged: paneIndex = Math.max(0, Math.min(paneIndex, paneCount - 1))

    function activatePane(i) {
        if (i < choicesAt)
            actions[i].run()
        else if (i < firmwareAt)
            chosenSource = choices[i - choicesAt].key
        else if (i < foldersAt)
            chooseFirmware(i - firmwareAt)
        else if (i < paneCount)
            manager.openFolder(current.id, i - foldersAt)
    }
    function chooseFirmware(i) {
        const item = firmware[i]
        if (!item.canImport || current.busy)
            return
        picker.index = i
        picker.emulatorId = current.id
        picker.title = "Import " + item.name
        picker.help = item.help
        picker.open()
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
            tools[Math.min(toolIndex, tools.length - 1)].run()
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
        } else if (zone === "pane" && left && (paneIndex === 0 || paneIndex >= choicesAt)) {
            zone = "list"
        } else if (zone === "pane" && (up || left)) {
            paneIndex = Math.max(0, paneIndex - 1)
        } else if (zone === "pane" && (down || right)) {
            paneIndex = Math.min(paneCount - 1, paneIndex + 1)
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
        title: "Emulators"
        subtitle: {
            const parts = [manager.installedCount + " of " + manager.items.length + " installed"]
            if (manager.requiredMissingCount > 0)
                parts.push(manager.requiredMissingCount + " needed by your library")
            if (manager.updateCount > 0)
                parts.push(manager.updateCount + (manager.updateCount === 1 ? " update" : " updates"))
            return parts.join("  ·  ")
        }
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

    ListView {
        id: list
        anchors.top: bar.bottom
        anchors.left: parent.left
        anchors.bottom: parent.bottom
        anchors.topMargin: 10 * root.scale_
        width: (parent.width - 24 * root.scale_) * 0.58
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        Glide { flick: list }
        model: root.manager.items
        delegate: EmulatorRow {
            width: list.width - 10 * root.scale_
            scale_: root.scale_
            emulator: modelData
            current: ListView.isCurrentItem
            selected: ListView.isCurrentItem && root.zone === "list"
            onActivated: { list.currentIndex = index; root.zone = "list" }
        }
    }
    ScrollHint { flick: list; scale_: root.scale_ }

    Rectangle {
        anchors.top: list.top
        anchors.bottom: parent.bottom
        anchors.left: list.right
        anchors.leftMargin: 12 * root.scale_
        width: 1
        color: T.color.strokeSoft
    }

    Flickable {
        id: pane
        anchors.top: list.top
        anchors.left: list.right
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.leftMargin: 34 * root.scale_
        clip: true
        contentHeight: paneColumn.height + 24 * root.scale_
        boundsBehavior: Flickable.StopAtBounds
        Glide { flick: pane }
        visible: root.current !== null

        Column {
            id: paneColumn
            width: pane.width - 12 * root.scale_
            spacing: 16 * root.scale_
            topPadding: 6 * root.scale_

            Item {
                width: parent.width
                height: 52 * root.scale_
                EmulatorIcon {
                    id: paneIcon
                    width: parent.height
                    height: width
                    scale_: root.scale_
                    emulator: root.current
                }
                Column {
                    anchors.left: paneIcon.right
                    anchors.leftMargin: 14 * root.scale_
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 5 * root.scale_
                    Text {
                        width: parent.width
                        text: root.current ? root.current.name : ""
                        font.family: T.font.display
                        font.pixelSize: T.size.title * root.scale_
                        font.weight: Font.Bold
                        color: T.color.text
                        elide: Text.ElideRight
                    }
                    StatusMark { scale_: root.scale_; emulator: root.current }
                }
            }

            Text {
                width: parent.width
                visible: text !== ""
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                text: root.current ? root.current.detail : ""
                font.family: T.font.ui
                font.features: T.tabular
                font.pixelSize: T.size.body * root.scale_
                color: root.current && root.current.status === "failed" ? T.color.bad : T.color.textMid
            }
            ProgressLine {
                width: parent.width
                scale_: root.scale_
                visible: root.current !== null && root.current.progress >= 0
                value: root.current ? root.current.progress : -1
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

            Column {
                width: parent.width
                spacing: 6 * root.scale_
                Repeater {
                    model: root.current ? [
                        ["Plays", root.current.consoles],
                        ["Installed", root.current.installedVersion || "No"],
                        ["Latest", root.current.latestVersion || "Not checked"],
                        ["Source", root.current.source],
                        ["Firmware", root.current.firmwareStatus]
                    ].filter(fact => fact[1] !== "") : []
                    delegate: Item {
                        width: paneColumn.width
                        height: value.height
                        Text {
                            text: modelData[0]
                            font.family: T.font.ui
                            font.pixelSize: T.size.small * root.scale_
                            color: T.color.textDim
                        }
                        Text {
                            id: value
                            anchors.right: parent.right
                            width: parent.width - 90 * root.scale_
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                            text: modelData[1]
                            font.family: T.font.ui
                            font.pixelSize: T.size.small * root.scale_
                            color: T.color.text
                        }
                    }
                }
            }

            PaneSection {
                title: "INSTALL FROM"
                count: root.choices.length
                rowText: i => root.choices[i].label
                rowNote: i => root.choices[i].package
                rowState: i => (root.chosenSource || root.choices[0].key) === root.choices[i].key ? "✓" : ""
                offset: root.choicesAt
            }
            PaneSection {
                title: "FIRMWARE"
                count: root.firmware.length
                rowText: i => root.firmware[i].name
                rowNote: i => root.firmware[i].help
                rowState: i => root.firmware[i].present ? "Found"
                             : root.firmware[i].canImport ? "Import…"
                             : root.firmware[i].required ? "Needed" : "Optional"
                offset: root.firmwareAt
            }
            PaneSection {
                title: "FILES"
                count: root.folders.length
                rowText: i => root.folders[i].label
                rowNote: i => root.folders[i].note
                rowState: i => root.folders[i].path !== "" ? "Open" : ""
                offset: root.foldersAt
            }

            Text {
                width: parent.width
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                lineHeight: 1.2
                text: root.current ? [root.current.limitations, root.current.evidence]
                                     .filter(t => t !== "").join("\n\n") : ""
                font.family: T.font.ui
                font.pixelSize: T.size.small * root.scale_
                color: T.color.textDim
            }
        }
    }
    ScrollHint { flick: pane; scale_: root.scale_ }

    component PaneSection: Column {
        id: section
        property string title: ""
        property int count: 0
        property int offset: 0
        property var rowText
        property var rowNote
        property var rowState

        width: parent.width
        visible: count > 0
        spacing: 4 * root.scale_

        Text {
            text: section.title
            font.family: T.font.ui
            font.pixelSize: 9.5 * root.scale_
            font.weight: Font.Bold
            font.letterSpacing: 1 * root.scale_
            color: T.color.textDim
        }
        Repeater {
            model: section.count
            delegate: Rectangle {
                id: line
                readonly property bool valid: index < section.count
                readonly property bool selected: root.zone === "pane" && root.paneIndex === section.offset + index
                width: section.width
                height: words.height + 14 * root.scale_
                radius: 8 * root.scale_
                color: selected || lineMouse.containsMouse ? T.color.surfaceUp : "transparent"
                border.width: selected ? 1 : 0
                border.color: T.color.accent
                onSelectedChanged: if (selected) root.reveal(line)
                Column {
                    id: words
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.left: parent.left
                    anchors.leftMargin: 10 * root.scale_
                    anchors.right: stateText.left
                    anchors.rightMargin: 10 * root.scale_
                    spacing: 2 * root.scale_
                    Text {
                        width: parent.width
                        textFormat: Text.PlainText
                        text: line.valid ? section.rowText(index) : ""
                        font.family: T.font.ui
                        font.pixelSize: T.size.body * root.scale_
                        color: T.color.text
                        elide: Text.ElideRight
                    }
                    Text {
                        width: parent.width
                        visible: text !== ""
                        textFormat: Text.PlainText
                        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                        text: line.valid ? section.rowNote(index) : ""
                        font.family: T.font.ui
                        font.pixelSize: T.size.micro * root.scale_
                        color: T.color.textDim
                    }
                }
                Text {
                    id: stateText
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.right: parent.right
                    anchors.rightMargin: 10 * root.scale_
                    text: line.valid ? section.rowState(index) : ""
                    font.family: T.font.ui
                    font.pixelSize: T.size.small * root.scale_
                    color: T.color.textMid
                }
                MouseArea {
                    id: lineMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.activatePane(section.offset + index)
                }
            }
        }
    }

    Sheet {
        id: confirm
        property var plan: ({})
        function close() { visible = false; focus = false; root.forceActiveFocus() }
        // Over the margin around the page too.
        anchors.fill: parent
        anchors.margins: -20 * root.scale_
        visible: false
        z: 5
        scale_: root.scale_
        title: plan.title || ""
        body: plan.body || ""
        actions: plan.button
            ? [{ "text": plan.button, "run": () => { confirm.close(); root.manager.run(confirm.plan) } },
               { "text": "Cancel", "run": () => confirm.close() }]
            : [{ "text": "Close", "run": () => confirm.close() }]
        onCancelled: close()
    }

    FilePicker {
        id: picker
        property int index: 0
        property string emulatorId: ""
        function close() { visible = false; focus = false; root.forceActiveFocus() }
        // Over the margin around the page too.
        anchors.fill: parent
        anchors.margins: -20 * root.scale_
        visible: false
        z: 5
        scale_: root.scale_
        onCancelled: close()
        onPicked: function(fileUrl) {
            close()
            root.manager.importFirmware(emulatorId, index, fileUrl)
        }
    }
}

import QtQuick
import "../js/Theme.js" as T

// Fetching portrait covers: what it does, the key it needs, how far it is.
Sheet {
    id: root

    property var portraits: null
    property bool editing: false
    readonly property bool asking: !!portraits && (!portraits.hasKey || editing)

    signal closed()

    function open() {
        editing = false
        key.text = ""
        visible = true
        forceActiveFocus()
        if (asking)
            key.forceActiveFocus()
    }
    function save() {
        if (key.text.trim() === "" || !portraits.setKey(key.text))
            return
        key.text = ""
        editing = false
        forceActiveFocus()
        portraits.start()
    }

    onCancelled: closed()

    title: "Portrait covers"
    body: asking
          ? "Games whose artwork is not portrait are shown on a backdrop. Rift can look for "
            + "portrait covers for them on SteamGridDB, with a free key from your account there.\n\n"
            + "Only the names of those games are sent. Your existing artwork is kept."
          : "Rift looks on SteamGridDB for the games whose artwork is not portrait. Each cover is "
            + "downloaded once and kept. A game with no match is tried again after a month."

    actions: {
        if (!portraits)
            return []
        const close = { "text": "Close", "run": () => root.closed() }
        if (asking)
            return [{ "text": "Save key and start", "run": () => root.save() },
                    { "text": "Get a key", "run": () =>
                        Qt.openUrlExternally("https://www.steamgriddb.com/profile/preferences/api") },
                    close]
        if (portraits.busy)
            return [{ "text": "Continue in background", "run": () => root.closed() },
                    { "text": "Stop", "run": () => root.portraits.stop() }]
        return [{ "text": "Look for covers", "run": () => root.portraits.start() },
                { "text": "Change key", "run": () => {
                    root.editing = true
                    key.forceActiveFocus()
                } }, close]
    }

    Rectangle {
        width: parent ? parent.width : 0
        height: 36 * root.scale_
        visible: root.asking
        radius: T.metric.radius * root.scale_
        color: T.color.glassSoft
        border.width: 1
        border.color: key.activeFocus ? T.color.accent : T.color.stroke

        TextInput {
            id: key
            objectName: "steamGridKey"
            anchors.fill: parent
            anchors.leftMargin: 12 * root.scale_
            anchors.rightMargin: 12 * root.scale_
            verticalAlignment: TextInput.AlignVCenter
            clip: true
            selectByMouse: true
            echoMode: TextInput.Password
            maximumLength: 200
            font.family: T.font.ui
            font.pixelSize: T.size.body * root.scale_
            color: T.color.text
            Keys.onReturnPressed: root.save()
            Keys.onEnterPressed: root.save()
            Keys.onEscapePressed: root.closed()
            Keys.onDownPressed: root.forceActiveFocus()
            Text {
                anchors.fill: parent
                verticalAlignment: Text.AlignVCenter
                visible: key.text === ""
                text: "SteamGridDB API key"
                font: key.font
                color: T.color.textDim
            }
        }
    }
    ProgressLine {
        width: parent ? parent.width : 0
        visible: !!root.portraits && root.portraits.busy
        scale_: root.scale_
        value: root.portraits ? root.portraits.progress : 0
    }
    Text {
        width: parent ? parent.width : 0
        visible: text !== ""
        textFormat: Text.PlainText
        elide: Text.ElideRight
        text: root.portraits ? root.portraits.status : ""
        font.family: T.font.ui
        font.pixelSize: T.size.small * root.scale_
        color: T.color.textMid
    }
}

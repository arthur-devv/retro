import QtQuick
import Qt5Compat.GraphicalEffects
import "../js/Theme.js" as T
import "../js/Filters.js" as F

// Full game page: background art, large cover, a Play button, the metadata
// Pegasus actually has, and screenshots. Rows with no data are not rendered
// at all — an empty "Developer —" line is worse than its absence.
FocusScope {
    id: root

    property real scale_: 1.0
    property var game: null
    property var covers: null          // CoverStore

    signal launchRequested(var game)
    signal stopRequested(var game)

    // This game is the one running now.
    readonly property bool open: !!game && api.activeGame === game
    function playOrCancel() {
        if (open)
            stopRequested(game)
        else
            launchRequested(game)
    }
    signal closed()

    // Shown under the buttons after a cover is set or reset, so the
    // action reports itself rather than only changing a picture that
    // may be scrolled out of view.
    property string coverNote: ""

    function setCover(url) {
        if (!covers || !game)
            return
        if (covers.apply(game, url))
            coverNote = "Cover set."
    }

    function takeRemoteCover(index) {
        if (!game)
            return
        coverNote = "Fetching that cover from iiDB…"
        api.iidb.choose(game, index)
    }

    Connections {
        target: api.iidb
        function onChosen(game, path) {
            if (game !== root.game || !root.covers)
                return
            root.coverNote = "Cover set from iiDB."
        }
        function onFailed(reason) {
            root.coverNote = "iiDB: " + reason
        }
    }

    // "8h 30m", "90m", "2.5h", or a bare number meaning hours. The same
    // forms pegasus-library accepts, so what you type here and what you
    // would type on the command line are the same thing.
    function parseDuration(text) {
        var t = String(text || "").trim().toLowerCase()
        if (t === "")
            return 0
        const number = /^(\d+(?:\.\d+)?)$/.exec(t)
        const units = /^(?:(\d+(?:\.\d+)?)\s*h\s*)?(?:(\d+(?:\.\d+)?)\s*m)?$/.exec(t)
        if (!number && !units)
            return -1
        const seconds = Math.round(number ? Number(number[1]) * 3600
            : Number(units[1] || 0) * 3600 + Number(units[2] || 0) * 60)
        return seconds <= 2147483647 ? seconds : -1
    }

    // Type "8h 30m", "90m", "2.5h" or just a number of hours.
    Component {
        id: beatEditor
        Rectangle {
            width: 88 * root.scale_
            height: 24 * root.scale_
            radius: 6 * root.scale_
            color: T.color.glassSoft
            border.width: 1
            border.color: T.color.accent
            property bool finishing: false

            // parent is the Loader, which carries the cell.
            function finish(save) {
                if (finishing)
                    return
                finishing = true
                if (save && root.game) {
                    const value = root.parseDuration(field.text)
                    if (value >= 0)
                        root.game.timeToBeat = value
                }
                parent.cell.editing = false     // unloads this
            }

            TextInput {
                id: field
                anchors.fill: parent
                anchors.leftMargin: 7 * root.scale_
                anchors.rightMargin: 7 * root.scale_
                verticalAlignment: TextInput.AlignVCenter
                font.family: T.font.ui
                font.pixelSize: T.size.small * root.scale_
                color: T.color.text
                selectByMouse: true
                clip: true
                text: (root.game && root.game.timeToBeat > 0)
                      ? (root.game.timeToBeat / 3600).toFixed(1).replace(/\.0$/, "") + "h"
                      : ""
                Component.onCompleted: { forceActiveFocus(); selectAll() }
                onAccepted: parent.finish(true)
                Keys.onEscapePressed: parent.finish(false)
                onActiveFocusChanged: if (!activeFocus) parent.finish(true)
            }
        }
    }

    // From C or a right click on the cover. Not for a game whose art has
    // nowhere to be written.
    function changeCover() {
        if (covers && covers.canEdit(game))
            coverDialog.open(game)
    }

    function resetCover() {
        if (!covers || !game)
            return
        if (!covers.hasOverride(game)) {
            coverNote = "This game is already using its default cover."
            return
        }
        if (covers.reset(game))
            coverNote = "Back to the default cover."
    }

    Connections {
        target: root.covers
        function onFailed(game, reason) {
            if (game === root.game)
                root.coverNote = "Could not change the cover: " + reason
        }
    }

    CoverPicker {
        id: coverDialog
        anchors.fill: parent
        scale_: root.scale_
        visible: false
        z: 40
        canReset: root.covers ? root.covers.hasOverride(root.game) : false

        onPicked: function(fileUrl) {
            visible = false
            root.setCover(fileUrl)
            root.forceActiveFocus()
        }
        onPickedRemote: function(index) {
            visible = false
            root.takeRemoteCover(index)
            root.forceActiveFocus()
        }
        onResetRequested: {
            visible = false
            root.resetCover()
            root.forceActiveFocus()
        }
        onCancelled: {
            api.iidb.clear()
            visible = false
            root.forceActiveFocus()
        }
    }

    readonly property real measure: 640 * scale_      // comfortable text width

    readonly property real coverRatio: T.metric.posterRatio
    readonly property string coverUrl: covers ? covers.posterFor(game) : _asset("boxFront")

    readonly property string systemName:
        (game && game.collection) ? game.collection.name : ""

    // One source of truth for the fact table, so the spacer above it can
    // know whether anything will render.
    readonly property var factRows: {
        if (!game)
            return []
        // Play time and last played have their own row
        // under the Play button, so they are not repeated here.
        var all = [
            { "k": "Released",     "v": T.releaseDate(game) },
            { "k": "Console",      "v": root.systemName },
            { "k": "Version",      "v": game.version || "" },
            { "k": "Developer",    "v": game.developer || "" },
            { "k": "Publisher",    "v": game.publisher || "" },
            { "k": "Genre",        "v": game.genre || "" },
            { "k": "Players",      "v": game.players > 1 ? String(game.players) : "" },
            { "k": "Times played", "v": game.playCount > 0 ? String(game.playCount) : "" }
        ]
        var out = []
        for (var i = 0; i < all.length; i++)
            if (String(all[i].v).length > 0)
                out.push(all[i])
        return out
    }

    readonly property string emulatorName: {
        const emulator = game && game.emulator ? api.emulators.find(game.emulator) : null
        return emulator ? emulator.name : ""
    }
    readonly property var ratings: ({
        perfect:  { label: "Perfect",       level: 5, color: T.color.good },
        great:    { label: "Great",         level: 4, color: T.color.good },
        playable: { label: "Playable",      level: 3, color: T.color.accent },
        issues:   { label: "Has problems",  level: 2, color: T.color.gold },
        broken:   { label: "Does not run",  level: 1, color: T.color.bad }
    })

    // Play time, time to beat, last played and how it runs. Always the same entries: "never played" is a fact worth stating plainly, and a row
    // that comes and goes makes the block jump about as you browse.
    readonly property var playRows: {
        if (!game)
            return []
        // Time to beat sits next to your own play time on purpose:
        // the pair is the interesting part. "25 min" means one thing
        // beside a two-hour game and another beside a sixty-hour one.
        const runs = game.compatibility
        const rating = ratings[runs.rating]
        return [
            { "k": "Play time", "icon": "clock",   "v": T.playTime(game.playTime) || "—",
              "accent": false },
            { "k": "Time to beat", "icon": "flag", "v": game.timeToBeat > 0
                                        ? (game.timeToBeatIsYours ? "" : "About ") + T.playTime(game.timeToBeat) : "—",
              "accent": false, "edit": true },
            { "k": "Last played", "icon": "calendar", "v": T.lastPlayed(game.lastPlayed) || "Never",
              "accent": false },
            { "k": emulatorName ? "Runs on " + emulatorName : "Emulation", "icon": "games",
              "v": rating ? rating.label : "Not rated", "accent": false,
              "tint": rating ? rating.color : T.color.textDim, "level": rating ? rating.level : 0,
              "note": !rating ? "" : runs.estimate ? "Estimate for this console" : runs.source }
        ]
    }

    // The media strip, exactly as the library wrote it: the title screen
    // first, then the game being played, five at most.
    //
    // The extras — screenshot, titlescreen, background — used to be
    // folded in on top of screenshotList. They are all drawn from the
    // same handful of files, so that only ever appended something the
    // library had already considered and ordered, and it is what put a
    // sixth thumbnail on the page. Duplicates are still filtered, since
    // Pegasus will happily hand back the same path twice.
    readonly property var shots: {
        if (!game || !game.assets)
            return []
        var out = []
        var list = game.assets.screenshots || []
        for (var i = 0; i < list.length; i++) {
            var u = list[i]
            if (!u)
                continue
            var seen = false
            for (var j = 0; j < out.length; j++)
                if (out[j] === u) { seen = true; break }
            if (!seen)
                out.push(u)
        }
        return out
    }

    // ── the two covers ───────────────────────────────────────────────
    // The page shows the cover in use and, beside it, the photograph of
    // the real box it was made from.

    function _asset(name) {
        return (game && game.assets) ? String(game.assets[name] || "") : ""
    }

    // Which picture the cover was drawn from.
    readonly property string coverKind:
        coverUrl === "" ? "none"
      : covers && covers.hasOverride(game) ? "own"
      : coverUrl.indexOf("/portraits/") !== -1 ? "fetched"
      : coverUrl === (_asset("boxArt") || coverUrl)
        && (_asset("boxArt") !== "" || coverUrl !== _asset("boxFront")) ? "box" : "front"

    // Empty when there is no scan, or when the scan IS the cover on
    // show — printing the same picture twice says nothing.
    readonly property string boxArtUrl:
        coverKind === "box" ? "" : _asset("boxArt") || (game && game.legacyScan) || ""

    property int lightboxIndex: -1
    property string lightboxUrl: ""
    readonly property bool lightboxOpen: lightboxIndex >= 0 || lightboxUrl !== ""

    // The strip: the box itself first, then the screenshots.
    readonly property var media: (boxArtUrl !== "" ? [{ url: boxArtUrl, box: true }] : [])
        .concat(shots.map((url, i) => ({ url: url, box: false, index: i })))

    function openLightbox(i) {
        if (i >= 0 && i < shots.length) {
            lightboxUrl = ""
            lightboxIndex = i
        }
    }
    // The box art is not in the screenshot strip, so it goes to the
    // lightbox by URL rather than by index.
    function openBoxLightbox() {
        if (boxArtUrl !== "") {
            lightboxIndex = -1
            lightboxUrl = boxArtUrl
        }
    }
    function closeLightbox() { lightboxIndex = -1; lightboxUrl = "" }
    function stepLightbox(d) {
        if (!lightboxOpen || shots.length === 0) return
        lightboxIndex = (lightboxIndex + d + shots.length) % shots.length
    }

    // Prefer the short summary. LaunchBox overviews run to several
    // paragraphs of marketing copy, which buries everything else on the
    // page; the long text stays in the metadata for anyone who wants it.
    readonly property string descText: {
        if (!game)
            return ""
        return game.summary || game.description || ""
    }

    Backdrop {}

    // The cover's own colours, fading into the page behind the masthead.
    Image {
        id: glow
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        height: Math.min(parent.height * 0.62, 620 * root.scale_)
        source: root.visible && root.coverUrl.startsWith("file:")
                ? "image://covers/" + encodeURIComponent("backdrop:" + root.coverUrl) : ""
        asynchronous: true
        fillMode: Image.Stretch
        opacity: status === Image.Ready ? 0.42 : 0
        Behavior on opacity { NumberAnimation { duration: T.anim.slow } }
    }
    Rectangle {
        anchors.fill: glow
        gradient: Gradient {
            GradientStop { position: 0; color: Qt.alpha(T.color.ground, 0) }
            GradientStop { position: 0.5; color: Qt.alpha(T.color.ground, 0.45) }
            GradientStop { position: 1; color: T.color.ground }
        }
    }

    ParallelAnimation {
        id: appear
        NumberAnimation { target: flick; property: "opacity"; from: 0; to: 1; duration: T.anim.normal }
        NumberAnimation { target: body; property: "y"; from: 18 * root.scale_; to: 0; duration: T.anim.slow; easing.type: Easing.OutCubic }
    }

    // ── top bar ──────────────────────────────────────────────────────
    Item {
        id: topbar
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        height: T.metric.topbarHeight * root.scale_

        MouseArea {
            id: backMouse
            anchors.left: parent.left
            anchors.leftMargin: (T.metric.pad + 2) * root.scale_
            anchors.verticalCenter: parent.verticalCenter
            width: backRow.width + 16 * root.scale_
            height: 34 * root.scale_
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.closed()

            Row {
                id: backRow
                anchors.centerIn: parent
                spacing: 8 * root.scale_
                Icon {
                    anchors.verticalCenter: parent.verticalCenter
                    name: "back"
                    size: 18 * root.scale_
                    color: backMouse.containsMouse ? T.color.text : T.color.textMid
                }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: "Back"
                    font.family: T.font.ui
                    font.pixelSize: T.size.body * root.scale_
                    font.weight: Font.Medium
                    color: backMouse.containsMouse ? T.color.text : T.color.textMid
                }
            }
        }

        Row {
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            anchors.rightMargin: (T.metric.pad + 6) * root.scale_
            spacing: 10 * root.scale_
            visible: root.systemName !== ""
            Text {
                anchors.verticalCenter: parent.verticalCenter
                textFormat: Text.PlainText
                text: root.systemName
                font.family: T.font.ui
                font.pixelSize: T.size.body * root.scale_
                font.weight: Font.Medium
                color: T.color.textMid
            }
            ConsoleMark {
                readonly property var console_: root.game ? root.game.collection : null
                anchors.verticalCenter: parent.verticalCenter
                width: 32 * root.scale_
                height: width
                scale_: width / 30
                image: console_ ? console_.icon : ""
                abbr: console_ ? console_.abbr : ""
                brand: console_ ? console_.brand : "other"
            }
        }
    }

    // ── scrollable body ──────────────────────────────────────────────
    Flickable {
        id: flick
        anchors.top: topbar.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        contentHeight: body.height + 56 * root.scale_
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        Glide { id: glide; flick: flick }
        flickDeceleration: 4000

        Column {
            id: body
            x: (T.metric.pad + 6) * root.scale_
            width: flick.width - 2 * x
            spacing: 36 * root.scale_

            // ── cover + info, side by side ───────────────────────────
            Item {
                width: body.width
                height: Math.max(cover.height, info.height)

                Item {
                    id: cover
                    // Hold the cover's AREA steady whatever its shape, so
                    // a wide box and a tall case occupy the page equally.
                    readonly property int artWidth: Math.min(Math.round(Math.sqrt(
                               Math.pow(300 * root.scale_, 2) * 1.4
                               / Math.max(0.55, root.coverRatio))),
                           body.width * 0.34)
                    readonly property int artHeight: Math.round(artWidth * root.coverRatio)

                    width: artWidth
                    height: artHeight

                    // Shadow grounds the cover against the blurred art.
                    RectangularGlow {
                        anchors.fill: coverArt
                        glowRadius: 18 * root.scale_
                        spread: 0.1
                        color: T.color.shadow
                        opacity: 0.6
                        cornerRadius: coverArt.radius + glowRadius
                    }

                    PosterArt {
                        id: coverArt
                        anchors.top: parent.top
                        anchors.left: parent.left
                        width: cover.artWidth
                        scale_: root.scale_
                        art: root.coverUrl
                        title: root.game ? root.game.title : ""
                        detail: root.systemName
                        MouseArea {
                            anchors.fill: parent
                            acceptedButtons: Qt.RightButton
                            onClicked: root.changeCover()
                        }
                    }
                }

                Column {
                    id: info
                    anchors.left: cover.right
                    anchors.leftMargin: 32 * root.scale_
                    anchors.top: parent.top
                    width: body.width - cover.width - 32 * root.scale_
                    spacing: 0

                    // Wordmark as the page's masthead, with the title in
                    // type when the game has no logo.
                    //
                    // The Image sits inside a box rather than being sized
                    // directly: setting only sourceSize.height leaves
                    // sourceSize.width reading back as 0, so the old width
                    // binding fell through to the full column width and
                    // PreserveAspectFit centred the logo — which is why a
                    // wordmark that belongs beside the cover was sitting
                    // on its own in the middle of the page. implicitWidth
                    // and implicitHeight are the decoded size and always
                    // carry the right ratio.
                    Item {
                        id: heroLogo
                        readonly property bool ready: logoImage.status === Image.Ready
                        readonly property real ratio:
                            (logoImage.implicitWidth > 0 && logoImage.implicitHeight > 0)
                            ? logoImage.implicitWidth / logoImage.implicitHeight : 3.0
                        visible: ready
                        width: parent.width
                        height: ready ? Math.min(138 * root.scale_,
                                                 parent.width / Math.max(0.2, ratio)) : 0

                        Image {
                            id: logoImage
                            anchors.left: parent.left
                            anchors.verticalCenter: parent.verticalCenter
                            height: parent.height
                            width: Math.min(parent.width, height * heroLogo.ratio)
                            source: (root.game && root.game.assets)
                                    ? (root.game.assets.logo || "") : ""
                            fillMode: Image.PreserveAspectFit
                            asynchronous: true
                            smooth: true
                            mipmap: true
                            sourceSize.height: 420
                        }
                    }

                    Text {
                        width: parent.width
                        visible: !heroLogo.visible
                        textFormat: Text.PlainText
                        text: root.game ? root.game.title : ""
                        font.family: T.font.ui
                        font.pixelSize: T.size.display * root.scale_
                        font.weight: Font.Bold
                        font.letterSpacing: -1.0 * root.scale_
                        color: T.color.text
                        wrapMode: Text.WordWrap
                        lineHeight: 1.08
                    }

                    // The title in small type under a wordmark, because a
                    // logo is artwork first and does not always spell the
                    // name the library sorts and searches by.
                    Text {
                        width: parent.width
                        visible: heroLogo.visible
                        topPadding: 6 * root.scale_
                        textFormat: Text.PlainText
                        text: root.game ? root.game.title : ""
                        font.family: T.font.ui
                        font.pixelSize: T.size.large * root.scale_
                        font.weight: Font.DemiBold
                        color: T.color.textMid
                        elide: Text.ElideRight
                    }

                    Item { width: 1; height: 22 * root.scale_ }

                    // ── actions ──────────────────────────────────────
                    Row {
                        spacing: 10 * root.scale_

                        // Play, or Cancel while this game is open.
                        Rectangle {
                            id: playButton
                            readonly property var shades: root.open ? T.color.cancel : T.color.play
                            readonly property real light: playMouse.pressed ? 0.88
                                                        : playMouse.containsMouse ? 1.12 : 1
                            width: 176 * root.scale_
                            height: 42 * root.scale_
                            radius: T.metric.radius * root.scale_
                            gradient: Gradient {
                                orientation: Gradient.Horizontal
                                GradientStop { position: 0; color: Qt.lighter(playButton.shades[0], playButton.light) }
                                GradientStop { position: 1; color: Qt.lighter(playButton.shades[1], playButton.light) }
                            }
                            Accessible.role: Accessible.Button
                            Accessible.name: playLabel.text

                            // Focus ring, so controller/keyboard users can
                            // see what Enter will do.
                            Rectangle {
                                anchors.fill: parent
                                anchors.margins: -3 * root.scale_
                                radius: (T.metric.radius + 3) * root.scale_
                                color: "transparent"
                                border.width: 2 * root.scale_
                                border.color: playButton.shades[0]
                                opacity: root.activeFocus ? 0.55 : 0
                                Behavior on opacity {
                                    NumberAnimation { duration: T.anim.fast }
                                }
                            }

                            Row {
                                anchors.centerIn: parent
                                spacing: 9 * root.scale_
                                Icon {
                                    anchors.verticalCenter: parent.verticalCenter
                                    name: root.open ? "close" : "play"
                                    size: 18 * root.scale_
                                    color: "white"
                                }
                                Text {
                                    id: playLabel
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: !root.open ? "Play" : api.stopping ? "Closing…" : "Cancel"
                                    font.family: T.font.ui
                                    font.pixelSize: T.size.medium * root.scale_
                                    font.weight: Font.DemiBold
                                    color: "white"
                                }
                            }

                            MouseArea {
                                id: playMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: root.playOrCancel()
                            }
                        }
                    }

                    // ── how far you are ──────────────────────────────
                    Item { width: 1; height: 14 * root.scale_ }

                    Row {
                        spacing: 6 * root.scale_
                        Repeater {
                            model: F.COMPLETION_ORDER
                            Rectangle {
                                id: choice
                                required property string modelData
                                readonly property bool on: !!root.game && root.game.status === modelData
                                width: choiceRow.width + 24 * root.scale_
                                height: 34 * root.scale_
                                radius: height / 2
                                color: on ? Qt.alpha(mark.tint, 0.16)
                                     : choiceMouse.containsMouse ? T.color.surfaceUp : "transparent"
                                border.width: 1
                                border.color: on ? mark.tint : T.color.line
                                Accessible.role: Accessible.RadioButton
                                Accessible.name: choiceLabel.text
                                Accessible.checked: on

                                Row {
                                    id: choiceRow
                                    anchors.centerIn: parent
                                    spacing: 8 * root.scale_
                                    CompletionMark {
                                        id: mark
                                        anchors.verticalCenter: parent.verticalCenter
                                        width: 15 * root.scale_
                                        status: choice.modelData
                                    }
                                    Text {
                                        id: choiceLabel
                                        anchors.verticalCenter: parent.verticalCenter
                                        text: F.COMPLETION_LABELS[choice.modelData]
                                        font.family: T.font.ui
                                        font.pixelSize: T.size.small * root.scale_
                                        color: choice.on ? T.color.text : T.color.textMid
                                    }
                                }
                                MouseArea {
                                    id: choiceMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: if (root.game) root.game.status = choice.modelData
                                }
                            }
                        }
                    }

                    // ── how much you have played it ──────────────────
                    Item { width: 1; height: 16 * root.scale_ }

                    Row {
                        spacing: 34 * root.scale_

                        Repeater {
                            model: root.playRows
                            delegate: Column {
                                id: statCell
                                spacing: 5 * root.scale_
                                property bool editing: false
                                // Nothing fills this in for you yet, so
                                // the one figure you can know yourself is
                                // typed here rather than only on the
                                // command line.
                                readonly property bool editable:
                                    modelData.edit === true
                                readonly property int level: modelData.level || 0
                                readonly property color tint: modelData.tint || T.color.text

                                Row {
                                    spacing: 6 * root.scale_
                                    Icon {
                                        anchors.verticalCenter: parent.verticalCenter
                                        name: modelData.icon
                                        size: 14 * root.scale_
                                        color: T.color.textDim
                                    }
                                    Text {
                                        anchors.verticalCenter: parent.verticalCenter
                                        text: modelData.k
                                        font.family: T.font.ui
                                        font.pixelSize: T.size.small * root.scale_
                                        color: T.color.textDim
                                    }
                                }

                                Item {
                                    width: Math.max(statValue.implicitWidth,
                                                    statCell.editable ? 88 * root.scale_ : 0)
                                    height: statValue.implicitHeight

                                    Text {
                                        id: statValue
                                        visible: !statCell.editing
                                        textFormat: Text.PlainText
                                        text: modelData.v
                                        font.family: T.font.ui
                                        font.pixelSize: T.size.medium * root.scale_
                                        font.weight: Font.DemiBold
                                        color: modelData.tint ? modelData.tint
                                             : modelData.accent ? T.color.good
                                             : (statCell.editable && statHover.hovered)
                                               ? T.color.accent : T.color.text
                                    }

                                    // The rating again, as bars.
                                    Row {
                                        anchors.left: statValue.right
                                        anchors.leftMargin: 12 * root.scale_
                                        anchors.verticalCenter: statValue.verticalCenter
                                        spacing: 3 * root.scale_
                                        visible: modelData.level > 0
                                        Repeater {
                                            model: modelData.level > 0 ? 5 : 0
                                            Rectangle {
                                                required property int index
                                                width: 12 * root.scale_
                                                height: 5 * root.scale_
                                                radius: height / 2
                                                color: index < statCell.level ? statCell.tint : T.color.line
                                            }
                                        }
                                    }

                                    HoverHandler {
                                        id: statHover
                                        enabled: statCell.editable && !statCell.editing
                                        cursorShape: Qt.PointingHandCursor
                                    }
                                    TapHandler {
                                        enabled: statCell.editable && !statCell.editing
                                        onTapped: statCell.editing = true
                                    }

                                    // Built only for the cell that can
                                    // be edited. One TextInput on the
                                    // page, not one per statistic with
                                    // three of them inert.
                                    Loader {
                                        anchors.verticalCenter: parent.verticalCenter
                                        anchors.left: parent.left
                                        active: statCell.editable && statCell.editing
                                        sourceComponent: beatEditor
                                        // Handed to the editor outright
                                        // rather than reached by walking
                                        // three parents up and hoping the
                                        // layout never changes.
                                        property var cell: statCell
                                    }
                                }

                                Text {
                                    visible: !!modelData.note
                                    textFormat: Text.PlainText
                                    text: modelData.note || ""
                                    font.family: T.font.ui
                                    font.pixelSize: T.size.micro * root.scale_
                                    color: T.color.textDim
                                }
                            }
                        }
                    }

                    // Outcome of the last cover change.
                    Text {
                        visible: text !== ""
                        width: root.measure
                        topPadding: 10 * root.scale_
                        textFormat: Text.PlainText
                        text: root.coverNote
                        wrapMode: Text.WordWrap
                        font.family: T.font.ui
                        font.pixelSize: T.size.micro * root.scale_
                        color: T.color.textDim
                    }

                    Item {
                        width: 1
                        height: 24 * root.scale_
                        visible: aboutPanel.visible
                    }

                    // ── about ────────────────────────────────────────
                    // Description and facts in one card rather than two
                    // stacks of loose text. They answer the same question
                    // — what is this game — and reading them as one block
                    // is the whole reason to group them.
                    Rectangle {
                        id: aboutPanel
                        // The card uses the width the column has; the
                        // prose inside does not, because a 110-character
                        // line is not easier to read for being wider.
                        width: parent.width
                        height: aboutCol.implicitHeight + 2 * aboutCol.pad
                        visible: root.descText !== "" || root.factRows.length > 0
                        radius: T.metric.panelRadius * root.scale_
                        color: T.color.glassSoft
                        border.width: 1
                        border.color: T.color.lineSoft

                        Column {
                            id: aboutCol
                            readonly property real pad: 20 * root.scale_
                            x: pad
                            y: pad
                            width: parent.width - 2 * pad
                            spacing: 0

                            Text {
                                width: Math.min(parent.width, root.measure)
                                visible: root.descText !== ""
                                textFormat: Text.PlainText
                                text: root.descText
                                font.family: T.font.ui
                                font.pixelSize: T.size.body * root.scale_
                                color: T.color.textMid
                                wrapMode: Text.WordWrap
                                lineHeight: 1.5
                            }

                            Item {
                                width: 1
                                height: 16 * root.scale_
                                visible: root.descText !== "" && root.factRows.length > 0
                            }

                            // Two columns where there is room: a single
                            // tall list of six short facts wastes the
                            // width this panel has and the eye has to
                            // travel further than the content deserves.
                            Grid {
                                width: parent.width
                                columns: parent.width > 460 * root.scale_ ? 2 : 1
                                columnSpacing: 26 * root.scale_
                                rowSpacing: 0

                                Repeater {
                                    model: root.factRows

                                    delegate: Item {
                                        width: (aboutCol.width
                                                - (parent.columns - 1) * 26 * root.scale_)
                                               / parent.columns
                                        height: 32 * root.scale_

                                        Rectangle {
                                            anchors.top: parent.top
                                            width: parent.width
                                            height: 1
                                            color: T.color.lineSoft
                                        }

                                        Text {
                                            anchors.left: parent.left
                                            anchors.verticalCenter: parent.verticalCenter
                                            width: 96 * root.scale_
                                            text: modelData.k
                                            font.family: T.font.ui
                                            font.pixelSize: T.size.micro * root.scale_
                                            font.letterSpacing: 0.8 * root.scale_
                                            color: T.color.textDim
                                            elide: Text.ElideRight
                                        }
                                        Text {
                                            anchors.left: parent.left
                                            anchors.leftMargin: 104 * root.scale_
                                            anchors.right: parent.right
                                            anchors.verticalCenter: parent.verticalCenter
                                            textFormat: Text.PlainText
                                            text: modelData.v
                                            font.family: T.font.ui
                                            font.pixelSize: T.size.body * root.scale_
                                            color: T.color.text
                                            elide: Text.ElideRight
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // ── media strip ──────────────────────────────────────────
            // Every image Pegasus has for this game, in one scrollable
            // row. Click any of them to see it full size.
            Column {
                width: body.width
                spacing: 12 * root.scale_
                visible: root.media.length > 0

                SectionTitle {
                    scale_: root.scale_
                    text: "Media"
                    note: T.plural(root.media.length, "image", "images")
                }

                Flickable {
                    width: body.width
                    height: shotRow.height
                    contentWidth: shotRow.width
                    contentHeight: shotRow.height
                    clip: true
                    flickableDirection: Flickable.HorizontalFlick
                    boundsBehavior: Flickable.StopAtBounds

                    Row {
                        id: shotRow
                        spacing: 12 * root.scale_

                        Repeater {
                            model: root.media

                            delegate: Rectangle {
                                width: 300 * root.scale_
                                height: Math.round(width * 0.75)
                                // Small, since a picture inside has square corners.
                                radius: 4 * root.scale_
                                color: T.color.glass
                                clip: true
                                border.width: 1
                                border.color: shotMouse.containsMouse
                                              ? T.color.accent : T.color.stroke
                                Behavior on border.color {
                                    ColorAnimation { duration: T.anim.fast }
                                }

                                Image {
                                    anchors.fill: parent
                                    anchors.margins: 1
                                    source: modelData.url
                                    fillMode: Image.PreserveAspectFit
                                    asynchronous: true
                                    // Retro screenshots are tiny; keep the
                                    // pixels crisp rather than smearing them.
                                    smooth: sourceSize.width > 400
                                    sourceSize.width: 800
                                }

                                Rectangle {
                                    anchors.fill: parent
                                    radius: parent.radius
                                    color: T.color.groundDeep
                                    opacity: shotMouse.containsMouse ? 0.25 : 0
                                    Behavior on opacity {
                                        NumberAnimation { duration: T.anim.fast }
                                    }
                                }

                                Rectangle {
                                    visible: modelData.box
                                    anchors.left: parent.left
                                    anchors.bottom: parent.bottom
                                    anchors.margins: 10 * root.scale_
                                    width: boxLabel.implicitWidth + 18 * root.scale_
                                    height: 24 * root.scale_
                                    radius: height / 2
                                    color: Qt.alpha(T.color.groundDeep, 0.82)
                                    Text {
                                        id: boxLabel
                                        anchors.centerIn: parent
                                        text: "Original box"
                                        font.family: T.font.ui
                                        font.pixelSize: T.size.micro * root.scale_
                                        color: T.color.text
                                    }
                                }

                                MouseArea {
                                    id: shotMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: modelData.box ? root.openBoxLightbox()
                                                             : root.openLightbox(modelData.index)
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // ── keys ─────────────────────────────────────────────────────────
    Keys.onPressed: function(event) {
        if (api.keys.isCancel(event) && !event.isAutoRepeat) {
            event.accepted = true
            if (root.lightboxOpen)
                root.closeLightbox()
            else
                root.closed()
            return
        }
        if (root.lightboxOpen) {
            if (event.key === Qt.Key_Left)  { event.accepted = true; root.stepLightbox(-1); return }
            if (event.key === Qt.Key_Right) { event.accepted = true; root.stepLightbox(1);  return }
        }
        if (api.keys.isAccept(event) && !event.isAutoRepeat) {
            event.accepted = true
            root.playOrCancel()
            return
        }
        if (event.key === Qt.Key_C && !event.isAutoRepeat && !root.lightboxOpen) {
            event.accepted = true
            root.changeCover()
            return
        }
        // S, which is also the left stick's click.
        if (event.key === Qt.Key_S && !event.isAutoRepeat && !root.lightboxOpen) {
            event.accepted = true
            if (root.game) {
                const all = F.COMPLETION_ORDER
                root.game.status = all[(all.indexOf(root.game.status) + 1) % all.length]
            }
            return
        }
        if (event.key === Qt.Key_Down) {
            event.accepted = true
            glide.to(glide.target + 80 * root.scale_)
            return
        }
        if (event.key === Qt.Key_Up) {
            event.accepted = true
            glide.to(glide.target - 80 * root.scale_)
            return
        }
    }

    // Reset scroll whenever a different game is shown. The cover note
    // goes too: it was about the game you were looking at.
    onGameChanged: {
        flick.contentY = 0
        lightboxIndex = -1
        lightboxUrl = ""
        coverNote = ""
        if (game)
            appear.restart()
    }

    // ── screenshot viewer ────────────────────────────────────────────
    // A window on the page rather than a takeover of it: the shot is
    // shown large with the page still visible around it, which keeps
    // the sense of where you are. Retro screenshots are tiny, so they
    // are scaled with smoothing off to stay crisp rather than blurred
    // up to fill the space.
    Rectangle {
        id: lightbox
        anchors.fill: parent
        color: "#C00B0D11"
        visible: root.lightboxOpen
        z: 50

        // Clicking the dimmed page behind the window closes it.
        MouseArea {
            anchors.fill: parent
            onClicked: root.closeLightbox()
            cursorShape: Qt.ArrowCursor
        }

        Rectangle {
            id: viewer
            anchors.centerIn: parent
            width: Math.min(parent.width * 0.72, 1180 * root.scale_)
            height: Math.min(parent.height * 0.78, 820 * root.scale_)
            radius: T.metric.panelRadius * root.scale_
            color: T.color.surface
            border.width: 1
            border.color: T.color.stroke

            // Swallow clicks inside the window so it does not close.
            MouseArea { anchors.fill: parent }

            Item {
                id: stage
                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: viewerFoot.top
                anchors.margins: 18 * root.scale_

                Image {
                    id: viewerImage
                    anchors.centerIn: parent
                    source: root.lightboxUrl !== "" ? root.lightboxUrl
                          : root.lightboxIndex >= 0 ? root.shots[root.lightboxIndex] : ""
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                    smooth: false
                    mipmap: false
                    // Fit inside the stage without ever enlarging past
                    // the stage itself; a 256x224 shot still fills it.
                    width: (sourceSize.width && sourceSize.height)
                           ? Math.min(parent.width,
                                      parent.height * sourceSize.width / sourceSize.height)
                           : parent.width
                    height: (sourceSize.width && sourceSize.height)
                            ? Math.min(parent.height,
                                       parent.width * sourceSize.height / sourceSize.width)
                            : parent.height

                    MouseArea {
                        anchors.fill: parent
                        cursorShape: root.lightboxUrl !== "" ? Qt.ArrowCursor
                                                             : Qt.PointingHandCursor
                        onClicked: root.lightboxUrl !== "" ? root.closeLightbox()
                                                           : root.stepLightbox(1)
                    }
                }
            }

            // ── arrows, one each side of the picture ─────────────────
            Repeater {
                model: (root.shots.length > 1 && root.lightboxUrl === "") ? [-1, 1] : []
                delegate: Rectangle {
                    width: 42 * root.scale_
                    height: width
                    radius: width / 2
                    anchors.verticalCenter: stage.verticalCenter
                    anchors.left: modelData === -1 ? viewer.left : undefined
                    anchors.right: modelData === 1 ? viewer.right : undefined
                    anchors.leftMargin: 14 * root.scale_
                    anchors.rightMargin: 14 * root.scale_
                    color: arrowMouse.containsMouse ? T.color.surfacePress
                                                    : T.color.surfaceUp
                    border.width: 1
                    border.color: T.color.line
                    Behavior on color { ColorAnimation { duration: T.anim.fast } }

                    Icon {
                        anchors.centerIn: parent
                        name: modelData === -1 ? "previous" : "next"
                        size: 26 * root.scale_
                        color: T.color.text
                    }
                    MouseArea {
                        id: arrowMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.stepLightbox(modelData)
                    }
                }
            }

            // ── footer: where you are, and how to get out ────────────
            Item {
                id: viewerFoot
                anchors.bottom: parent.bottom
                anchors.left: parent.left
                anchors.right: parent.right
                height: 48 * root.scale_

                Rectangle {
                    anchors.top: parent.top
                    anchors.left: parent.left
                    anchors.right: parent.right
                    height: 1
                    color: T.color.strokeSoft
                }

                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.left: parent.left
                    anchors.leftMargin: 20 * root.scale_
                    text: root.lightboxUrl !== "" ? "Original box"
                          : root.lightboxIndex >= 0
                            ? (root.lightboxIndex + 1) + " / " + root.shots.length : ""
                    font.family: T.font.ui
                    font.pixelSize: T.size.body * root.scale_
                    color: T.color.text
                }

                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.right: closeViewer.left
                    anchors.rightMargin: 14 * root.scale_
                    visible: root.shots.length > 1 && root.lightboxUrl === ""
                    text: "Arrow keys to move"
                    font.family: T.font.ui
                    font.pixelSize: 9 * root.scale_
                    color: T.color.textDim
                }

                Rectangle {
                    id: closeViewer
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.right: parent.right
                    anchors.rightMargin: 16 * root.scale_
                    width: 92 * root.scale_
                    height: 30 * root.scale_
                    radius: T.metric.radius * root.scale_
                    color: closeViewerMouse.containsMouse ? T.color.surfaceUp
                                                          : "transparent"
                    border.width: 1
                    border.color: T.color.line
                    Text {
                        anchors.centerIn: parent
                        text: "Close  Esc"
                        font.family: T.font.ui
                        font.pixelSize: T.size.small * root.scale_
                        color: T.color.textMid
                    }
                    MouseArea {
                        id: closeViewerMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.closeLightbox()
                    }
                }
            }
        }
    }

    ScrollHint {
        flick: flick
        scale_: root.scale_
        inset: 6
    }
}

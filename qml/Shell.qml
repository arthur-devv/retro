import QtQuick
import Retro
import "js/Theme.js" as T
import "js/Sort.js" as Sort
import "js/Filters.js" as F
import "ui"

// ── Retro ─────────────────────────────────────────────────────────
// iiSU's visual language on the desktop: the pointed-at game's artwork
// fills the window, blurred, and every control floats on glass above it.
// Controller hints are replaced by real hover/click targets.
FocusScope {
    id: root

    focus: true

    readonly property real scale_: T.scaleFor(root.height)

    // Where you are: "home", "games", or "console:<short name>" for the
    // Library tab narrowed to one console from the filter sheet.
    property string collectionKey: "home"
    // Consoles with at least one game, oldest first. Undated consoles follow the dated ones.
    property var consoles: []
    // Null for every console, and for one that is no longer in the library.
    readonly property var openConsole:
        consoles.find(c => "console:" + c.shortName === collectionKey) || null
    property int sortMode: 0
    property bool sortAscending: Sort.defaultAscending(0)
    property int coverSize: T.coverSizeDefault
    // How wide a cover may be for that many rows to fit below the masthead.
    // Home and the collections use the same, so covers match everywhere.
    readonly property int coverRows: T.coverRows[coverSize]
    readonly property real tile:
        ((height / scale_ - T.metric.topbarH - 4 - 58 - 34 - 4 - 8) / coverRows - T.metric.gap)
        / T.metric.posterRatio
    property var detailGame: null
    property var hoverGame: null
    property bool filtersOpen: false
    property string picker: ""
    function togglePicker(name) {
        filtersOpen = false
        picker = picker === name ? "" : name
    }
    onPickerChanged: if (!picker && !filtersOpen && !pageOpen && !inDetail) focusShelf()

    readonly property bool inDetail: !!detailGame

    // Pages that take over the whole frame: "" is the shelf, the rest
    // are the collection side of the app. The top bar, the grid and
    // the dock all hide behind this, so these are not another panel on top
    // of the shelf — they are where you are.
    property string page: ""
    property var openFranchise: null
    property string openEmulator: ""
    readonly property bool pageOpen: page !== ""

    // Home is a place with no shelf behind it; anything else is a set
    // of games.
    readonly property bool onHome: collectionKey === "home"

    // The game whose artwork is on the backdrop and whose name is in the
    // centre pill: the detail page's game, else whatever is pointed at.
    readonly property var focusGame: inDetail ? detailGame : hoverGame

    function open(key) {
        collectionKey = key
        grid.restart()
        persist()
    }

    function rebuildConsoles() {
        const found = []
        for (let i = 0; i < api.collections.count; i++) {
            const c = api.collections.get(i)
            if (c && c.count > 0)
                found.push(c)
        }
        found.sort((a, b) => (a.year || Infinity) - (b.year || Infinity)
                   || a.order - b.order || String(a.name).localeCompare(String(b.name)))
        consoles = found
    }

    function focusShelf() {
        if (onHome)
            home.forceActiveFocus()
        else
            grid.forceActiveFocus()
    }

    Component.onCompleted: {
        rebuildConsoles()
        // Favourites used to be a place of its own; it is a filter now.
        const key = api.memory.has("collectionKey") ? api.memory.get("collectionKey") : "home"
        collectionKey = key === "favourites" ? "games" : key
        sortMode        = Sort.restore(api.memory.has("sortMode") ? api.memory.get("sortMode") : "")
        sortAscending   = api.memory.has("sortAscending") ? api.memory.get("sortAscending")
                                                          : Sort.defaultAscending(sortMode)
        if (api.memory.has("coverSize"))
            coverSize = Math.max(0, Math.min(T.coverRows.length - 1,
                                             Math.round(api.memory.get("coverSize")) || 0))
        focusShelf()
    }

    function setCoverSize(size) {
        coverSize = Math.max(0, Math.min(T.coverRows.length - 1, size))
        api.memory.set("coverSize", coverSize)
    }

    onPageOpenChanged: if (!pageOpen && !inDetail) focusShelf()
    onFiltersOpenChanged: {
        if (filtersOpen) {
            picker = ""
            filterPanel.forceActiveFocus()
        } else if (!inDetail && !pageOpen)
            focusShelf()
    }

    // Somewhere to start when you do not know where to start. It opens
    // the page rather than launching: a die roll that drops you
    // straight into an emulator is a worse offer than one that shows
    // you what it picked.
    function openRandom() {
        if (!api.allGames || api.allGames.count === 0)
            return
        var g = api.allGames.get(Math.floor(Math.random() * api.allGames.count))
        if (g)
            openDetail(g)
    }

    // Tapping a catalogue entry opens the game you own, when you own
    // it. Otherwise there is nothing to open — it is a game you do not
    // have — so the star is the only thing it does.
    function gameById(id) {
        for (var i = 0; i < api.allGames.count; i++) {
            var g = api.allGames.get(i)
            if (g && g.id === id)
                return g
        }
        return null
    }

    function openCatalogueEntry(entry) {
        if (entry && entry.matchedGameId)
            openDetail(gameById(entry.matchedGameId))
    }

    function restoreOpenItems() {
        if (detailGame) {
            const restored = gameById(detailGame.id)
            if (restored)
                detailGame = restored
            else
                closeDetail()
        }
        if (page === "franchise" && openFranchise) {
            const name = openFranchise.name
            const franchises = api.catalogue.franchises
            openFranchise = null
            for (let i = 0; i < franchises.count; i++) {
                const franchise = franchises.get(i)
                if (franchise && franchise.name === name) {
                    openFranchise = franchise
                    break
                }
            }
            if (!openFranchise)
                page = "collections"
        }
    }

    function persist() {
        api.memory.set("collectionKey", collectionKey)
        api.memory.set("sortMode", Sort.label(sortMode))
        api.memory.set("sortAscending", sortAscending)
    }

    // ── the shelf ────────────────────────────────────────────────────
    // One filter model, driven by properties. Everything the old build
    // expressed as QML filter objects — search, favourites, genre,
    // decade, franchise, completion — is a property set from here.
    GameFilter {
        id: shownGames
        sourceModel: api.allGames
        collection: root.openConsole ? root.openConsole.shortName : ""
        favouriteFilter: filterPanel.favouriteFilter === "favourites" ? GameFilter.Favourites
                       : filterPanel.favouriteFilter === "notFavourites" ? GameFilter.NotFavourites
                       : GameFilter.AnyFavourite
        search: search.text
        genres: filterPanel.genres
        decades: filterPanel.decades
        franchises: filterPanel.franchises
        completion: filterPanel.completion
        sortMode: Sort.key(root.sortMode)
        sortAscending: root.sortAscending
    }

    // Games actually launched, newest first. playCount is the honest
    // test — lastPlayed alone can carry a placeholder date.
    GameFilter {
        id: recentGames
        sourceModel: api.allGames
        playedOnly: true
        sortMode: "lastPlayed"
        sortAscending: false
    }

    // Played but not finished, newest first: the one you are in the
    // middle of is the first row of this.
    GameFilter {
        id: playingGames
        sourceModel: api.allGames
        completion: "playing"
        sortMode: "lastPlayed"
        sortAscending: false
    }

    // Newest ROM file first, which is what "recently added" means here
    // — when it landed on disk, not when it came out.
    GameFilter {
        id: addedGames
        sourceModel: api.allGames
        sortMode: "added"
        sortAscending: false
    }

    // ── covers set from inside the launcher ─────────────────────────
    CoverStore { id: coverStore }

    // ── what the backend has to say ─────────────────────────────────
    Connections {
        target: api
        function onLaunchFailed(message, game) { toast.show(message) }
        function onLaunchNeeds(what, emulator, message, game) {
            emulatorPrompt.ask(what, emulator, message, game)
        }
        function onNotice(text) { toast.show(text) }
        function onLibraryChanged() {
            root.restoreOpenItems()
            if (emulatorPrompt.visible)
                emulatorPrompt.game = root.gameById(emulatorPrompt.gameId)
            root.rebuildConsoles()
            filterPanel.tally()
        }
    }

    // ── backdrop ─────────────────────────────────────────────────────
    Backdrop {
        anchors.fill: parent
        game: root.focusGame
        scale_: root.scale_
    }

    // ── top bar ──────────────────────────────────────────────────────
    // Navigation, search, library filters, sorting and settings.
    Item {
        id: topbar
        readonly property real unit: Math.min(root.scale_, width / 970)
        readonly property real menuHeight: Math.min(520 * unit, root.height - height - 16 * unit)
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        height: T.metric.topbarH * root.scale_
        visible: (!root.inDetail) && !root.pageOpen
        z: 16

        Rectangle {
            anchors.fill: parent
            color: T.color.surface
            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: 1
                color: T.color.stroke
            }
        }

        NavBar {
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            anchors.left: parent.left
            // The label, not its click area, lines up with the page below.
            anchors.leftMargin: (T.metric.pad - 12) * topbar.unit
            scale_: topbar.unit
            tabs: [{ key: "home", label: "HOME" }, { key: "games", label: "LIBRARY" }]
            current: root.onHome ? "home" : "games"
            onSelected: function(key) {
                root.picker = ""
                root.filtersOpen = false
                root.open(key)
                root.focusShelf()
            }
        }

        // Each popup stays inside the right edge, even with a long console name.
        Row {
            id: rightRow
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            anchors.rightMargin: T.metric.pad * topbar.unit
            spacing: 9 * topbar.unit

            SearchField {
                id: search
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(210, Math.max(118, topbar.width / topbar.unit - 850)) * topbar.unit
                onActiveChanged: if (active && (root.filtersOpen || root.picker)) {
                    root.filtersOpen = false
                    root.picker = ""
                    search.take()
                }
                height: T.metric.pillH * topbar.unit
                scale_: topbar.unit
                onTextChanged: if (text.length > 0 && root.onHome)
                    root.open("games")
                onReleased: root.focusShelf()
            }

            LibraryPicker {
                objectName: "gamePicker"
                scale_: topbar.unit
                rightLimit: rightRow.width - x
                maxHeight: topbar.menuHeight
                title: "Show"
                value: filterPanel.completion || filterPanel.favouriteFilter
                readonly property int extra: filterPanel.genres.length + filterPanel.decades.length
                    + filterPanel.franchises.length + (filterPanel.completion && filterPanel.favouriteFilter ? 1 : 0)
                label: (F.COMPLETION_LABELS[value] || (value === "notFavourites" ? "Not favourites" : value ? "Favourites" : "All"))
                       + (extra ? "  +" + extra : "")
                highlighted: !!value || extra > 0
                options: [{key: "", label: "All"}].concat(F.FAVOURITE_OPTIONS)
                    .concat(F.COMPLETION_ORDER.map(k => ({key: k, label: F.COMPLETION_LABELS[k], status: k})))
                    .concat([{key: "more", label: "More filters…"}])
                expanded: root.picker === "games"
                onToggle: root.togglePicker("games")
                onPicked: function(key) {
                    root.picker = ""
                    if (root.onHome) root.open("games")
                    if (key === "more") {
                        root.filtersOpen = true
                        return
                    }
                    filterPanel.favouriteFilter = F.FAVOURITE_OPTIONS.some(o => o.key === key) ? key : ""
                    filterPanel.completion = F.COMPLETION_LABELS[key] ? key : ""
                    if (!key) {
                        filterPanel.genres = []
                        filterPanel.decades = []
                        filterPanel.franchises = []
                    }
                    grid.restart()
                    root.focusShelf()
                }
            }

            LibraryPicker {
                objectName: "consolePicker"
                scale_: topbar.unit
                rightLimit: rightRow.width - x
                maxHeight: topbar.menuHeight
                menuWidth: 328
                title: "Console"
                label: root.openConsole ? root.openConsole.name : "All consoles"
                value: filterPanel.platform
                highlighted: !!value
                options: [{key: "", label: "All consoles"}].concat(root.consoles.map(c =>
                    ({key: c.shortName, label: c.name, note: c.year ? String(c.year) : ""})))
                expanded: root.picker === "consoles"
                onToggle: root.togglePicker("consoles")
                onPicked: function(key) {
                    root.picker = ""
                    root.open(key ? "console:" + key : "games")
                    root.focusShelf()
                }
            }

            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: sortRow.width + 24 * topbar.unit
                height: T.metric.pillH * topbar.unit
                radius: T.metric.pillRadius * topbar.unit
                color: sortMouse.containsMouse ? T.color.glassPress : T.color.glassSoft
                border.width: 1
                border.color: T.color.stroke
                Behavior on color {
                    ColorAnimation { duration: T.anim.fast }
                }

                Row {
                    id: sortRow
                    anchors.centerIn: parent
                    spacing: 7 * topbar.unit
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: Sort.label(root.sortMode)
                        font.family: T.font.ui
                        font.pixelSize: T.size.small * topbar.unit
                        color: T.color.text
                    }
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: root.sortAscending ? "↑" : "↓"
                        font.family: T.font.ui
                        font.pixelSize: T.size.small * topbar.unit
                        color: T.color.accent
                    }
                }

                MouseArea {
                    id: sortMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    onClicked: function(mouse) {
                        root.picker = ""
                        if (mouse.button === Qt.RightButton) {
                            root.sortAscending = !root.sortAscending
                        } else {
                            root.sortMode = Sort.next(root.sortMode)
                            root.sortAscending = Sort.defaultAscending(root.sortMode)
                        }
                        root.persist()
                    }
                }
            }

            LibraryPicker {
                objectName: "settingsPicker"
                scale_: topbar.unit
                rightLimit: rightRow.width - x
                maxHeight: topbar.menuHeight
                menuWidth: 242
                sizing: true
                title: "Cover size"
                label: "Settings"
                value: String(root.coverSize)
                options: T.coverSizeNames.map((name, i) =>
                    ({key: String(i), label: name, note: T.coverRows[i] + " rows"}))
                    .concat(root.canFetchCovers ? [{key: "portraits", label: "Portrait covers…"}] : [])
                expanded: root.picker === "settings"
                onToggle: root.togglePicker("settings")
                onResized: function(size) { root.setCoverSize(size) }
                onPicked: function(key) {
                    if (key === "portraits") {
                        root.picker = ""
                        root.openPortraits()
                    } else {
                        root.setCoverSize(Number(key))
                    }
                }
            }
        }
    }

    // ── console masthead ─────────────────────────────────────────────
    ConsoleHeader {
        id: consoleHeader
        anchors.top: topbar.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: T.metric.pad * root.scale_
        anchors.rightMargin: T.metric.pad * root.scale_
        anchors.topMargin: 4 * root.scale_
        // Home opens straight onto its cards; the tab already names it.
        height: root.onHome ? 0 : 58 * root.scale_
        scale_: root.scale_
        visible: !root.onHome && !root.inDetail && !root.pageOpen
        z: 4
        glyph: root.openConsole ? "" : Qt.resolvedUrl("ui/icons/games.svg")
        gameCount: shownGames.count
        collection: root.openConsole
    }

    // ── home ────────────────────────────────────────────────────────
    HomeView {
        id: home
        anchors.top: consoleHeader.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: dock.top
        anchors.topMargin: 8 * root.scale_
        anchors.bottomMargin: 4 * root.scale_
        sideMargin: T.metric.pad * root.scale_
        tile: root.tile
        scale_: root.scale_
        covers: coverStore
        visible: root.onHome && !root.inDetail && !root.pageOpen
        z: 4

        currentGame: playingGames.count > 0 ? playingGames.get(0) : null
        recentModel: recentGames
        addedModel: addedGames

        owned: api.allGames ? api.allGames.count : 0
        beaten: api.beatenCount
        completed: api.completedCount
        playTimeTotal: api.playTimeTotal
        consoles: root.consoles.length
        playable: {
            if (!api.allGames)
                return 0
            var n = 0
            for (var i = 0; i < api.allGames.count; i++) {
                var g = api.allGames.get(i)
                if (g && g.playable)
                    n++
            }
            return n
        }

        onLaunchRequested: function(game) { root.launch(game) }
        onDetailsRequested: function(game) { root.openDetail(game) }
        onHovered: function(game) { root.hoverGame = game }
        onRandomRequested: root.openRandom()
        onCollectionsRequested: root.page = "collections"
        onMissingRequested: root.page = "missing"
        onEmulatorsRequested: root.openEmulators("")
        emptyMessage: api.error
    }

    // ── collections and what is missing from them ───────────────────
    Loader {
        id: collectionPage
        anchors.fill: parent
        anchors.leftMargin: T.metric.pad * root.scale_
        anchors.rightMargin: T.metric.pad * root.scale_
        anchors.topMargin: 14 * root.scale_
        anchors.bottomMargin: 10 * root.scale_
        z: 6
        active: root.pageOpen && !root.inDetail
        visible: active
        sourceComponent: root.page === "collections" ? collectionsPage
                       : root.page === "franchise" ? franchisePage
                       : root.page === "missing" ? missingPage
                       : root.page === "emulators" ? emulatorsPage : null
        onLoaded: item.forceActiveFocus()
    }

    Component {
        id: collectionsPage
        CollectionsPage {
            scale_: root.scale_
            onClosed: root.page = ""
            onFranchiseRequested: function(franchise) {
                root.openFranchise = franchise
                root.page = "franchise"
            }
        }
    }
    Component {
        id: franchisePage
        FranchisePage {
            scale_: root.scale_
            franchise: root.openFranchise
            tile: root.tile
            onClosed: root.page = "collections"
            onEntryActivated: function(entry) { root.openCatalogueEntry(entry) }
        }
    }
    Component {
        id: missingPage
        MissingPage {
            scale_: root.scale_
            tile: root.tile
            onClosed: root.page = ""
            onEntryActivated: function(entry) { root.openCatalogueEntry(entry) }
        }
    }

    Component {
        id: emulatorsPage
        EmulatorsPage {
            scale_: root.scale_
            startAt: root.openEmulator
            onClosed: root.page = ""
        }
    }

    ScrollHint {
        flick: home
        scale_: root.scale_
        z: 5
    }

    // ── grid ─────────────────────────────────────────────────────────
    GameGrid {
        id: grid
        anchors.top: consoleHeader.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: dock.top
        anchors.bottomMargin: 4 * root.scale_
        scale_: root.scale_
        model: shownGames
        covers: coverStore
        sideMargin: T.metric.pad * root.scale_
        tile: root.tile
        rows: root.coverRows
        visible: !root.inDetail && !root.onHome && !root.pageOpen
        focus: true
        z: 3

        onLaunchRequested: function(game) { root.launch(game) }
        onDetailsRequested: function(game) { root.openDetail(game) }
        onHovered: function(game) { root.hoverGame = game }
    }

    // ── bottom dock ──────────────────────────────────────────────────
    // The reference's category dock, reinterpreted as desktop actions.
    Item {
        id: dock
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        width: parent.width
        // Was a 62px bar carrying a pill of seven buttons across the
        // middle. The buttons have moved to the two corners, so this is
        // now only as tall as a line of hint text — and the grid above
        // gets the difference, which is what was clipping the last row
        // of covers.
        height: 34 * root.scale_
        visible: !root.inDetail && !root.pageOpen
        z: 5

        // Pointer hints, where the handheld shows button prompts. Every
        // action the dock used to offer has a key or a click; the two
        // hint lines are merged into one so the right corner is free.
        Text {
            anchors.verticalCenter: parent.verticalCenter
            anchors.left: parent.left
            anchors.leftMargin: T.metric.pad * root.scale_
            anchors.right: dockTools.left
            anchors.rightMargin: T.metric.pad * root.scale_
            textFormat: Text.PlainText
            elide: Text.ElideRight
            // With a pad plugged in the keyboard hints are the wrong
            // advice, so the line says what the buttons do instead.
            // It is also the only way to tell the pad was seen at all.
            text: {
                if (api.pad.connected) {
                    return "✦  " + api.pad.name + "   ·   "
                         + "D-pad moves  ·  A opens  ·  B backs out  ·  "
                         + "X favourites  ·  Y filters  ·  LB/RB switch tabs"
                }
                var bits = ["Click opens", "Right-click plays", "/ searches",
                            "F favourites", "T filters", "+/− cover size", "Q/E switch tabs"]
                return bits.join("  ·  ")
            }
            font.family: T.font.ui
            font.pixelSize: 9 * root.scale_
            color: T.color.textDim
        }

        Row {
            id: dockTools
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: refreshButton.left
            anchors.rightMargin: 10 * root.scale_
            spacing: 14 * root.scale_

            Text {
                anchors.verticalCenter: parent.verticalCenter
                visible: root.canFetchCovers && (api.portraits.busy || !api.portraits.hasKey)
                text: visible && api.portraits.busy
                      ? "Finding covers  " + Math.round(api.portraits.progress * 100) + "%"
                      : "Find portrait covers"
                font.family: T.font.ui
                font.features: T.tabular
                font.pixelSize: T.size.small * root.scale_
                color: portraitMouse.containsMouse ? T.color.text : T.color.textMid
                MouseArea {
                    id: portraitMouse
                    anchors.fill: parent
                    anchors.margins: -6 * root.scale_
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.openPortraits()
                }
            }
        }

        // ── refresh, bottom right ────────────────────────────────────
        Rectangle {
            id: refreshButton
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            anchors.rightMargin: T.metric.pad * root.scale_
            width: refreshRow.width + 20 * root.scale_
            height: 26 * root.scale_
            radius: 13 * root.scale_
            color: refreshMouse.containsMouse ? T.color.glassPress : T.color.glassSoft
            border.width: 1
            border.color: refreshMouse.containsMouse ? T.color.stroke : "transparent"
            Behavior on color { ColorAnimation { duration: T.anim.fast } }

            Row {
                id: refreshRow
                anchors.centerIn: parent
                spacing: 6 * root.scale_
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: "\u27f3"
                    font.family: T.font.ui
                    font.pixelSize: T.size.small * root.scale_
                    color: "#86d7c4"
                }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: api.refreshing ? "Refreshing…" : "Refresh library"
                    font.family: T.font.ui
                    font.pixelSize: T.size.small * root.scale_
                    color: T.color.textMid
                }
            }

            MouseArea {
                id: refreshMouse
                anchors.fill: parent
                hoverEnabled: true
                enabled: !api.refreshing
                cursorShape: Qt.PointingHandCursor
                onClicked: {
                    api.refreshLibrary()
                }
            }
        }
    }

    MouseArea {
        anchors.fill: parent
        visible: root.picker !== "" || root.filtersOpen
        z: 14
        acceptedButtons: Qt.AllButtons
        onPressed: {
            root.picker = ""
            root.filtersOpen = false
        }
        onWheel: function(wheel) { wheel.accepted = true }
    }

    // ── filter sheet ─────────────────────────────────────────────────
    FilterPanel {
        id: filterPanel
        anchors.top: consoleHeader.bottom
        anchors.right: parent.right
        anchors.rightMargin: T.metric.pad * root.scale_
        anchors.topMargin: 4 * root.scale_
        width: Math.min(420 * root.scale_, parent.width * 0.4)
        height: Math.min(implicitContentHeight, parent.height * 0.62)
        property real implicitContentHeight: 430 * root.scale_
        scale_: root.scale_
        source: shownGames
        consoles: root.consoles
        platform: root.openConsole ? root.openConsole.shortName : ""
        visible: root.filtersOpen && !root.inDetail
        focus: visible
        z: 15

        onClosed: root.filtersOpen = false
        onChanged: grid.restart()
        onPlatformPicked: function(shortName) {
            if (shortName !== "")
                root.open("console:" + shortName)
            else if (!root.onHome)
                root.open("games")
        }
    }

    // ── toast ────────────────────────────────────────────────────────
    Rectangle {
        id: toast
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: dock.top
        anchors.bottomMargin: 14 * root.scale_
        width: Math.min(root.width - 24 * root.scale_, toastText.implicitWidth + 30 * root.scale_)
        height: toastText.height + 18 * root.scale_
        radius: 17 * root.scale_
        color: T.color.glass
        border.width: 1
        border.color: T.color.stroke
        opacity: 0
        visible: opacity > 0.01
        z: 20

        property alias text: toastText.text
        function show(msg) {
            toastText.text = msg
            opacity = 1
            hideTimer.restart()
        }

        Text {
            id: toastText
            anchors.centerIn: parent
            width: parent.width - 30 * root.scale_
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            horizontalAlignment: Text.AlignHCenter
            font.family: T.font.ui
            font.pixelSize: T.size.small * root.scale_
            color: T.color.text
        }

        Behavior on opacity {
            NumberAnimation { duration: T.anim.normal }
        }
        Timer {
            id: hideTimer
            interval: 2600
            onTriggered: toast.opacity = 0
        }
    }

    // ── detail page ──────────────────────────────────────────────────
    GameDetail {
        id: detail
        anchors.fill: parent
        scale_: root.scale_
        game: root.detailGame
        covers: coverStore
        visible: root.inDetail
        focus: root.inDetail
        z: 10

        onClosed: root.closeDetail()
        onLaunchRequested: function(game) { root.launch(game) }
    }

    // ── what a game needs before it can start ────────────────────────
    EmulatorPrompt {
        id: emulatorPrompt
        anchors.fill: parent
        scale_: root.scale_
        visible: false
        z: 18

        onClosed: root.closePrompt()
        onLaunchRequested: function(game, anyway) {
            root.closePrompt()
            if (anyway)
                api.launchAnyway(game)
            else
                root.launch(game)
        }
        onEmulatorsRequested: function(id) {
            emulatorPrompt.visible = false
            root.detailGame = null
            root.openEmulators(id)
        }
    }

    // ── portrait covers ──────────────────────────────────────────────
    PortraitPrompt {
        id: portraitPrompt
        anchors.fill: parent
        scale_: root.scale_
        portraits: root.canFetchCovers ? api.portraits : null
        visible: false
        z: 18
        onClosed: root.closePrompt()
    }

    // ── actions ──────────────────────────────────────────────────────
    readonly property bool canFetchCovers: !!api.portraits
    function openPortraits() { portraitPrompt.open() }

    function launch(game) {
        if (game)
            game.launch()
    }

    function openEmulators(id) {
        openEmulator = id
        page = "emulators"
        if (collectionPage.item)
            collectionPage.item.forceActiveFocus()
    }

    function closePrompt() {
        emulatorPrompt.visible = false
        portraitPrompt.visible = false
        if (inDetail)
            detail.forceActiveFocus()
        else if (pageOpen && collectionPage.item)
            collectionPage.item.forceActiveFocus()
        else if (filtersOpen)
            filterPanel.forceActiveFocus()
        else
            focusShelf()
    }

    function openDetail(game) {
        if (!game)
            return
        detailGame = game
        detail.forceActiveFocus()
    }

    function closeDetail() {
        grid.select(detailGame)
        detailGame = null
        if (pageOpen && collectionPage.item)
            collectionPage.item.forceActiveFocus()
        else
            focusShelf()
    }


    // ── global keys ──────────────────────────────────────────────────
    Keys.onPressed: function(event) {
        if (root.inDetail || root.pageOpen || search.active)
            return

        if (picker && api.keys.isCancel(event)) {
            event.accepted = true
            picker = ""
            return
        }
        if ((picker || filtersOpen) && (api.keys.isPrevPage(event) || api.keys.isNextPage(event))) {
            event.accepted = true
            const menus = ["games", "consoles", "settings"]
            const index = Math.max(0, menus.indexOf(picker))
            togglePicker(menus[(index + (api.keys.isNextPage(event) ? 1 : 2)) % 3])
            return
        }
        if (event.key === Qt.Key_Comma && !event.isAutoRepeat) {
            event.accepted = true
            togglePicker("settings")
            return
        }
        if (event.key === Qt.Key_F5 && !event.isAutoRepeat) {
            event.accepted = true
            api.refreshLibrary()
            return
        }

        if (event.key === Qt.Key_Plus || event.key === Qt.Key_Equal || event.key === Qt.Key_Minus) {
            event.accepted = true
            root.setCoverSize(root.coverSize + (event.key === Qt.Key_Minus ? -1 : 1))
            return
        }

        if (event.key === Qt.Key_Slash && !event.isAutoRepeat) {
            event.accepted = true
            root.picker = ""
            root.filtersOpen = false
            search.take()
            return
        }
        if (event.key === Qt.Key_S && !event.isAutoRepeat) {
            event.accepted = true
            root.sortMode = Sort.next(root.sortMode)
            root.sortAscending = Sort.defaultAscending(root.sortMode)
            root.persist()
            return
        }
        if (api.keys.isFilters(event) && !event.isAutoRepeat) {
            event.accepted = true
            if (filtersOpen || picker) {
                filtersOpen = false
                picker = ""
            } else {
                togglePicker("games")
            }
            return
        }
        // Favourite had no shortcut while the dock carried a button for
        // it. It does now, since the button is gone.
        if (grid.activeFocus && event.key === Qt.Key_F && !event.isAutoRepeat) {
            event.accepted = true
            var fg = grid.currentGame()
            if (fg) fg.favorite = !fg.favorite
            return
        }
        if (api.keys.isCancel(event) && !event.isAutoRepeat) {
            event.accepted = true
            if (root.filtersOpen)
                root.filtersOpen = false
            else if (search.text.length > 0)
                search.clear()
            return
        }
        if (api.keys.isPrevPage(event) || api.keys.isNextPage(event)) {
            event.accepted = true
            const home = api.keys.isPrevPage(event)
            if (home !== root.onHome) {
                root.open(home ? "home" : "games")
                root.focusShelf()
            }
            return
        }
    }

    Connections {
        target: shownGames
        function onCountChanged() {
            if (grid.currentIndex >= shownGames.count)
                grid.currentIndex = Math.max(0, shownGames.count - 1)
        }
    }
}

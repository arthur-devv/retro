.pragma library

// ── Retro ─────────────────────────────────────────────────────────
// Keep the canvas independent of the artwork, including on hover.
var color = {
    ground:       "#18212d",
    groundDeep:   "#0d141e",
    surface:      "#131a24",
    surfaceUp:    "#2b3e53",
    surfacePress: "#364e68",

    glass:      "#131a24",
    glassSoft:  "#0f1721",
    glassLift:  "#2b3e53",
    glassPress: "#364e68",

    stroke:     "#334356",
    strokeSoft: "#273648",
    line:       "#334356",
    lineSoft:   "#273648",

    text:       "#edf3fa",
    textMid:    "#bdcbdb",
    textDim:    "#99acc1",

    // One accent, unchanged — the desktop's own blue.
    accent:     "#83b5ff",
    accentDeep: "#4a86e0",
    accentGlow: "#8C82B5FF",

    // Play, and Cancel while the game is open. Each runs left to right.
    play:       ["#45b52c", "#159a4c"],
    cancel:     ["#3a97ee", "#2459d2"],

    gold:       "#f0c468",
    good:       "#6fcf97",
    purple:     "#b48cf2",
    bad:        "#e88a82",   // something failed and needs a look
    shadow:     "#000000",

    bgDeep:     "#0d141e"
}

var font = {
    ui:   "Inter",
    // Inter's optical size for large text: tighter spacing and smaller
    // apertures, which is what keeps a 34px heading from looking like
    // body text that was scaled up.
    display: "Inter Display",
    // Kept for what is genuinely machine text — a filesystem path in
    // the cover picker. It used to set every number on screen as well,
    // and a counter rail of slashed zeroes at 8px reads as a terminal
    // someone left open, not as part of the shelf.
    mono: "JetBrains Mono"
}

// Numerals that line up in a column.
//
// Inter's default figures are proportional: a 1 is narrower than a 0,
// so a stack of counts down the rail sits on a ragged right edge and
// jitters as the numbers change. `tnum` is the OpenType feature that
// puts every digit on the same advance width. Pass it to font.features
// on anything whose numbers are read as a column or a table — counts,
// years, durations — and leave it off running prose, where proportional
// figures are the better read.
var tabular = { "tnum": 1 }

// Authored at 1080p; scales linearly. 1440p lands on 1.333.
function scaleFor(screenHeight) {
    if (!screenHeight || screenHeight <= 0)
        return 1.0
    return Math.max(0.8, Math.min(2.0, screenHeight / 1080.0))
}

var size = {
    // 10px was a mono size, and mono carries its own width. Inter at
    // the same nominal size reads smaller, so the floor moves up: this
    // is a label you are meant to read at a glance from a metre away,
    // not a footnote.
    micro:  11,
    small:  12,
    body:   13,
    medium: 15,
    large:  19,
    title:  24,
    hero:   34,
    // The game page's masthead, for a game with no wordmark to show.
    display: 46
}

var metric = {
    topbarH:     64,
    dockH:       62,
    pad:         18,
    // Room between covers.
    gap:         18,
    pillH:       38,
    pillRadius:  19,
    panelRadius: 18,

    // Every cover is 2:3. Height over width, and the corner as a share of
    // the width: Thumbnails.h draws covers with the same one.
    posterRatio:  1.5,
    posterCorner: 0.045,
    cardRadius:  14,
    radius:      12,
    topbarHeight: 64
}

// Cover size, as the number of whole rows the library shows.
var coverRows = [6, 5, 4, 3, 2]
var coverSizeNames = ["Smallest", "Small", "Medium", "Large", "Largest"]
var coverSizeDefault = 2

// How many covers share a row, and how wide that makes each one. They
// shrink a little so that the row is always full, and never grow, so that
// the rows still fit.
function columnsFor(width, tile, gap) {
    return Math.max(1, Math.ceil((width + gap) / (tile + gap) - 0.001))
}
function tileFor(width, tile, gap) {
    return Math.max(1, Math.floor((width + gap) / columnsFor(width, tile, gap)) - gap)
}

var anim = {
    fast:   130,
    normal: 200,
    slow:   320
}

// ── formatting ───────────────────────────────────────────────────────

function playTime(seconds) {
    if (!seconds || seconds <= 0)
        return ""
    if (seconds < 60)
        return seconds + "s"
    var mins = Math.round(seconds / 60)
    if (mins < 60)
        return mins + " min"
    var hours = Math.floor(mins / 60)
    var rem = mins % 60
    return rem > 0 ? (hours + " h " + rem + " min") : (hours + " h")
}

function lastPlayed(date) {
    if (!date || isNaN(date.getTime()) || date.getFullYear() < 1980)
        return ""
    var days = Math.floor((new Date() - date) / 86400000)
    if (days <= 0) return "Today"
    if (days === 1) return "Yesterday"
    if (days < 30) return days + " days ago"
    return date.toLocaleDateString(Qt.locale(), "d MMM yyyy")
}

function releaseDate(game) {
    if (!game)
        return ""
    var d = game.release
    if (d && !isNaN(d.getTime()) && d.getFullYear() > 1900) {
        if (game.releaseMonth > 0 && game.releaseDay > 0)
            return d.toLocaleDateString(Qt.locale(), "d MMMM yyyy")
        if (game.releaseMonth > 0)
            return d.toLocaleDateString(Qt.locale(), "MMMM yyyy")
    }
    if (game.releaseYear > 0)
        return String(game.releaseYear)
    return ""
}

function plural(n, one, many) {
    return n + " " + (n === 1 ? one : many)
}

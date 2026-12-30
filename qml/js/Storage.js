.pragma library

// How the storage pages write sizes, places and times.

function size(bytes) {
    const units = ["bytes", "KB", "MB", "GB", "TB"]
    let n = bytes || 0, i = 0
    while (n >= 1000 && i < units.length - 1) {
        n /= 1000
        i++
    }
    return (i === 0 || n >= 100 ? Math.round(n) : n.toFixed(1)) + " " + units[i]
}

function count(n, one, many) {
    return n.toLocaleString(Qt.locale("en_GB"), "f", 0) + " " + (n === 1 ? one : many)
}

function place(path, home) {
    path = String(path || "")
    return home && (path === home || path.indexOf(home + "/") === 0) ? "~" + path.substring(home.length) : path
}

function when(seconds) {
    return new Date(seconds * 1000).toLocaleString(Qt.locale(), "d MMM yyyy, HH:mm")
}

// A folder picked in the interface, as a path.
function localPath(url) {
    return decodeURIComponent(String(url).replace(/^file:\/\//, ""))
}

// "a, b, c and 4 more"
function some(list, most) {
    return list.length <= most ? list.join("\n")
         : list.slice(0, most).join("\n") + "\nand " + (list.length - most) + " more"
}

function stateText(state) {
    return state === "missing" ? "Not created yet" : state === "offline" ? "Not connected"
         : state === "readOnly" ? "Read only" : state === "notAFolder" ? "Not a folder" : ""
}

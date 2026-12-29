.pragma library

// What is left of the old filter library.
//
// Genre splitting, decade bucketing, franchise lookup and completion
// state all moved into the C++ model, which is the only place that
// needs them now — the panel asks the model for its own vocabulary
// instead of recomputing it over every game on every change.

// In the order you go through them. The library sorts them differently;
// see Game::statuses(). "completed" is the name in saved progress.
var COMPLETION_LABELS = {
    "unplayed":  "Not started",
    "playing":   "Playing",
    "beaten":    "Beaten",
    "completed": "Mastered"
}
var COMPLETION_ORDER = ["unplayed", "playing", "beaten", "completed"]

var FAVOURITE_OPTIONS = [
    {key: "favourites", label: "★ Favourites"},
    {key: "notFavourites", label: "☆ Not favourites"}
]

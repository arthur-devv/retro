.pragma library

// What is left of the old filter library.
//
// Genre splitting, decade bucketing, franchise lookup and completion
// state all moved into the C++ model, which is the only place that
// needs them now — the panel asks the model for its own vocabulary
// instead of recomputing it over every game on every change.

// The order the library sorts them in; see Game::statuses().
var COMPLETION_LABELS = {
    "playing":   "Playing",
    "unplayed":  "Not started",
    "beaten":    "Beaten",
    "completed": "Completed"
}
var COMPLETION_ORDER = ["playing", "unplayed", "beaten", "completed"]

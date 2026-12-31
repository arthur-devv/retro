//! Keyboard shortcuts of your own, from the `keys.json` of the Qt application.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use crate::state_file::read_limited;

/// What can be bound, and the keys that do it unless you say otherwise. The
/// first is the one the interface knows the action by. Earlier actions win a
/// key that is bound twice.
const ACTIONS: &[(&str, &[&str])] = &[
    ("accept", &["Enter"]),
    ("cancel", &["Escape", "Backspace"]),
    ("details", &["i"]),
    ("filters", &["t"]),
    ("prevPage", &["q"]),
    ("nextPage", &["e"]),
    ("pageUp", &["PageUp"]),
    ("pageDown", &["PageDown"]),
];

/// What a browser calls the key with this Qt code.
fn browser_name(code: u32) -> Option<String> {
    const NAMED: &[(u32, &str)] = &[
        (0x00, "Escape"),
        (0x01, "Tab"),
        (0x03, "Backspace"),
        (0x04, "Enter"),
        (0x05, "Enter"),
        (0x06, "Insert"),
        (0x07, "Delete"),
        (0x08, "Pause"),
        (0x10, "Home"),
        (0x11, "End"),
        (0x12, "ArrowLeft"),
        (0x13, "ArrowUp"),
        (0x14, "ArrowRight"),
        (0x15, "ArrowDown"),
        (0x16, "PageUp"),
        (0x17, "PageDown"),
        (0x20, "Shift"),
        (0x21, "Control"),
        (0x22, "Meta"),
        (0x23, "Alt"),
        (0x55, "ContextMenu"),
        (0x61, "BrowserBack"),
    ];
    match code.checked_sub(0x0100_0000) {
        None => {
            let letter = char::from_u32(code).filter(|c| *c >= ' ')?;
            Some(letter.to_lowercase().collect())
        }
        Some(n @ 0x30..=0x47) => Some(format!("F{}", n - 0x2f)),
        Some(n) => {
            let found = NAMED.iter().find(|(code, _)| *code == n);
            found.map(|(_, name)| name.to_string())
        }
    }
}

/// Which key the interface should hear for the one that was pressed. Keys that
/// are not in it mean themselves. An empty name is a key that lost its action.
pub fn key_map(file: &Path) -> BTreeMap<String, String> {
    let bytes = read_limited(file, 64 * 1024).unwrap_or_default();
    let Ok(Value::Object(custom)) = serde_json::from_slice(&bytes) else {
        return BTreeMap::new();
    };
    let mut map = BTreeMap::new();
    let mut lost = BTreeSet::<&str>::new();
    for (action, defaults) in ACTIONS {
        let codes = custom.get(*action).and_then(Value::as_array);
        let bound: BTreeSet<String> = codes
            .into_iter()
            .flatten()
            .filter_map(|v| browser_name(u32::try_from(v.as_i64()?).ok()?))
            .collect();
        if bound.is_empty() {
            for key in *defaults {
                map.entry(key.to_string()).or_insert(key.to_string());
            }
            continue;
        }
        for key in &bound {
            let same = defaults.contains(&key.as_str());
            let meaning = if same { key } else { defaults[0] };
            map.entry(key.clone()).or_insert(meaning.into());
        }
        lost.extend(defaults.iter().copied().filter(|k| !bound.contains(*k)));
    }
    for key in lost {
        map.entry(key.to_string()).or_default();
    }
    map.retain(|key, meaning| key != meaning);
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(json: &str) -> Vec<(String, String)> {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("keys.json");
        std::fs::write(&file, json).unwrap();
        key_map(&file).into_iter().collect()
    }
    fn pair(key: &str, meaning: &str) -> (String, String) {
        (key.into(), meaning.into())
    }

    #[test]
    fn nothing_changes_without_a_usable_file() {
        assert!(key_map(Path::new("/nowhere/keys.json")).is_empty());
        for text in [
            "oops",
            "[]",
            "{}",
            r#"{"accept":[],"jump":[65],"cancel":["x",-1,0]}"#,
        ] {
            assert_eq!(map(text), [], "{text}");
        }
    }

    #[test]
    fn a_binding_replaces_the_default() {
        // Space accepts, Return no longer does.
        assert_eq!(
            map(r#"{"accept":[32]}"#),
            [pair(" ", "Enter"), pair("Enter", "")]
        );
        // Escape stays; Backspace and F1 change.
        assert_eq!(
            map(r#"{"cancel":[16777216,16777264]}"#),
            [pair("Backspace", ""), pair("F1", "Escape")]
        );
    }

    #[test]
    fn a_default_can_move_to_another_action() {
        assert_eq!(
            map(r#"{"filters":[81],"prevPage":[84]}"#),
            [pair("q", "t"), pair("t", "q")]
        );
    }
}
// timing
// timing 2

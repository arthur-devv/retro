//! Default controls for melonDS, which starts with none. Anything already
//! assigned is left as it is.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::host::Host;
use super::installation::{Installation, resolve};
use super::registry::{Emulator, Source};
use crate::state_file::{read_limited, write_atomic};

type Buttons = HashMap<&'static str, i32>;

const NAMES: [&str; 12] = [
    "A", "B", "X", "Y", "L", "R", "Start", "Select", "Up", "Down", "Left", "Right",
];
/// Qt key codes, which is what melonDS stores.
const KEYBOARD: [i32; 12] = [
    0x58,
    0x5a,
    0x53,
    0x41,
    0x51,
    0x57,
    0x0100_0004,
    0x0100_0003,
    0x0100_0013,
    0x0100_0015,
    0x0100_0012,
    0x0100_0014,
];
/// melonDS packs a button or hat in the low half of a number and an axis in
/// the high half, and accepts either.
const NO_BUTTON: i32 = 0xFFFF;

/// One input of an SDL mapping, such as b3, h0.4, a1, -a1 or a1~. A whole
/// axis stands for the half of it that `negative` names.
fn input_code(input: &str, negative: bool) -> Option<i32> {
    static INPUT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:b([0-9]{1,2})|h([0-9])\.([1248])|([+-]?)a([0-9])(~?))$").unwrap()
    });
    let found = INPUT.captures(input)?;
    let number = |i| found.get(i).and_then(|m| m.as_str().parse::<i32>().ok());
    if let Some(button) = number(1) {
        return Some(button);
    }
    if let (Some(hat), Some(way)) = (number(2), number(3)) {
        return Some(0x100 | (hat << 4) | way);
    }
    let negative = match &found[4] {
        "" => negative != (&found[6] == "~"),
        sign => sign == "-",
    };
    Some(0x10000 | (i32::from(negative) << 20) | (number(5)? << 24) | NO_BUTTON)
}

/// Controllers the old SDL in the official release reads itself, without the
/// kernel's driver: Switch Pro, DualShock 4 and DualSense.
fn read_by_bundled_sdl(guid: &str) -> bool {
    let word = |at: usize| format!("{}{}", &guid[at + 2..at + 4], &guid[at..at + 2]);
    [
        "057e:2009",
        "054c:05c4",
        "054c:09cc",
        "054c:0ba0",
        "054c:0ce6",
    ]
    .contains(&format!("{}:{}", word(8), word(16)).as_str())
}

fn buttons(mapping: &str, source: Source) -> Buttons {
    let mut fields = mapping.split(',');
    let guid = fields.next().unwrap_or_default().to_lowercase();
    if guid.len() != 32 || !guid.is_ascii() {
        return Buttons::new();
    }
    let mut inputs: HashMap<&str, &str> =
        fields.skip(1).filter_map(|f| f.split_once(':')).collect();
    // SDL marks the controllers it reads itself with an "h". Newer versions
    // number those buttons differently from the one melonDS ships.
    if source == Source::Upstream && &guid[28..30] == "68" {
        if !read_by_bundled_sdl(&guid) {
            return Buttons::new();
        }
        inputs = HashMap::from([
            ("a", "b0"),
            ("b", "b1"),
            ("x", "b2"),
            ("y", "b3"),
            ("back", "b4"),
            ("start", "b6"),
            ("leftshoulder", "b9"),
            ("rightshoulder", "b10"),
            ("dpup", "b11"),
            ("dpdown", "b12"),
            ("dpleft", "b13"),
            ("dpright", "b14"),
            ("leftx", "a0"),
            ("lefty", "a1"),
        ]);
    }
    let code = |name: &str, negative| inputs.get(name).and_then(|i| input_code(i, negative));

    let mut result = Buttons::new();
    let plain = [
        "a",
        "b",
        "x",
        "y",
        "leftshoulder",
        "rightshoulder",
        "start",
        "back",
    ];
    result.extend(
        NAMES
            .into_iter()
            .zip(plain)
            .filter_map(|(ds, sdl)| Some((ds, code(sdl, false)?))),
    );
    // The d-pad and the left stick both steer, where one number has room.
    for (ds, pad, stick, negative) in [
        ("Up", "dpup", "lefty", true),
        ("Down", "dpdown", "lefty", false),
        ("Left", "dpleft", "leftx", true),
        ("Right", "dpright", "leftx", false),
    ] {
        let both = match (code(pad, negative), code(stick, negative)) {
            (Some(p), Some(s)) if p & 0x10000 == 0 && s & 0x10000 != 0 => {
                Some(p | (s & !NO_BUTTON))
            }
            (p, s) => p.or(s),
        };
        result.extend(both.map(|c| (ds, c)));
    }
    result
}

/// Add defaults to one section, unless it assigns something already.
fn fill(lines: &mut Vec<String>, section: &str, defaults: &Buttons) {
    if defaults.is_empty() {
        return;
    }
    let header = format!("[{section}]");
    let mut unset = HashMap::new();
    let start = match lines.iter().position(|l| l.trim() == header) {
        Some(start) => {
            for (i, line) in lines.iter().enumerate().skip(start + 1) {
                if line.trim().starts_with('[') {
                    break;
                }
                let Some((key, value)) = line.split_once('=') else {
                    continue;
                };
                if !NAMES.contains(&key.trim()) {
                    continue;
                }
                if value.trim() != "-1" {
                    return;
                }
                unset.insert(key.trim().to_owned(), i);
            }
            start
        }
        None => {
            while lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.pop();
            }
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.extend([header, String::new()]);
            lines.len() - 2
        }
    };
    let mut added = Vec::new();
    for name in NAMES {
        let Some(code) = defaults.get(name) else {
            continue;
        };
        let line = format!("{name} = {code}");
        match unset.get(name) {
            Some(&i) => lines[i] = line,
            None => added.push(line),
        }
    }
    lines.splice(start + 1..start + 1, added);
}

fn with_controls(settings: &str, joystick: &Buttons) -> String {
    // melonDS always writes plain [Instance0.…] sections. Anything else was
    // written by hand, and is not for Rift to edit.
    static UNUSUAL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^\s*Instance0\s*[.=]").unwrap());
    if UNUSUAL.is_match(settings) {
        return settings.into();
    }
    let before: Vec<String> = settings.split('\n').map(str::to_owned).collect();
    let mut lines = before.clone();
    fill(
        &mut lines,
        "Instance0.Keyboard",
        &NAMES.into_iter().zip(KEYBOARD).collect(),
    );
    fill(&mut lines, "Instance0.Joystick", joystick);
    if lines == before {
        return settings.into();
    }
    // melonDS crashes when it saves if the file only implied the parent.
    if !lines.iter().any(|l| l.trim() == "[Instance0]")
        && let Some(child) = lines
            .iter()
            .position(|l| l.trim().starts_with("[Instance0."))
    {
        lines.splice(child..child, ["[Instance0]".into(), String::new()]);
    }
    lines.join("\n")
}

/// The game can still be played with a mouse, so a failure is only logged.
pub fn prepare(emulator: &Emulator, installation: &Installation, mapping: &str, host: &Host) {
    let Some(path) = emulator
        .controllers
        .first()
        .and_then(|l| resolve(l, installation, host))
    else {
        return;
    };
    let folder = path.parent().unwrap_or(Path::new("/"));
    let settings = if fs::symlink_metadata(&path).is_ok() {
        match read_limited(&path, 1024 * 1024)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
        {
            Some(text) if path.is_file() => text,
            _ => return,
        }
    } else if folder.join("melonDS.ini").exists() {
        // An older version's settings are imported only into none.
        return;
    } else {
        String::new()
    };
    let filled = with_controls(&settings, &buttons(mapping, installation.source));
    if filled == settings {
        return;
    }
    // Write through a link rather than replacing it.
    let target = path.canonicalize().unwrap_or_else(|_| path.clone());
    let saved =
        fs::create_dir_all(folder).and_then(|()| write_atomic(&target, filled.as_bytes(), 0o644));
    if let Err(e) = saved {
        log::warn!("melonDS: could not save default controls: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XBOX: &str = "030000005e0400008e02000014010000,Xbox 360,a:b0,b:b1,x:b2,y:b3,leftshoulder:b4,\
                        rightshoulder:b5,start:b7,back:b6,dpup:h0.1,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,leftx:a0,lefty:a1,";

    #[test]
    fn maps_a_controller() {
        let map = buttons(XBOX, Source::Upstream);
        assert_eq!((map["A"], map["Start"]), (0, 7));
        assert_eq!(map["Up"], 0x101 | 0x10000 | 1 << 20 | 1 << 24);
        assert_eq!(map["Right"], 0x102 | 0x10000);
        assert!(buttons("", Source::System).is_empty());
    }

    #[test]
    fn fills_only_what_is_unset() {
        let map = buttons(XBOX, Source::Upstream);
        let fresh = with_controls("", &map);
        assert!(
            fresh.starts_with("[Instance0]\n\n[Instance0.Keyboard]\nA = 88\n"),
            "{fresh}"
        );
        assert_eq!(with_controls(&fresh, &map), fresh, "stable");
        let chosen = "[Instance0]\n\n[Instance0.Keyboard]\nA = 1\n\n[Instance0.Joystick]\nA = 3\n";
        assert_eq!(with_controls(chosen, &map), chosen);
        let manual = "Instance0.Keyboard.A = 4\n";
        assert_eq!(with_controls(manual, &map), manual);
    }
}

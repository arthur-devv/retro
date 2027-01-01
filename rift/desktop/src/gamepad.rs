//! Turns a controller into the keys the interface already understands.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, Instant};

use rift_core::engine::ControllerFamily;
use rift_core::state_file::{read_limited, write_atomic};
use sdl2::GameControllerSubsystem;
use sdl2::controller::{Axis, Button, GameController};
use sdl2::event::Event;
use serde_json::{Map, Value};

/// How long a button is held before it repeats, and how fast it goes then.
/// Each repeat takes `step` off the interval, down to `floor`.
struct Cadence {
    delay: u64,
    start: u64,
    floor: u64,
    step: u64,
}
const MOVE: Cadence = Cadence {
    delay: 380,
    start: 150,
    floor: 90,
    step: 10,
};
/// Changing a whole view at the speed of the cursor would overshoot.
const PAGE: Cadence = Cadence {
    delay: 420,
    start: 260,
    floor: 120,
    step: 18,
};

/// A stick is pushed past the first and let go inside the second, so
/// resting near the edge does not chatter.
const STICK_PRESS: i16 = 18000;
const RELEASE: i16 = 11000;
const TRIGGER_PRESS: i16 = 16000;

/// Names in pad.json, and what a browser calls the same keys.
const KEYS: &[(&str, &str)] = &[
    ("up", "ArrowUp"),
    ("down", "ArrowDown"),
    ("left", "ArrowLeft"),
    ("right", "ArrowRight"),
    ("return", "Enter"),
    ("escape", "Escape"),
    ("backspace", "Backspace"),
    ("pageup", "PageUp"),
    ("pagedown", "PageDown"),
    ("home", "Home"),
    ("end", "End"),
    ("space", " "),
    ("slash", "/"),
    ("tab", "Tab"),
];

const DEFAULTS: &[(&str, &str)] = &[
    ("a", "return"),
    ("b", "escape"),
    ("back", "escape"),
    ("dpdown", "down"),
    ("dpleft", "left"),
    ("dpright", "right"),
    ("dpup", "up"),
    ("guide", "escape"),
    ("leftshoulder", "q"),
    ("leftstick", "s"),
    ("lefttrigger", "pageup"),
    ("leftx+", "right"),
    ("leftx-", "left"),
    ("lefty+", "down"),
    ("lefty-", "up"),
    ("rightshoulder", "e"),
    ("rightstick", "h"),
    ("righttrigger", "pagedown"),
    ("righty+", "pagedown"),
    ("righty-", "pageup"),
    ("start", "return"),
    ("x", "f"),
    ("y", "t"),
];

fn key(name: &str) -> Option<String> {
    let name = name.trim().to_lowercase();
    let name = match name.as_str() {
        "esc" => "escape",
        "enter" => "return",
        "pgup" => "pageup",
        "pgdn" | "pgdown" => "pagedown",
        other => other,
    };
    if let Some((_, key)) = KEYS.iter().find(|(n, _)| *n == name) {
        return Some(key.to_string());
    }
    let mut letters = name.chars();
    letters
        .next()
        .filter(|c| c.is_alphanumeric() && letters.next().is_none())
        .map(String::from)
}

pub type Buttons = HashMap<String, String>;

/// Read the button map, or write the defaults out once so that there is
/// something to edit.
pub fn load(path: &Path) -> Buttons {
    let mut buttons: Buttons = DEFAULTS
        .iter()
        .map(|(b, k)| (b.to_string(), key(k).unwrap()))
        .collect();
    let bytes = match read_limited(path, 64 * 1024) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound && fs::symlink_metadata(path).is_err() => {
            let names: Map<String, Value> = DEFAULTS
                .iter()
                .map(|(b, k)| (b.to_string(), (*k).into()))
                .collect();
            let text = serde_json::to_vec_pretty(&names).expect("plain data");
            let saved = path
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| write_atomic(path, &text, 0o644));
            if let Err(e) = saved {
                log::warn!("could not write {}: {e}", path.display());
            }
            return buttons;
        }
        Err(e) => {
            log::warn!("cannot read {}: {e}", path.display());
            return buttons;
        }
    };
    let Ok(Value::Object(custom)) = serde_json::from_slice(&bytes) else {
        log::warn!("{} is not a button map; using the defaults", path.display());
        return buttons;
    };
    for (button, name) in custom {
        match name.as_str() {
            Some("") => {
                buttons.remove(&button);
            }
            Some(name) => match key(name) {
                Some(key) => {
                    buttons.insert(button, key);
                }
                None => log::warn!("{}: unknown key {name:?} for {button}", path.display()),
            },
            None => {}
        }
    }
    buttons
}

fn is_direction(key: &str) -> bool {
    key.starts_with("Arrow")
}

/// Holding favourite or accept does what tapping it does, once.
fn cadence(key: &str) -> Option<&'static Cadence> {
    match key {
        _ if is_direction(key) => Some(&MOVE),
        "PageUp" | "PageDown" | "q" | "e" => Some(&PAGE),
        _ => None,
    }
}

struct Hold {
    input: String,
    next: Instant,
    fired: u64,
}

/// Which keys are held, and what repeats when.
#[derive(Default)]
struct Repeater {
    holds: HashMap<String, Hold>,
}

impl Repeater {
    /// Whether this press reaches the interface now.
    fn change(&mut self, input: &str, key: &str, down: bool, now: Instant) -> bool {
        if !down {
            // Another button may hold the same key.
            if self.holds.get(key).is_some_and(|h| h.input == input) {
                self.holds.remove(key);
            }
            return false;
        }
        if let Some(cadence) = cadence(key) {
            if is_direction(key) {
                self.holds.retain(|k, _| !is_direction(k));
            }
            let next = now + Duration::from_millis(cadence.delay);
            self.holds.insert(
                key.into(),
                Hold {
                    input: input.into(),
                    next,
                    fired: 0,
                },
            );
        }
        true
    }

    fn due(&mut self, now: Instant) -> Vec<String> {
        let mut due = Vec::new();
        for (key, hold) in self.holds.iter_mut().filter(|(_, h)| now >= h.next) {
            let cadence = cadence(key).expect("only these are held");
            hold.fired += 1;
            let interval = cadence
                .start
                .saturating_sub(cadence.step * hold.fired)
                .max(cadence.floor);
            hold.next = now + Duration::from_millis(interval);
            due.push(key.clone());
        }
        due
    }
}

fn direction(axis: Axis, value: i16, was: i8) -> i8 {
    let trigger = matches!(axis, Axis::TriggerLeft | Axis::TriggerRight);
    if trigger {
        return i8::from(value > if was == 0 { TRIGGER_PRESS } else { RELEASE });
    }
    match value {
        _ if value > STICK_PRESS => 1,
        _ if value < -STICK_PRESS => -1,
        _ if value.saturating_abs() < RELEASE || i32::from(value) * i32::from(was) < 0 => 0,
        _ => was,
    }
}

fn axis_input(axis: Axis, direction: i8) -> String {
    let sign = if direction > 0 { "+" } else { "-" };
    match axis {
        Axis::LeftX => format!("leftx{sign}"),
        Axis::LeftY => format!("lefty{sign}"),
        Axis::RightX => format!("rightx{sign}"),
        Axis::RightY => format!("righty{sign}"),
        Axis::TriggerLeft => "lefttrigger".into(),
        Axis::TriggerRight => "righttrigger".into(),
    }
}

fn button_name(button: Button) -> Option<&'static str> {
    Some(match button {
        Button::A => "a",
        Button::B => "b",
        Button::X => "x",
        Button::Y => "y",
        Button::Back => "back",
        Button::Guide => "guide",
        Button::Start => "start",
        Button::LeftStick => "leftstick",
        Button::RightStick => "rightstick",
        Button::LeftShoulder => "leftshoulder",
        Button::RightShoulder => "rightshoulder",
        Button::DPadUp => "dpup",
        Button::DPadDown => "dpdown",
        Button::DPadLeft => "dpleft",
        Button::DPadRight => "dpright",
        _ => return None,
    })
}

pub enum Input {
    /// The controller's name, SDL mapping and family, or `None` when unplugged.
    Controller(Option<(String, String, ControllerFamily)>),
    /// A button and the key it stands for.
    Button(String, Option<String>),
    /// A key for the interface, repeats included.
    Key(String),
}

unsafe extern "C" {
    // As a number: SDL can know more types than the Rust list of them.
    fn SDL_GameControllerTypeForIndex(index: std::ffi::c_int) -> std::ffi::c_int;
}

fn family(kind: i32) -> ControllerFamily {
    match kind {
        3 | 4 | 7 => ControllerFamily::PlayStation,
        5 | 11..=13 => ControllerFamily::Nintendo,
        _ => ControllerFamily::Xbox,
    }
}

struct Pad {
    controller: GameController,
    family: ControllerFamily,
    axes: HashMap<u8, i8>,
}

fn open(system: &GameControllerSubsystem) -> Option<Pad> {
    let count = system.num_joysticks().unwrap_or(0);
    let (controller, kind) = (0..count)
        .filter(|&i| system.is_game_controller(i))
        .find_map(|i| {
            let controller = system.open(i).ok()?;
            // SAFETY: SDL runs, as `system` shows, and checks the index.
            Some((controller, unsafe {
                SDL_GameControllerTypeForIndex(i as i32)
            }))
        })?;
    Some(Pad {
        controller,
        family: family(kind),
        axes: HashMap::new(),
    })
}

/// Watch the first controller until the process ends. `active` says whether
/// the window is listening. SDL wants all of this on one thread.
pub fn watch(
    buttons: &Buttons,
    active: impl Fn() -> bool,
    mut emit: impl FnMut(Input),
) -> Result<(), String> {
    // SDL has no window here, and must leave SIGINT and SIGTERM alone.
    sdl2::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
    sdl2::hint::set("SDL_NO_SIGNAL_HANDLERS", "1");
    let sdl = sdl2::init()?;
    let system = sdl.game_controller()?;
    let mut pump = sdl.event_pump()?;
    let describe = |pad: &Option<Pad>| {
        Input::Controller(
            pad.as_ref()
                .map(|p| (p.controller.name(), p.controller.mapping(), p.family)),
        )
    };
    let mut pad = open(&system);
    emit(describe(&pad));
    let mut repeater = Repeater::default();

    loop {
        // An idle controller costs one wake-up a second; a held one repeats.
        let wait = if repeater.holds.is_empty() { 1000 } else { 8 };
        let first = pump.wait_event_timeout(wait);
        let events: Vec<_> = first.into_iter().chain(pump.poll_iter()).collect();
        let listening = active();
        if !listening {
            repeater.holds.clear();
        }
        if pad.as_ref().is_some_and(|p| !p.controller.attached())
            || (pad.is_none() && !events.is_empty())
        {
            let had = pad.take().is_some();
            repeater.holds.clear();
            pad = open(&system);
            if had || pad.is_some() {
                emit(describe(&pad));
            }
        }
        let Some(pad) = &mut pad else { continue };
        let which = pad.controller.instance_id();
        let mut changes = Vec::new();
        for event in events {
            match event {
                Event::ControllerButtonDown {
                    which: w, button, ..
                } if w == which => {
                    changes.extend(button_name(button).map(|b| (b.to_string(), true)));
                }
                Event::ControllerButtonUp {
                    which: w, button, ..
                } if w == which => {
                    changes.extend(button_name(button).map(|b| (b.to_string(), false)));
                }
                Event::ControllerAxisMotion {
                    which: w,
                    axis,
                    value,
                    ..
                } if w == which => {
                    let was = pad.axes.entry(axis as u8).or_default();
                    let now = direction(axis, value, *was);
                    if now != *was {
                        if *was != 0 {
                            changes.push((axis_input(axis, *was), false));
                        }
                        if now != 0 {
                            changes.push((axis_input(axis, now), true));
                        }
                        *was = now;
                    }
                }
                _ => {}
            }
        }
        let now = Instant::now();
        for (input, down) in changes {
            let key = buttons.get(&input);
            if down {
                emit(Input::Button(input.clone(), key.cloned()));
            }
            if let Some(key) = key.filter(|_| listening)
                && repeater.change(&input, key, down, now)
            {
                emit(Input::Key(key.clone()));
            }
        }
        repeater
            .due(now)
            .into_iter()
            .for_each(|key| emit(Input::Key(key)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_the_button_map() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config/pad.json");
        let defaults = load(&path);
        assert_eq!(defaults["a"], "Enter");
        assert_eq!(load(&path), defaults, "what it writes, it reads");
        fs::write(
            &path,
            r#"{ "a": "Esc", "b": "ENTER", "x": "", "y": "nonsense", "l4": "g", "start": 3 }"#,
        )
        .unwrap();
        let custom = load(&path);
        assert_eq!(
            (
                custom["a"].as_str(),
                custom["b"].as_str(),
                custom["l4"].as_str()
            ),
            ("Escape", "Enter", "g")
        );
        assert!(!custom.contains_key("x"));
        assert_eq!(
            (custom["y"].as_str(), custom["start"].as_str()),
            ("t", "Enter")
        );
        fs::write(&path, "[]").unwrap();
        assert_eq!(load(&path), defaults);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[]",
            "never overwritten"
        );
    }

    #[test]
    fn repeats_what_is_worth_repeating() {
        let mut repeater = Repeater::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert!(repeater.change("a", "Enter", true, start));
        assert!(repeater.due(at(5000)).is_empty());

        assert!(repeater.change("dpdown", "ArrowDown", true, start));
        assert!(repeater.due(at(379)).is_empty());
        assert_eq!(repeater.due(at(380)), ["ArrowDown"]);
        assert!(repeater.due(at(380 + 139)).is_empty());
        assert_eq!(repeater.due(at(380 + 140)), ["ArrowDown"]);

        // One direction at a time, and the d-pad does not let go of the stick.
        assert!(repeater.change("leftx+", "ArrowRight", true, at(600)));
        repeater.change("dpdown", "ArrowDown", false, at(610));
        repeater.change("dpright", "ArrowRight", false, at(610));
        assert_eq!(repeater.due(at(2000)), ["ArrowRight"]);
        repeater.change("leftx+", "ArrowRight", false, at(2001));
        assert!(repeater.due(at(9000)).is_empty());
    }

    #[test]
    fn knows_whose_buttons_they_are() {
        use sdl2::sys::SDL_GameControllerType::*;
        let of = |kind| family(kind as i32);
        assert_eq!(of(SDL_CONTROLLER_TYPE_XBOXONE), ControllerFamily::Xbox);
        assert_eq!(of(SDL_CONTROLLER_TYPE_UNKNOWN), ControllerFamily::Xbox);
        for kind in [
            SDL_CONTROLLER_TYPE_PS3,
            SDL_CONTROLLER_TYPE_PS4,
            SDL_CONTROLLER_TYPE_PS5,
        ] {
            assert_eq!(of(kind), ControllerFamily::PlayStation);
        }
        for kind in [
            SDL_CONTROLLER_TYPE_NINTENDO_SWITCH_PRO,
            SDL_CONTROLLER_TYPE_NINTENDO_SWITCH_JOYCON_PAIR,
        ] {
            assert_eq!(of(kind), ControllerFamily::Nintendo);
        }
    }

    #[test]
    fn sticks_do_not_chatter() {
        assert_eq!(direction(Axis::LeftX, 17000, 0), 0);
        assert_eq!(direction(Axis::LeftX, 19000, 0), 1);
        assert_eq!(direction(Axis::LeftX, 12000, 1), 1);
        assert_eq!(direction(Axis::LeftX, 10000, 1), 0);
        assert_eq!(direction(Axis::LeftX, -12000, 1), 0);
        assert_eq!(direction(Axis::LeftX, i16::MIN, 0), -1);
        assert_eq!(direction(Axis::TriggerLeft, 15000, 0), 0);
        assert_eq!(direction(Axis::TriggerLeft, 15000, 1), 1);
    }
}

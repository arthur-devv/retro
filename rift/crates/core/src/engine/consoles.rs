//! Changes one console in `library.json`. Everything else in that file, and
//! what Rift does not know, stays as it is.

use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value, json};
use ts_rs::TS;

use super::Engine;
use crate::emulators::registry;
use crate::launch::{quoted, tokenize};
use crate::setup::shown;
use crate::state_file;

/// How one console is set up.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleSetup {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub games: u32,
    /// Why the folder cannot be opened, or empty.
    pub problem: String,
    /// The emulator Rift would use, or empty when it has none.
    pub usual: String,
    /// The emulator Rift uses, or empty.
    pub emulator: String,
    /// A program of your own that is used instead, or empty.
    pub program: String,
    pub arguments: String,
}

fn systems(library: &Map<String, Value>) -> impl Iterator<Item = &Value> {
    library
        .get("systems")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

impl Engine {
    /// Nothing for a library that another program keeps.
    pub fn console_setups(&self) -> Vec<ConsoleSetup> {
        let Ok(config) = self.folders() else {
            return vec![];
        };
        let file = state_file::read(config).unwrap_or_default();
        let state = self.state();
        let name = |id: &str| {
            registry::emulator(id)
                .map(|e| e.name.clone())
                .unwrap_or_default()
        };
        let setups = systems(&file).filter_map(|system| {
            let console = state.library.console(system["id"].as_str()?)?;
            let arguments = system["emulator"]["arguments"].as_array();
            let arguments = arguments.into_iter().flatten().filter_map(Value::as_str);
            Some(ConsoleSetup {
                id: console.short_name.clone(),
                name: console.name.clone(),
                folder: shown(&console.directory, &self.host),
                games: console.count,
                problem: console.problem.clone(),
                usual: registry::console(&console.short_name)
                    .map(|c| name(&c.emulator))
                    .unwrap_or_default(),
                emulator: name(&console.emulator),
                program: console.program.clone(),
                arguments: arguments.map(quoted).collect::<Vec<_>>().join(" "),
            })
        });
        setups.collect()
    }

    fn change_console(
        &self,
        id: &str,
        edit: impl FnOnce(&mut Vec<Value>, usize),
    ) -> Result<(), String> {
        let config = self.folders()?;
        {
            let state = self.state();
            if state.active.is_some() {
                return Err("Close your game first.".into());
            }
            if state.refreshing {
                return Err("The library is being refreshed. Try again in a moment.".into());
            }
        }
        let mut found = false;
        let saved = state_file::update(config, |library| {
            let Some(Value::Array(systems)) = library.get_mut("systems") else {
                return;
            };
            if let Some(at) = systems.iter().position(|s| s["id"] == id) {
                found = true;
                edit(systems, at);
            }
        });
        saved.map_err(|e| format!("Cannot change {}: {e}.", config.display()))?;
        if !found {
            return Err("This console is no longer in the library.".into());
        }
        self.refresh();
        let error = self.state().error.clone();
        if error.is_empty() { Ok(()) } else { Err(error) }
    }

    /// Its games keep their progress when they are in the same place there.
    pub fn move_console(&self, id: &str, folder: &Path) -> Result<(), String> {
        std::fs::read_dir(folder).map_err(|e| format!("Cannot read this folder: {e}."))?;
        let folder = folder.to_str();
        let folder = folder.ok_or("Rename this folder first: its name is not valid text.")?;
        self.change_console(id, |systems, at| systems[at]["directory"] = json!(folder))
    }

    /// Without a program, the emulator Rift has for it plays it again.
    pub fn set_console_program(
        &self,
        id: &str,
        program: &str,
        arguments: &str,
    ) -> Result<(), String> {
        let program = program.trim();
        if program.is_empty() {
            registry::console(id).ok_or("Rift has no emulator for this console.")?;
            return self.change_console(id, |systems, at| {
                if let Some(system) = systems[at].as_object_mut() {
                    system.remove("emulator");
                }
            });
        }
        if self.host.resolve_program(program).is_none() {
            return Err("Choose a program that can be run.".into());
        }
        let mut arguments = tokenize(arguments).ok_or("The options have an unfinished quote.")?;
        if !arguments.iter().any(|a| a.contains("{file.")) {
            arguments.push("{file.path}".into());
        }
        let player = json!({ "program": program, "arguments": arguments });
        self.change_console(id, |systems, at| systems[at]["emulator"] = player)
    }

    /// Takes it out of the library. Its files and progress stay.
    pub fn remove_console(&self, id: &str) -> Result<(), String> {
        self.change_console(id, |systems, at| drop(systems.remove(at)))
    }
}

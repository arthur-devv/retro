//! Which emulators Rift knows, what they play and how they are started.
//!
//! The data is `registry.json`, exported from the Qt application's tables.
//! docs/EMULATORS.md records where each value comes from.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    System,
    Upstream,
    Aur,
    Flatpak,
    /// On PATH, but owned by no package manager Rift knows.
    External,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Release {
    pub repository: String,
    pub asset: String,
    #[serde(default)]
    pub member: String,
    /// An archive in the archive, which holds the program.
    #[serde(default)]
    pub inner: String,
    pub version: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Method {
    pub source: Source,
    #[serde(default)]
    pub package: String,
    pub release: Option<Release>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Base {
    #[default]
    Config,
    Data,
    Home,
    /// `XDG_CONFIG_HOME` when exported, else `~/.local/share`.
    ConfigIfSet,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Arch package",
            Self::Upstream => "Official release",
            Self::Aur => "AUR",
            Self::Flatpak => "Flathub",
            Self::External => "Installed outside Rift",
        }
    }
}

/// The first path that exists wins, else the first is where it will appear.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Location {
    pub base: Base,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FirmwareCheck {
    FileOfSize,
    Exists,
    Setting,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Firmware {
    pub name: String,
    #[serde(default)]
    pub optional: bool,
    pub help: String,
    pub check: FirmwareCheck,
    #[serde(default)]
    pub location: Location,
    #[serde(default)]
    pub sizes: Vec<u64>,
    #[serde(default)]
    pub minimum_size: u64,
    #[serde(default)]
    pub maximum_size: u64,
    #[serde(default)]
    pub settings: Location,
    #[serde(default)]
    pub section: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub import: String,
    #[serde(default)]
    pub import_name: String,
    #[serde(default)]
    pub import_arguments: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Emulator {
    pub id: String,
    pub name: String,
    pub website: String,
    pub repository: String,
    pub methods: Vec<Method>,
    pub executables: Vec<String>,
    /// `{file}` is the ROM, `{folder}` its folder, `{name}` its name without
    /// the extension, `{title}` the title ID in its path.
    pub launch: Vec<String>,
    /// Used instead when the ROM's path has no title ID.
    #[serde(default)]
    pub launch_file: Vec<String>,
    #[serde(default)]
    pub fullscreen: Vec<String>,
    #[serde(default)]
    pub windowed: Vec<String>,
    #[serde(default)]
    pub open: Vec<String>,
    #[serde(default)]
    pub saves: Vec<Location>,
    #[serde(default)]
    pub states: Vec<Location>,
    pub config: Vec<Location>,
    #[serde(default)]
    pub controllers: Vec<Location>,
    #[serde(default)]
    pub saves_beside_game: bool,
    /// What is in the folders for saves but is none: names, or `*.` and an
    /// ending. In lower case.
    #[serde(default)]
    pub saves_exclude: Vec<String>,
    /// Why the saves cannot be backed up, if they cannot.
    #[serde(default)]
    pub saves_unavailable: String,
    #[serde(default)]
    pub firmware: Vec<Firmware>,
    #[serde(default)]
    pub titles: Location,
    #[serde(default)]
    pub install_package: Vec<String>,
    #[serde(default)]
    pub package_help: String,
    /// Exit statuses worth explaining; `%1` is the name of the game's file.
    #[serde(default)]
    pub exits: HashMap<i32, String>,
    #[serde(default)]
    pub limitations: String,
    pub evidence: String,
}

impl Emulator {
    pub fn method(&self, source: Source) -> Option<&Method> {
        self.methods.iter().find(|m| m.source == source)
    }

    pub fn package(&self, source: Source) -> Option<&str> {
        self.method(source).map(|m| m.package.as_str())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Console {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub emulator: String,
    pub formats: Vec<String>,
    /// Extensions the emulator has to install first.
    #[serde(default)]
    pub packages: Vec<String>,
    /// Extension to why it cannot be played, and what to do.
    #[serde(default)]
    pub blocked: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Tables {
    emulators: Vec<Emulator>,
    consoles: Vec<Console>,
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let tables: Tables = serde_json::from_str(include_str!("registry.json"))
        .expect("the embedded registry is valid");
    #[cfg(windows)]
    let tables = {
        let mut tables = tables;
        for emulator in &mut tables.emulators {
            super::windows::configure(emulator);
        }
        tables
    };
    tables
});

pub fn emulators() -> &'static [Emulator] {
    &TABLES.emulators
}

pub fn emulator(id: &str) -> Option<&'static Emulator> {
    TABLES.emulators.iter().find(|e| e.id == id)
}

pub fn consoles() -> &'static [Console] {
    &TABLES.consoles
}

/// By id or alias, ignoring case.
pub fn console(id: &str) -> Option<&'static Console> {
    let key = id.to_lowercase();
    TABLES
        .consoles
        .iter()
        .find(|c| c.id == key || c.aliases.contains(&key))
}

pub fn consoles_of(emulator: &str) -> impl Iterator<Item = &'static Console> {
    TABLES
        .consoles
        .iter()
        .filter(move |c| c.emulator == emulator)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn tables_are_sound() {
        let mut names = HashSet::new();
        for c in &TABLES.consoles {
            let player = emulator(&c.emulator).expect("a known emulator");
            assert!(!c.formats.is_empty(), "{}", c.id);
            for name in std::iter::once(&c.id).chain(&c.aliases) {
                assert!(names.insert(name), "{name} is repeated");
                assert_eq!(*name, name.to_lowercase());
            }
            for package in &c.packages {
                assert!(!c.formats.contains(package) && !c.blocked.contains_key(package));
                assert!(!player.titles.paths.is_empty() && !player.package_help.is_empty());
            }
            assert!(c.formats.iter().all(|f| !c.blocked.contains_key(f)));
        }
        let mut ids = HashSet::new();
        for e in emulators() {
            assert!(ids.insert(&e.id));
            assert!(
                !e.executables.is_empty()
                    && (cfg!(windows) || !e.methods.is_empty())
                    && consoles_of(&e.id).next().is_some()
            );
            assert!(
                !e.saves.is_empty() || e.saves_beside_game,
                "{} hides its saves",
                e.id
            );
            for name in &e.saves_exclude {
                assert_eq!(*name, name.to_lowercase(), "{}", e.id);
            }
            assert!(e.website.starts_with("https://") && e.repository.starts_with("https://"));
            for form in [&e.launch, &e.launch_file]
                .into_iter()
                .filter(|f| !f.is_empty())
            {
                let has = |s: &str| form.iter().any(|a| a == s);
                assert!(
                    has("{file}") || has("{title}") || (has("{folder}") && has("{name}")),
                    "{}",
                    e.id
                );
                assert_eq!(has("{fullscreen}"), !e.fullscreen.is_empty(), "{}", e.id);
            }
        }
    }
}

//! Projects that play a game natively: ports, decompilations and
//! recompilations.
//!
//! Rift can install the ones with a `guide`: from their official release,
//! after looking whether your copy of the game is one they accept. None of
//! them comes with a game.

pub mod copy;
pub mod manager;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

use crate::emulators::host::Host;
use crate::emulators::registry::{self, Base, Release};
use crate::launch::Command;
use crate::saves::Format;
use crate::titles::comparable;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Port {
    pub id: String,
    pub name: String,
    pub console: String,
    pub titles: Vec<String>,
    pub website: String,
    /// Which copy it needs.
    pub needs: String,
    #[serde(default)]
    pub limitations: String,
    pub guide: Option<Guide>,
}

/// Everything Rift has to know to install one and look after it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Guide {
    pub release: Release,
    pub folder: Folder,
    /// What is different about its build for Windows.
    pub windows: Option<Windows>,
    /// `{folder}` is the folder above.
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
    /// `{file}` is your copy of the game.
    #[serde(default)]
    pub arguments: Vec<String>,
    /// It looks for its files where it is started, not beside its program.
    #[serde(default)]
    pub works_in_folder: bool,
    pub copy: copy::Rule,
    /// What it makes from your copy. With one of these it needs no copy.
    #[serde(default)]
    pub prepared: Vec<String>,
    /// Which files in its folder are saves.
    pub saves: Vec<String>,
    /// The least version it runs with, or empty.
    #[serde(default)]
    pub vulkan: String,
    pub first_start: String,
    pub import: Option<Import>,
}

/// Where it keeps saves and settings. Never where its program is, so neither
/// an update nor a removal touches them.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    base: Base,
    path: String,
}

/// The same project on Windows. Everything else in its guide holds there too.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Windows {
    pub asset: String,
    pub member: String,
    /// When it is another one than on Linux.
    pub folder: Option<Folder>,
}

/// An emulator whose saves of this game it can use, and in which format.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Import {
    pub format: Format,
    pub emulator: String,
    /// Of the emulator's save file.
    pub suffix: String,
    pub target: String,
}

pub const GITHUB: &str = "https://github.com/";

impl Port {
    /// Is this repository its home?
    pub fn is_at(&self, repository: &str) -> bool {
        let place = self.website.strip_prefix(GITHUB);
        place.is_some_and(|p| p.trim_end_matches('/').eq_ignore_ascii_case(repository))
    }
}

pub fn ports() -> &'static [Port] {
    static PORTS: LazyLock<Vec<Port>> = LazyLock::new(|| {
        let mut ports: Vec<Port> =
            serde_json::from_str(include_str!("ports.json")).expect("the embedded list is valid");
        if cfg!(windows) {
            for port in &mut ports {
                port.guide = port.guide.take().and_then(Guide::for_windows);
            }
        }
        ports
    });
    &PORTS
}

pub fn port(id: &str) -> Option<&'static Port> {
    ports().iter().find(|p| p.id == id)
}

/// Where the programs are, one folder each.
pub fn store(host: &Host) -> PathBuf {
    host.data_home.join("rift/ports")
}

/// A title says which projects to look at. It never proves your copy is one
/// they accept.
pub fn known(console: &str, title: &str) -> Vec<&'static Port> {
    let console = registry::console(console).map_or(console, |c| c.id.as_str());
    let title = comparable(title);
    ports()
        .iter()
        .filter(|p| p.console == console && p.titles.contains(&title))
        .collect()
}

impl Guide {
    /// How to set it up on Windows, when it has a build for that.
    pub fn for_windows(mut self) -> Option<Self> {
        let windows = self.windows.take()?;
        self.release.asset = windows.asset;
        self.release.member = windows.member;
        self.release.inner.clear();
        self.folder = windows.folder.unwrap_or(self.folder);
        // Only Linux builds look at these. The others use the folder they are
        // started in, and Direct3D instead of Vulkan.
        self.environment.clear();
        self.vulkan.clear();
        Some(self)
    }

    pub fn folder(&self, host: &Host) -> PathBuf {
        let base = match self.folder.base {
            Base::Data => &host.data_home,
            Base::Home => &host.home,
            Base::Config | Base::ConfigIfSet => &host.config_home,
        };
        base.join(&self.folder.path)
    }

    pub fn save_patterns(&self) -> Vec<Regex> {
        let patterns = self.saves.iter();
        patterns
            .map(|p| Regex::new(p).expect("checked by a test"))
            .collect()
    }

    /// Add what this project needs to a command that starts its program.
    pub fn complete(&self, command: &mut Command, game: &Path, host: &Host) -> std::io::Result<()> {
        let folder = self.folder(host);
        std::fs::create_dir_all(&folder)?;
        let text = folder.to_string_lossy();
        for (name, value) in &self.environment {
            let value = value.replace("{folder}", &text);
            command.environment.push((name.clone(), value));
        }
        let file = game.to_string_lossy();
        let arguments = self.arguments.iter().map(|a| a.replace("{file}", &file));
        command.arguments.splice(0..0, arguments);
        if self.works_in_folder {
            command.directory = folder;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_sound() {
        let mut ids = std::collections::HashSet::new();
        for port in ports() {
            assert!(ids.insert(&port.id), "{} twice", port.id);
            let titles = &port.titles;
            assert!(
                titles.iter().all(|t| *t == comparable(t)),
                "{}: {titles:?}",
                port.id
            );
            assert!(registry::console(&port.console).is_some(), "{}", port.id);
            assert!(port.website.starts_with("https://"));
            let Some(guide) = &port.guide else { continue };
            Regex::new(&guide.release.asset).unwrap();
            assert!(!guide.save_patterns().is_empty());
            // Its folder outlives its program, on both systems.
            let app = format!("rift/ports/{}/app", port.id);
            let windows = guide.clone().for_windows();
            for guide in std::iter::once(guide).chain(&windows) {
                assert!(!guide.folder.path.starts_with(&app));
            }
            if let Some(windows) = &windows {
                Regex::new(&windows.release.asset).unwrap();
                assert!(windows.release.member.ends_with(".exe"), "{}", port.id);
                assert!(windows.release.inner.is_empty());
                assert!(windows.environment.is_empty() && windows.vulkan.is_empty());
                // Relative to where it is started, so that must be its folder.
                let beside = windows.folder.path.starts_with("rift/ports/");
                assert_eq!(beside, windows.works_in_folder, "{}", port.id);
            }
            if let Some(import) = &guide.import {
                assert!(registry::emulator(&import.emulator).is_some());
                assert!(
                    guide
                        .save_patterns()
                        .iter()
                        .any(|p| p.is_match(&import.target))
                );
            }
        }
    }

    #[test]
    fn suggests_ports_by_console_and_title() {
        let names = |c, t| {
            let ports = known(c, t).into_iter();
            ports.map(|p| p.name.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(
            names("n64", "The Legend of Zelda: Majora’s Mask"),
            ["Zelda 64: Recompiled", "2 Ship 2 Harkinian"]
        );
        assert!(names("n3ds", "The Legend of Zelda: Majora's Mask").is_empty());
    }
}

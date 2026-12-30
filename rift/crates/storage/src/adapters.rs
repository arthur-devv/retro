//! What each emulator calls its folders.
//!
//! Emulators and ports disagree about where saves go, so nothing here is
//! forced into Rift's own layout. An adapter only says where a program keeps
//! its files. The embedded list can be extended or corrected in
//! `~/.config/rift/adapters.json`, which has the same form.

use std::path::PathBuf;

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::files::read_limited;
use crate::xdg::Dirs;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Base {
    #[default]
    Config,
    Data,
    Home,
    /// `XDG_CONFIG_HOME` when exported, else `~/.local/share`.
    ConfigIfSet,
}

/// Alternatives: a program uses the first that exists.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Location {
    pub base: Base,
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Adapter {
    pub id: String,
    pub name: String,
    /// The Flatpak application ID.
    #[serde(default)]
    pub flatpak: String,
    #[serde(default)]
    pub saves: Vec<Location>,
    #[serde(default)]
    pub states: Vec<Location>,
    #[serde(default)]
    pub config: Vec<Location>,
    #[serde(default)]
    pub firmware_folders: Vec<Location>,
    #[serde(default)]
    pub mods: Vec<Location>,
    #[serde(default)]
    pub screenshots: Vec<Location>,
    #[serde(default)]
    pub updates: Vec<Location>,
    #[serde(default)]
    pub dlc: Vec<Location>,
    /// Folder names below `saves` that hold installed games, not saves.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Saves are written next to the ROM, so they have to move with it.
    #[serde(default)]
    pub saves_beside_game: bool,
}

impl Adapter {
    /// Every place that exists, for each way the program can be installed.
    pub fn existing(&self, locations: &[Location], dirs: &Dirs) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = Vec::new();
        for location in locations {
            let native = match location.base {
                Base::Config => dirs.config_home.clone(),
                Base::ConfigIfSet if dirs.config_home_set => dirs.config_home.clone(),
                Base::ConfigIfSet => dirs.home.join(".local/share"),
                Base::Data => dirs.data_home.clone(),
                Base::Home => dirs.home.clone(),
            };
            let mut bases = vec![native];
            if !self.flatpak.is_empty() {
                let app = dirs.home.join(".var/app").join(&self.flatpak);
                bases.push(match location.base {
                    Base::Config | Base::ConfigIfSet => app.join("config"),
                    Base::Data => app.join("data"),
                    Base::Home => app,
                });
            }
            for base in bases {
                if let Some(path) = location.paths.iter().map(|p| base.join(p)).find(|p| p.exists()) {
                    // One location is often inside another.
                    if !found.iter().any(|f| path.starts_with(f)) {
                        found.push(path);
                    }
                }
            }
        }
        found
    }
}

pub fn parse(text: &[u8]) -> std::result::Result<Vec<Adapter>, serde_json::Error> {
    serde_json::from_slice(text)
}

/// The embedded adapters, with your own on top. One of yours with a known id
/// replaces it.
pub fn load(dirs: &Dirs) -> Result<Vec<Adapter>> {
    let mut adapters = parse(include_bytes!("adapters.json")).expect("the embedded list is valid");
    let path = dirs.adapters_file();
    match read_limited(&path, 1024 * 1024) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(Error::io("read", &path, &e)),
        Ok(text) => {
            let own = parse(&text).map_err(|e| Error::invalid(format!("{} cannot be read: {e}.", path.display())))?;
            adapters.retain(|a| own.iter().all(|o| o.id != a.id));
            adapters.extend(own);
        }
    }
    Ok(adapters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_native_and_flatpak_folders_and_takes_your_corrections() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let dirs = Dirs { home: home.into(), config_home: home.join("c"), data_home: home.join("d"), ..Default::default() };
        let all = load(&dirs).unwrap();
        assert!(all.iter().all(|a| !a.config.is_empty() && (a.saves_beside_game || !a.saves.is_empty())));
        let rmg = all.iter().find(|a| a.id == "rmg").unwrap();
        assert!(rmg.existing(&rmg.saves, &dirs).is_empty());
        for p in ["d/RMG/Save/Game", ".var/app/com.github.Rosalie241.RMG/data/RMG/Save/Game"] {
            fs::create_dir_all(home.join(p)).unwrap();
        }
        assert_eq!(rmg.existing(&rmg.saves, &dirs).len(), 2);

        fs::create_dir_all(home.join("c/rift")).unwrap();
        fs::write(dirs.adapters_file(), r#"[{"id":"rmg","name":"Mine","saves":[{"base":"home","paths":["n64"]}]}]"#).unwrap();
        let all = load(&dirs).unwrap();
        assert_eq!(all.iter().filter(|a| a.id == "rmg").map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Mine"]);
        fs::write(dirs.adapters_file(), "nonsense").unwrap();
        assert!(load(&dirs).is_err());
    }
}

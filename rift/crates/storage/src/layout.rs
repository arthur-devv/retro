//! The folders inside the storage, and what a game's own folder is called.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

macro_rules! categories {
    ($($name:ident $key:literal $label:literal $folder:literal $per_game:literal)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
        pub enum Category { $(#[serde(rename = $key)] $name),* }
        impl Category {
            pub const ALL: &'static [Category] = &[$(Self::$name),*];
            /// Used in settings and references. Never changes.
            pub fn key(self) -> &'static str { match self { $(Self::$name => $key),* } }
            pub fn label(self) -> &'static str { match self { $(Self::$name => $label),* } }
            /// Below the storage folder, unless you chose another place.
            pub fn folder(self) -> &'static str { match self { $(Self::$name => $folder),* } }
            /// Sorted into `<console>/<game>/`.
            pub fn per_game(self) -> bool { match self { $(Self::$name => $per_game),* } }
        }
    };
}

categories! {
    Roms        "roms"        "ROMs"        "ROMs"             false
    Updates     "updates"     "Updates"     "Updates"          true
    Dlc         "dlc"         "DLC"         "DLC"              true
    GameSaves   "gameSaves"   "Game saves"  "Saves/GameSaves"  true
    SaveStates  "saveStates"  "Save states" "Saves/SaveStates" true
    Native      "native"      "Native games" "Native"          true
    Emulators   "emulators"   "Emulators"   "Emulators"        false
    Firmware    "firmware"    "Firmware"    "Firmware"         false
    Runtimes    "runtimes"    "Runtimes"    "Runtimes"         false
    Mods        "mods"        "Mods"        "Mods"             true
    Screenshots "screenshots" "Screenshots" "Screenshots"      true
    Backups     "backups"     "Backups"     "Backups"          false
    Downloads   "downloads"   "Downloads"   "Downloads"        false
    Metadata    "metadata"    "Metadata"    "Metadata"         false
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.key())
    }
}
impl FromStr for Category {
    type Err = Error;
    fn from_str(key: &str) -> Result<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|c| c.key() == key)
            .ok_or_else(|| Error::invalid(format!("There is no storage category called {key}.")))
    }
}

/// A game as the library knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRef {
    pub console: String,
    /// The library's ID. Progress, covers and native versions use the same.
    pub id: String,
    pub title: String,
}

impl GameRef {
    /// What ends the name of the game's folder, however it is titled.
    pub fn tag(&self) -> String {
        hex(&Sha256::digest(self.id.as_bytes()))[..12].into()
    }
    /// Readable first, unique last: `mario-kart-ds-3f9a0c21b7d4`.
    pub fn folder_name(&self) -> String {
        let slug = slug(&self.title);
        if slug.is_empty() { self.tag() } else { format!("{slug}-{}", self.tag()) }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !matches!(c, '\'' | '’') && !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    out.trim_end_matches('-').into()
}

/// A single folder or file name that cannot lead anywhere else.
pub fn check_name(name: &str) -> Result<&str> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) || name.len() > 255 {
        return Err(Error::invalid(format!("{name:?} cannot be used as a folder name.")));
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_folders_are_readable_and_follow_the_id() {
        let game = |id: &str, title: &str| GameRef { console: "nds".into(), id: id.into(), title: title.into() };
        let a = game("nds/a.nds", "Pokémon: Mystery Dungeon / Explorers");
        assert!(a.folder_name().starts_with("pok-mon-mystery-dungeon-explorers-"), "{}", a.folder_name());
        assert_ne!(a.folder_name(), game("nds/b.nds", &a.title).folder_name());
        assert_eq!(a.tag(), game("nds/a.nds", "Renamed").tag());
        assert_eq!(game("x", "ゼルダ").folder_name(), game("x", "").tag());
        assert!(check_name(&a.folder_name()).is_ok());
    }

    #[test]
    fn keys_read_back() {
        for c in Category::ALL {
            assert_eq!(c.key().parse::<Category>().unwrap(), *c);
            assert_eq!(serde_json::to_string(c).unwrap(), format!("{:?}", c.key()));
        }
        assert!("Roms".parse::<Category>().is_err());
    }
}

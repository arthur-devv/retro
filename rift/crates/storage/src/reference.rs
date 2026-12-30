//! Names a stored file without saying where the storage is.
//!
//! `roms/nds/Mario Kart DS.nds` means the same file on this computer, on
//! another one and on a server, so anything Rift remembers about stored files
//! should use this and not an absolute path.

use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::layout::{Category, GameRef};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "string"))]
pub struct StorageRef {
    category: Category,
    path: String,
}

impl StorageRef {
    /// `path` is relative to the category's folder.
    pub fn new(category: Category, path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let bad = || Error::invalid(format!("{} is not a path inside the storage.", path.display()));
        let mut parts = Vec::new();
        for part in path.components() {
            match part {
                Component::Normal(name) => parts.push(name.to_str().filter(|n| !n.contains('\0')).ok_or_else(bad)?),
                _ => return Err(bad()),
            }
        }
        if parts.is_empty() {
            return Err(bad());
        }
        Ok(Self { category, path: parts.join("/") })
    }
    pub fn category(&self) -> Category {
        self.category
    }
    pub fn path(&self) -> &Path {
        Path::new(&self.path)
    }
    /// `<console>/<game>/<file>` for the categories sorted by game.
    pub fn for_game(category: Category, game: &GameRef, file: &str) -> Result<Self> {
        Self::new(category, PathBuf::from(&game.console).join(game.folder_name()).join(file))
    }
}

impl fmt::Display for StorageRef {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}/{}", self.category, self.path)
    }
}
impl FromStr for StorageRef {
    type Err = Error;
    fn from_str(text: &str) -> Result<Self> {
        let (category, path) =
            text.split_once('/').ok_or_else(|| Error::invalid(format!("{text} is not a storage reference.")))?;
        Self::new(category.parse()?, path)
    }
}
impl TryFrom<String> for StorageRef {
    type Error = Error;
    fn try_from(text: String) -> Result<Self> {
        text.parse()
    }
}
impl From<StorageRef> for String {
    fn from(r: StorageRef) -> Self {
        r.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_inside_the_storage() {
        let r: StorageRef = "roms/nds/Mario Kart DS.nds".parse().unwrap();
        assert_eq!((r.category(), r.path()), (Category::Roms, Path::new("nds/Mario Kart DS.nds")));
        assert_eq!(r.to_string(), "roms/nds/Mario Kart DS.nds");
        for bad in ["roms", "roms/", "roms/../x", "roms//etc", "roms/a/../../b", "nowhere/a", "roms/a\0b"] {
            assert!(bad.parse::<StorageRef>().is_err(), "{bad:?}");
        }
        assert!(serde_json::from_str::<StorageRef>("\"roms/../../etc/passwd\"").is_err());
    }
}

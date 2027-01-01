//! Keeps you signed in: the one secret that is worth a password goes where
//! the system keeps those, and into a file only you can read if it has no
//! such place.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::state_file::{read_limited, write_atomic};

/// Where the sign-in is kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Keeping {
    /// The keyring of the desktop, Credential Manager or Keychain.
    System,
    /// A file only you can read.
    File,
    /// Nowhere, so it ends with Rift.
    #[default]
    Memory,
}

/// Blocks, also while the system asks you to unlock it.
pub trait Keyring: Send + Sync {
    fn get(&self) -> Result<Option<String>, String>;
    fn set(&self, secret: &str) -> Result<(), String>;
    fn clear(&self) -> Result<(), String>;
}

/// `name` tells apart the sign-ins of different servers.
pub struct SystemKeyring {
    pub name: String,
}

impl SystemKeyring {
    fn entry(&self) -> keyring::Result<keyring::Entry> {
        keyring::Entry::new("Rift account", &self.name)
    }
}

impl Keyring for SystemKeyring {
    fn get(&self) -> Result<Option<String>, String> {
        match self.entry().and_then(|e| e.get_password()) {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn set(&self, secret: &str) -> Result<(), String> {
        let saved = self.entry().and_then(|e| e.set_password(secret));
        saved.map_err(|e| e.to_string())
    }
    fn clear(&self) -> Result<(), String> {
        match self.entry().and_then(|e| e.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

pub struct Keeper {
    keyring: Box<dyn Keyring>,
    file: PathBuf,
}

fn gone(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

impl Keeper {
    pub fn new(keyring: Box<dyn Keyring>, file: PathBuf) -> Self {
        Self { keyring, file }
    }

    /// Nothing when it is not there. An error when it could not be looked for,
    /// for example because you did not unlock the keyring.
    pub fn get(&self, kept: Keeping) -> Result<Option<String>, String> {
        match kept {
            Keeping::System => self.keyring.get(),
            Keeping::File => match read_limited(&self.file, 4096) {
                Ok(bytes) => Ok(String::from_utf8(bytes).ok()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.to_string()),
            },
            Keeping::Memory => Ok(None),
        }
    }

    pub fn set(&self, secret: &str) -> Keeping {
        match self.keyring.set(secret) {
            Ok(()) => {
                let _ = gone(&self.file);
                return Keeping::System;
            }
            Err(why) => log::warn!("the keyring cannot be used: {why}"),
        }
        let folder = self.file.parent().expect("inside Rift's folder");
        let saved = fs::create_dir_all(folder)
            .and_then(|()| write_atomic(&self.file, secret.as_bytes(), 0o600));
        match saved {
            Ok(()) => Keeping::File,
            Err(e) => {
                log::error!("{}: {e}", self.file.display());
                Keeping::Memory
            }
        }
    }

    pub fn clear(&self, kept: Keeping) {
        if kept == Keeping::System
            && let Err(why) = self.keyring.clear()
        {
            log::error!("the keyring still has your sign-in: {why}");
        }
        if let Err(e) = gone(&self.file) {
            log::error!("{}: {e}", self.file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run it by hand where there is a keyring: `cargo test -- --ignored`.
    #[test]
    #[ignore = "uses the keyring of this computer"]
    fn the_keyring_of_this_computer_works() {
        let ring = SystemKeyring {
            name: format!("test {}", std::process::id()),
        };
        assert_eq!(ring.get().unwrap(), None);
        ring.set("first").unwrap();
        ring.set("second").unwrap();
        assert_eq!(ring.get().unwrap().as_deref(), Some("second"));
        ring.clear().unwrap();
        ring.clear().unwrap();
        assert_eq!(ring.get().unwrap(), None);
    }
}

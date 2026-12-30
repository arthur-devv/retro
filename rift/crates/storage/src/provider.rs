//! What Rift needs from a place that holds files.
//!
//! Only this computer's disks are implemented, which includes shares the
//! system has mounted. A home server becomes another implementation: callers
//! name files with a [`StorageRef`] and ask for a local path only when
//! `capabilities().local_paths` says there is one.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::error::{Error, Kind, Result};
use crate::files::{self, Task, modified, occupied};
use crate::layout::Category;
use crate::reference::StorageRef;
use crate::storage::Storage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// Emulators can open the files directly. Without it a file has to be
    /// fetched into a local cache before it can be played.
    pub local_paths: bool,
    pub writable: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stat {
    pub file: StorageRef,
    pub bytes: u64,
    /// Nanoseconds since 1970.
    pub modified: i128,
}

pub trait Provider: Send + Sync {
    /// Stays the same for as long as the storage exists, on every device.
    fn id(&self) -> &str;
    fn capabilities(&self) -> Capabilities;
    /// `Ok(None)` when there is no such file. An error means it is not known,
    /// for example because the provider cannot be reached.
    fn stat(&self, file: &StorageRef) -> Result<Option<Stat>>;
    /// Every file of a category, sorted.
    fn list(&self, category: Category) -> Result<Vec<Stat>>;
    fn open(&self, file: &StorageRef) -> Result<Box<dyn Read + Send>>;
    fn local_path(&self, file: &StorageRef) -> Option<PathBuf>;
    /// Store a verified copy and return its SHA-256. Never overwrites.
    fn put(&self, file: &StorageRef, from: &Path, task: &Task) -> Result<String>;
    /// Bytes free, and in total.
    fn space(&self, category: Category) -> Result<(u64, u64)>;
}

/// The storage on this computer.
pub struct Local {
    storage: Storage,
}

impl Local {
    pub fn new(storage: Storage) -> Self {
        Self { storage }
    }
    /// The storage is there, and so is the place this category is kept,
    /// which may be on another disk.
    fn reach(&self, category: Category) -> Result<PathBuf> {
        self.storage.require()?;
        let folder = self.storage.dir(category);
        if folder.is_dir() {
            Ok(folder)
        } else {
            Err(Error::new(Kind::Offline, format!("{} is not connected.", folder.display())))
        }
    }
    fn describe(&self, file: StorageRef, meta: &fs::Metadata) -> Stat {
        Stat { file, bytes: meta.len(), modified: modified(meta) }
    }
}

impl Provider for Local {
    fn id(&self) -> &str {
        &self.storage.config.volume
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities { local_paths: true, writable: self.storage.ready() }
    }
    fn stat(&self, file: &StorageRef) -> Result<Option<Stat>> {
        // An unplugged disk must not look like a deleted file.
        self.reach(file.category())?;
        let path = self.storage.resolve(file);
        match fs::metadata(&path) {
            Ok(m) if m.is_file() => Ok(Some(self.describe(file.clone(), &m))),
            Ok(_) => Ok(None),
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Ok(None),
            Err(e) => Err(Error::io("read", &path, &e)),
        }
    }
    fn list(&self, category: Category) -> Result<Vec<Stat>> {
        let folder = self.reach(category)?;
        let mut found = Vec::new();
        for entry in WalkDir::new(&folder).follow_root_links(true).sort_by_file_name() {
            let entry = entry.map_err(|e| {
                let path = e.path().unwrap_or(&folder).to_owned();
                Error::io("read", &path, &e.into_io_error().unwrap_or_else(|| io::ErrorKind::Other.into()))
            })?;
            let hidden = entry.file_name().as_encoded_bytes().starts_with(files::PARTIAL.as_bytes());
            if !entry.file_type().is_file() || hidden {
                continue;
            }
            // A name that is not text cannot be referred to from elsewhere.
            let Some(file) = entry.path().strip_prefix(&folder).ok().and_then(|p| StorageRef::new(category, p).ok())
            else {
                continue;
            };
            if let Ok(meta) = entry.metadata() {
                found.push(self.describe(file, &meta));
            }
        }
        Ok(found)
    }
    fn open(&self, file: &StorageRef) -> Result<Box<dyn Read + Send>> {
        self.reach(file.category())?;
        let path = self.storage.resolve(file);
        Ok(Box::new(File::open(&path).map_err(|e| Error::io("read", &path, &e))?))
    }
    fn local_path(&self, file: &StorageRef) -> Option<PathBuf> {
        Some(self.storage.resolve(file)).filter(|p| occupied(p))
    }
    fn put(&self, file: &StorageRef, from: &Path, task: &Task) -> Result<String> {
        self.reach(file.category())?;
        files::copy_new(from, &self.storage.resolve(file), task, &mut |_| {})
    }
    fn space(&self, category: Category) -> Result<(u64, u64)> {
        self.storage.require()?;
        files::space(&self.storage.dir(category))
    }
}

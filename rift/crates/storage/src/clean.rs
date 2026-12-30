//! Removes what can be made or downloaded again, and nothing else.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde::Serialize;
use walkdir::WalkDir;

use crate::classify::suffix;
use crate::error::Result;
use crate::files::{PARTIAL, Task, real, users_of};
use crate::layout::Category;
use crate::storage::Storage;

/// Seconds. A download that was touched this recently may still be running.
const QUIET: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Junk {
    pub path: PathBuf,
    pub bytes: u64,
    /// "Unfinished downloads", "Unfinished copies" or "Caches".
    pub kind: &'static str,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Cleaned {
    pub files: usize,
    pub bytes: u64,
    /// Files that could not be removed.
    pub kept: usize,
    /// Programs that were using a folder, which was then left alone.
    pub busy: Vec<String>,
}

fn collect(folder: &Path, kind: &'static str, wanted: impl Fn(&Path, &fs::Metadata) -> bool, junk: &mut Vec<Junk>) {
    // Links are never followed, so nothing outside the folder is reached.
    for entry in WalkDir::new(real(folder)).into_iter().flatten().filter(|e| e.file_type().is_file()) {
        if let Ok(m) = entry.metadata() {
            if wanted(entry.path(), &m) {
                junk.push(Junk { bytes: m.len(), path: entry.into_path(), kind });
            }
        }
    }
}

/// What cleaning would remove. A finished download is never listed.
pub fn find(storage: &Storage, now: u64) -> Vec<Junk> {
    // When the file itself was last written, not the date it was given.
    let quiet = |m: &fs::Metadata| now.saturating_sub(m.ctime().max(0) as u64) > QUIET;
    let mut junk = Vec::new();
    if storage.ready() {
        for &category in Category::ALL {
            collect(&storage.dir(category), "Unfinished copies", |p, m| {
                p.file_name().is_some_and(|n| n.as_encoded_bytes().starts_with(PARTIAL.as_bytes())) && quiet(m)
            }, &mut junk);
        }
        collect(&storage.dir(Category::Downloads), "Unfinished downloads", |p, m| {
            ["part", "partial", "crdownload", "tmp", "aria2"].contains(&suffix(p).as_str()) && quiet(m)
        }, &mut junk);
    }
    // Covers are fetched and drawn again when they are needed.
    for folder in [storage.dirs.cache(), storage.dirs.cache_home.join("retro/retro/covers")] {
        collect(&folder, "Caches", |_, _| true, &mut junk);
    }
    junk
}

/// Remove what [`find`] lists now.
pub fn clean(storage: &Storage, now: u64, task: &Task) -> Result<Cleaned> {
    let junk = find(storage, now);
    let mut result = Cleaned::default();
    let downloads: Vec<PathBuf> = junk.iter().filter(|j| j.kind != "Caches").map(|j| j.path.clone()).collect();
    if !downloads.is_empty() {
        result.busy = users_of(&downloads, &storage.dirs.proc);
    }
    for (i, item) in junk.iter().enumerate() {
        task.check()?;
        task.say("Cleaning", i as u64, junk.len() as u64);
        if item.kind != "Caches" && !result.busy.is_empty() {
            continue;
        }
        match fs::remove_file(&item.path) {
            Ok(()) => {
                result.files += 1;
                result.bytes += item.bytes;
            }
            Err(_) => result.kept += 1,
        }
    }
    Ok(result)
}

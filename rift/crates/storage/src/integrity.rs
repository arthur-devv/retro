//! Checksums of stored files, and copies of the same file.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::classify::save_kind;
use crate::error::{Error, Result};
use crate::files::{Task, hash_file, read_limited, write_atomic};
use crate::layout::{Category, hex};
use crate::provider::Provider;
use crate::reference::StorageRef;
use crate::storage::Storage;

/// Files that should never change once they are stored.
const CHECKED: [Category; 4] = [Category::Roms, Category::Updates, Category::Dlc, Category::Firmware];

type Sums = BTreeMap<StorageRef, String>;

#[derive(Default, Serialize, Deserialize)]
struct Known {
    version: u32,
    sha256: Sums,
}

fn file(storage: &Storage) -> PathBuf {
    storage.dir(Category::Metadata).join("checksums.json")
}

fn load(storage: &Storage) -> Result<Sums> {
    let path = file(storage);
    match read_limited(&path, 256 * 1024 * 1024) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Sums::new()),
        Err(e) => Err(Error::io("read", &path, &e)),
        Ok(bytes) => serde_json::from_slice::<Known>(&bytes)
            .map(|k| k.sha256)
            .map_err(|e| Error::invalid(format!("The checksums in {} cannot be read: {e}.", path.display()))),
    }
}

fn save(storage: &Storage, sums: Sums) -> Result<()> {
    let text = serde_json::to_vec_pretty(&Known { version: 1, sha256: sums }).map_err(|e| Error::invalid(e.to_string()))?;
    write_atomic(&file(storage), &text)
}

/// Remember the checksums of files that were just stored.
pub fn record(storage: &Storage, new: impl IntoIterator<Item = (StorageRef, String)>) -> Result<()> {
    let mut new = new.into_iter().filter(|(r, _)| CHECKED.contains(&r.category())).peekable();
    if new.peek().is_none() {
        return Ok(());
    }
    let mut sums = load(storage)?;
    sums.extend(new);
    save(storage, sums)
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Verified {
    pub intact: usize,
    /// Seen for the first time. The next check compares with this one.
    pub recorded: usize,
    pub changed: Vec<StorageRef>,
    pub missing: Vec<StorageRef>,
}

/// Read every stored game and compare it with its checksum. `accept` makes the
/// files as they are now the new reference.
pub fn verify(storage: &Storage, provider: &dyn Provider, accept: bool, task: &Task) -> Result<Verified> {
    let mut sums = load(storage)?;
    let mut result = Verified::default();
    let mut all = Vec::new();
    for category in CHECKED {
        all.extend(provider.list(category)?.into_iter().filter(|s| save_kind(s.file.path()).is_none()));
    }
    let total = all.iter().map(|s| s.bytes).sum();
    let (mut done, mut seen) = (0, HashSet::new());
    let mut fresh = Sums::new();
    let mut buffer = vec![0; 1024 * 1024];
    for stat in all {
        task.say(&format!("Checking {}", stat.file.path().display()), done, total);
        let mut source = provider.open(&stat.file)?;
        let mut hash = Sha256::new();
        loop {
            task.check()?;
            let n = source.read(&mut buffer).map_err(|e| Error::io("read", stat.file.path(), &e))?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
            done += n as u64;
        }
        let sum = hex(&hash.finalize());
        match sums.get(&stat.file) {
            Some(known) if *known == sum => result.intact += 1,
            Some(_) => {
                result.changed.push(stat.file.clone());
                fresh.insert(stat.file.clone(), sum);
            }
            None => {
                result.recorded += 1;
                sums.insert(stat.file.clone(), sum);
            }
        }
        seen.insert(stat.file);
    }
    result.missing = sums.keys().filter(|k| !seen.contains(k)).cloned().collect();
    if accept {
        sums.extend(fresh);
        sums.retain(|k, _| seen.contains(k));
    }
    if accept || result.recorded > 0 {
        save(storage, sums)?;
    }
    Ok(result)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Duplicates {
    pub bytes: u64,
    pub files: Vec<PathBuf>,
}

/// The first and last part, which tells most files of one size apart without
/// reading gigabytes.
fn edges(path: &PathBuf, size: u64) -> Option<Vec<u8>> {
    const PART: u64 = 64 * 1024;
    let mut file = File::open(path).ok()?;
    let mut hash = Sha256::new();
    let mut part = Vec::new();
    (&mut file).take(PART).read_to_end(&mut part).ok()?;
    hash.update(&part);
    if size > PART {
        part.clear();
        file.seek(SeekFrom::Start(size - PART)).ok()?;
        file.read_to_end(&mut part).ok()?;
        hash.update(&part);
    }
    Some(hash.finalize().to_vec())
}

/// Files with the same content. Hard links are one file, not two.
pub fn duplicates(paths: impl IntoIterator<Item = PathBuf>, task: &Task) -> Result<Vec<Duplicates>> {
    let mut inodes = HashSet::new();
    let mut sizes = HashMap::<u64, Vec<PathBuf>>::new();
    for path in paths {
        let Ok(m) = fs::symlink_metadata(&path) else { continue };
        if m.is_file() && m.len() > 0 && inodes.insert((m.dev(), m.ino())) {
            sizes.entry(m.len()).or_default().push(path);
        }
    }
    sizes.retain(|_, files| files.len() > 1);
    let mut likely = HashMap::<(u64, Vec<u8>), Vec<PathBuf>>::new();
    for (size, files) in sizes {
        for path in files {
            task.check()?;
            if let Some(key) = edges(&path, size) {
                likely.entry((size, key)).or_default().push(path);
            }
        }
    }
    likely.retain(|_, files| files.len() > 1);
    let total = likely.iter().map(|((size, _), files)| size * files.len() as u64).sum();
    let mut done = 0;
    let mut found = Vec::new();
    for ((size, _), files) in likely {
        let mut same = HashMap::<String, Vec<PathBuf>>::new();
        for path in files {
            task.say(&format!("Comparing {}", path.file_name().unwrap_or_default().to_string_lossy()), done, total);
            let sum = hash_file(&path, task, &mut |n| done += n)?;
            same.entry(sum).or_default().push(path);
        }
        for (_, mut files) in same {
            if files.len() > 1 {
                files.sort();
                found.push(Duplicates { bytes: size, files });
            }
        }
    }
    found.sort_by(|a, b| (b.bytes, &a.files).cmp(&(a.bytes, &b.files)));
    Ok(found)
}

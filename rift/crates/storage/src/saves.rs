//! Copies of saves, and where Rift's own saves go.
//!
//! Emulators keep their saves in their own folders and are left to it. Rift
//! copies them to `Backups/`, checks every copy, and restores one only over
//! files you agreed to replace.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::adapters::Adapter;
use crate::classify::suffix;
use crate::error::{Error, Kind, Result};
use crate::files::{self, Task, copy_new, copy_over, hash_file, identical, occupied, read_limited, real};
use crate::layout::{Category, GameRef, check_name};
use crate::storage::Storage;

const MANIFEST: &str = "backup.json";
/// Settings are small. Anything larger is a cache or a database.
const SETTINGS_LIMIT: u64 = 4 * 1024 * 1024;

/// Something to back up: a folder, or single files below it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    /// A name for people, such as "Dolphin saves".
    pub label: String,
    /// What the paths in `files` are relative to.
    pub folder: PathBuf,
    pub files: Vec<PathBuf>,
    pub bytes: u64,
}

impl Origin {
    /// Everything below `folder` that `wanted` accepts.
    pub fn collect(label: impl Into<String>, folder: &Path, wanted: impl Fn(&walkdir::DirEntry) -> bool) -> Option<Self> {
        let folder = real(folder);
        let mut origin = Self { label: label.into(), files: vec![], bytes: 0, folder: folder.clone() };
        for entry in WalkDir::new(&folder).sort_by_file_name().into_iter().filter_entry(|e| e.file_type().is_dir() || wanted(e)).flatten() {
            // A linked file is copied. A linked folder is not entered: the one
            // of a Windows prefix leads to the whole disk.
            if let Some(meta) = fs::metadata(entry.path()).ok().filter(fs::Metadata::is_file) {
                origin.bytes += meta.len();
                origin.files.push(entry.path().strip_prefix(&folder).ok()?.to_owned());
            }
        }
        if origin.files == [PathBuf::new()] {
            // The location is a file itself.
            origin.files = vec![folder.file_name()?.into()];
            origin.folder = folder.parent()?.into();
        }
        (!origin.files.is_empty()).then_some(origin)
    }
}

/// The saves, save states and settings of every emulator in use.
pub fn emulator_origins(adapters: &[Adapter], dirs: &crate::xdg::Dirs) -> Vec<Origin> {
    let mut found: Vec<Origin> = Vec::new();
    for a in adapters {
        let excluded = |e: &walkdir::DirEntry| {
            // Only what is below the location itself.
            e.path().components().rev().take(e.depth()).any(|c| a.exclude.iter().any(|x| c.as_os_str() == x.as_str()))
        };
        let mut add = |origin: Option<Origin>| {
            if let Some(o) = origin {
                if !found.iter().any(|f| f.folder == o.folder && f.files == o.files) {
                    found.push(o);
                }
            }
        };
        for path in a.existing(&a.saves, dirs) {
            add(Origin::collect(format!("{} saves", a.name), &path, |e| !excluded(e)));
        }
        for path in a.existing(&a.states, dirs) {
            add(Origin::collect(format!("{} save states", a.name), &path, |_| true));
        }
        for path in a.existing(&a.config, dirs) {
            add(Origin::collect(format!("{} settings", a.name), &path, |e| {
                e.depth() <= 3
                    && ["ini", "toml", "json", "cfg", "conf", "xml", "yml", "yaml"].contains(&suffix(e.path()).as_str())
                    && e.metadata().is_ok_and(|m| m.len() <= SETTINGS_LIMIT)
            }));
        }
    }
    found
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    /// Below the backup's own folder.
    stored: PathBuf,
    origin: PathBuf,
    sha256: String,
    bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    version: u32,
    created: u64,
    reason: String,
    labels: Vec<String>,
    files: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub id: String,
    pub path: PathBuf,
    pub created: u64,
    pub reason: String,
    pub labels: Vec<String>,
    pub files: usize,
    pub bytes: u64,
}

fn summary(path: PathBuf, m: Manifest) -> Backup {
    Backup {
        id: path.file_name().unwrap_or_default().to_string_lossy().into(),
        created: m.created,
        reason: m.reason,
        labels: m.labels,
        files: m.files.len(),
        bytes: m.files.iter().map(|f| f.bytes).sum(),
        path,
    }
}

/// Copy the origins into a new backup and check every copy. A backup that
/// could not be finished is removed again.
pub fn back_up(storage: &Storage, reason: &str, origins: &[Origin], task: &Task) -> Result<Backup> {
    storage.require()?;
    let total: u64 = origins.iter().map(|o| o.bytes).sum();
    let place = storage.dir(Category::Backups);
    let (free, _) = files::space(&place)?;
    if free < total {
        return Err(Error::new(Kind::NoSpace, format!("The backup needs {}, and {} is free.", files::human(total), files::human(free))));
    }
    // Unique even across storages, because backups can be merged later.
    let folder = place.join(format!("saves-{}-{}", files::stamp(files::now()), &files::unique_id()[..4]));
    files::create_dir(&place)?;
    // Not one that exists, because a failure removes it.
    fs::create_dir(&folder).map_err(|e| Error::io("create", &folder, &e))?;

    let result = (|| {
        let mut manifest =
            Manifest { version: 1, created: files::now(), reason: reason.into(), labels: vec![], files: vec![] };
        let mut done = 0;
        for (i, origin) in origins.iter().enumerate() {
            manifest.labels.push(origin.label.clone());
            for file in &origin.files {
                task.say(&format!("Backing up {}", origin.label), done, total);
                let from = origin.folder.join(file);
                let stored = PathBuf::from(format!("{i:03}")).join(file);
                let sha256 = copy_new(&from, &folder.join(&stored), task, &mut |n| done += n)?;
                let bytes = fs::metadata(folder.join(&stored)).map_or(0, |m| m.len());
                manifest.files.push(Entry { stored, origin: from, sha256, bytes });
            }
        }
        // Written last: a folder without it is not a backup.
        let text = serde_json::to_vec_pretty(&manifest).map_err(|e| Error::invalid(e.to_string()))?;
        files::write_atomic(&folder.join(MANIFEST), &text)?;
        Ok(summary(folder.clone(), manifest))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&folder);
    }
    result
}

fn manifest(folder: &Path) -> Result<Manifest> {
    let path = folder.join(MANIFEST);
    let bytes = read_limited(&path, 256 * 1024 * 1024).map_err(|e| Error::io("read the backup", &path, &e))?;
    let m: Manifest =
        serde_json::from_slice(&bytes).map_err(|e| Error::invalid(format!("{} is damaged: {e}.", path.display())))?;
    if m.version != 1 || m.files.iter().any(|f| f.stored.components().any(|c| !matches!(c, std::path::Component::Normal(_))) || !f.origin.is_absolute() || files::clean(&f.origin) != f.origin) {
        return Err(Error::invalid(format!("{} is not a backup Rift can restore.", path.display())));
    }
    Ok(m)
}

/// Newest first.
pub fn backups(storage: &Storage) -> Vec<Backup> {
    let mut all: Vec<Backup> = fs::read_dir(storage.dir(Category::Backups))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some(summary(e.path(), manifest(&e.path()).ok()?)))
        .collect();
    all.sort_by(|a, b| (b.created, &b.id).cmp(&(a.created, &a.id)));
    all
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    pub restored: usize,
    pub unchanged: usize,
    /// Files that are there with other content. When this is not empty and
    /// you had not agreed to replace them, nothing was restored.
    pub differ: Vec<PathBuf>,
    /// Where the replaced files were copied to first.
    pub safety: Option<String>,
}

/// Put a backup's files back where they came from. Without `replace`, any file
/// that has other content now stops it before the first change.
pub fn restore(storage: &Storage, id: &str, replace: bool, task: &Task) -> Result<Restored> {
    storage.require()?;
    let folder = storage.dir(Category::Backups).join(check_name(id)?);
    let backup = manifest(&folder)?;
    let mut result = Restored::default();
    let mut wanted = Vec::new();
    for (i, entry) in backup.files.iter().enumerate() {
        task.say("Checking the backup", i as u64, backup.files.len() as u64);
        let stored = folder.join(&entry.stored);
        if hash_file(&stored, task, &mut |_| {})? != entry.sha256 {
            return Err(Error::new(Kind::Corrupt, format!("{} in the backup is damaged. Nothing was restored.", entry.stored.display())));
        }
        if occupied(&entry.origin) {
            if identical(&stored, &entry.origin, task)? {
                result.unchanged += 1;
                continue;
            }
            result.differ.push(entry.origin.clone());
        }
        wanted.push(entry);
    }
    if !result.differ.is_empty() && !replace {
        return Ok(result);
    }
    let folders: Vec<PathBuf> = wanted.iter().filter_map(|e| e.origin.parent().map(Path::to_owned)).collect();
    let users = files::users_of(&folders, &storage.dirs.proc);
    if !users.is_empty() {
        return Err(Error::new(Kind::InUse, format!("Close {} first. It is using these saves.", users.join(", "))));
    }
    let state = |p: &Path| fs::metadata(p).ok().map(|m| (m.len(), files::modified(&m)));
    let before: Vec<_> = result.differ.iter().map(|p| state(p)).collect();
    if !result.differ.is_empty() {
        let current: Vec<Origin> = result
            .differ
            .iter()
            .filter_map(|p| Origin::collect(p.file_name()?.to_string_lossy(), p, |_| true))
            .collect();
        result.safety = Some(back_up(storage, "Before restoring a backup", &current, task)?.id);
    }
    task.check()?;
    // Some saves are several files that only work together, so from here on it
    // does not stop halfway because you asked it to.
    let task = &task.unstoppable();
    for (i, entry) in wanted.iter().enumerate() {
        task.say("Restoring", i as u64, wanted.len() as u64);
        let from = folder.join(&entry.stored);
        let done = match result.differ.iter().position(|p| *p == entry.origin) {
            Some(n) if state(&entry.origin) != before[n] => {
                Err(Error::new(Kind::InUse, format!("{} changed just now, so it was kept.", entry.origin.display())))
            }
            Some(_) => copy_over(&from, &entry.origin, task),
            None => copy_new(&from, &entry.origin, task, &mut |_| {}),
        };
        if let Err(e) = done {
            let kept = result.safety.map_or_else(String::new, |id| format!(" The saves from before are in the backup {id}."));
            return Err(Error::new(e.kind, format!("{} {} of {} files were restored.{kept}", e.message, result.restored, wanted.len())));
        }
        result.restored += 1;
    }
    Ok(result)
}

// ── saves Rift places itself ─────────────────────────────────────────

/// One way to play a game: `emulator-rmg`, `native-zelda64recomp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player(String);

impl Player {
    pub fn emulator(id: &str) -> Result<Self> {
        Ok(Self(format!("emulator-{}", check_name(id)?)))
    }
    pub fn native(id: &str) -> Result<Self> {
        Ok(Self(format!("native-{}", check_name(id)?)))
    }
}

/// Two ways to play that were shown to read each other's saves.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Verified {
    game: String,
    players: Vec<String>,
    #[allow(dead_code)] // Required, so that no pair is added without it.
    evidence: String,
}

fn verified() -> &'static [Verified] {
    static LIST: std::sync::LazyLock<Vec<Verified>> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("shared_saves.json")).expect("the embedded list is valid")
    });
    &LIST
}

fn shared<'a>(list: &'a [Verified], title: &str, player: &Player) -> Option<&'a Verified> {
    list.iter().find(|v| !title.is_empty() && v.game == title && v.players.contains(&player.0))
}

/// May these two use the same save files? `title` names the exact release, for
/// example its title ID. Only pairs that were tested say yes.
pub fn may_share(title: &str, a: &Player, b: &Player) -> bool {
    a == b || shared(verified(), title, a).is_some_and(|v| v.players.contains(&b.0))
}

/// Where a player that lets Rift choose keeps a game's saves. Each player has
/// a folder of its own unless sharing was verified.
pub fn save_dir(storage: &Storage, game: &GameRef, title: &str, player: &Player) -> Result<PathBuf> {
    let base = storage.game_dir(Category::GameSaves, game)?;
    Ok(base.join(if shared(verified(), title, player).is_some() { "shared" } else { &player.0 }))
}

/// Save states only work in the emulator that made them, so they are never
/// shared and never kept with the saves.
pub fn state_dir(storage: &Storage, game: &GameRef, player: &Player) -> Result<PathBuf> {
    Ok(storage.game_dir(Category::SaveStates, game)?.join(&player.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_are_shared_only_when_verified() {
        let list: Vec<Verified> = serde_json::from_str(
            r#"[{"game":"NZSE","players":["emulator-rmg","native-z64"],"evidence":"tested"}]"#,
        )
        .unwrap();
        let (rmg, z64, other) =
            (Player::emulator("rmg").unwrap(), Player::native("z64").unwrap(), Player::native("2ship").unwrap());
        assert!(shared(&list, "NZSE", &rmg).is_some_and(|v| v.players.contains(&z64.0)));
        assert!(shared(&list, "NZSE", &other).is_none());
        assert!(shared(&list, "NZSJ", &rmg).is_none(), "another release");
        assert!(!may_share("NZSE", &rmg, &z64), "nothing is verified yet");
        assert!(may_share("", &rmg, &rmg));
        assert!(Player::native("../x").is_err());
    }
}

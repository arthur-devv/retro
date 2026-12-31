//! Copies of the saves of native versions, and bringing one over from an
//! emulator.
//!
//! A backup is a folder with the files and a manifest of what they are and
//! where they came from. It has the same form as those of `rift-storage`, so
//! both can live in one place later.

use std::fs;
#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::ports::copy::hex;
use crate::state_file::{read_limited, write_atomic};

const MANIFEST: &str = "backup.json";
/// Much more than any save here. Something else is in the folder then.
const LIMIT: u64 = 256 * 1024 * 1024;
/// How many of the ones Rift makes by itself are kept for each project.
const KEEP: usize = 30;

/// Why a backup was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Playing,
    Played,
    Updating,
    Removing,
    Restoring,
    Importing,
    Asked,
}

impl Reason {
    fn text(self) -> &'static str {
        match self {
            Self::Playing => "Before playing",
            Self::Played => "After playing",
            Self::Updating => "Before an update",
            Self::Removing => "Before removing it",
            Self::Restoring => "Before restoring a backup",
            Self::Importing => "Before bringing in a save",
            Self::Asked => "Made by you",
        }
    }
}

/// The saves of one project.
pub struct Place {
    pub id: String,
    pub name: String,
    /// Each is a numbered folder of a backup, so their order must not change.
    pub roots: Vec<Root>,
    /// Anything larger than this is not a save. Without it, it is a mistake.
    pub largest: Option<u64>,
}

/// A folder and which files in it are saves.
#[derive(Debug, Clone)]
pub struct Root {
    pub folder: PathBuf,
    pub patterns: Vec<Regex>,
    /// What to look at right below the folder. Everything, when there is none.
    first: Option<Regex>,
    skip: Option<PathBuf>,
}

impl Root {
    pub fn new(folder: PathBuf, patterns: Vec<Regex>) -> Self {
        Self {
            folder,
            patterns,
            first: None,
            skip: None,
        }
    }

    /// One file, everything in one folder, or what a `*` in the name fits.
    pub fn of(path: PathBuf, skip: PathBuf) -> Self {
        let name = regex::escape(&name_of(&path)).replace(r"\*", "[^/]*");
        let regex = |text: String| Regex::new(&text).expect("an escaped name");
        Self {
            folder: path.parent().unwrap_or(Path::new("/")).to_owned(),
            patterns: vec![regex(format!("^{name}(/|$)"))],
            first: Some(regex(format!("^{name}$"))),
            skip: Some(skip),
        }
    }

    fn is_save(&self, file: &Path) -> bool {
        let Some(name) = file.to_str() else {
            return false;
        };
        #[cfg(windows)]
        let name = name.replace('\\', "/");
        self.patterns.iter().any(|p| p.is_match(name.as_ref()))
    }

    fn files(&self) -> Vec<PathBuf> {
        // Someone may keep the folder elsewhere and link to it. The library
        // notices a link that leads back up.
        walkdir::WalkDir::new(&self.folder)
            .follow_links(true)
            .max_depth(if self.first.is_some() { 10 } else { 4 })
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                (e.depth() != 1 || self.first.as_ref().is_none_or(|f| f.is_match(&name)))
                    && self.skip.as_deref() != Some(e.path())
            })
            .flatten()
            .filter(|e| e.file_type().is_file())
            .filter_map(|e| Some(e.path().strip_prefix(&self.folder).ok()?.to_owned()))
            .filter(|p| self.is_save(p))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Backup {
    pub id: String,
    /// Seconds since 1970.
    #[ts(type = "number")]
    pub created: i64,
    pub reason: String,
    pub files: u32,
    #[ts(type = "number")]
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    /// Below the backup's own folder.
    stored: PathBuf,
    origin: PathBuf,
    sha256: String,
    bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    created: u64,
    reason: String,
    labels: Vec<String>,
    /// Whose saves these are.
    #[serde(default)]
    port: String,
    files: Vec<Entry>,
}

impl Manifest {
    fn read(folder: &Path) -> Option<Self> {
        let bytes = read_limited(&folder.join(MANIFEST), 16 * 1024 * 1024).ok()?;
        let manifest: Self = serde_json::from_slice(&bytes).ok()?;
        let plain = |p: &Path| p.components().all(|c| matches!(c, Component::Normal(_)));
        let sound = manifest.version == 1
            && manifest
                .files
                .iter()
                .all(|f| plain(&f.stored) && f.origin.is_absolute());
        sound.then_some(manifest)
    }

    fn contents(&self) -> Vec<(&Path, &str)> {
        let files = self.files.iter();
        files.map(|f| (&*f.origin, &*f.sha256)).collect()
    }

    fn view(&self, id: String) -> Backup {
        Backup {
            id,
            created: self.created as i64,
            reason: self.reason.clone(),
            files: self.files.len() as u32,
            bytes: self.files.iter().map(|f| f.bytes).sum(),
        }
    }
}

impl Place {
    /// The saves that are there: which root they belong to, and where in it.
    pub fn files(&self) -> Vec<(usize, PathBuf)> {
        let mut seen = std::collections::HashSet::new();
        let roots = self.roots.iter().enumerate();
        roots
            .flat_map(|(i, root)| root.files().into_iter().map(move |f| (i, f)))
            .filter(|(i, f)| {
                let path = self.roots[*i].folder.join(f);
                let size = path.metadata().map_or(0, |m| m.len());
                self.largest.is_none_or(|most| size <= most) && seen.insert(path)
            })
            .collect()
    }
}

pub struct Saves {
    root: PathBuf,
    /// One change at a time.
    gate: Mutex<()>,
}

impl Saves {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            gate: Mutex::new(()),
        }
    }

    fn all(&self, id: &str) -> Vec<(PathBuf, Manifest)> {
        let entries = fs::read_dir(&self.root).into_iter().flatten().flatten();
        let mut all: Vec<_> = entries
            .map(|e| e.path())
            // One that was cut off has a dot in front.
            .filter(|p| !name_of(p).starts_with('.'))
            .filter_map(|p| Manifest::read(&p).map(|m| (p, m)))
            .filter(|(_, m)| m.port == id)
            .collect();
        all.sort_by(|(a, m), (b, n)| (n.created, b).cmp(&(m.created, a)));
        all
    }

    /// Newest first.
    pub fn backups(&self, id: &str) -> Vec<Backup> {
        let all = self.all(id).into_iter();
        all.map(|(path, m)| m.view(name_of(&path))).collect()
    }

    /// Copy the saves, unless there are none or the newest backup already has
    /// exactly these.
    pub fn back_up(&self, place: &Place, reason: Reason) -> Result<Option<Backup>, String> {
        let _one = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.copy(place, reason)
    }

    fn copy(&self, place: &Place, reason: Reason) -> Result<Option<Backup>, String> {
        let failed = |what: &Path, e: std::io::Error| {
            format!(
                "Could not back up the saves of {}. {}: {e}",
                place.name,
                what.display()
            )
        };
        let (mut files, mut total) = (Vec::new(), 0);
        for (root, relative) in place.files() {
            let origin = place.roots[root].folder.join(&relative);
            let bytes = read_limited(&origin, LIMIT - total).map_err(|e| failed(&origin, e))?;
            total += bytes.len() as u64;
            let entry = Entry {
                stored: Path::new(&format!("{root:03}")).join(relative),
                origin,
                sha256: hex(&Sha256::digest(&bytes)),
                bytes: bytes.len() as u64,
            };
            files.push((entry, bytes));
        }
        if files.is_empty() {
            return Ok(None);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let manifest = Manifest {
            version: 1,
            created: now.as_secs(),
            reason: reason.text().into(),
            labels: vec![format!("{} saves", place.name)],
            port: place.id.clone(),
            files: files.iter().map(|(entry, _)| entry.clone()).collect(),
        };
        let newest = self.all(&place.id).into_iter().next();
        if let Some((_, newest)) = newest
            && newest.contents() == manifest.contents()
        {
            return Ok(None);
        }

        let time = DateTime::<Utc>::from(UNIX_EPOCH + now).format("%Y%m%d-%H%M%S");
        // Names sort by time, also within a second.
        let name = format!("saves-{time}-{:04x}", now.subsec_micros() / 16);
        let (unfinished, folder) = (self.root.join(format!(".{name}")), self.root.join(&name));
        let write = || -> std::io::Result<()> {
            let mut private = fs::DirBuilder::new();
            private.recursive(true);
            #[cfg(unix)]
            private.mode(0o700);
            private.create(&unfinished)?;
            for (entry, bytes) in &files {
                let target = unfinished.join(&entry.stored);
                private.create(target.parent().unwrap_or(&unfinished))?;
                write_atomic(&target, bytes, 0o600)?;
                if fs::read(&target)? != *bytes {
                    return Err(std::io::Error::other("the copy differs"));
                }
            }
            let text = serde_json::to_vec_pretty(&manifest)?;
            write_atomic(&unfinished.join(MANIFEST), &text, 0o600)?;
            fs::rename(&unfinished, &folder)
        };
        if let Err(e) = write() {
            let _ = fs::remove_dir_all(&unfinished);
            return Err(failed(&self.root, e));
        }
        self.trim(&place.id);
        Ok(Some(manifest.view(name)))
    }

    /// Only the ones made around playing are ever deleted.
    fn trim(&self, id: &str) {
        let routine = [Reason::Playing.text(), Reason::Played.text()];
        let all = self.all(id).into_iter();
        for (folder, _) in all
            .filter(|(_, m)| routine.contains(&&*m.reason))
            .skip(KEEP)
        {
            if let Err(e) = fs::remove_dir_all(&folder) {
                log::warn!("{}: {e}", folder.display());
            }
        }
    }

    /// Put the saves back as they were in a backup. The ones that are there
    /// now are backed up first.
    pub fn restore(&self, place: &Place, id: &str) -> Result<(), String> {
        let _one = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let mut all = self.all(&place.id).into_iter();
        let (folder, manifest) = all
            .find(|(path, _)| name_of(path) == id)
            .ok_or("This backup is no longer there.")?;
        let mut wanted = Vec::new();
        for entry in &manifest.files {
            let mut parts = entry.stored.components();
            let first = parts.next().map(|c| c.as_os_str().to_string_lossy());
            let relative = parts.as_path();
            let root = first.and_then(|c| c.parse::<usize>().ok()).unwrap_or(0);
            let root = place.roots.get(root).filter(|r| r.is_save(relative));
            let bytes = read_limited(&folder.join(&entry.stored), LIMIT).unwrap_or_default();
            let Some(root) = root.filter(|_| hex(&Sha256::digest(&bytes)) == entry.sha256) else {
                return Err(format!(
                    "{} in the backup is damaged. Nothing was restored.",
                    relative.display()
                ));
            };
            wanted.push((root.folder.join(relative), bytes));
        }
        self.copy(place, Reason::Restoring)?;
        for (target, bytes) in &wanted {
            replace(target, bytes)?;
        }
        // A save that did not exist then is in the backup just made.
        for (root, file) in place.files() {
            let file = place.roots[root].folder.join(file);
            if !wanted.iter().any(|(target, _)| *target == file) {
                let _ = fs::remove_file(file);
            }
        }
        Ok(())
    }

    /// Bring over a save of an emulator, in the format of this project. The
    /// emulator's file is only read.
    pub fn import(
        &self,
        place: &Place,
        from: &Path,
        format: Format,
        target: &str,
    ) -> Result<(), String> {
        let _one = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        let bytes = read_limited(from, 1024 * 1024)
            .map_err(|e| format!("Could not read the save. {}: {e}", from.display()))?;
        let converted = format.convert(&bytes)?;
        self.copy(place, Reason::Importing)?;
        replace(&place.roots[0].folder.join(target), &converted)
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn replace(target: &Path, bytes: &[u8]) -> Result<(), String> {
    // Through a link, not in place of it.
    let target = target.canonicalize().unwrap_or_else(|_| target.to_owned());
    let folder = target.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(folder)
        .and_then(|()| write_atomic(&target, bytes, 0o600))
        .map_err(|e| format!("Could not write {}: {e}", target.display()))
}

// ── formats ──────────────────────────────────────────────────────────

/// A save that RMG writes and a recompilation reads. Both keep the raw memory
/// of the cartridge, so no progress is reinterpreted. Sources:
///
/// - mupen64plus-core, `device/cart/flashram.c` and `sram.c`: flash memory is
///   kept in words of the computer's byte order. `eeprom.c`: as it is, and
///   always 2048 bytes long.
/// - N64ModernRuntime, `librecomp/src/pi.cpp`: in the console's byte order,
///   as long as the chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    /// 128 KB of flash memory. `z_sram_NES.c` of zeldaret/mm says where each
    /// file is and how its checksum is made.
    MajorasMask,
    /// 512 bytes of EEPROM, twice the same save. `fox_save.c` of sonicdcer/sf64.
    StarFox64,
}

impl Format {
    /// Only a save the game itself would accept gets through.
    pub fn convert(self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let wrong = || "This save could not be recognised, so nothing was changed.".to_owned();
        match self {
            Self::MajorasMask => {
                if bytes.len() != 0x20000 {
                    return Err(wrong());
                }
                let mut bytes = bytes.to_vec();
                bytes
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .for_each(|word| word.reverse());
                // Both files and their copies.
                let valid = |start: usize| {
                    let save = &bytes[start..start + 0x100c];
                    let sum = |part: &[u8]| part.iter().map(|b| u32::from(*b)).sum::<u32>();
                    let stored = u32::from(u16::from_be_bytes([save[0x100a], save[0x100b]]));
                    &save[0x24..0x2a] == b"ZELDA3" && sum(&save[..0x100a]) & 0xffff == stored
                };
                let found = [0, 0x2000, 0x4000, 0x6000].into_iter().any(valid);
                found.then_some(bytes).ok_or_else(wrong)
            }
            Self::StarFox64 => {
                let bytes = bytes.get(..0x200).ok_or_else(wrong)?;
                let valid = |save: &[u8]| {
                    let sum = save[..0xfe].iter().fold(0u16, |sum, b| {
                        let next = (sum ^ u16::from(*b)) << 1;
                        (next & 0xfe) | (next >> 8 & 1)
                    });
                    u16::from_be_bytes([save[0xfe], save[0xff]]) == (sum & 0xff) | 0x9500
                };
                let found = bytes.as_chunks::<0x100>().0.iter().any(|save| valid(save));
                found.then(|| bytes.to_vec()).ok_or_else(wrong)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        dir: tempfile::TempDir,
        saves: Saves,
    }
    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let saves = Saves::new(dir.path().join("backups"));
            Self { dir, saves }
        }
        fn place(&self) -> Place {
            let patterns = vec![Regex::new("^Save/").unwrap()];
            Place {
                id: "x".into(),
                name: "X".into(),
                roots: vec![Root::new(self.dir.path().join("x"), patterns)],
                largest: None,
            }
        }
        fn write(&self, name: &str, text: &str) {
            let path = self.dir.path().join("x").join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        fn text(&self, name: &str) -> String {
            fs::read_to_string(self.dir.path().join("x").join(name)).unwrap_or_default()
        }
    }

    #[test]
    fn restores_exactly_what_was_there() {
        let f = Fixture::new();
        let place = f.place();
        assert_eq!(f.saves.back_up(&place, Reason::Asked), Ok(None), "no saves");
        f.write("Save/1", "one");
        f.write("settings", "mine");
        let first = f.saves.back_up(&place, Reason::Asked).unwrap().unwrap();
        assert_eq!((first.files, first.bytes), (1, 3));
        assert_eq!(f.saves.back_up(&place, Reason::Played), Ok(None), "same");

        f.write("Save/1", "changed");
        f.write("Save/2", "two");
        f.write("settings", "newer");
        f.saves.restore(&place, &first.id).unwrap();
        assert_eq!(f.text("Save/1"), "one");
        assert_eq!(f.text("Save/2"), "", "did not exist then");
        assert_eq!(f.text("settings"), "newer", "is not a save");
        // What was replaced can come back as well.
        let latest = f.saves.backups("x").remove(0);
        assert_eq!(
            (latest.reason.as_str(), latest.files),
            ("Before restoring a backup", 2)
        );
        f.saves.restore(&place, &latest.id).unwrap();
        assert_eq!(
            (f.text("Save/1"), f.text("Save/2")),
            ("changed".into(), "two".into())
        );
        assert!(f.saves.backups("y").is_empty());
    }

    #[test]
    fn keeps_several_places_apart() {
        let f = Fixture::new();
        let base = f.dir.path().join("x");
        let of = |path: &str| Root::of(base.join(path), base.join("data/cache"));
        let place = Place {
            id: "p".into(),
            name: "P".into(),
            roots: vec![of("data"), of("save*.sav"), of("one.toml"), of("data/deep")],
            largest: Some(5),
        };
        for (name, text) in [
            ("data/deep/a", "a"),
            ("data/cache/b", "b"),
            ("data/huge", "123456"),
            ("save1.sav", "s"),
            ("one.toml", "o"),
            ("one.toml.old", "x"),
            ("other", "x"),
        ] {
            f.write(name, text);
        }
        let backup = f.saves.back_up(&place, Reason::Asked).unwrap().unwrap();
        assert_eq!(backup.files, 3);
        f.write("save1.sav", "new");
        f.write("save2.sav", "new");
        f.saves.restore(&place, &backup.id).unwrap();
        assert_eq!(
            (f.text("save1.sav"), f.text("save2.sav")),
            ("s".into(), "".into())
        );
        assert_eq!(
            (f.text("data/huge"), f.text("other")),
            ("123456".into(), "x".into())
        );
    }

    #[test]
    fn a_damaged_backup_changes_nothing() {
        let f = Fixture::new();
        let place = f.place();
        f.write("Save/1", "one");
        f.write("Save/2", "two");
        let backup = f.saves.back_up(&place, Reason::Asked).unwrap().unwrap();
        let folder = f.dir.path().join("backups").join(&backup.id);
        fs::write(folder.join("000/Save/2"), "twisted").unwrap();
        f.write("Save/1", "now");
        assert!(
            f.saves
                .restore(&place, &backup.id)
                .unwrap_err()
                .contains("damaged")
        );
        assert_eq!(f.text("Save/1"), "now");
        assert!(f.saves.restore(&place, "../x").is_err());
    }

    #[test]
    fn a_manifest_cannot_lead_elsewhere() {
        let f = Fixture::new();
        f.write("Save/1", "one");
        let backup = f.saves.back_up(&f.place(), Reason::Asked).unwrap().unwrap();
        let path = f.dir.path().join("backups").join(&backup.id).join(MANIFEST);
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        manifest["files"][0]["stored"] = "../../outside".into();
        fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        assert!(f.saves.backups("x").is_empty());
    }

    #[test]
    fn keeps_a_limited_number_of_its_own() {
        let f = Fixture::new();
        let place = f.place();
        f.write("Save/1", "first");
        f.saves.back_up(&place, Reason::Asked).unwrap();
        for i in 0..KEEP + 5 {
            f.write("Save/1", &i.to_string());
            f.saves.back_up(&place, Reason::Played).unwrap();
        }
        let left = f.saves.backups("x");
        assert_eq!(left.len(), KEEP + 1);
        assert!(left.iter().any(|b| b.reason == Reason::Asked.text()));
    }

    #[test]
    #[cfg(unix)]
    fn follows_a_linked_save_folder() {
        let f = Fixture::new();
        f.write("Save/1", "one");
        let (inside, away) = (f.dir.path().join("x/Save"), f.dir.path().join("synced"));
        fs::rename(&inside, &away).unwrap();
        std::os::unix::fs::symlink(&away, &inside).unwrap();
        let backup = f.saves.back_up(&f.place(), Reason::Asked).unwrap().unwrap();
        fs::write(away.join("1"), "two").unwrap();
        f.saves.restore(&f.place(), &backup.id).unwrap();
        assert_eq!(fs::read_to_string(away.join("1")).unwrap(), "one");
        assert!(inside.symlink_metadata().unwrap().is_symlink());
    }

    /// As the game writes it, in the console's byte order.
    fn majoras_mask() -> Vec<u8> {
        let mut flash = vec![0u8; 0x20000];
        flash[0x4024..0x402a].copy_from_slice(b"ZELDA3");
        flash[0x4030] = 200;
        let sum: u32 = flash[0x4000..0x500a].iter().map(|b| u32::from(*b)).sum();
        flash[0x500a..0x500c].copy_from_slice(&(sum as u16).to_be_bytes());
        flash
    }

    #[test]
    fn converts_only_a_save_the_game_would_accept() {
        let console = majoras_mask();
        let mut emulator = console.clone();
        emulator
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|word| word.reverse());
        assert_eq!(Format::MajorasMask.convert(&emulator).unwrap(), console);
        assert!(
            Format::MajorasMask.convert(&console).is_err(),
            "already converted"
        );
        emulator[0x4031] ^= 1;
        assert!(Format::MajorasMask.convert(&emulator).is_err(), "damaged");
        assert!(Format::MajorasMask.convert(&[0; 0x20000]).is_err(), "empty");
        assert!(Format::MajorasMask.convert(b"short").is_err());

        // All zero but for the checksum of that.
        let mut eeprom = vec![0u8; 0x800];
        eeprom[0x1fe] = 0x95;
        assert_eq!(Format::StarFox64.convert(&eeprom).unwrap(), eeprom[..0x200]);
        eeprom[0x1fe] = 0;
        assert!(Format::StarFox64.convert(&eeprom).is_err());
    }

    #[test]
    fn an_import_keeps_both_sides() {
        let f = Fixture::new();
        let place = f.place();
        let mut emulator = majoras_mask();
        emulator
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|word| word.reverse());
        let source = f.dir.path().join("game.fla");
        fs::write(&source, &emulator).unwrap();
        f.write("Save/mm", "progress");
        f.saves
            .import(&place, &source, Format::MajorasMask, "Save/mm")
            .unwrap();
        assert_eq!(fs::read(&source).unwrap(), emulator);
        assert_eq!(
            fs::read(place.roots[0].folder.join("Save/mm")).unwrap(),
            majoras_mask()
        );
        let backup = f.saves.backups("x").remove(0);
        f.saves.restore(&place, &backup.id).unwrap();
        assert_eq!(f.text("Save/mm"), "progress");
        fs::write(&source, "not a save").unwrap();
        assert!(
            f.saves
                .import(&place, &source, Format::MajorasMask, "Save/mm")
                .is_err()
        );
        assert_eq!(f.text("Save/mm"), "progress");
    }
}

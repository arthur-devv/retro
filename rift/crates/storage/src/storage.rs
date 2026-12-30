//! The storage itself: where each kind of file goes, and whether that place
//! can be used right now.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{Error, Kind, Result};
use crate::files::{self, clean, exists_above, read_limited, real};
use crate::layout::{Category, GameRef, check_name};
use crate::reference::StorageRef;
use crate::xdg::Dirs;

const VERSION: u32 = 1;
/// Says which storage this is, to every device that uses it.
const MARKER: &str = "storage.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub version: u32,
    pub root: PathBuf,
    /// Categories kept somewhere other than below the root.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub locations: BTreeMap<Category, PathBuf>,
    /// The storage last found at `root`. Without it, an unplugged disk could
    /// not be told from an empty folder.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub volume: String,
    /// Places a category was kept before, while files are still there.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub previous: BTreeMap<Category, Vec<PathBuf>>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Marker {
    version: u32,
    id: String,
    created: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum State {
    Ready,
    /// The folder will be made when you set the storage up.
    Missing,
    NotAFolder,
    ReadOnly,
    /// It was there before. Its disk or share is probably not connected.
    Offline,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub key: Category,
    pub label: &'static str,
    pub path: PathBuf,
    pub state: State,
    /// You chose this place yourself.
    pub custom: bool,
}

#[derive(Debug, Clone)]
pub struct Storage {
    pub dirs: Dirs,
    pub config: Config,
}

impl Storage {
    /// Reads the settings. Creates nothing.
    pub fn open(dirs: Dirs) -> Result<Self> {
        let path = dirs.config_file();
        let config = match read_limited(&path, 1024 * 1024) {
            Ok(bytes) => {
                let config: Config = serde_json::from_slice(&bytes).map_err(|e| {
                    Error::invalid(format!("The storage settings in {} cannot be read: {e}.", path.display()))
                })?;
                if config.version != VERSION {
                    return Err(Error::invalid(format!(
                        "The storage settings in {} were written by a newer version of Rift.",
                        path.display()
                    )));
                }
                config
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config {
                version: VERSION,
                root: dirs.default_root(),
                locations: BTreeMap::new(),
                volume: String::new(),
                previous: BTreeMap::new(),
                unknown: Map::new(),
            },
            Err(e) => return Err(Error::io("read", &path, &e)),
        };
        let storage = Self { dirs, config };
        // Someone may have edited the file.
        storage.check_layout()?;
        Ok(storage)
    }

    fn save(&self) -> Result<()> {
        let text = serde_json::to_vec_pretty(&self.config).map_err(|e| Error::invalid(e.to_string()))?;
        files::write_atomic(&self.dirs.config_file(), &text)
    }

    pub fn root(&self) -> &Path {
        &self.config.root
    }

    pub fn dir(&self, category: Category) -> PathBuf {
        match self.config.locations.get(&category) {
            Some(path) => path.clone(),
            None => self.config.root.join(category.folder()),
        }
    }

    pub fn resolve(&self, reference: &StorageRef) -> PathBuf {
        self.dir(reference.category()).join(reference.path())
    }

    /// The reference for a stored file, or `None` if it is kept elsewhere.
    pub fn reference(&self, path: &Path) -> Option<StorageRef> {
        let path = real(path);
        Category::ALL.iter().find_map(|&c| {
            path.strip_prefix(real(&self.dir(c))).ok().and_then(|p| StorageRef::new(c, p).ok())
        })
    }

    /// Where a game's files of one kind go. The folder may not exist yet: it
    /// is made by whoever first puts something in it. A renamed game keeps the
    /// folder it has.
    pub fn game_dir(&self, category: Category, game: &GameRef) -> Result<PathBuf> {
        if !category.per_game() {
            return Err(Error::invalid(format!("{} are not sorted by game.", category.label())));
        }
        let console = self.dir(category).join(check_name(&game.console)?);
        let ending = format!("-{}", game.tag());
        let known = fs::read_dir(&console).into_iter().flatten().flatten().find(|e| {
            e.file_name().to_str().is_some_and(|n| n == game.tag() || n.ends_with(&ending)) && e.path().is_dir()
        });
        Ok(known.map_or_else(|| console.join(game.folder_name()), |e| e.path()))
    }

    // ── state ────────────────────────────────────────────────────────

    fn marker(&self) -> PathBuf {
        self.config.root.join(Category::Metadata.folder()).join(MARKER)
    }

    fn read_marker(&self) -> Option<Marker> {
        serde_json::from_slice(&read_limited(&self.marker(), 64 * 1024).ok()?).ok()
    }

    /// Set up before, but not there now.
    pub fn offline(&self) -> bool {
        !self.config.volume.is_empty() && self.read_marker().is_none_or(|m| m.id != self.config.volume)
    }

    pub fn ready(&self) -> bool {
        !self.config.volume.is_empty() && !self.offline()
    }

    /// Fail unless files can be stored now.
    pub fn require(&self) -> Result<()> {
        if self.offline() {
            return Err(Error::new(
                Kind::Offline,
                format!("The storage at {} is not connected.", self.config.root.display()),
            ));
        }
        if self.config.volume.is_empty() {
            return Err(Error::new(Kind::NotFound, "Set up the storage folders first."));
        }
        Ok(())
    }

    pub fn folders(&self) -> Vec<Folder> {
        let offline = self.offline();
        Category::ALL
            .iter()
            .map(|&key| {
                let path = self.dir(key);
                let custom = self.config.locations.contains_key(&key);
                let state = if offline && !custom { State::Offline } else { folder_state(&path) };
                Folder { key, label: key.label(), path, state, custom }
            })
            .collect()
    }

    /// Make the folders that are missing. Existing files are left alone.
    /// `replace` accepts that a storage set up before is gone for good.
    pub fn create(&mut self, replace: bool) -> Result<()> {
        if self.offline() && !replace {
            return self.require();
        }
        self.check_layout()?;
        for category in Category::ALL {
            let path = self.dir(*category);
            files::create_dir(&path)?;
            if folder_state(&path) != State::Ready {
                return Err(Error::new(Kind::Io, format!("Rift cannot write to {}.", path.display())));
            }
        }
        let id = match self.read_marker() {
            Some(marker) if marker.version > VERSION => {
                return Err(Error::invalid("This storage was set up by a newer version of Rift."));
            }
            Some(marker) => marker.id,
            None => {
                let marker = Marker { version: VERSION, id: files::unique_id(), created: files::now() };
                let text = serde_json::to_vec_pretty(&marker).map_err(|e| Error::invalid(e.to_string()))?;
                files::write_atomic(&self.marker(), &text)?;
                marker.id
            }
        };
        if self.config.volume != id || !self.dirs.config_file().exists() {
            self.config.volume = id;
            self.save()?;
        }
        Ok(())
    }

    // ── changing places ──────────────────────────────────────────────

    /// Use another folder from now on. Files stay where they are until you
    /// migrate them.
    pub fn set_root(&mut self, root: &Path) -> Result<()> {
        let mut next = self.clone();
        next.config.root = check_location(root, &self.dirs)?;
        next.config.volume = String::new();
        self.adopt(next)
    }

    /// Keep one category elsewhere, or `None` to put it back below the root.
    pub fn set_location(&mut self, category: Category, path: Option<&Path>) -> Result<()> {
        if category == Category::Metadata && path.is_some() {
            return Err(Error::invalid("Metadata describes the whole storage, so it stays in its folder."));
        }
        let mut next = self.clone();
        match path {
            Some(path) => next.config.locations.insert(category, check_location(path, &self.dirs)?),
            None => next.config.locations.remove(&category),
        };
        if next.dir(category) == next.config.root.join(category.folder()) {
            next.config.locations.remove(&category);
        }
        self.adopt(next)
    }

    fn adopt(&mut self, mut next: Self) -> Result<()> {
        next.check_layout()?;
        for &category in Category::ALL {
            let (old, new) = (self.dir(category), next.dir(category));
            // Metadata names this storage, and backups must stay readable
            // from where their origin was recorded.
            if old != new && category != Category::Metadata && holds_files(&old) {
                next.config.previous.entry(category).or_default().push(old);
            }
        }
        next.tidy_previous();
        next.save()?;
        *self = next;
        Ok(())
    }

    fn tidy_previous(&mut self) {
        let current: Vec<PathBuf> = Category::ALL.iter().map(|&c| self.dir(c)).collect();
        for places in self.config.previous.values_mut() {
            places.sort();
            places.dedup();
            places.retain(|p| !current.contains(p) && holds_files(p));
        }
        self.config.previous.retain(|_, places| !places.is_empty());
    }

    /// Stop remembering places that no longer hold anything.
    pub fn forget_empty_places(&mut self) -> Result<()> {
        let before = self.config.previous.clone();
        self.tidy_previous();
        if self.config.previous == before { Ok(()) } else { self.save() }
    }

    /// One category must not be inside another, or files would belong to both.
    fn check_layout(&self) -> Result<()> {
        if !self.config.root.is_absolute() {
            return Err(Error::invalid("The storage folder must be an absolute path."));
        }
        let places: Vec<_> = Category::ALL.iter().map(|&c| (c, real(&self.dir(c)))).collect();
        for (i, (a, at)) in places.iter().enumerate() {
            if !self.dir(*a).is_absolute() {
                return Err(Error::invalid(format!("The folder for {} must be an absolute path.", a.label())));
            }
            for (b, other) in &places[i + 1..] {
                if at.starts_with(other) || other.starts_with(at) {
                    return Err(Error::invalid(format!(
                        "{} and {} cannot share a folder, or be inside one another.",
                        a.label(),
                        b.label()
                    )));
                }
            }
        }
        Ok(())
    }
}

fn holds_files(path: &Path) -> bool {
    walkdir::WalkDir::new(path).into_iter().flatten().any(|e| e.file_type().is_file())
}

fn folder_state(path: &Path) -> State {
    match fs::metadata(path) {
        Err(_) if files::occupied(path) => State::NotAFolder,
        Err(_) => State::Missing,
        Ok(m) if !m.is_dir() => State::NotAFolder,
        Ok(_) if !writable(path) => State::ReadOnly,
        Ok(_) => State::Ready,
    }
}

fn writable(path: &Path) -> bool {
    use rustix::fs::Access;
    rustix::fs::access(path, Access::WRITE_OK | Access::EXEC_OK).is_ok()
}

/// A place Rift may keep files in.
pub fn check_location(path: &Path, dirs: &Dirs) -> Result<PathBuf> {
    let say = |why: &str| Err(Error::invalid(format!("{} cannot be used: {why}", path.display())));
    if !path.is_absolute() || path.to_str().is_none_or(|p| p.contains('\0')) {
        return say("choose a full path.");
    }
    let path = clean(path);
    let at = real(&path);
    if real(&dirs.home).starts_with(&at) {
        return say("choose a folder of its own inside it.");
    }
    let system = ["/proc", "/sys", "/dev", "/run/user", "/boot", "/etc", "/usr", "/bin", "/sbin", "/lib", "/tmp"];
    if system.iter().any(|s| at.starts_with(s)) && !at.starts_with(real(&dirs.home)) {
        return say("it belongs to the system.");
    }
    for own in [dirs.state(), dirs.cache(), dirs.config_home.join("rift")] {
        let own = real(&own);
        if at.starts_with(&own) || own.starts_with(&at) {
            return say("Rift keeps its own settings there.");
        }
    }
    match folder_state(&path) {
        State::Ready => Ok(path),
        State::Missing if exists_above(&path).is_dir() && writable(exists_above(&path)) => Ok(path),
        State::NotAFolder => say("it is not a folder."),
        _ => say("Rift may not write there."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn dirs(home: &Path) -> Dirs {
        Dirs {
            home: home.into(),
            config_home: home.join(".config"),
            data_home: home.join(".local/share"),
            cache_home: home.join(".cache"),
            config_home_set: false,
            proc: home.join("proc"),
        }
    }

    fn temp() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        (dir, home)
    }

    #[test]
    fn creates_the_whole_structure_only_when_asked() {
        let (_dir, home) = temp();
        let mut s = Storage::open(dirs(&home)).unwrap();
        assert!(fs::read_dir(&home).unwrap().next().is_none(), "opening creates nothing");
        assert!(s.folders().iter().all(|f| f.state == State::Missing));
        assert_eq!(s.require().unwrap_err().kind, Kind::NotFound);
        s.create(false).unwrap();
        for folder in ["ROMs", "Updates", "DLC", "Saves/GameSaves", "Saves/SaveStates", "Native", "Emulators", "Firmware",
            "Runtimes", "Mods", "Screenshots", "Backups", "Downloads", "Metadata"] {
            assert!(home.join("Rift").join(folder).is_dir(), "{folder}");
        }
        let again = Storage::open(dirs(&home)).unwrap();
        assert!(again.ready() && again.config.volume == s.config.volume);
        assert_eq!(fs::read_dir(home.join("Rift/ROMs")).unwrap().count(), 0, "no folders for games you do not have");
    }

    #[test]
    fn an_unplugged_disk_is_not_an_empty_storage() {
        let (_dir, home) = temp();
        let mut s = Storage::open(dirs(&home)).unwrap();
        s.set_root(&home.join("disk/Rift")).unwrap();
        s.create(false).unwrap();
        fs::rename(home.join("disk"), home.join("unplugged")).unwrap();
        fs::create_dir(home.join("disk")).unwrap();
        assert!(s.offline() && s.folders().iter().all(|f| f.state == State::Offline));
        assert_eq!(s.create(false).unwrap_err().kind, Kind::Offline);
        assert_eq!(fs::read_dir(home.join("disk")).unwrap().count(), 0, "nothing written to the mount point");
        fs::remove_dir(home.join("disk")).unwrap();
        fs::rename(home.join("unplugged"), home.join("disk")).unwrap();
        assert!(s.ready());
    }

    #[test]
    fn refuses_places_that_would_hurt() {
        let (_dir, home) = temp();
        let mut s = Storage::open(dirs(&home)).unwrap();
        s.create(false).unwrap();
        fs::write(home.join("file"), "").unwrap();
        for bad in ["/", "/usr/games", "relative", home.to_str().unwrap(), home.parent().unwrap().to_str().unwrap(),
            home.join("file").to_str().unwrap(), home.join(".config/rift").to_str().unwrap(), home.join(".config").to_str().unwrap()] {
            assert!(s.set_root(Path::new(bad)).is_err(), "{bad}");
        }
        // Inside, around or the same as another category.
        for bad in ["Rift/ROMs", "Rift/ROMs/dlc", "Rift", "Rift/Saves"] {
            assert!(s.set_location(Category::Dlc, Some(&home.join(bad))).is_err(), "{bad}");
        }
        std::os::unix::fs::symlink(home.join("Rift/ROMs"), home.join("link")).unwrap();
        assert!(s.set_location(Category::Dlc, Some(&home.join("link"))).is_err(), "the same place by another name");
        assert_eq!(s.config, Storage::open(dirs(&home)).unwrap().config, "nothing was saved");
    }

    #[test]
    fn remembers_places_that_still_hold_files() {
        let (_dir, home) = temp();
        let mut s = Storage::open(dirs(&home)).unwrap();
        s.create(false).unwrap();
        fs::write(home.join("Rift/Mods/a"), "x").unwrap();
        s.set_location(Category::Mods, Some(&home.join("Mods"))).unwrap();
        s.set_location(Category::Dlc, Some(&home.join("DLC"))).unwrap();
        assert_eq!(s.config.previous, BTreeMap::from([(Category::Mods, vec![home.join("Rift/Mods")])]));
        assert!(home.join("Rift/Mods/a").exists(), "nothing moved");
        s.set_location(Category::Mods, None).unwrap();
        assert!(s.config.previous.is_empty() && !s.config.locations.contains_key(&Category::Mods));
    }

    #[test]
    fn never_replaces_settings_it_cannot_read() {
        let (_dir, home) = temp();
        let file = dirs(&home).config_file();
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        for text in ["{ broken", r#"{"version": 9, "root": "/x"}"#, r#"{"version": 1, "root": "relative"}"#] {
            fs::write(&file, text).unwrap();
            assert!(Storage::open(dirs(&home)).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), text);
        }
    }

    #[test]
    fn a_renamed_game_keeps_its_folder() {
        let (_dir, home) = temp();
        let s = Storage::open(dirs(&home)).unwrap();
        let mut game = GameRef { console: "nds".into(), id: "nds/a".into(), title: "Old".into() };
        let first = s.game_dir(Category::Mods, &game).unwrap();
        assert!(!first.exists(), "made only when needed");
        fs::create_dir_all(&first).unwrap();
        game.title = "New".into();
        assert_eq!(s.game_dir(Category::Mods, &game).unwrap(), first);
        assert!(s.game_dir(Category::Roms, &game).is_err());
        game.console = "../..".into();
        assert!(s.game_dir(Category::Mods, &game).is_err());
    }
}

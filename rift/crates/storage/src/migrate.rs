//! Brings an existing library into the storage, and back out again.
//!
//! A plan lists every file before anything happens. Applying it:
//!
//! 1. checks that nothing changed since the preview and nothing is in use,
//! 2. backs up saves and settings,
//! 3. moves the files. On one disk that is a rename, which copies nothing.
//!    To another disk it is a copy that is read back and compared, and the
//!    originals stay until every copy is safe,
//! 4. points the library at the new places and checks that it still finds
//!    every game under the same ID,
//! 5. only then deletes copied originals and leaves a link at each old folder.
//!
//! The plan is also the journal. Which files have moved can be seen from
//! where they are, so an interrupted migration needs no other record than how
//! far it got: before step 5 it is put back, from step 5 on it is finished.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::adapters::Adapter;
use crate::classify::{FileKind, classify, console, save_kind, suffix};
use crate::error::{Error, Kind, Result};
use crate::files::{self, Task, clean, copy_new, device, human, identical, modified, occupied, read_limited, real, rename_new};
use crate::layout::{Category, check_name};
use crate::library::{self, Library, Source};
use crate::saves::{self, Origin};
use crate::storage::Storage;
use crate::usage::NativeInstall;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Below the unit's source.
    from: PathBuf,
    to: PathBuf,
    size: u64,
    modified: i128,
    link: Option<PathBuf>,
}

/// One folder that moves as a whole, or not at all.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unit {
    category: Category,
    /// Empty for a category that moved to another place.
    console: String,
    name: String,
    source: PathBuf,
    /// What the library calls the source, which may be a link to it.
    alias: PathBuf,
    target: PathBuf,
    items: Vec<Item>,
    /// Every folder below the source, outermost first.
    folders: Vec<PathBuf>,
    bytes: u64,
    games: usize,
    saves: usize,
    /// The target is on another disk.
    copy: bool,
    /// The target did not exist, so whatever is there later came with it.
    fresh: bool,
    /// Why it cannot move.
    blocked: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    version: u32,
    pub id: String,
    created: u64,
    volume: String,
    library: Option<(bool, PathBuf)>,
    /// Leave a link where each folder was.
    link: bool,
    units: Vec<Unit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// A preview. Nothing has happened.
    Planned,
    Moving,
    /// The library uses the new places. Only leftovers are being removed.
    Finishing,
    Done,
    /// Files are being put back.
    Undoing,
    Undone,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: Phase,
    /// The backup made before files moved.
    pub backup: Option<String>,
    /// What needs a look, such as an original that was kept.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub created: u64,
    pub games: usize,
    pub bytes: u64,
    #[serde(flatten)]
    pub progress: Progress,
}

// ── what the preview shows ───────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Line {
    pub name: String,
    pub bytes: u64,
    pub files: usize,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct UnitPreview {
    /// What to pass to plan only some of them.
    pub key: String,
    pub console: String,
    pub name: String,
    pub source: PathBuf,
    pub target: PathBuf,
    pub games: usize,
    pub files: usize,
    pub saves: usize,
    pub bytes: u64,
    pub copy: bool,
    pub blocked: Option<String>,
    /// Everything directly inside the source.
    pub entries: Vec<Line>,
    /// Updates and DLC that go to a folder of their own.
    pub sorted: Vec<Line>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub id: String,
    pub units: Vec<UnitPreview>,
    pub games: usize,
    pub files: usize,
    pub bytes: u64,
    pub link: bool,
    /// Saves and settings that are copied to Backups first.
    pub backups: Vec<Line>,
    pub backup_bytes: u64,
    /// The library file, and how many entries change in it.
    pub library: Option<(PathBuf, u64)>,
    /// Settings of other programs that name an old folder. They are not
    /// changed, and the links keep them working.
    pub mentions: Vec<PathBuf>,
    /// Programs using the files now.
    pub busy: Vec<String>,
    /// Space the copies need, and what is free there.
    pub needed: u64,
    pub free: u64,
    /// Why it cannot be applied as it is.
    pub problem: Option<String>,
}

// ── making a plan ────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Options {
    /// Only units with these keys: a console, or `:mods` for a category that
    /// was kept elsewhere. Empty for everything.
    pub consoles: Vec<String>,
    /// Leave a link where each folder was.
    pub link: bool,
    /// Games that would stop working if they moved.
    pub installed: Vec<NativeInstall>,
}

fn key(category: Category, console: &str) -> String {
    if console.is_empty() { format!(":{category}") } else { console.into() }
}

fn blocked_folder(source: &Path, storage: &Storage, installed: &[NativeInstall]) -> Option<String> {
    let dirs = &storage.dirs;
    let home = real(&dirs.home);
    let personal = ["Desktop", "Documents", "Downloads", "Music", "Pictures", "Public", "Templates", "Videos"];
    let owns = [&dirs.config_home, &dirs.data_home, &dirs.cache_home, &dirs.state(), &dirs.home];
    if owns.iter().any(|d| real(d).starts_with(source)) || personal.iter().any(|p| home.join(p) == source) {
        return Some("The games are in a folder that holds other files too. Give them a folder of their own first.".into());
    }
    if let Some(game) = installed.iter().find(|n| real(&n.path).starts_with(source)) {
        return Some(format!("{} keeps {} in this folder. Give your ROMs a folder of their own first.", game.owner, game.name));
    }
    if source.parent().is_none_or(|p| device(p) != device(source)) {
        return Some("The folder is a whole disk. Rift only moves folders on it.".into());
    }
    None
}

/// Every file below a folder, or why the folder cannot be moved whole.
fn walk(source: &Path) -> std::result::Result<(Vec<Item>, Vec<PathBuf>), String> {
    let disk = device(source);
    let (mut items, mut folders) = (Vec::new(), Vec::new());
    for entry in WalkDir::new(source).min_depth(1).sort_by_file_name() {
        let entry = entry.map_err(|e| format!("Not everything in it can be read: {e}."))?;
        let from = entry.path().strip_prefix(source).expect("below the source").to_owned();
        let shown = from.display();
        if from.to_str().is_none() {
            return Err(format!("The name of {shown} is not valid text. Rename it first."));
        }
        let meta = entry.metadata().map_err(|e| format!("{shown} cannot be read: {e}."))?;
        if entry.file_type().is_dir() {
            if Some(meta.dev()) != disk {
                return Err(format!("Another disk is mounted at {shown}."));
            }
            folders.push(from);
            continue;
        }
        let mut link = None;
        if entry.file_type().is_symlink() {
            let to = fs::read_link(entry.path()).map_err(|e| format!("{shown} cannot be read: {e}."))?;
            let leads = clean(&entry.path().parent().unwrap_or(source).join(&to));
            // It must lead to the same file from the new place.
            if to.is_absolute() == leads.starts_with(source) {
                return Err(format!("{shown} is a link that would break."));
            }
            link = Some(to);
        } else if !entry.file_type().is_file() {
            return Err(format!("{shown} is not a regular file."));
        }
        items.push(Item { to: PathBuf::new(), size: meta.len(), modified: modified(&meta), link, from });
    }
    Ok((items, folders))
}

/// Reads only. The plan is kept, so that what is applied is what you saw.
pub fn plan(storage: &Storage, source: Option<&Source>, library: &Library, options: &Options, task: &Task) -> Result<Plan> {
    storage.require()?;
    if let Some(open) = unfinished(storage) {
        return Err(Error::new(Kind::Conflict, format!("The migration {open} was interrupted. Finish that first.")));
    }
    let mut wanted: Vec<(Category, String, String, PathBuf, PathBuf)> = Vec::new();
    for shelf in &library.shelves {
        let target = storage.dir(Category::Roms).join(check_name(&shelf.console)?);
        wanted.push((Category::Roms, shelf.console.clone(), shelf.name.clone(), shelf.folder.clone(), target));
    }
    for (&category, places) in &storage.config.previous {
        for place in places {
            if category == Category::Roms {
                // Consoles the library does not read.
                for entry in fs::read_dir(place).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if !library.shelves.iter().any(|s| real(&s.folder) == real(&entry.path())) {
                        wanted.push((category, name.clone(), name.clone(), entry.path(), storage.dir(category).join(name)));
                    }
                }
            } else {
                wanted.push((category, String::new(), category.label().into(), place.clone(), storage.dir(category)));
            }
        }
    }
    if !options.consoles.is_empty() {
        wanted.retain(|w| options.consoles.contains(&key(w.0, &w.1)));
    }

    let known: HashSet<PathBuf> = library.games.iter().map(|g| real(&g.file)).collect();
    let titles: BTreeMap<String, &library::Game> = library
        .games
        .iter()
        .filter_map(|g| Some((classify(&g.file, console(&g.game.console)).title?, g)))
        .collect();
    let mut units: Vec<Unit> = Vec::new();
    let mut taken = HashSet::new();
    let count = wanted.len() as u64;
    for (i, (category, console_id, name, alias, target)) in wanted.into_iter().enumerate() {
        task.check()?;
        task.say(&format!("Looking at {name}"), i as u64, count);
        let source = real(&alias);
        if source == real(&target) {
            continue; // Already there.
        }
        let mut unit = Unit {
            category,
            console: console_id,
            name,
            alias,
            copy: device(&source) != device(&target),
            fresh: !occupied(&target),
            source,
            target,
            items: vec![],
            folders: vec![],
            bytes: 0,
            games: 0,
            saves: 0,
            blocked: None,
        };
        let root = real(storage.root());
        let target = real(&unit.target);
        if !unit.source.is_dir() {
            unit.blocked = Some("The folder is not there.".into());
        } else if let Some(why) = blocked_folder(&unit.source, storage, &options.installed) {
            unit.blocked = Some(why);
        } else if root.starts_with(&unit.source) || target.starts_with(&unit.source) || unit.source.starts_with(&target) {
            unit.blocked = Some("The storage is inside this folder.".into());
        } else {
            match walk(&unit.source) {
                Err(why) => unit.blocked = Some(why),
                Ok((items, folders)) => (unit.items, unit.folders) = (items, folders),
            }
        }
        // What a link leads to has to stay where the link expects it.
        let linked: HashSet<PathBuf> = unit
            .items
            .iter()
            .filter_map(|i| Some(clean(&unit.source.join(&i.from).parent()?.join(i.link.as_ref()?))))
            .collect();
        for item in &mut unit.items {
            let path = unit.source.join(&item.from);
            let game = known.contains(&path);
            unit.bytes += item.size;
            unit.games += usize::from(game);
            unit.saves += usize::from(save_kind(&path).is_some());
            item.to = unit.target.join(&item.from);
            if category == Category::Roms && !game && item.link.is_none() && !linked.iter().any(|l| path.starts_with(l)) {
                // Updates and DLC lying among the games.
                let class = classify(&path, console(&unit.console));
                let place = match class.kind {
                    FileKind::Update => Some(Category::Updates),
                    FileKind::Dlc => Some(Category::Dlc),
                    _ => None,
                };
                if let (Some(place), Some(game)) = (place, class.title.and_then(|t| titles.get(&t))) {
                    if let (Ok(folder), Some(name)) = (storage.game_dir(place, &game.game), item.from.file_name()) {
                        item.to = folder.join(name);
                    }
                }
            }
            if unit.blocked.is_none() && (occupied(&item.to) || !taken.insert(item.to.clone())) {
                unit.blocked = Some(format!("{} exists already.", item.to.display()));
            }
        }
        units.push(unit);
    }
    let sources: Vec<PathBuf> = units.iter().map(|u| u.source.clone()).collect();
    for (i, unit) in units.iter_mut().enumerate() {
        let shares = |s: &PathBuf| s.starts_with(&unit.source) || unit.source.starts_with(s);
        if sources.iter().enumerate().any(|(j, s)| i != j && shares(s)) {
            unit.blocked = Some("Several consoles share this folder. Give each one its own first.".into());
        }
    }
    let plan = Plan {
        version: 1,
        id: (0..)
            .map(|n| format!("{}{}", files::stamp(files::now()), if n == 0 { String::new() } else { format!("-{n}") }))
            .find(|id| !folder(storage, id).exists())
            .expect("names do not run out"),
        created: files::now(),
        volume: storage.config.volume.clone(),
        library: source.map(|s| {
            let path = std::path::absolute(s.path()).unwrap_or_else(|_| s.path().into());
            (matches!(s, Source::Config(_)), path)
        }),
        link: options.link,
        units,
    };
    discard_previews(storage);
    write(&folder(storage, &plan.id).join("plan.json"), &plan)?;
    set_progress(storage, &plan.id, &Progress { phase: Phase::Planned, backup: None, warnings: vec![] })?;
    Ok(plan)
}

fn origins(storage: &Storage, adapters: &[Adapter], plan: &Plan) -> Vec<Origin> {
    let mut all = saves::emulator_origins(adapters, &storage.dirs);
    for unit in plan.active() {
        let saves = matches!(unit.category, Category::GameSaves | Category::SaveStates);
        let label = if saves { unit.name.clone() } else { format!("Saves beside {} games", unit.name) };
        all.extend(Origin::collect(label, &unit.source, |e| saves || save_kind(e.path()).is_some()));
    }
    let json = |e: &walkdir::DirEntry| e.depth() == 1 && suffix(e.path()) == "json";
    all.extend(Origin::collect("Rift settings and progress", &storage.dirs.config_home.join("retro/retro"), json));
    all.extend(Origin::collect("Storage settings", &storage.dirs.config_home.join("rift"), json));
    if let Some((_, path)) = &plan.library {
        all.extend(Origin::collect("Library", path, |_| true));
    }
    all
}

/// Settings of other programs that name one of these folders.
fn mentions(storage: &Storage, adapters: &[Adapter], sources: &[&Path]) -> Vec<PathBuf> {
    let dirs = &storage.dirs;
    let mut places: Vec<PathBuf> = adapters.iter().flat_map(|a| a.existing(&a.config, dirs)).collect();
    places.push(dirs.data_home.join("com.recomplauncher.app/library.json"));
    places.push(dirs.data_home.join("pegasus-launcher/systems.json"));
    places.push(dirs.config_home.join("pegasus-frontend"));
    // Some only name the folder above, which holds every console.
    let names: HashSet<&[u8]> = sources
        .iter()
        .map(|s| s.parent().filter(|p| p.components().count() > 3).unwrap_or(s))
        .map(|p| p.as_os_str().as_encoded_bytes())
        .collect();
    let mut found = Vec::new();
    for place in places {
        for entry in WalkDir::new(place).max_depth(2).into_iter().flatten().filter(|e| e.file_type().is_file()) {
            let text = ["ini", "toml", "json", "cfg", "conf", "xml", "yml", "txt"].contains(&suffix(entry.path()).as_str());
            if text && !found.contains(&entry.path().to_owned()) {
                let bytes = read_limited(entry.path(), 16 * 1024 * 1024).unwrap_or_default();
                if names.iter().any(|n| bytes.windows(n.len()).any(|w| w == *n)) {
                    found.push(entry.into_path());
                }
            }
        }
    }
    found
}

impl Plan {
    fn active(&self) -> impl Iterator<Item = &Unit> {
        self.units.iter().filter(|u| u.blocked.is_none())
    }
    fn source(&self) -> Option<Source> {
        self.library.as_ref().map(|(config, path)| if *config { Source::Config(path.clone()) } else { Source::Export(path.clone()) })
    }
    /// Where a file or folder is after this migration. For anything else that
    /// remembers paths, such as the program that starts a native game.
    pub fn moved(&self, path: &Path) -> Option<PathBuf> {
        let unit = self.active().find(|u| path.starts_with(&u.alias) || path.starts_with(&u.source))?;
        let below = path.strip_prefix(&unit.alias).or_else(|_| path.strip_prefix(&unit.source)).ok()?;
        if below.as_os_str().is_empty() {
            return Some(unit.target.clone());
        }
        let item = unit.items.iter().find(|i| i.from == below).map(|i| i.to.clone());
        Some(item.unwrap_or_else(|| unit.target.join(below)))
    }
    /// The way back after an undo, by the name the library used.
    pub fn came_from(&self, path: &Path) -> Option<PathBuf> {
        self.active().find_map(|u| {
            if path == u.target {
                return Some(u.alias.clone());
            }
            let item = u.items.iter().find(|i| i.to == path).map(|i| u.alias.join(&i.from));
            // Something added later stays, unless the whole folder went back.
            let gone = u.fresh || !path.exists();
            item.or_else(|| path.strip_prefix(&u.target).ok().filter(|_| gone).map(|p| u.alias.join(p)))
        })
    }
    fn total(&self) -> u64 {
        self.active().map(|u| u.bytes).sum()
    }
    fn sources(&self) -> Vec<PathBuf> {
        self.active().map(|u| u.source.clone()).collect()
    }

    /// Space needed on each disk, with a folder on it.
    fn needs(&self, storage: &Storage, backup: u64) -> Vec<(u64, PathBuf)> {
        let mut disks: BTreeMap<Option<u64>, (u64, PathBuf)> = BTreeMap::new();
        let place = storage.dir(Category::Backups);
        disks.insert(device(&place), (backup, place));
        for unit in self.active().filter(|u| u.copy) {
            disks.entry(device(&unit.target)).or_insert((0, unit.target.clone())).0 += unit.bytes;
        }
        disks.into_values().collect()
    }

    pub fn preview(&self, storage: &Storage, adapters: &[Adapter]) -> Result<Preview> {
        let origins = origins(storage, adapters, self);
        let backup_bytes = origins.iter().map(|o| o.bytes).sum();
        let mut tightest = (0, u64::MAX);
        for (needed, place) in self.needs(storage, backup_bytes) {
            let free = files::space(&place)?.0;
            if free.saturating_sub(needed) < tightest.1.saturating_sub(tightest.0) || tightest.1 == u64::MAX {
                tightest = (needed, free);
            }
        }
        let sources = self.sources();
        let busy = files::users_of(&sources, &storage.dirs.proc);
        let problem = if self.active().next().is_none() {
            Some(if self.units.is_empty() { "Everything is in the storage already." } else { "None of the folders can be moved as they are." }.into())
        } else if !busy.is_empty() {
            Some(format!("Close {} first. It is using these files.", busy.join(", ")))
        } else if tightest.0 > tightest.1 {
            Some(format!("This needs {}, and {} is free.", human(tightest.0), human(tightest.1)))
        } else {
            None
        };
        Ok(Preview {
            id: self.id.clone(),
            units: self.units.iter().map(Unit::preview).collect(),
            games: self.active().map(|u| u.games).sum(),
            files: self.active().map(|u| u.items.len()).sum(),
            bytes: self.total(),
            link: self.link,
            backups: origins.iter().map(|o| Line { name: o.label.clone(), bytes: o.bytes, files: o.files.len() }).collect(),
            backup_bytes,
            library: match self.source() {
                Some(s) => Some((s.path().into(), library::follow(&s, &|p| self.moved(p), false)?)),
                None => None,
            },
            mentions: mentions(storage, adapters, &sources.iter().map(PathBuf::as_path).collect::<Vec<_>>()),
            busy,
            needed: tightest.0,
            free: tightest.1,
            problem,
        })
    }
}

impl Unit {
    fn preview(&self) -> UnitPreview {
        let mut entries: BTreeMap<String, (u64, usize)> = BTreeMap::new();
        let mut sorted = Vec::new();
        for item in &self.items {
            if item.to == self.target.join(&item.from) {
                let first = item.from.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned());
                let entry = entries.entry(first.unwrap_or_default()).or_default();
                (entry.0, entry.1) = (entry.0 + item.size, entry.1 + 1);
            } else {
                sorted.push(Line { name: item.to.to_string_lossy().into(), bytes: item.size, files: 1 });
            }
        }
        UnitPreview {
            key: key(self.category, &self.console),
            console: self.console.clone(),
            name: self.name.clone(),
            source: self.alias.clone(),
            target: self.target.clone(),
            games: self.games,
            files: self.items.len(),
            saves: self.saves,
            bytes: self.bytes,
            copy: self.copy,
            blocked: self.blocked.clone(),
            entries: entries.into_iter().map(|(name, (bytes, files))| Line { name, bytes, files }).collect(),
            sorted,
        }
    }
}

// ── the record on disk ───────────────────────────────────────────────

fn folder(storage: &Storage, id: &str) -> PathBuf {
    storage.dirs.state().join("migrations").join(id)
}

fn write<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let text = serde_json::to_vec(value).map_err(|e| Error::invalid(e.to_string()))?;
    files::write_atomic(path, &text)
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = read_limited(path, 256 * 1024 * 1024).map_err(|e| Error::io("read", path, &e))?;
    serde_json::from_slice(&bytes).map_err(|e| Error::invalid(format!("{} is damaged: {e}.", path.display())))
}

fn set_progress(storage: &Storage, id: &str, progress: &Progress) -> Result<()> {
    write(&folder(storage, id).join("progress.json"), progress)
}

pub fn load(storage: &Storage, id: &str) -> Result<(Plan, Progress)> {
    let folder = folder(storage, check_name(id)?);
    let plan: Plan = read(&folder.join("plan.json"))?;
    if plan.version != 1 {
        return Err(Error::invalid(format!("The migration {id} was made by a newer version of Rift.")));
    }
    Ok((plan, read(&folder.join("progress.json"))?))
}

/// Newest first, without previews that were never applied.
pub fn history(storage: &Storage) -> Vec<Record> {
    let mut ids: Vec<String> = fs::read_dir(storage.dirs.state().join("migrations"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    ids.sort_by(|a, b| b.cmp(a));
    ids.iter()
        .filter_map(|id| load(storage, id).ok())
        .filter(|(_, progress)| progress.phase != Phase::Planned)
        .map(|(plan, progress)| Record {
            games: plan.active().map(|u| u.games).sum(),
            bytes: plan.total(),
            created: plan.created,
            id: plan.id,
            progress,
        })
        .collect()
}

/// The migration that was interrupted. One whose record cannot be read
/// counts, because files may be anywhere: `recover` says what is wrong.
pub fn unfinished(storage: &Storage) -> Option<String> {
    let folders = fs::read_dir(storage.dirs.state().join("migrations")).into_iter().flatten().flatten();
    let mut ids: Vec<String> = folders.filter_map(|e| e.file_name().into_string().ok()).collect();
    ids.sort_by(|a, b| b.cmp(a));
    ids.into_iter().find(|id| {
        // The progress is written after the plan and before any file moves.
        occupied(&folder(storage, id).join("progress.json"))
            && load(storage, id).map_or(true, |(_, p)| matches!(p.phase, Phase::Moving | Phase::Finishing | Phase::Undoing))
    })
}

fn discard_previews(storage: &Storage) {
    for entry in fs::read_dir(storage.dirs.state().join("migrations")).into_iter().flatten().flatten() {
        let id = entry.file_name().to_string_lossy().into_owned();
        if load(storage, &id).is_ok_and(|(_, p)| p.phase == Phase::Planned) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

// ── moving ───────────────────────────────────────────────────────────

/// Move one file to a place where nothing is. To another disk this leaves the
/// original, which is removed later.
fn carry(from: &Path, to: &Path, link: Option<&Path>, copy: bool, task: &Task, each: &mut dyn FnMut(u64)) -> Result<()> {
    if let Some(folder) = to.parent() {
        files::create_dir(folder)?;
    }
    if !copy {
        return rename_new(from, to).map_err(|e| Error::io("move", from, &e));
    }
    match link {
        Some(leads) => symlink(leads, to).map_err(|e| Error::io("create", to, &e)),
        None => copy_new(from, to, task, each).map(drop),
    }
}

/// Is this still the file the preview saw?
fn unchanged(path: &Path, item: &Item) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.len() == item.size && modified(&m) == item.modified)
}

/// Everything that must be true before the first file moves.
fn check(storage: &Storage, adapters: &[Adapter], plan: &Plan) -> Result<Vec<Origin>> {
    storage.require()?;
    let stale = || Error::new(Kind::Conflict, "Files changed since the preview. Look at a new preview first.");
    if plan.volume != storage.config.volume || plan.active().any(|u| !u.target.starts_with(storage.dir(u.category))) {
        return Err(stale());
    }
    let origins = origins(storage, adapters, plan);
    if let Some(problem) = plan.preview(storage, adapters)?.problem {
        let kind = if files::users_of(&plan.sources(), &storage.dirs.proc).is_empty() { Kind::Conflict } else { Kind::InUse };
        return Err(Error::new(kind, problem));
    }
    for unit in plan.active() {
        let (now, _) = walk(&unit.source).map_err(|_| stale())?;
        let same = |(a, b): (&Item, &Item)| (&a.from, a.size, a.modified, &a.link) == (&b.from, b.size, b.modified, &b.link);
        if now.len() != unit.items.len() || !now.iter().zip(&unit.items).all(same) || real(&unit.alias) != unit.source {
            return Err(stale());
        }
        if unit.items.iter().any(|i| occupied(&i.to)) {
            return Err(stale());
        }
    }
    Ok(origins)
}

/// Do what the preview said. On any failure everything is put back.
pub fn apply(storage: &mut Storage, adapters: &[Adapter], id: &str, task: &Task) -> Result<Progress> {
    let (plan, mut progress) = load(storage, id)?;
    if progress.phase != Phase::Planned {
        return Err(Error::new(Kind::Conflict, "This migration was applied before."));
    }
    if let Some(open) = unfinished(storage) {
        return Err(Error::new(Kind::Conflict, format!("The migration {open} was interrupted. Finish that first.")));
    }
    task.say("Checking that nothing changed", 0, 0);
    let origins = check(storage, adapters, &plan)?;
    if !origins.is_empty() {
        progress.backup = Some(saves::back_up(storage, "Before moving the library", &origins, task)?.id);
    }
    progress.phase = Phase::Moving;
    set_progress(storage, id, &progress)?;
    let moved = move_all(storage, &plan, task).and_then(|()| {
        // The record must not get ahead of the files.
        files::settle(plan.active().flat_map(|u| [u.source.as_path(), u.target.as_path()]));
        progress.phase = Phase::Finishing;
        set_progress(storage, id, &progress)
    });
    if let Err(e) = moved {
        // Said first, so that a second failure does not hide the first.
        let why = Error::new(e.kind, format!("{} Everything was put back.", e.message));
        put_back(storage, &plan, progress, &task.unstoppable()).map_err(|again| {
            Error::new(again.kind, format!("{} Putting the files back also failed: {again} No file was deleted. Try again from Storage.", e.message))
        })?;
        return Err(why);
    }
    finish(storage, &plan, progress, &task.unstoppable())
}

fn move_all(storage: &Storage, plan: &Plan, task: &Task) -> Result<()> {
    let before = plan.source().map(|s| Library::load(&s)).transpose()?;
    let (mut done, total) = (0, plan.total());
    for unit in plan.active() {
        files::create_dir(&unit.target)?;
        for below in &unit.folders {
            files::create_dir(&unit.target.join(below))?;
        }
        for item in &unit.items {
            task.check()?;
            task.say(&format!("Moving {}", unit.name), done, total);
            let mut seen = 0;
            carry(&unit.source.join(&item.from), &item.to, item.link.as_deref(), unit.copy, task, &mut |n| {
                seen += n;
                task.say(&format!("Copying {}", unit.name), done + seen, total);
            })?;
            if !unchanged(&item.to, item) && item.link.is_none() {
                return Err(Error::new(Kind::Corrupt, format!("{} is not what was moved.", item.to.display())));
            }
            done += item.size;
        }
    }
    // A game may have saved while other files were copied. The library must
    // not go on with the older save.
    for unit in plan.active().filter(|u| u.copy) {
        if let Some(item) = unit.items.iter().find(|i| !unchanged(&unit.source.join(&i.from), i)) {
            let path = unit.source.join(&item.from);
            return Err(Error::new(Kind::InUse, format!("{} changed while the library was moved.", path.display())));
        }
    }
    let (Some(source), Some(before)) = (plan.source(), before) else { return Ok(()) };
    task.say("Updating the library", total, total);
    let copy = folder(storage, &plan.id).join("library.json.before");
    if !copy.exists() {
        copy_new(source.path(), &copy, task, &mut |_| {})?;
    }
    library::follow(&source, &|p| plan.moved(p), true)?;
    // The library must find every game it found before, by the same ID.
    let after: BTreeMap<String, PathBuf> = Library::load(&source)?.games.into_iter().map(|g| (g.game.id, g.file)).collect();
    for game in &before.games {
        let was_there = plan.moved(&game.file).map_or_else(|| game.file.exists(), |p| p.exists());
        if was_there && !after.get(&game.game.id).is_some_and(|p| p.exists()) {
            return Err(Error::new(Kind::Corrupt, format!("The library would lose {}.", game.game.title)));
        }
    }
    Ok(())
}

/// Remove what is left at the old places. Can be repeated after a crash.
fn finish(storage: &mut Storage, plan: &Plan, mut progress: Progress, task: &Task) -> Result<Progress> {
    for unit in plan.active() {
        task.say(&format!("Tidying up {}", unit.name), 0, 0);
        for item in unit.items.iter().filter(|_| unit.copy) {
            let from = unit.source.join(&item.from);
            // Only an original whose verified copy is in place.
            if !occupied(&from) || fs::symlink_metadata(&unit.source).is_ok_and(|m| m.is_symlink()) {
                continue;
            }
            if !occupied(&item.to) || !unchanged(&from, item) || fs::remove_file(&from).is_err() {
                progress.warnings.push(format!("{} was kept, because it changed or could not be deleted.", from.display()));
            }
        }
        let there = fs::symlink_metadata(&unit.source).ok();
        if there.as_ref().is_some_and(|m| !m.is_dir()) {
            continue;
        }
        for below in unit.folders.iter().rev() {
            let _ = fs::remove_dir(unit.source.join(below));
        }
        // Without the folder, it stopped just before making the link.
        if there.is_some() && fs::remove_dir(&unit.source).is_err() {
            progress.warnings.push(format!("{} was kept, because it is not empty.", unit.source.display()));
        } else if plan.link && !unit.console.is_empty() {
            if let Err(e) = symlink(&unit.target, &unit.source) {
                progress.warnings.push(format!("Could not leave a link at {}: {e}.", unit.source.display()));
            }
        }
    }
    progress.phase = Phase::Done;
    set_progress(storage, &plan.id, &progress)?;
    // Only bookkeeping, so it must not turn a finished move into a failure.
    let _ = storage.forget_empty_places();
    Ok(progress)
}

// ── putting back ─────────────────────────────────────────────────────

/// Bring every file back to where it came from. Can be repeated: each file is
/// judged by where it is. Files that were added to a moved folder since, such
/// as new saves, come along.
fn put_back(storage: &Storage, plan: &Plan, mut progress: Progress, task: &Task) -> Result<Progress> {
    reachable(plan)?;
    progress.phase = Phase::Undoing;
    set_progress(storage, &plan.id, &progress)?;
    let (mut done, total) = (0, plan.total());
    for unit in plan.active() {
        task.say(&format!("Putting back {}", unit.name), done, total);
        if fs::symlink_metadata(&unit.source).is_ok_and(|m| m.is_symlink()) {
            if real(&unit.source) != real(&unit.target) {
                return Err(Error::new(Kind::Conflict, format!("{} leads somewhere else now.", unit.source.display())));
            }
            fs::remove_file(&unit.source).map_err(|e| Error::io("remove the link", &unit.source, &e))?;
        }
        files::create_dir(&unit.source)?;
        for below in &unit.folders {
            files::create_dir(&unit.source.join(below))?;
        }
        let mut back: Vec<(PathBuf, PathBuf, Option<PathBuf>)> =
            unit.items.iter().map(|i| (i.to.clone(), unit.source.join(&i.from), i.link.clone())).collect();
        {
            let planned: HashSet<&Path> = unit.items.iter().map(|i| i.to.as_path()).collect();
            // In a folder that had files before, only saves of these games.
            let games: HashSet<(Option<&Path>, &std::ffi::OsStr)> =
                planned.iter().filter(|p| save_kind(p).is_none()).filter_map(|p| Some((p.parent(), p.file_stem()?))).collect();
            let ours = |path: &Path| {
                let mut name = path.with_extension("");
                let mut found = unit.fresh;
                while !found && save_kind(path).is_some() {
                    // "Game.sav", and "Game.nds.sav" or "Game.state.auto".
                    found = name.file_name().is_some_and(|n| games.contains(&(path.parent(), n)));
                    if name.extension().is_none() {
                        break;
                    }
                    name.set_extension("");
                }
                found
            };
            for entry in WalkDir::new(&unit.target).into_iter().flatten().filter(|e| !e.file_type().is_dir()) {
                if entry.file_name().as_encoded_bytes().starts_with(files::PARTIAL.as_bytes()) {
                    // A copy that was cut off. Its original is untouched.
                    let _ = fs::remove_file(entry.path());
                } else if !planned.contains(entry.path()) && ours(entry.path()) {
                    let below = entry.path().strip_prefix(&unit.target).expect("below the target");
                    let link = fs::read_link(entry.path()).ok();
                    back.push((entry.path().into(), unit.source.join(below), link));
                }
            }
        }
        for (i, (now, home, link)) in back.iter().enumerate() {
            let item = unit.items.get(i);
            match (occupied(now), occupied(home)) {
                (false, true) => {} // Never moved, or back already.
                (true, false) => {
                    let mut seen = 0;
                    carry(now, home, link.as_deref(), unit.copy, task, &mut |n| {
                        seen += n;
                        task.say(&format!("Putting back {}", unit.name), done + seen, total);
                    })?;
                    if unit.copy {
                        fs::remove_file(now).map_err(|e| Error::io("remove", now, &e))?;
                    }
                }
                (true, true) => {
                    // A copy whose original is still in place.
                    let known = item.is_some_and(|i| unchanged(home, i) && unchanged(now, i));
                    let same = known || (link.is_some() && fs::read_link(now).ok() == fs::read_link(home).ok());
                    if same || (link.is_none() && identical(now, home, task)?) {
                        fs::remove_file(now).map_err(|e| Error::io("remove", now, &e))?;
                    } else {
                        progress.warnings.push(format!("{} and {} differ, so both were kept.", now.display(), home.display()));
                    }
                }
                (false, false) => progress.warnings.push(format!("{} is in neither place.", home.display())),
            }
            done += item.map_or(0, |i| i.size);
        }
        // Folders that are empty now, up to the category's own.
        let mut folders: Vec<PathBuf> = unit.folders.iter().map(|f| unit.target.join(f)).collect();
        folders.extend(back.iter().filter_map(|b| b.0.parent().map(Path::to_owned)));
        folders.push(unit.target.clone());
        let above: Vec<PathBuf> = folders.iter().filter_map(|f| f.parent().map(Path::to_owned)).collect();
        folders.extend(above);
        let kept: Vec<PathBuf> = Category::ALL.iter().map(|&c| storage.dir(c)).collect();
        folders.retain(|f| kept.iter().any(|k| f.starts_with(k) && f != k));
        folders.sort_by_key(|f| std::cmp::Reverse(f.components().count()));
        folders.dedup();
        for f in folders {
            let _ = fs::remove_dir(f);
        }
    }
    if let Some(source) = plan.source() {
        library::follow(&source, &|p| plan.came_from(p), true)?;
    }
    files::settle(plan.active().flat_map(|u| [u.source.as_path(), u.target.as_path()]));
    progress.phase = Phase::Undone;
    set_progress(storage, &plan.id, &progress)?;
    Ok(progress)
}

/// Fail if a disk with some of the files is not connected. Without this they
/// would look deleted, and folders would be made below an empty mount point.
fn reachable(plan: &Plan) -> Result<()> {
    for unit in plan.active() {
        let away = |place: &Path| Err(Error::new(Kind::Offline, format!("{} is not connected.", place.display())));
        let above = unit.source.parent().unwrap_or(Path::new("/"));
        if !above.is_dir() {
            return away(above);
        }
        let there = unit.target.is_dir();
        if !there && unit.items.iter().any(|i| !occupied(&i.to) && !occupied(&unit.source.join(&i.from))) {
            return away(&unit.target);
        }
        // They were on two disks. If they are on one now, a disk is missing.
        if unit.copy && there && device(above) == device(&unit.target) {
            return away(above);
        }
    }
    Ok(())
}

/// Take back a finished migration. The newest goes first, because an older
/// one knows only where its files were before the newer one.
pub fn undo(storage: &Storage, id: &str, task: &Task) -> Result<Progress> {
    storage.require()?;
    let (plan, progress) = load(storage, id)?;
    if progress.phase != Phase::Done {
        return Err(Error::new(Kind::Conflict, "Only a finished migration can be undone."));
    }
    if let Some(newer) = history(storage).into_iter().take_while(|r| r.id != id).find(|r| r.progress.phase == Phase::Done) {
        return Err(Error::new(Kind::Conflict, format!("Undo the newer migration {} first.", newer.id)));
    }
    reachable(&plan)?;
    let targets: Vec<PathBuf> = plan.active().flat_map(|u| [u.target.clone(), u.source.clone()]).collect();
    let busy = files::users_of(&targets, &storage.dirs.proc);
    if !busy.is_empty() {
        return Err(Error::new(Kind::InUse, format!("Close {} first. It is using these files.", busy.join(", "))));
    }
    let mut needs: BTreeMap<Option<u64>, (u64, &Path)> = BTreeMap::new();
    for unit in plan.active().filter(|u| u.copy) {
        needs.entry(device(&unit.source)).or_insert((0, &unit.source)).0 += unit.bytes;
    }
    for (bytes, place) in needs.into_values() {
        let (free, _) = files::space(place)?;
        if free < bytes {
            return Err(Error::new(Kind::NoSpace, format!("This needs {} at {}, and {} is free.", human(bytes), place.display(), human(free))));
        }
    }
    put_back(storage, &plan, Progress { warnings: vec![], ..progress }, &task.unstoppable())
}

/// Bring an interrupted migration to a good end: put back if the library was
/// still using the old places, finish otherwise.
pub fn recover(storage: &mut Storage, task: &Task) -> Result<Option<Record>> {
    let Some(id) = unfinished(storage) else { return Ok(None) };
    storage.require()?;
    let (plan, progress) = load(storage, &id)?;
    let task = task.unstoppable();
    reachable(&plan)?;
    // After a power cut, a disk can be older than the record of it.
    let arrived = plan.active().all(|u| u.items.iter().all(|i| occupied(&i.to) || !occupied(&u.source.join(&i.from))));
    match progress.phase {
        Phase::Finishing if arrived => finish(storage, &plan, progress, &task)?,
        _ => put_back(storage, &plan, progress, &task)?,
    };
    Ok(history(storage).into_iter().find(|r| r.id == id))
}

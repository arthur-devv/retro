//! Sets up a library from a folder of games: which console each belongs to,
//! and what to write in `library.json` for it.
//!
//! A folder's name says it first, then the kind of file, then what is in a
//! disc image. Whatever none of them can tell is left for the user to say.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Value, json};
use ts_rs::TS;
use walkdir::WalkDir;

use crate::artwork::suffix;
use crate::emulators::host::Host;
use crate::emulators::registry::{self, Console};
use crate::library::starts_a_game;
use crate::state_file;
use crate::titles;

/// Enough for any collection, and an end for a whole disk.
const MOST_ENTRIES: usize = 200_000;

/// Files that belong to one console wherever they are.
const CERTAIN: [(&str, &str); 23] = [
    ("nes", "nes"),
    ("gb", "gb"),
    ("gbc", "gbc"),
    ("gba", "gba"),
    ("sfc", "snes"),
    ("smc", "snes"),
    ("z64", "n64"),
    ("n64", "n64"),
    ("v64", "n64"),
    ("nds", "nds"),
    ("3ds", "n3ds"),
    ("cci", "n3ds"),
    ("cxi", "n3ds"),
    ("cia", "n3ds"),
    ("gcm", "gamecube"),
    ("wbfs", "wii"),
    ("wua", "wiiu"),
    ("wud", "wiiu"),
    ("wux", "wiiu"),
    ("nsp", "switch"),
    ("xci", "switch"),
    ("nsz", "switch"),
    ("xcz", "switch"),
];

/// Files that are games, but of more than one console.
const UNCERTAIN: [&str; 11] = [
    "iso", "chd", "cue", "cso", "pbp", "gcz", "ciso", "rvz", "wia", "zip", "7z",
];

/// Parts of an unpacked game far more often than a game.
const PARTS: [&str; 9] = [
    "elf", "dol", "prx", "self", "oelf", "axf", "nso", "nca", "app",
];

/// Folders beside games that hold none.
const NO_GAMES: [&str; 8] = [
    "bios",
    "firmware",
    "saves",
    "states",
    "savestates",
    "covers",
    "screenshots",
    "node_modules",
];

/// Names of folders, besides what the registry calls a console.
const NAMES: [(&str, &str); 8] = [
    ("supernintendoentertainmentsystem", "snes"),
    ("supernes", "snes"),
    ("familycomputer", "nes"),
    ("playstation1", "ps1"),
    ("psone", "ps1"),
    ("gbadvance", "gba"),
    ("megadrivegenesis", "megadrive"),
    ("genesismegadrive", "megadrive"),
];

/// How the shelf shows a console: its initials, maker and first year.
const LOOKS: [(&str, &str, &str, u32); 22] = [
    ("nes", "NES", "nintendo", 1985),
    ("gb", "GB", "nintendo", 1989),
    ("snes", "SNES", "nintendo", 1990),
    ("ps1", "PS1", "sony", 1994),
    ("n64", "N64", "nintendo", 1996),
    ("gbc", "GBC", "nintendo", 1998),
    ("ps2", "PS2", "sony", 2000),
    ("gba", "GBA", "nintendo", 2001),
    ("gamecube", "GC", "nintendo", 2001),
    ("xbox", "XBOX", "microsoft", 2001),
    ("nds", "DS", "nintendo", 2004),
    ("psp", "PSP", "sony", 2004),
    ("xbox360", "360", "microsoft", 2005),
    ("ps3", "PS3", "sony", 2006),
    ("wii", "WII", "nintendo", 2006),
    ("n3ds", "3DS", "nintendo", 2011),
    ("psvita", "VITA", "sony", 2011),
    ("wiiu", "WIIU", "nintendo", 2012),
    ("ps4", "PS4", "sony", 2013),
    ("switch", "NSW", "nintendo", 2017),
    ("arcade", "ARC", "", 0),
    ("megadrive", "MD", "sega", 1988),
];

// ── what the interface sees ──────────────────────────────────────────

/// A usual place for games that has some. Chosen by its row.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct GamesPlace {
    pub folder: String,
    pub games: u32,
    pub consoles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct FoundConsole {
    pub id: String,
    pub name: String,
    pub emulator: String,
    pub games: u32,
    pub folder: String,
    /// Where the library has this console already, or empty.
    pub known: String,
}

/// Games Rift cannot put on a console by itself.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Unsorted {
    pub folder: String,
    pub games: u32,
    pub extensions: Vec<String>,
    /// What to do about them, when choosing a console does not help.
    pub note: String,
    pub choices: Vec<ConsoleChoice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ConsoleChoice {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct FoundGames {
    pub folder: String,
    pub consoles: Vec<FoundConsole>,
    pub unsorted: Vec<Unsorted>,
    /// The folder holds too much to read all of it.
    pub partial: bool,
}

// ── telling consoles apart ───────────────────────────────────────────

/// Which console a folder is named after, as in `SNES`, `PS2 Games` or
/// `Nintendo - Game Boy Advance (USA)`.
fn named(folder: &str) -> Option<&'static Console> {
    let plain = |s: &str| -> String {
        let letters = s.chars().filter(|c| c.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    };
    let known = |name: &str| {
        registry::console(name)
            .or_else(|| {
                let (_, id) = NAMES.iter().find(|(n, _)| *n == name)?;
                registry::console(id)
            })
            .or_else(|| registry::consoles().iter().find(|c| plain(&c.name) == name))
    };
    let folder = folder.split(['(', '[']).next().unwrap_or_default();
    // The whole name first, then its parts from the last.
    std::iter::once(folder)
        .chain(folder.rsplit(" - "))
        .find_map(|part| {
            let name = plain(part);
            let short = ["roms", "games", "isos"]
                .iter()
                .find_map(|end| name.strip_suffix(end))
                .unwrap_or(&name);
            let bare = ["nintendo", "sony", "sega", "microsoft"]
                .iter()
                .find_map(|maker| short.strip_prefix(maker))
                .unwrap_or(short);
            known(&name)
                .or_else(|| known(short))
                .or_else(|| known(bare))
        })
}

fn bytes_at(file: &mut File, at: u64, count: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(at)).is_ok() {
        let _ = file.take(count).read_to_end(&mut bytes);
    }
    bytes
}

/// Which console a game is for by what is in it.
fn inspect(path: &Path) -> Option<&'static str> {
    let kind = suffix(path);
    if kind == "cue" {
        let sheet = state_file::read_limited(path, 64 * 1024).ok()?;
        let sheet = String::from_utf8_lossy(&sheet).into_owned();
        let track = sheet.split('"').nth(1)?;
        // Only ever a file beside it.
        let track = Path::new(track).file_name()?;
        return disc(&path.with_file_name(track));
    }
    let mut file = File::open(path).ok()?;
    match kind.as_str() {
        // Most .md files are text.
        "md" | "gen" => bytes_at(&mut file, 0x100, 5)
            .windows(4)
            .any(|w| w == b"SEGA")
            .then_some("megadrive"),
        "rvz" | "wia" => match bytes_at(&mut file, 0x48, 4)[..] {
            [0, 0, 0, 1] => Some("gamecube"),
            [0, 0, 0, 2] => Some("wii"),
            _ => None,
        },
        "iso" => disc(path),
        _ => None,
    }
}

fn disc(path: &Path) -> Option<&'static str> {
    let mut file = File::open(path).ok()?;
    let start = bytes_at(&mut file, 0, 32);
    if start.get(0x18..0x1c) == Some(&[0x5d, 0x1c, 0x9e, 0xa3]) {
        return Some("wii");
    }
    if start.get(0x1c..0x20) == Some(&[0xc2, 0x33, 0x9f, 0x3d]) {
        return Some("gamecube");
    }
    // The system's name in the volume descriptor, in plain or raw sectors.
    let system = [0x8008, 16 * 2352 + 24 + 8, 16 * 2352 + 16 + 8]
        .map(|at| bytes_at(&mut file, at, 11))
        .into_iter()
        .find(|name| name.starts_with(b"PSP GAME") || name.starts_with(b"PLAYSTATION"))?;
    if system.starts_with(b"PSP") {
        return Some("psp");
    }
    // Its boot file names the drive: cdrom0: on the second console only.
    let text = bytes_at(&mut file, 0, 4 * 1024 * 1024);
    let has = |what: &[u8]| text.windows(what.len()).any(|w| w == what);
    if has(b"cdrom0:") {
        Some("ps2")
    } else if has(b"cdrom:") {
        Some("ps1")
    } else {
        // More than a CD holds.
        (file.metadata().ok()?.len() > 900 * 1024 * 1024).then_some("ps2")
    }
}

// ── a search ─────────────────────────────────────────────────────────

struct Candidate {
    path: PathBuf,
    extension: String,
    /// The closest folder that is named after a console.
    named: Option<(&'static Console, PathBuf)>,
    /// The console it is for wherever it is.
    certain: Option<&'static Console>,
}

/// What was found in one folder, and what the user said about it.
pub struct Search {
    root: PathBuf,
    files: Vec<Candidate>,
    /// Folders with a sheet that describes the tracks beside it.
    sheets: HashSet<PathBuf>,
    chosen: HashMap<PathBuf, &'static Console>,
    partial: bool,
}

/// One console, with everything its entry needs.
#[derive(Debug)]
struct Shelf {
    console: &'static Console,
    folder: PathBuf,
    extensions: BTreeSet<String>,
    games: u32,
}

struct Group {
    folder: PathBuf,
    games: u32,
    extensions: BTreeSet<String>,
    note: String,
}

fn accepts(console: &Console, extension: &str) -> bool {
    let is = |e: &String| e == extension;
    !PARTS.contains(&extension)
        && (console.formats.iter().any(is) || console.packages.iter().any(is))
}

fn common(folders: &BTreeSet<PathBuf>) -> PathBuf {
    let mut folders = folders.iter();
    let mut shared = folders.next().cloned().unwrap_or_default();
    for folder in folders {
        while !folder.starts_with(&shared) && shared.pop() {}
    }
    shared
}

impl Search {
    pub fn new(root: &Path) -> Self {
        let mut search = Self {
            root: root.into(),
            files: vec![],
            sheets: HashSet::new(),
            chosen: HashMap::new(),
            partial: false,
        };
        let mut names = HashMap::<PathBuf, Option<(&'static Console, PathBuf)>>::new();
        let visible = |e: &walkdir::DirEntry| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            e.depth() == 0
                || !(name.starts_with('.')
                    || e.file_type().is_dir() && NO_GAMES.contains(&name.as_str()))
        };
        let entries = WalkDir::new(root).into_iter().filter_entry(visible);
        for (seen, entry) in entries.flatten().enumerate() {
            if seen >= MOST_ENTRIES {
                search.partial = true;
                break;
            }
            let path = entry.path();
            if entry.file_type().is_dir() {
                let own = entry.file_name().to_str().and_then(named);
                let named = own.map(|c| (c, path.to_owned())).or_else(|| {
                    let parent = path.parent().filter(|_| entry.depth() > 0)?;
                    names.get(parent)?.clone()
                });
                names.insert(path.into(), named);
                continue;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let extension = suffix(path);
            let parent = path.parent().unwrap_or(root);
            if ["cue", "ccd", "mds"].contains(&extension.as_str()) {
                search.sheets.insert(parent.into());
            }
            let named = names.get(parent).cloned().flatten();
            let fits = named.as_ref().is_some_and(|(c, _)| accepts(c, &extension));
            let certain = CERTAIN
                .iter()
                .find(|(e, _)| *e == extension)
                .map(|(_, id)| *id)
                .or_else(|| (!fits).then(|| inspect(path)).flatten())
                .and_then(registry::console);
            if fits || certain.is_some() || UNCERTAIN.contains(&extension.as_str()) {
                search.files.push(Candidate {
                    path: path.into(),
                    extension,
                    named,
                    certain,
                });
            }
        }
        search
    }

    /// What a file is listed under when Rift cannot place it: the folder in
    /// the root it is in, so that one folder for each game is one question.
    fn group(&self, file: &Candidate) -> PathBuf {
        if let Some((_, folder)) = &file.named {
            return folder.clone();
        }
        let inside = file.path.strip_prefix(&self.root).unwrap_or(&file.path);
        let mut parts = inside.components();
        match (parts.next(), parts.next()) {
            (Some(first), Some(_)) => self.root.join(first),
            _ => self.root.clone(),
        }
    }

    /// The console of a file, and the folder that stands for it.
    fn place(&self, file: &Candidate) -> Option<(&'static Console, PathBuf, bool)> {
        let parent = || file.path.parent().unwrap_or(&self.root).to_owned();
        if let Some((console, folder)) = &file.named
            && accepts(console, &file.extension)
        {
            return Some((*console, folder.clone(), true));
        }
        if let Some(console) = file.certain {
            return Some((console, parent(), false));
        }
        let console = self.chosen.get(&self.group(file))?;
        accepts(console, &file.extension).then(|| (*console, parent(), false))
    }

    /// A track of a disc that a sheet beside it describes.
    fn is_track(&self, file: &Candidate, console: &Console) -> bool {
        ["bin", "img", "mdf"].contains(&file.extension.as_str())
            && accepts(console, "cue")
            && file.path.parent().is_some_and(|p| self.sheets.contains(p))
    }

    fn sort(&self) -> (Vec<Shelf>, Vec<Group>) {
        struct Sorted {
            console: &'static Console,
            folders: BTreeSet<PathBuf>,
            by_name: bool,
            files: Vec<usize>,
        }
        let mut sorted = BTreeMap::<&str, Sorted>::new();
        let mut owner = vec![""; self.files.len()];
        let mut groups = BTreeMap::<(PathBuf, String), Group>::new();
        let mut leave = |file: &Candidate, note: String| {
            let folder = self.group(file);
            let group = groups
                .entry((folder.clone(), note.clone()))
                .or_insert(Group {
                    folder,
                    note,
                    games: 0,
                    extensions: BTreeSet::new(),
                });
            group.games += 1;
            group.extensions.insert(file.extension.clone());
        };
        for (i, file) in self.files.iter().enumerate() {
            let extension = &file.extension;
            let Some((console, folder, by_name)) = self.place(file) else {
                let note = file.named.as_ref().map_or(String::new(), |(console, _)| {
                    let player = registry::emulator(&console.emulator);
                    console.blocked.get(extension).cloned().unwrap_or(format!(
                        "{} cannot open {} files. If they are packed games, unpack them first.",
                        player.map_or("Its emulator", |p| &p.name),
                        extension.to_uppercase()
                    ))
                });
                leave(file, note);
                continue;
            };
            if let Some(why) = console.blocked.get(extension) {
                leave(file, why.clone());
                continue;
            }
            owner[i] = &console.id;
            if self.is_track(file, console) || !starts_a_game(console, &file.path) {
                continue;
            }
            let entry = sorted.entry(&console.id).or_insert(Sorted {
                console,
                folders: BTreeSet::new(),
                by_name,
                files: vec![],
            });
            entry.by_name &= by_name;
            entry.folders.insert(folder);
            entry.files.push(i);
        }

        let mut shelves = Vec::new();
        for (id, entry) in sorted {
            let console = entry.console;
            let folder = common(&entry.folders);
            let found = entry.files.iter().map(|&i| self.files[i].extension.clone());
            let mut extensions: BTreeSet<String> = found.collect();
            // A folder of its own takes everything the emulator does, so that
            // games added later are found too. Tracks would be games as well.
            if entry.by_name && entry.folders.len() == 1 {
                let all = console.formats.iter().chain(&console.packages);
                let tracks = accepts(console, "cue");
                extensions.extend(
                    all.filter(|e| {
                        accepts(console, e) && !(tracks && (*e == "bin" || *e == "img"))
                    })
                    .cloned(),
                );
            }
            // One entry is a folder and kinds of file, so a kind that would
            // bring in something else from there has to stay out.
            for (i, file) in self.files.iter().enumerate() {
                let other = owner[i] != id || self.is_track(file, console);
                if other && extensions.contains(&file.extension) && file.path.starts_with(&folder) {
                    extensions.remove(&file.extension);
                }
            }
            // The discs of one game are one in the library.
            let mut games = HashSet::new();
            for &i in &entry.files {
                let file = &self.files[i];
                if extensions.contains(&file.extension) {
                    let name = file.path.file_stem().unwrap_or_default();
                    let name = titles::without_disc(&name.to_string_lossy());
                    games.insert((file.path.parent(), name, &file.extension));
                } else {
                    leave(
                        file,
                        format!(
                            "{} games that share a folder with other files of the same kind. Move them to a folder \
                             of their own, named {}.",
                            console.name, console.id
                        ),
                    );
                }
            }
            let games = games.len() as u32;
            if games > 0 {
                shelves.push(Shelf {
                    console,
                    folder,
                    extensions,
                    games,
                });
            }
        }
        // As the registry has them: by year.
        let order = |s: &Shelf| {
            registry::consoles()
                .iter()
                .position(|c| c.id == s.console.id)
        };
        shelves.sort_by_key(order);
        let mut groups: Vec<_> = groups.into_values().collect();
        groups.sort_by_key(|g| std::cmp::Reverse(g.games));
        (shelves, groups)
    }

    /// The user's answer for a row of `unsorted`.
    pub fn choose(&mut self, row: usize, console: &str) -> Result<(), String> {
        let (_, groups) = self.sort();
        let group = groups.get(row).filter(|g| g.note.is_empty());
        let group = group.ok_or("These games are no longer there.")?;
        let console = registry::console(console).ok_or("Rift does not know this console.")?;
        self.chosen.insert(group.folder.clone(), console);
        Ok(())
    }

    pub fn view(&self, config: &Path, host: &Host) -> FoundGames {
        let known = known(config);
        let (shelves, groups) = self.sort();
        FoundGames {
            folder: shown(&self.root, host),
            consoles: shelves
                .iter()
                .map(|s| FoundConsole {
                    id: s.console.id.clone(),
                    name: s.console.name.clone(),
                    emulator: s.console.emulator.clone(),
                    games: s.games,
                    folder: shown(&s.folder, host),
                    known: known
                        .get(s.console.id.as_str())
                        .map(|folder| shown(folder, host))
                        .unwrap_or_default(),
                })
                .collect(),
            unsorted: groups
                .into_iter()
                .map(|g| Unsorted {
                    folder: shown(&g.folder, host),
                    games: g.games,
                    choices: registry::consoles()
                        .iter()
                        .filter(|c| g.note.is_empty() && g.extensions.iter().any(|e| accepts(c, e)))
                        .map(|c| ConsoleChoice {
                            id: c.id.clone(),
                            name: c.name.clone(),
                        })
                        .collect(),
                    extensions: g.extensions.into_iter().collect(),
                    note: g.note,
                })
                .collect(),
            partial: self.partial,
        }
    }

    /// The emulators of what would be added.
    pub fn emulators(&self, config: &Path, skip: &[String]) -> HashSet<String> {
        let known = known(config);
        let (shelves, _) = self.sort();
        shelves
            .iter()
            .filter(|s| !skip.contains(&s.console.id) && !known.contains_key(s.console.id.as_str()))
            .map(|s| s.console.emulator.clone())
            .collect()
    }

    /// Add what was found to the library. What it has already stays as it is.
    pub fn save(&self, config: &Path, skip: &[String]) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("Cannot change {}: {e}.", config.display());
        let old = state_file::read(config).map_err(fail)?;
        if old.get("systems").is_some_and(|s| !s.is_array()) {
            return Err(format!(
                "{} must have a systems array. Correct it first.",
                config.display()
            ));
        }
        let known = known(config);
        let (shelves, _) = self.sort();
        let mut added = Vec::new();
        for shelf in &shelves {
            let id = &shelf.console.id;
            if skip.contains(id) || known.contains_key(id.as_str()) {
                continue;
            }
            let folder = shelf.folder.to_str().ok_or_else(|| {
                format!(
                    "Rename {} first: its name is not valid text.",
                    shelf.folder.display()
                )
            })?;
            let mut entry = json!({
                "id": id,
                "name": shelf.console.name,
                "directory": folder,
                "extensions": shelf.extensions,
            });
            if let Some((_, abbr, brand, year)) = LOOKS.iter().find(|l| l.0 == id) {
                entry["abbr"] = json!(abbr);
                if *year > 0 {
                    entry["brand"] = json!(brand);
                    entry["year"] = json!(year);
                }
            }
            added.push(entry);
        }
        if added.is_empty() {
            return Err("There is nothing new to add.".into());
        }
        state_file::update(config, |library| {
            let systems = library.entry("systems").or_insert_with(|| json!([]));
            if let Value::Array(systems) = systems {
                systems.extend(added);
            }
        })
        .map_err(fail)?;
        Ok(())
    }
}

/// The consoles a library has, by the registry's ID, and their folders.
fn known(config: &Path) -> HashMap<&'static str, PathBuf> {
    let library = state_file::read(config).unwrap_or_default();
    let base = config.parent().unwrap_or(Path::new("/"));
    let systems = library.get("systems").and_then(Value::as_array);
    systems
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let console = registry::console(s["id"].as_str()?)?;
            let folder = base.join(s["directory"].as_str().unwrap_or_default());
            Some((console.id.as_str(), folder))
        })
        .collect()
}

pub(crate) fn shown(path: &Path, host: &Host) -> String {
    match path.strip_prefix(&host.home) {
        Ok(rest) if host.os != "windows" && !rest.as_os_str().is_empty() => {
            format!("~/{}", rest.display())
        }
        _ => path.display().to_string(),
    }
}

// ── usual places ─────────────────────────────────────────────────────

/// Folders people keep games in that have some, with what is there.
pub fn places(host: &Host) -> Vec<(PathBuf, GamesPlace)> {
    const USUAL: [&str; 7] = [
        "ROMs",
        "roms",
        "Roms",
        "Emulation/roms",
        "RetroPie/roms",
        "Games",
        "games",
    ];
    let mut bases = vec![
        host.home.clone(),
        host.documents(),
        host.home.join("Downloads"),
    ];
    if cfg!(windows) {
        bases.extend(('C'..='Z').map(|drive| PathBuf::from(format!("{drive}:\\"))));
    } else if let Some(user) = host.home.file_name() {
        for mounts in ["/run/media", "/media"] {
            let disks = std::fs::read_dir(Path::new(mounts).join(user));
            bases.extend(disks.into_iter().flatten().flatten().map(|d| d.path()));
        }
    }
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for folder in bases
        .iter()
        .flat_map(|base| USUAL.map(|name| base.join(name)))
    {
        // The same folder by two names, where capitals do not count.
        let Some(real) = folder.canonicalize().ok().filter(|f| f.is_dir()) else {
            continue;
        };
        if !seen.insert(real) {
            continue;
        }
        let (shelves, _) = Search::new(&folder).sort();
        if shelves.is_empty() {
            continue;
        }
        let place = GamesPlace {
            folder: shown(&folder, host),
            games: shelves.iter().map(|s| s.games).sum(),
            consoles: shelves.iter().map(|s| s.console.name.clone()).collect(),
        };
        found.push((folder, place));
    }
    found.sort_by_key(|(_, place)| std::cmp::Reverse(place.games));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Library, Source};
    use std::fs;

    fn games(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join("Games").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "game").unwrap();
        }
        dir
    }

    /// The count of each console, and of what is left.
    fn sorted(search: &Search) -> (Vec<(&str, u32)>, u32) {
        let (shelves, groups) = search.sort();
        // What is promised is what the library then has.
        let config = search.root.with_file_name("library.json");
        if !shelves.is_empty() {
            let _ = fs::remove_file(&config);
            search.save(&config, &[]).unwrap();
            let library = Library::load(&Source::Config(config)).unwrap();
            for shelf in &shelves {
                let console = library.console(&shelf.console.id).unwrap();
                assert_eq!(console.count, shelf.games, "{shelf:?}");
            }
        }
        (
            shelves
                .iter()
                .map(|s| (s.console.id.as_str(), s.games))
                .collect(),
            groups.iter().map(|g| g.games).sum(),
        )
    }

    #[test]
    fn knows_consoles_by_the_names_of_folders() {
        for (folder, id) in [
            ("SNES", "snes"),
            ("psx", "ps1"),
            ("PS2 Games", "ps2"),
            ("Nintendo 64", "n64"),
            ("Nintendo - Game Boy Advance (USA)", "gba"),
            (
                "Nintendo - Super Nintendo Entertainment System [Best]",
                "snes",
            ),
            ("Sony - PlayStation", "ps1"),
            ("Sony PSP", "psp"),
            ("Sega - Mega Drive - Genesis", "megadrive"),
            ("MAME ROMs", "arcade"),
        ] {
            assert_eq!(named(folder).map(|c| c.id.as_str()), Some(id), "{folder}");
        }
        for folder in ["Nintendo", "Sony", "ROMs", "Games", "USA", ""] {
            assert!(named(folder).is_none(), "{folder}");
        }
    }

    #[test]
    fn every_console_has_its_looks() {
        for console in registry::consoles() {
            assert!(LOOKS.iter().any(|l| l.0 == console.id), "{}", console.id);
        }
        for id in CERTAIN.iter().chain(&NAMES).map(|(_, id)| id) {
            assert!(registry::console(id).is_some(), "{id}");
        }
    }

    #[test]
    fn sorts_folders_and_loose_games() {
        let dir = games(&[
            "SNES/Zelda.zip",
            "SNES/Hacks/Metroid.sfc",
            "psx/Spyro/Spyro.cue",
            "psx/Spyro/Spyro (Track 1).bin",
            "psx/Spyro/Spyro (Track 2).bin",
            "psx/bios/scph1001.bin",
            "ps3/Flower/PS3_GAME/USRDIR/EBOOT.BIN",
            "ps3/Flower/PS3_GAME/USRDIR/data.bin",
            "Mario.nes",
            "Metroid.gba",
            "Kirby.gb",
            "Shantae.gbc",
            "README.md",
            "notes.txt",
        ]);
        let search = Search::new(&dir.path().join("Games"));
        assert_eq!(
            sorted(&search),
            (
                vec![
                    ("nes", 1),
                    ("gb", 1),
                    ("snes", 2),
                    ("ps1", 1),
                    ("gbc", 1),
                    ("gba", 1),
                    ("ps3", 1)
                ],
                0
            )
        );
    }

    #[test]
    fn asks_about_what_it_cannot_tell() {
        let dir = games(&[
            "Discs/One/One.chd",
            "Discs/Two/Two.chd",
            "gb/Packed.zip",
            "Loose.nsz",
        ]);
        let host = Host::default();
        let config = dir.path().join("library.json");
        let mut search = Search::new(&dir.path().join("Games"));
        let found = search.view(&config, &host);
        assert!(found.consoles.is_empty());
        assert_eq!(found.unsorted.len(), 3);
        let discs = &found.unsorted[0];
        assert!(discs.games == 2 && discs.choices.iter().any(|c| c.id == "ps2"));
        for other in &found.unsorted[1..] {
            assert!(!other.note.is_empty() && other.choices.is_empty());
        }
        assert!(search.choose(1, "gb").is_err());
        search.choose(0, "ps2").unwrap();
        assert_eq!(sorted(&search), (vec![("ps2", 2)], 2));
    }

    #[test]
    fn looks_into_discs() {
        let dir = games(&["a.iso", "b.iso", "c.cue", "d.iso", "e.rvz", "f.md", "g.iso"]);
        let at = |name: &str| dir.path().join("Games").join(name);
        let image = |name: &str, parts: &[(usize, &[u8])]| {
            let mut bytes = vec![0; 0x10000];
            for (start, part) in parts {
                bytes[*start..start + part.len()].copy_from_slice(part);
            }
            fs::write(at(name), bytes).unwrap();
        };
        image("a.iso", &[(0x18, &[0x5d, 0x1c, 0x9e, 0xa3])]);
        image(
            "b.iso",
            &[(0x8008, b"PLAYSTATION"), (0x9000, b"BOOT2 = cdrom0:\\S")],
        );
        fs::write(at("c.cue"), "FILE \"c.bin\" BINARY").unwrap();
        image(
            "c.bin",
            &[(37664, b"PLAYSTATION"), (0xa000, b"BOOT = cdrom:\\S")],
        );
        image("d.iso", &[(0x8008, b"PSP GAME")]);
        image("e.rvz", &[(0x48, &[0, 0, 0, 1])]);
        image("f.md", &[(0x100, b"SEGA MEGA")]);
        for (name, id) in [
            ("a.iso", Some("wii")),
            ("b.iso", Some("ps2")),
            ("c.cue", Some("ps1")),
            ("d.iso", Some("psp")),
            ("e.rvz", Some("gamecube")),
            ("f.md", Some("megadrive")),
            ("g.iso", None),
        ] {
            assert_eq!(inspect(&at(name)), id, "{name}");
        }
        // Discs of several consoles in one folder cannot be one entry each.
        let search = Search::new(&dir.path().join("Games"));
        assert_eq!(
            sorted(&search),
            (vec![("ps1", 1), ("gamecube", 1), ("megadrive", 1)], 4)
        );
    }

    #[test]
    fn keeps_what_the_library_has() {
        let dir = games(&["gba/Metroid.gba", "nes/Mario.nes"]);
        let config = dir.path().join("library.json");
        let own = json!({ "theme": 1, "systems": [
            { "id": "gameboyadvance", "name": "Mine", "directory": "other", "extensions": ["gba"] },
        ]});
        fs::write(&config, own.to_string()).unwrap();
        let search = Search::new(&dir.path().join("Games"));
        let found = search.view(&config, &Host::default());
        assert!(found.consoles[1].known.ends_with("other"));
        assert_eq!(search.emulators(&config, &[]), ["mesen".into()].into());
        search.save(&config, &[]).unwrap();
        let saved = state_file::read(&config).unwrap();
        assert_eq!(saved["theme"], 1);
        assert_eq!(saved["systems"][0], own["systems"][0]);
        assert_eq!(saved["systems"][1]["id"], "nes");
        assert!(search.save(&config, &[]).is_err());

        fs::write(&config, "{ broken").unwrap();
        assert!(search.save(&config, &[]).is_err());
        assert_eq!(fs::read_to_string(&config).unwrap(), "{ broken");
    }

    #[test]
    fn finds_the_usual_places() {
        let dir = games(&["Mario.nes"]);
        fs::create_dir(dir.path().join("ROMs")).unwrap();
        let host = Host {
            home: dir.path().into(),
            ..Default::default()
        };
        let found = places(&host);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.folder, "~/Games");
        assert_eq!(found[0].1.games, 1);
    }
}

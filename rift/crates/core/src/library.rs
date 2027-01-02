//! Reads the library: a folder configuration to scan, or a Pegasus export.
//!
//! Loading is a pure function of what is on disk, so it can run in the
//! background and only replace the open library when it succeeds.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::UNIX_EPOCH;

use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use walkdir::WalkDir;

use crate::artwork::{self, suffix};
use crate::emulators::registry;
use crate::state_file::read_limited;
use crate::{launch, titles};

const CONFIG_LIMIT: u64 = 4 * 1024 * 1024;
const EXPORT_LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Config(PathBuf),
    Export { path: PathBuf, trust_commands: bool },
}

impl Source {
    pub fn path(&self) -> &Path {
        match self {
            Source::Config(path) | Source::Export { path, .. } => path,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Console {
    pub short_name: String,
    pub name: String,
    pub abbr: String,
    pub brand: String,
    pub year: u32,
    pub date: String,
    pub note: String,
    pub order: i32,
    pub count: u32,
    pub has_icon: bool,
    /// Why its games are not here now, or empty.
    pub problem: String,
    #[serde(skip)]
    pub icon: Option<PathBuf>,
    #[serde(skip)]
    pub directory: PathBuf,
    #[serde(skip)]
    pub program: String,
    #[serde(skip)]
    pub emulator: String,
    #[serde(skip)]
    pub covers: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct Compatibility {
    pub rating: String,
    pub source: String,
    pub estimate: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Assets {
    pub box_front: Option<PathBuf>,
    pub auto_cover: Option<PathBuf>,
    pub box_art: Option<PathBuf>,
    pub logo: Option<PathBuf>,
    pub screenshots: Vec<PathBuf>,
    /// A JPEG scan stored under a .png name.
    pub legacy_scan: Option<PathBuf>,
}

/// One game as the library describes it. What you have done with it lives in
/// [`crate::store::Progress`].
#[derive(Debug, Clone, Default)]
pub struct Game {
    pub id: String,
    pub title: String,
    /// What its file calls it, when Rift knows a better name.
    pub listed: String,
    /// The console and the title of the game a native version is of, for one
    /// that has no original in the library.
    pub original: Option<(String, String)>,
    /// The title is made of the name of the file.
    pub from_file: bool,
    pub sort_by: String,
    pub franchise: String,
    pub summary: String,
    pub description: String,
    pub developer: String,
    pub publisher: String,
    pub genre: String,
    pub players: u32,
    pub release: String,
    pub release_year: i32,
    /// The page on Wikipedia its description is from, or 0.
    pub page: u64,
    /// For a game on several discs, the first.
    pub file: PathBuf,
    /// All of them, in order. Empty for a game with one.
    pub discs: Vec<Disc>,
    pub tags: Vec<String>,
    /// Another game on the same console has the same title.
    pub ambiguous: bool,
    pub added: i64,
    pub time_to_beat: u32,
    pub compatibility: Option<Compatibility>,
    pub console: String,
    pub assets: Assets,
    /// Why it cannot be emulated, or empty.
    pub blocked: String,
    /// The emulator Rift manages for it, or empty.
    pub emulator: String,
    /// A command of its own, which comes before the emulator.
    pub command: Vec<String>,
}

impl Game {
    pub fn version(&self) -> String {
        self.tags.join(" · ")
    }
}

/// Where games you add yourself are. No configuration can name a console so.
pub const OWN_CONSOLE: &str = "rift:pc";
/// What their IDs begin with.
pub const OWN: &str = "own:";

/// A game you added yourself. How it starts is one of its native versions.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnGame {
    pub id: String,
    pub title: String,
    pub added: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Disc {
    /// As in its file name, such as "Disc 2".
    pub label: String,
    pub file: PathBuf,
}

#[derive(Debug, Default)]
pub struct Library {
    pub consoles: Vec<Console>,
    pub games: Vec<Game>,
    index: HashMap<String, usize>,
    // Title parsing depends only on the basename. Refresh still walks the
    // tree and checks artwork, so changes beside a game are visible.
    pub(crate) names: Arc<HashMap<String, Arc<titles::Clean>>>,
}

impl Library {
    pub fn load(source: &Source) -> Result<Self, String> {
        Self::rescan(source, &HashMap::new())
    }

    pub(crate) fn rescan(
        source: &Source,
        previous: &HashMap<String, Arc<titles::Clean>>,
    ) -> Result<Self, String> {
        let mut library = match source {
            Source::Config(path) => scan(path, previous)?,
            Source::Export {
                path,
                trust_commands,
            } => import(path, *trust_commands)?,
        };
        library.finish()?;
        Ok(library)
    }

    pub fn game(&self, id: &str) -> Option<&Game> {
        self.index.get(id).map(|&i| &self.games[i])
    }

    pub fn console(&self, id: &str) -> Option<&Console> {
        self.consoles.iter().find(|c| c.short_name == id)
    }

    /// Games by ID, title or file name, for the command line.
    pub fn matching(&self, query: &str) -> Vec<&Game> {
        if let Some(game) = self.game(query) {
            return vec![game];
        }
        self.games
            .iter()
            .filter(|g| {
                g.title == query
                    || g.file.file_name().is_some_and(|n| n == query)
                    || g.file.file_stem().is_some_and(|n| n == query)
            })
            .collect()
    }

    /// Show the games you added yourself, instead of those shown before.
    pub(crate) fn set_own(&mut self, own: Vec<OwnGame>) {
        self.consoles.retain(|c| c.short_name != OWN_CONSOLE);
        self.games.retain(|g| g.console != OWN_CONSOLE);
        if !own.is_empty() {
            self.consoles.push(Console {
                short_name: OWN_CONSOLE.into(),
                name: "PC Games".into(),
                abbr: "PC".into(),
                order: i32::MAX,
                count: own.len() as u32,
                ..Default::default()
            });
        }
        self.games.extend(own.into_iter().map(|g| Game {
            id: g.id,
            sort_by: titles::sort_title(&g.title),
            title: g.title,
            added: g.added,
            players: 1,
            console: OWN_CONSOLE.into(),
            ..Default::default()
        }));
        self.index.clear();
        for (i, game) in self.games.iter().enumerate() {
            self.index.insert(game.id.clone(), i);
        }
    }

    fn finish(&mut self) -> Result<(), String> {
        let mut consoles = HashSet::new();
        for c in &self.consoles {
            if c.short_name.trim().is_empty()
                || c.short_name.contains('\0')
                || !consoles.insert(&c.short_name)
            {
                return Err("Each collection needs a unique shortname.".into());
            }
        }
        for (i, game) in self.games.iter().enumerate() {
            if game.id.trim().is_empty()
                || game.id.contains('\0')
                || self.index.insert(game.id.clone(), i).is_some()
            {
                return Err("Each game needs a unique id.".into());
            }
        }
        let key = |g: &Game| (g.console.clone(), g.title.to_lowercase());
        let mut same = HashMap::<_, u32>::new();
        for game in &self.games {
            *same.entry(key(game)).or_default() += 1;
        }
        for game in &mut self.games {
            game.ambiguous = same[&key(game)] > 1;
        }
        Ok(())
    }
}

fn text(object: &Value, field: &str) -> String {
    object[field].as_str().unwrap_or_default().to_owned()
}

fn read_json(
    path: &Path,
    limit: u64,
    what: &str,
    needs: &[&str],
) -> Result<Map<String, Value>, String> {
    let shown = path.display();
    let bytes = read_limited(path, limit)
        .map_err(|e| format!("Cannot read the {what} at {shown}: {e}."))?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("The {what} at {shown} is not valid JSON: {e}."))?;
    match value {
        Value::Object(object)
            if needs
                .iter()
                .all(|field| object.get(*field).is_some_and(Value::is_array)) =>
        {
            Ok(object)
        }
        _ => Err(format!(
            "{shown} must be a JSON object with {}.",
            match needs {
                [one] => format!("a {one} array"),
                _ => format!("{} arrays", needs.join(" and ")),
            }
        )),
    }
}

/// Resolve `.` and `..` without touching the disk.
pub fn clean_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => drop(out.pop()),
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

// ── a Pegasus export ─────────────────────────────────────────────────

fn local_path(path: &str, base: &Path) -> Option<PathBuf> {
    if path.trim().is_empty() || path.contains('\0') || path.starts_with(":/") {
        return None;
    }
    if path
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("file:"))
    {
        let url = url::Url::parse(path).ok()?;
        if url.has_host() || url.query().is_some() || url.fragment().is_some() {
            return None;
        }
        return url.to_file_path().ok().map(|p| clean_path(&p));
    }
    if path.contains("://") && !path.starts_with('/') {
        return None;
    }
    Some(clean_path(&base.join(path)))
}

fn import(path: &Path, trust_commands: bool) -> Result<Library, String> {
    let path = &std::path::absolute(path).map_err(|e| e.to_string())?;
    let root = read_json(
        path,
        EXPORT_LIMIT,
        "imported library",
        &["collections", "games"],
    )?;
    let base = path.parent().unwrap_or(Path::new("/"));
    let asset = |value: &Value| {
        local_path(value.as_str().unwrap_or_default(), base).and_then(artwork::raster)
    };
    let list = |field: &str| root[field].as_array().into_iter().flatten();

    let consoles = list("collections")
        .map(|c| {
            // Prefer a dark variant of the exporter's icon.
            let icon = asset(&c["icon"]).map(|icon| {
                let dark = icon
                    .with_file_name("dark")
                    .join(icon.file_name().unwrap_or_default());
                artwork::raster(dark).unwrap_or(icon)
            });
            Console {
                short_name: text(c, "shortname"),
                name: text(c, "name"),
                abbr: text(c, "abbr"),
                brand: text(c, "brand"),
                year: c["year"].as_u64().unwrap_or(0).min(9999) as u32,
                date: text(c, "date"),
                note: text(c, "note"),
                order: c["order"].as_i64().unwrap_or(0) as i32,
                count: c["count"].as_u64().unwrap_or(0) as u32,
                has_icon: icon.is_some(),
                icon,
                ..Default::default()
            }
        })
        .collect();

    let games = list("games")
        .map(|g| {
            let a = &g["assets"];
            let mut assets = Assets {
                box_front: asset(&a["boxFront"]),
                auto_cover: asset(&a["autoCover"]),
                box_art: asset(&a["boxArt"]),
                logo: asset(&a["logo"]),
                screenshots: a["screenshots"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(&asset)
                    .collect(),
                legacy_scan: None,
            };
            if assets.box_front.is_none() {
                assets.box_front = assets.auto_cover.clone().or_else(|| assets.box_art.clone());
            }
            if assets.box_art.is_none() {
                assets.legacy_scan = local_path(a["boxArt"].as_str().unwrap_or_default(), base)
                    .filter(|p| artwork::is_misnamed_jpeg(p));
            }
            let mut seen = HashSet::new();
            assets.screenshots.retain(|p| seen.insert(p.clone()));

            let mut game = described(g);
            game.file =
                local_path(g["file"].as_str().unwrap_or_default(), base).unwrap_or_default();
            game.assets = assets;
            imported_command(&mut game, &text(g, "launch"), trust_commands);
            game
        })
        .collect();
    Ok(Library {
        consoles,
        games,
        ..Default::default()
    })
}

fn described(g: &Value) -> Game {
    let release = text(g, "release");
    let release = release
        .get(..10)
        .filter(|d| d.parse::<chrono::NaiveDate>().is_ok())
        .unwrap_or_default();
    let year = g["releaseYear"].as_i64().unwrap_or(0).clamp(0, 9999) as i32;
    let title = text(g, "title");
    let sort = text(g, "sortTitle");
    let c = &g["compatibility"];
    let rating = text(c, "rating");
    Game {
        id: text(g, "id"),
        sort_by: if sort.is_empty() { title.clone() } else { sort },
        title,
        franchise: text(g, "franchise"),
        summary: text(g, "summary"),
        description: text(g, "description"),
        developer: text(g, "developer"),
        publisher: text(g, "publisher"),
        genre: text(g, "genre"),
        players: g["players"].as_u64().unwrap_or(1).clamp(1, 999) as u32,
        release_year: if year > 0 {
            year
        } else {
            release.get(..4).and_then(|y| y.parse().ok()).unwrap_or(0)
        },
        release: release.into(),
        tags: g["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                Some(
                    titles::simplified(t.as_str()?)
                        .chars()
                        .take(64)
                        .collect::<String>(),
                )
            })
            .filter(|t| !t.is_empty())
            .take(16)
            .collect(),
        added: g["added"]
            .as_i64()
            .filter(|t| (1..=253_402_300_799).contains(t))
            .unwrap_or(0),
        time_to_beat: g["timeToBeat"].as_u64().unwrap_or(0).min(i32::MAX as u64) as u32,
        compatibility: ["perfect", "great", "playable", "issues", "broken"]
            .contains(&rating.as_str())
            .then(|| Compatibility {
                rating,
                source: text(c, "source"),
                estimate: c["estimate"].as_bool().unwrap_or(false),
            }),
        console: text(g, "collection"),
        blocked: text(g, "blocked"),
        ..Default::default()
    }
}

/// A trusted command comes first. Without one, a console Rift manages an
/// emulator for is played there: that takes nothing from the file but the
/// console and the ROM, so it is safe for any export.
fn imported_command(game: &mut Game, raw: &str, trusted: bool) {
    let has_file = !game.file.as_os_str().is_empty();
    if game.blocked.is_empty() {
        if !has_file {
            game.blocked = "No local ROM file configured for this game.".into();
        } else if raw.trim().is_empty() {
            game.blocked =
                "Rift has no emulator for this console, and the library gives no launch command."
                    .into();
        } else if !trusted {
            game.blocked = "Rift has no emulator for this console. The library names one, but Rift does not run \
                            commands from an imported library unless you allow it."
                .into();
        } else {
            match launch::tokenize(raw).filter(|c| c.first().is_some_and(|p| !p.is_empty())) {
                Some(command) => game.command = command,
                None => game.blocked = "The imported launch command is invalid.".into(),
            }
        }
    }
    if game.command.is_empty()
        && has_file
        && let Some(console) = registry::console(&game.console)
    {
        game.emulator = console.emulator.clone();
        game.blocked.clear();
    }
}

// ── folders to scan ──────────────────────────────────────────────────

#[derive(Default)]
struct Player {
    managed: String,
    program: String,
    arguments: Vec<String>,
}

/// Left out, the console's own emulator is used; null asks for none.
fn read_player(value: Option<&Value>, system: &str) -> Option<Player> {
    let Some(value) = value else {
        let managed = registry::console(system)
            .map(|c| c.emulator.clone())
            .unwrap_or_default();
        return Some(Player {
            managed,
            ..Default::default()
        });
    };
    if value.is_null() {
        return Some(Player::default());
    }
    let object = value.as_object()?;
    if let Some(id) = object.get("id") {
        let managed = id
            .as_str()
            .filter(|id| object.len() == 1 && registry::emulator(id).is_some())?;
        return Some(Player {
            managed: managed.into(),
            ..Default::default()
        });
    }
    let program = object.get("program")?.as_str()?;
    if program.trim().is_empty()
        || program.contains('\0')
        || program.contains("{file.")
        || ((program.contains('/') || (cfg!(windows) && program.contains(['\\', ':'])))
            && !Path::new(program).is_absolute())
    {
        return None;
    }
    let arguments = match object.get("arguments") {
        None => vec!["{file.path}".into()],
        Some(list) => list
            .as_array()?
            .iter()
            .map(|a| a.as_str().filter(|a| !a.contains('\0')).map(str::to_owned))
            .collect::<Option<_>>()?,
    };
    Some(Player {
        program: program.into(),
        arguments,
        ..Default::default()
    })
}

/// Without the number the system adds.
fn reason(error: &std::io::Error) -> String {
    let text = error.to_string();
    let end = text.find(" (os error").unwrap_or(text.len());
    let mut text = text[..end].trim_end_matches('.').to_owned();
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_lowercase();
    }
    text
}

/// Installed PS3, PS4 and Vita games are all called eboot; their folder has
/// the name.
fn game_name(file: &Path) -> String {
    let base = file
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if !base.eq_ignore_ascii_case("eboot") {
        return base;
    }
    file.ancestors()
        .skip(1)
        .filter_map(Path::file_name)
        .find(|n| *n != "USRDIR" && *n != "PS3_GAME")
        .map_or(base, |n| n.to_string_lossy().into_owned())
}

/// Installed PS3, PS4 and Vita games have many .bin files, and start from one.
pub(crate) fn starts_a_game(console: &registry::Console, file: &Path) -> bool {
    !["ps3", "ps4", "psvita"].contains(&console.id.as_str())
        || suffix(file) != "bin"
        || file
            .file_stem()
            .is_some_and(|n| n.eq_ignore_ascii_case("eboot"))
}

fn game_id(system: &str, relative: &Path) -> String {
    let mut hash = Sha256::new();
    hash.update(system);
    hash.update([0]);
    let relative = relative.to_string_lossy();
    #[cfg(windows)]
    let relative = relative.replace('\\', "/");
    hash.update(relative.as_bytes());
    format!("scan:{}", hex(&hash.finalize()))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The files a playlist names, which are played through it.
fn playlist(file: &Path) -> Vec<PathBuf> {
    let text = read_limited(file, 64 * 1024).unwrap_or_default();
    let text = String::from_utf8_lossy(&text).into_owned();
    let folder = file.parent().unwrap_or(Path::new("/"));
    let lines = text.trim_start_matches('\u{feff}').lines().map(str::trim);
    let lines = lines.filter(|l| !l.is_empty() && !l.starts_with('#'));
    lines
        .map(|line| clean_path(&folder.join(line.replace('\\', "/"))))
        .collect()
}

/// One game for all the discs it came on. Only what differs in nothing but
/// the number of the disc belongs together.
fn join_discs(mut games: Vec<Game>) -> Vec<Game> {
    let lists = games.iter().filter(|g| suffix(&g.file) == "m3u");
    let listed: HashSet<PathBuf> = lists.flat_map(|g| playlist(&g.file)).collect();
    games.retain(|g| !listed.contains(&g.file) || suffix(&g.file) == "m3u");

    let mut sets = HashMap::<_, Vec<(u32, usize)>>::new();
    for (i, game) in games.iter().enumerate() {
        let Some((at, number)) = game
            .tags
            .iter()
            .enumerate()
            .find_map(|(at, tag)| Some((at, titles::disc(tag)?)))
        else {
            continue;
        };
        let mut others = game.tags.clone();
        others.remove(at);
        // Some sets have a folder for each disc.
        let folder = game.file.parent().unwrap_or(Path::new("/"));
        let named = folder.file_name().unwrap_or_default().to_string_lossy();
        let own = titles::without_disc(&named) != named;
        let folder = folder.parent().filter(|_| own).unwrap_or(folder);
        let key = (
            folder.to_owned(),
            game.title.to_lowercase(),
            others,
            suffix(&game.file),
        );
        sets.entry(key).or_default().push((number, i));
    }
    let mut dropped = HashSet::new();
    for ((_, _, others, _), mut discs) in sets {
        discs.sort_unstable();
        let twice = discs.windows(2).any(|pair| pair[0].0 == pair[1].0);
        if discs.len() < 2 || twice {
            continue;
        }
        let label = |g: &Game| {
            let mut tags = g.tags.iter();
            tags.find(|t| titles::disc(t).is_some()).cloned()
        };
        let all = discs.iter().map(|&(_, i)| Disc {
            label: label(&games[i]).unwrap_or_default(),
            file: games[i].file.clone(),
        });
        let all: Vec<_> = all.collect();
        let pictures =
            |of: fn(&Game) -> Option<PathBuf>| discs.iter().find_map(|&(_, i)| of(&games[i]));
        let cover = pictures(|g| g.assets.box_front.clone());
        let shot = pictures(|g| g.assets.screenshots.first().cloned());
        let first = discs[0].1;
        dropped.extend(discs[1..].iter().map(|&(_, i)| i));
        let game = &mut games[first];
        game.assets.box_front = cover;
        game.assets.screenshots = shot.into_iter().collect();
        game.discs = all;
        game.tags = others;
    }
    let mut at = 0;
    games.retain(|_| {
        at += 1;
        !dropped.contains(&(at - 1))
    });
    games
}

/// Images by lower-case base name. PNG wins when a pack has both.
type Images = HashMap<String, PathBuf>;

fn image_rank(path: &Path) -> Option<usize> {
    let suffix = suffix(path);
    ["png", "jpg", "jpeg", "webp"]
        .iter()
        .position(|s| *s == suffix)
}

fn add_image(images: &mut Images, path: PathBuf) {
    let Some(rank) = image_rank(&path) else {
        return;
    };
    let key = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    if images
        .get(&key)
        .and_then(|old| image_rank(old))
        .is_none_or(|old| rank < old)
    {
        images.insert(key, path);
    }
}

fn artwork_folders(
    value: Option<&Value>,
    config: &Path,
    root: &Path,
    usual: &[&str],
) -> Option<Vec<Images>> {
    let folders: Vec<PathBuf> = match value {
        None | Some(Value::Null) => usual.iter().map(|name| root.join(name)).collect(),
        Some(Value::String(path)) => vec![config.join(path)],
        Some(Value::Array(paths)) => paths
            .iter()
            .map(|p| p.as_str().map(|p| config.join(p)))
            .collect::<Option<_>>()?,
        Some(_) => return None,
    };
    let index = |folder: PathBuf| {
        let folder = clean_path(&folder);
        if !fs::symlink_metadata(&folder).ok()?.is_dir() {
            return None;
        }
        let mut images = Images::new();
        for entry in fs::read_dir(&folder).ok()?.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_file()) {
                add_image(&mut images, entry.path());
            }
        }
        Some(images)
    };
    Some(folders.into_iter().filter_map(index).collect())
}

fn find_image<'a>(
    indexes: impl IntoIterator<Item = &'a Images>,
    names: &[String],
) -> Option<PathBuf> {
    indexes.into_iter().find_map(|index| {
        names
            .iter()
            .filter_map(|n| index.get(&n.to_lowercase()))
            .find(|p| artwork::is_raster(p))
            .cloned()
    })
}

fn scan(path: &Path, previous: &HashMap<String, Arc<titles::Clean>>) -> Result<Library, String> {
    static SYSTEM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^[a-z0-9][a-z0-9_-]{0,63}$").unwrap());
    static EXTENSION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("^[a-z0-9][a-z0-9_+-]{0,31}$").unwrap());

    let path = &std::path::absolute(path).map_err(|e| e.to_string())?;
    if !path.exists() {
        return Err(format!(
            "There is no library yet. Choose your games folder in Rift, or create {}.",
            path.display()
        ));
    }
    let config = read_json(path, CONFIG_LIMIT, "library configuration", &["systems"])?;
    let config_dir = path.parent().unwrap_or(Path::new("/"));
    let mut seen = HashSet::new();
    let mut library = Library::default();
    let mut parsed = HashMap::new();

    for (i, system) in config["systems"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let id = text(system, "id");
        let name = text(system, "name").trim().to_owned();
        let directory = text(system, "directory");
        if !SYSTEM.is_match(&id)
            || !seen.insert(id.clone())
            || name.is_empty()
            || directory.trim().is_empty()
            || directory.contains('\0')
        {
            return Err(format!(
                "System {} needs a unique lower-case id, a name and a directory.",
                i + 1
            ));
        }

        let mut extensions = HashSet::new();
        for item in system["extensions"].as_array().into_iter().flatten() {
            let extension = item.as_str().unwrap_or_default().to_lowercase();
            let extension = extension.strip_prefix('.').unwrap_or(&extension);
            if !EXTENSION.is_match(extension) {
                return Err(format!("System '{id}' lists an invalid file extension."));
            }
            extensions.insert(extension.to_owned());
        }
        if extensions.is_empty() {
            return Err(format!(
                "System '{id}' needs at least one ROM file extension."
            ));
        }
        let Some(player) = read_player(system.get("emulator"), &id) else {
            return Err(format!(
                "System '{id}' has an invalid emulator. Use a program name or an absolute program path and an array \
                 of argument strings, or the id of an emulator Rift manages."
            ));
        };
        let clean = match system.get("titles").map(|t| t.as_str()) {
            None | Some(Some("clean")) => true,
            Some(Some("file")) => false,
            _ => {
                return Err(format!(
                    "System '{id}' has an invalid titles setting. Use \"clean\" or \"file\"."
                ));
            }
        };

        let join = match system.get("discs").map(|d| d.as_str()) {
            None | Some(Some("join")) => clean,
            Some(Some("separate")) => false,
            _ => {
                return Err(format!(
                    "System '{id}' has an invalid discs setting. Use \"join\" or \"separate\"."
                ));
            }
        };

        let root = clean_path(&config_dir.join(&directory));
        // A drive that is not connected must not take the other consoles along.
        let problem = match fs::read_dir(&root) {
            Ok(_) => String::new(),
            Err(e) => format!("Cannot open {}: {}.", root.display(), reason(&e)),
        };
        let folders = |field: &str, usual: &[&str]| {
            artwork_folders(system.get(field), config_dir, &root, usual)
        };
        let (Some(covers), Some(shots)) = (
            folders(
                "covers",
                &[
                    "covers",
                    "media/covers",
                    "media/box2dfront",
                    "boxart",
                    "Named_Boxarts",
                ],
            ),
            folders(
                "screenshots",
                &["screenshots", "media/screenshots", "snaps", "Named_Snaps"],
            ),
        ) else {
            return Err(format!(
                "System '{id}' lists invalid artwork folders. Use a path or an array of paths."
            ));
        };

        // Links out of the tree are not followed, and archives not opened.
        // Images on the way may be covers saved beside their game.
        let managed = registry::console(&id).filter(|_| !player.managed.is_empty());
        let mut files = Vec::new();
        let mut beside = HashMap::<PathBuf, Images>::new();
        let visible = |e: &walkdir::DirEntry| {
            e.depth() == 0 || !e.file_name().as_encoded_bytes().starts_with(b".")
        };
        for entry in WalkDir::new(&root)
            .into_iter()
            .filter_entry(visible)
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            if extensions.contains(&suffix(entry.path())) {
                if managed.is_none_or(|c| starts_a_game(c, entry.path())) {
                    files.push(entry);
                }
            } else if image_rank(entry.path()).is_some() {
                let folder = entry.path().parent().unwrap_or(&root).to_owned();
                add_image(beside.entry(folder).or_default(), entry.into_path());
            }
        }
        files.sort_by(|a, b| a.path().as_os_str().cmp(b.path().as_os_str()));

        let mut games = Vec::new();
        for entry in &files {
            let file = entry.path();
            let base = game_name(file);
            let mut game = Game {
                id: game_id(&id, file.strip_prefix(&root).unwrap_or(file)),
                title: base.clone(),
                sort_by: base.clone(),
                from_file: clean,
                players: 1,
                console: id.clone(),
                file: file.into(),
                added: entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok()?.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as i64),
                emulator: player.managed.clone(),
                ..Default::default()
            };
            if !player.program.is_empty() {
                game.command = vec![player.program.clone()];
                game.command.extend(player.arguments.iter().cloned());
            } else if player.managed.is_empty() {
                game.blocked =
                    "Add an emulator for this system in the library configuration.".into();
            }
            let mut names = vec![base.clone(), titles::thumbnail_name(&base)];
            if clean {
                let c = parsed.entry(base.clone()).or_insert_with(|| {
                    previous
                        .get(&base)
                        .cloned()
                        .unwrap_or_else(|| Arc::new(titles::from_file_name(&base)))
                });
                let all = titles::without_disc(&base);
                names.extend([titles::thumbnail_name(&all), all]);
                names.extend([c.title.clone(), titles::thumbnail_name(&c.title)]);
                (game.title, game.sort_by, game.tags) =
                    (c.title.clone(), c.sort_title.clone(), c.tags.clone());
            }
            let own = beside.get(file.parent().unwrap_or(&root));
            game.assets.box_front = find_image(own.into_iter().chain(&covers), &names);
            game.assets.screenshots = find_image(&shots, &names).into_iter().collect();
            games.push(game);
        }
        if join {
            games = join_discs(games);
        }
        let covered = games.iter().filter(|g| g.assets.box_front.is_some());
        let (covers, count) = (covered.count() as u32, games.len() as u32);
        library.games.append(&mut games);

        let abbr = system["abbr"].as_str().map_or_else(
            || id.chars().take(4).collect::<String>().to_uppercase(),
            str::to_owned,
        );
        library.consoles.push(Console {
            abbr,
            name,
            brand: text(system, "brand"),
            year: system["year"].as_u64().unwrap_or(0).min(9999) as u32,
            order: library.consoles.len() as i32,
            count,
            directory: root,
            program: player.program,
            emulator: player.managed,
            covers,
            short_name: id,
            problem,
            ..Default::default()
        });
    }
    library.names = Arc::new(parsed);
    Ok(library)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelf(files: &[(&str, &str)], discs: &str) -> Vec<(String, String, usize)> {
        let dir = tempfile::tempdir().unwrap();
        let roms = dir.path().join("roms");
        for (name, text) in files {
            let file = roms.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let config = dir.path().join("library.json");
        let system = serde_json::json!({
            "id": "ps1", "name": "PlayStation", "directory": roms,
            "extensions": ["cue", "chd", "m3u"], "discs": discs,
        });
        let text = serde_json::json!({ "systems": [system] }).to_string();
        fs::write(&config, text).unwrap();
        let library = Library::load(&Source::Config(config)).unwrap();
        assert_eq!(library.consoles[0].count as usize, library.games.len());
        let games = library.games.iter();
        let mut games: Vec<_> = games
            .map(|g| (g.title.clone(), g.version(), g.discs.len()))
            .collect();
        games.sort();
        games
    }

    fn is(title: &str, version: &str, discs: usize) -> (String, String, usize) {
        (title.into(), version.into(), discs)
    }

    #[test]
    fn joins_the_discs_of_one_game() {
        let files = [
            ("A (USA) (Disc 1).chd", ""),
            ("A (USA) (Disc 2).chd", ""),
            ("A (USA) (Disc 10).chd", ""),
            // Another region, kind of file or revision is another copy.
            ("A (Japan) (Disc 1).chd", ""),
            ("A (USA) (Disc 1).cue", ""),
            ("A (USA) (Disc 3) (Rev 1).chd", ""),
            // A folder for each disc, without the first.
            ("B (Disc B)/B (Disc B).cue", ""),
            ("B (Disc C)/B (Disc C).cue", ""),
            ("Discworld (Europe).cue", ""),
        ];
        assert_eq!(
            shelf(&files, "join"),
            [
                is("A", "Japan · Disc 1", 0),
                is("A", "USA", 3),
                is("A", "USA · Disc 1", 0),
                is("A", "USA · Disc 3 · Rev 1", 0),
                is("B", "", 2),
                is("Discworld", "Europe", 0),
            ]
        );
        assert_eq!(shelf(&files, "separate").len(), files.len());
    }

    #[test]
    fn a_playlist_stands_for_its_discs() {
        let files = [
            ("A (Disc 1).chd", ""),
            ("A (Disc 2).chd", ""),
            (
                "A.m3u",
                "\u{feff}#EXTM3U\r\nA (Disc 1).chd\r\n./A (Disc 2).chd\r\n",
            ),
            ("B.chd", ""),
        ];
        assert_eq!(shelf(&files, "join"), [is("A", "", 0), is("B", "", 0)]);
        assert_eq!(shelf(&files, "separate").len(), 4);
    }

    #[test]
    fn a_title_without_brackets_is_never_a_disc() {
        assert_eq!(titles::disc("Disc 2 of 3"), Some(2));
        assert_eq!(titles::disc("disk b"), Some(2));
        assert_eq!(titles::disc("Disc 1 Extras"), None);
        assert_eq!(
            titles::without_disc("Disc 2 (USA) (Disc 2)"),
            "Disc 2 (USA)"
        );
    }
}

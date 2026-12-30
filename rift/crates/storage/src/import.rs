//! Finds games in a folder and copies them to where the library looks.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use walkdir::WalkDir;

use crate::classify::{self, FileKind, classify, console, is_web_page, suffix};
use crate::error::{Error, Kind, Result};
use crate::files::{Task, clean, copy_new, identical, modified, occupied, real, space, human};
use crate::integrity;
use crate::layout::{Category, GameRef};
use crate::library::Library;
use crate::storage::Storage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Status {
    New,
    /// The library has a file with the same content.
    Duplicate,
    /// Another file has its name.
    Conflict,
    /// Several consoles use this file type. Say which one it is.
    NeedsConsole,
    Problem,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub title: String,
    pub kind: FileKind,
    pub console: Option<&'static str>,
    /// What to copy, and where to. A disc image has several files.
    pub files: Vec<(PathBuf, PathBuf)>,
    pub bytes: u64,
    pub status: Status,
    pub note: String,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub items: Vec<Item>,
    /// Files the library has already.
    pub known: usize,
    /// Saves, artwork and everything else that is not a game.
    pub ignored: usize,
}

fn name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into()
}

/// A Wii U game as a folder.
fn is_folder_game(path: &Path) -> bool {
    ["code", "content", "meta"].iter().all(|n| path.join(n).is_dir())
}

/// Everything a sheet needs, following playlists into cue sheets.
fn with_parts(path: &Path) -> std::result::Result<Vec<PathBuf>, String> {
    let mut all = vec![path.to_owned()];
    let mut i = 0;
    while i < all.len() {
        let folder = all[i].parent().unwrap_or(Path::new("/")).to_owned();
        let parts = classify::parts(&all[i]).ok_or("It names files in another folder.")?;
        let mut parts: Vec<_> = parts.into_iter().map(|n| folder.join(n)).collect();
        parts.sort();
        for part in parts {
            if !part.is_file() {
                return Err(format!("{} is missing.", name(&part)));
            }
            if !all.contains(&part) {
                all.push(part);
            }
        }
        i += 1;
    }
    Ok(all)
}

/// Look through a folder, or at one file. Reads only.
pub fn find(storage: &Storage, library: &Library, place: &Path, hint: Option<&str>, task: &Task) -> Result<Found> {
    let hint = match hint {
        Some(name) => Some(console(name).ok_or_else(|| Error::invalid(format!("Rift does not know the console {name}.")))?),
        None => None,
    };
    let place = clean(place);
    if !place.exists() {
        return Err(Error::new(Kind::NotFound, format!("{} does not exist.", place.display())));
    }
    let mut own: Vec<PathBuf> = library.shelves.iter().map(|s| real(&s.folder)).collect();
    own.extend(Category::ALL.iter().filter(|c| **c != Category::Downloads).map(|&c| real(&storage.dir(c))));
    let known: HashSet<PathBuf> = library.games.iter().map(|g| real(&g.file)).collect();

    let mut found = Found::default();
    let mut candidates: Vec<(Vec<PathBuf>, PathBuf, bool)> = Vec::new();
    let mut walk = WalkDir::new(&place).follow_root_links(true).sort_by_file_name().into_iter();
    while let Some(entry) = walk.next() {
        task.check()?;
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let hidden = entry.depth() > 0 && entry.file_name().as_encoded_bytes().starts_with(b".");
        if entry.file_type().is_dir() {
            if own.contains(&real(path)) {
                found.known += known.iter().filter(|k| k.starts_with(real(path))).count();
                walk.skip_current_dir();
            } else if hidden {
                walk.skip_current_dir();
            } else if is_folder_game(path) {
                let files = WalkDir::new(path).sort_by_file_name().into_iter().flatten().filter(|e| e.file_type().is_file());
                candidates.push((files.map(|e| e.into_path()).collect(), path.to_owned(), true));
                walk.skip_current_dir();
            }
            continue;
        }
        if !entry.file_type().is_file() || hidden {
            continue;
        }
        if known.contains(&real(path)) {
            found.known += 1;
            continue;
        }
        candidates.push((vec![path.to_owned()], path.to_owned(), false));
    }

    // Playlists first, so that they claim their cue sheets.
    let mut claimed = HashSet::new();
    let rank = |p: &Path| match suffix(p).as_str() {
        "m3u" => 0,
        "cue" | "ccd" | "mds" => 1,
        _ => 2,
    };
    let mut broken = HashMap::new();
    let mut order: Vec<usize> = (0..candidates.len()).filter(|&i| !candidates[i].2).collect();
    order.sort_by_key(|&i| rank(&candidates[i].1));
    for i in order {
        let main = candidates[i].1.clone();
        if claimed.contains(&main) || rank(&main) == 2 {
            continue;
        }
        match with_parts(&main) {
            Ok(files) => {
                claimed.extend(files[1..].iter().cloned());
                candidates[i].0 = files;
            }
            Err(why) => drop(broken.insert(main, why)),
        }
    }
    candidates.retain(|c| !claimed.contains(&c.1));

    // Games by title ID, for the updates and DLC that belong to them.
    let mut titles: HashMap<String, GameRef> = HashMap::new();
    for g in &library.games {
        if let Some(id) = classify(&g.file, console(&g.game.console)).title {
            titles.entry(id).or_insert_with(|| g.game.clone());
        }
    }
    let mut sizes = HashMap::<&'static str, HashMap<u64, Vec<PathBuf>>>::new();
    let mut taken = HashSet::new();
    let count = candidates.len() as u64;
    for (i, (files, main, folder_game)) in candidates.into_iter().enumerate() {
        task.say(&format!("Looking at {}", name(&main)), i as u64, count);
        // The nearest folder named after a console.
        let near = main
            .ancestors()
            .skip(1)
            .take_while(|p| p.starts_with(&place))
            .find_map(|p| console(&name(p)));
        let class = if folder_game {
            classify::Class { kind: FileKind::Game, console: Some("wiiu"), title: None }
        } else {
            classify(&main, hint.or(near))
        };
        let category = match class.kind {
            FileKind::Game => Category::Roms,
            FileKind::Update => Category::Updates,
            FileKind::Dlc => Category::Dlc,
            _ => {
                found.ignored += 1;
                continue;
            }
        };
        let title = if folder_game { name(&main) } else { main.file_stem().unwrap_or_default().to_string_lossy().into() };
        let bytes = files.iter().filter_map(|f| fs::metadata(f).ok()).map(|m| m.len()).sum();
        let mut item =
            Item { title, kind: class.kind, console: class.console, files: vec![], bytes, status: Status::New, note: String::new() };
        let mut stop = |mut item: Item, status, note: String| {
            (item.status, item.note) = (status, note);
            // Still name the file it is about.
            item.files = vec![(main.clone(), PathBuf::new())];
            found.items.push(item);
        };
        if let Some(why) = broken.remove(&main) {
            stop(item, Status::Problem, why);
            continue;
        }
        if is_web_page(&main) {
            stop(item, Status::Problem, "It is a web page, not a game. Its download probably failed.".into());
            continue;
        }
        let Some(console_id) = class.console else {
            stop(item, Status::NeedsConsole, "Several consoles use this file type.".into());
            continue;
        };
        let folder = if category == Category::Roms {
            let shelf = library.shelf(console_id).map(|s| s.folder.clone());
            shelf.unwrap_or_else(|| storage.dir(Category::Roms).join(console_id))
        } else {
            match class.title.as_ref().and_then(|t| titles.get(t)) {
                Some(game) => storage.game_dir(category, game)?,
                None => {
                    stop(item, Status::Problem, "Rift could not tell which of your games it belongs to.".into());
                    continue;
                }
            }
        };
        let base = main.parent().unwrap_or(Path::new("/"));
        let folder = if files.len() > 1 && !folder_game { folder.join(&item.title) } else { folder };
        item.files = files.iter().map(|f| (f.clone(), folder.join(f.strip_prefix(base).unwrap_or(f)))).collect();

        // The largest file stands for all of them.
        let largest = files.iter().max_by_key(|f| fs::metadata(f).map_or(0, |m| m.len())).expect("at least one");
        let size = fs::metadata(largest).map_or(0, |m| m.len());
        if category == Category::Roms {
            let index = sizes.entry(console_id).or_insert_with(|| {
                let mut index = HashMap::<u64, Vec<PathBuf>>::new();
                for g in library.games.iter().filter(|g| console(&g.game.console) == Some(console_id)) {
                    for part in with_parts(&g.file).unwrap_or_else(|_| vec![g.file.clone()]) {
                        if let Ok(m) = fs::metadata(&part) {
                            index.entry(m.len()).or_default().push(part);
                        }
                    }
                }
                index
            });
            let mut same = None;
            for other in index.get(&size).into_iter().flatten() {
                if identical(largest, other, task)? {
                    same = Some(other.clone());
                    break;
                }
            }
            if let Some(same) = same {
                (item.status, item.note) = (Status::Duplicate, format!("The same as {}.", name(&same)));
                found.items.push(item);
                continue;
            }
            index.entry(size).or_default().push(largest.clone());
        }
        if let Some((_, to)) = item.files.iter().find(|(_, to)| occupied(to) || taken.contains(to)) {
            let same = item.files.iter().all(|(from, to)| identical(from, to, task).unwrap_or(false));
            (item.status, item.note) = if same {
                (Status::Duplicate, "It is stored already.".into())
            } else {
                (Status::Conflict, format!("{} exists already, with other content.", name(to)))
            };
        }
        if item.status == Status::New {
            taken.extend(item.files.iter().map(|(_, to)| to.clone()));
        }
        found.items.push(item);
    }
    Ok(found)
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub imported: usize,
    pub bytes: u64,
    pub failed: Vec<(String, String)>,
    /// Checked copies whose original could not be deleted.
    pub kept: Vec<PathBuf>,
}

/// Copy the new items. Every copy is read back and compared. With `remove`,
/// the originals of an item are deleted once all of its files are safe.
/// One item that fails is undone and does not stop the others.
pub fn import(storage: &Storage, items: &[Item], remove: bool, task: &Task) -> Result<Imported> {
    storage.require()?;
    let new: Vec<&Item> = items.iter().filter(|i| i.status == Status::New).collect();
    let total: u64 = new.iter().map(|i| i.bytes).sum();
    let mut needed = HashMap::<Option<u64>, (u64, PathBuf)>::new();
    for item in &new {
        if let Some((_, to)) = item.files.first() {
            needed.entry(crate::files::device(to)).or_insert((0, to.clone())).0 += item.bytes;
        }
    }
    for (bytes, place) in needed.values() {
        let (free, _) = space(place)?;
        if free < *bytes {
            return Err(Error::new(Kind::NoSpace, format!("This needs {}, and {} is free.", human(*bytes), human(free))));
        }
    }
    let mut result = Imported::default();
    let mut done = 0;
    for item in new {
        let start = done;
        let mut written: Vec<(PathBuf, String)> = Vec::new();
        // Folders that will be made for this item alone, innermost first.
        let mut made: Vec<PathBuf> =
            item.files.iter().flat_map(|(_, to)| to.ancestors().skip(1)).filter(|f| !f.exists()).map(Path::to_owned).collect();
        made.sort_by_key(|f| std::cmp::Reverse(f.components().count()));
        made.dedup();
        let copied: Result<()> = item.files.iter().try_for_each(|(from, to)| {
            task.say(&format!("Copying {}", item.title), done, total);
            let sum = copy_new(from, to, task, &mut |n| done += n)?;
            written.push((to.clone(), sum));
            Ok(())
        });
        match copied {
            Ok(()) => {
                result.imported += 1;
                result.bytes += item.bytes;
                let sums = written.into_iter().filter_map(|(p, sum)| Some((storage.reference(&p)?, sum)));
                // Without it, the next check records them for the first time.
                let _ = integrity::record(storage, sums);
                if remove {
                    // A copy has its original's date, so this sees a change.
                    let state = |p: &Path| fs::symlink_metadata(p).ok().map(|m| (m.len(), modified(&m)));
                    let kept = item.files.iter().filter(|(from, to)| state(from) != state(to) || fs::remove_file(from).is_err());
                    result.kept.extend(kept.map(|(from, _)| from.clone()));
                }
            }
            Err(e) => {
                for (path, _) in &written {
                    let _ = fs::remove_file(path);
                }
                for folder in made {
                    let _ = fs::remove_dir(folder);
                }
                if e.kind == Kind::Cancelled {
                    return Err(e);
                }
                result.failed.push((item.title.clone(), e.message));
                done = start + item.bytes;
            }
        }
    }
    Ok(result)
}

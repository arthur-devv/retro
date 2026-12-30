//! The part of a Rift library the storage needs: which game is which file,
//! and how to follow files that moved.
//!
//! Both kinds of library are supported: folders to scan, and an export with a
//! list of games. IDs come from a file's path below its console's folder, so
//! as long as that path stays the same a game keeps its progress and covers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::classify::suffix;
use crate::error::{Error, Result};
use crate::files::{clean, read_limited, write_atomic};
use crate::json::Json;
use crate::layout::{GameRef, hex};

const LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// `library.json` with a `systems` array.
    Config(PathBuf),
    /// An export with `collections` and `games`.
    Export(PathBuf),
}

impl Source {
    pub fn path(&self) -> &Path {
        match self {
            Source::Config(p) | Source::Export(p) => p,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Game {
    pub game: GameRef,
    pub file: PathBuf,
}

/// A folder a console's games are read from.
#[derive(Debug, Clone, PartialEq)]
pub struct Shelf {
    pub console: String,
    pub name: String,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct Library {
    pub games: Vec<Game>,
    pub shelves: Vec<Shelf>,
}

fn read(path: &Path) -> Result<Json> {
    let bytes = read_limited(path, LIMIT).map_err(|e| Error::io("read the library", path, &e))?;
    serde_json::from_slice(&bytes).map_err(|e| Error::invalid(format!("The library at {} is not valid: {e}.", path.display())))
}

/// A path as a library file may write it: absolute, relative or `file://`.
fn local(text: &str, base: &Path) -> Option<PathBuf> {
    if text.trim().is_empty() || text.contains('\0') {
        return None;
    }
    if let Some(url) = text.strip_prefix("file://") {
        let mut bytes = Vec::new();
        let raw = url.as_bytes();
        let mut i = 0;
        while i < raw.len() {
            let code = (raw[i] == b'%').then(|| url.get(i + 1..i + 3)).flatten();
            if let Some(byte) = code.and_then(|c| u8::from_str_radix(c, 16).ok()) {
                bytes.push(byte);
                i += 3;
            } else {
                bytes.push(raw[i]);
                i += 1;
            }
        }
        let path = String::from_utf8(bytes).ok()?;
        return path.starts_with('/').then(|| clean(Path::new(&path)));
    }
    if text.contains("://") && !text.starts_with('/') {
        return None;
    }
    Some(clean(&base.join(text)))
}

fn folder_of(path: &Path) -> PathBuf {
    std::path::absolute(path).ok().and_then(|p| p.parent().map(Path::to_owned)).unwrap_or_else(|| "/".into())
}

impl Library {
    pub fn load(source: &Source) -> Result<Self> {
        let root = read(source.path())?;
        let base = folder_of(source.path());
        let mut library = Self::default();
        match source {
            Source::Export(_) => {
                let names: BTreeMap<&str, &str> =
                    root.list("collections").iter().map(|c| (c.text("shortname"), c.text("name"))).collect();
                for g in root.list("games") {
                    let Some(file) = local(g.text("file"), &base) else { continue };
                    let game = GameRef {
                        console: g.text("collection").into(),
                        id: g.text("id").into(),
                        title: g.text("title").into(),
                    };
                    // "nds/Sub/a.nds" says how deep below the console's
                    // folder the file is.
                    let relative = game.id.strip_prefix(&format!("{}/", game.console)).unwrap_or_default();
                    let depth = Path::new(relative).components().count();
                    let folder = if depth > 0 && file.ends_with(relative) {
                        file.ancestors().nth(depth)
                    } else {
                        file.parent()
                    };
                    let shelf = Shelf {
                        name: names.get(game.console.as_str()).copied().unwrap_or(&game.console).into(),
                        console: game.console.clone(),
                        folder: folder.unwrap_or(Path::new("/")).into(),
                    };
                    if !library.shelves.contains(&shelf) {
                        library.shelves.push(shelf);
                    }
                    library.games.push(Game { game, file });
                }
            }
            Source::Config(_) => {
                for system in root.list("systems") {
                    let (console, Some(folder)) = (system.text("id"), local(system.text("directory"), &base)) else {
                        continue;
                    };
                    let extensions: Vec<String> = system
                        .list("extensions")
                        .iter()
                        .filter_map(|e| if let Json::Text(t) = e { Some(t.trim_start_matches('.').to_lowercase()) } else { None })
                        .collect();
                    let visible =
                        |e: &walkdir::DirEntry| e.depth() == 0 || !e.file_name().as_encoded_bytes().starts_with(b".");
                    for entry in WalkDir::new(&folder).into_iter().filter_entry(visible).flatten() {
                        if !entry.file_type().is_file() || !extensions.contains(&suffix(entry.path())) {
                            continue;
                        }
                        let relative = entry.path().strip_prefix(&folder).unwrap_or(entry.path());
                        library.games.push(Game {
                            game: GameRef {
                                console: console.into(),
                                id: scan_id(console, relative),
                                title: entry.path().file_stem().unwrap_or_default().to_string_lossy().into(),
                            },
                            file: entry.into_path(),
                        });
                    }
                    library.shelves.push(Shelf { console: console.into(), name: system.text("name").into(), folder });
                }
            }
        }
        Ok(library)
    }

    /// Where new games for a console have to go to appear in the library.
    pub fn shelf(&self, console: &str) -> Option<&Shelf> {
        let mut all = self.shelves.iter().filter(|s| s.console == console);
        all.next().filter(|_| all.next().is_none())
    }
}

/// The ID the library scanner gives a file.
pub fn scan_id(console: &str, relative: &Path) -> String {
    let mut hash = Sha256::new();
    hash.update(console);
    hash.update([0]);
    hash.update(relative.to_string_lossy().as_bytes());
    format!("scan:{}", hex(&hash.finalize()))
}

/// Point a library at files that moved. `moved` returns the new path of a file
/// or folder, or `None` for one that stays. Returns how many entries changed,
/// and writes only when `save` is set.
pub fn follow(source: &Source, moved: &dyn Fn(&Path) -> Option<PathBuf>, save: bool) -> Result<u64> {
    let mut root = read(source.path())?;
    let base = folder_of(source.path());
    // Fields that hold a path even when it does not look like one.
    let paths: &[&str] = match source {
        Source::Config(_) => &["directory", "covers", "screenshots"],
        Source::Export(_) => &["file"],
    };
    let mut changed = 0;
    root.each_text("", &mut |field, text| {
        if !paths.contains(&field) && !text.starts_with('/') {
            return;
        }
        if let Some(new) = local(text, &base).and_then(|p| moved(&p)).and_then(|p| p.to_str().map(str::to_owned)) {
            *text = new;
            changed += 1;
        }
    });
    if save && changed > 0 {
        let mut bytes = serde_json::to_vec_pretty(&root).map_err(|e| Error::invalid(e.to_string()))?;
        bytes.push(b'\n');
        // The library is often a link into a dotfiles repository.
        write_atomic(&crate::files::real(source.path()), &bytes)?;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reads_an_export_and_finds_each_consoles_folder() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        fs::write(&path, r#"{"collections":[{"shortname":"ps1","name":"PlayStation"}],"games":[
            {"id":"ps1/Crash/Crash.cue","collection":"ps1","title":"Crash","file":"/g/PS1/Crash/Crash.cue"},
            {"id":"ps1/Spyro.bin","collection":"ps1","title":"Spyro","file":"file:///g/PS1/Spy%72o.bin"},
            {"id":"other","collection":"nds","title":"A","file":"roms/a.nds"},
            {"id":"remote","collection":"nds","title":"B","file":"https://example.invalid/a"}]}"#).unwrap();
        let library = Library::load(&Source::Export(path)).unwrap();
        assert_eq!(library.games.len(), 3);
        assert_eq!(library.shelf("ps1").unwrap().folder, Path::new("/g/PS1"));
        assert_eq!(library.shelf("ps1").unwrap().name, "PlayStation");
        assert_eq!(library.shelf("nds").unwrap().folder, dir.path().join("roms"));
    }

    #[test]
    fn follows_moves_and_keeps_everything_else() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        let text = "{\n  \"zebra\": 1.5,\n  \"systems\": [\n    {\n      \"id\": \"nds\",\n      \"directory\": \"games/DS\",\n      \
                    \"name\": \"games/DS\",\n      \"emulator\": null\n    }\n  ],\n  \"apple\": -3\n}\n";
        fs::write(&path, text).unwrap();
        let old = dir.path().join("games/DS");
        let moved = |p: &Path| p.strip_prefix(&old).ok().map(|r| if r.as_os_str().is_empty() { "/new/nds".into() } else { Path::new("/new/nds").join(r) });
        let source = Source::Config(path.clone());
        assert_eq!(follow(&source, &moved, false).unwrap(), 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        follow(&source, &moved, true).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text.replacen("games/DS", "/new/nds", 1));
    }
}

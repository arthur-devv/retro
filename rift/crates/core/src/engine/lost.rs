//! Games you did something with whose file is gone, most often because it got
//! another name or folder. A game is known by its place, so it looks new then.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Serialize;
use ts_rs::TS;

use super::{Engine, Event, State, modified};
use crate::emulators::registry;
use crate::identity::{fingerprint, stamp};
use crate::library::Game;
use crate::store::{Known, Progress, Status};
use crate::titles::comparable;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LostGame {
    pub id: String,
    pub title: String,
    pub console: String,
    /// Where it was, below the folder of its console.
    pub file: String,
    pub favorite: bool,
    pub status: Status,
    pub play_time: u32,
    #[ts(type = "number")]
    pub last_played: i64,
    /// What it could be now, the most likely first.
    pub matches: Vec<FileMatch>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileMatch {
    pub game: String,
    pub file: String,
    /// The files have the same contents, and not just the same title.
    pub same_file: bool,
}

/// Below the folder of its console, as that is what tells files apart.
fn shown(state: &State, console: &str, file: &Path) -> String {
    let folder = state.library.console(console).map(|c| &c.directory);
    let folder = folder.filter(|f| !f.as_os_str().is_empty());
    let below = folder.and_then(|f| file.strip_prefix(f).ok());
    below.unwrap_or(file).display().to_string()
}

fn full_title(game: &Game) -> String {
    match game.version() {
        version if version.is_empty() => game.title.clone(),
        version => format!("{} ({version})", game.title),
    }
}

impl Engine {
    /// You did something with it that would be missed.
    fn is_dear(&self, state: &State, native: &HashSet<String>, id: &str) -> bool {
        state.store.progress(id) != Progress::default()
            || native.contains(id)
            || self.covers.has_own(id)
    }

    /// Note what the files of these games are, to find them again. Reads
    /// only those that are new or changed.
    fn remember(&self, games: Vec<Game>) {
        if games.is_empty() {
            return;
        }
        let known = self.state().store.known().unwrap_or_default();
        let known: HashMap<_, _> = known.iter().map(|k| (&*k.game, k)).collect();
        let mut changed = Vec::new();
        for game in games {
            let Some((size, modified)) = stamp(&game.file) else {
                continue;
            };
            let mut now = Known {
                title: full_title(&game),
                game: game.id,
                console: game.console,
                file: game.file,
                size,
                modified,
                fingerprint: String::new(),
            };
            let before = known.get(&*now.game);
            if let Some(before) = before.filter(|b| (b.size, b.modified) == (size, modified)) {
                now.fingerprint = before.fingerprint.clone();
            }
            if now.fingerprint.is_empty() {
                match fingerprint(&now.file) {
                    Ok(print) => now.fingerprint = print,
                    Err(e) => {
                        log::warn!("{}: {e}", now.file.display());
                        continue;
                    }
                }
            }
            if before.is_none_or(|b| **b != now) {
                changed.push(now);
            }
        }
        if !changed.is_empty()
            && let Err(e) = self.state().store.remember_files(&changed)
        {
            log::warn!("{e}");
        }
    }

    pub(super) fn remember_one(&self, id: &str) {
        let state = self.state();
        let native = state.store.games_with_native().unwrap_or_default();
        let game = state.library.game(id);
        let game = game.filter(|g| self.is_dear(&state, &native, &g.id));
        let game = game.cloned();
        drop(state);
        self.remember(game.into_iter().collect());
    }

    /// Away from the interface: the first time, this reads a little of each
    /// game you played.
    pub(super) fn remember_all(&self) {
        let Some(engine) = self.this.upgrade() else {
            return;
        };
        std::thread::spawn(move || {
            let state = engine.state();
            let native = state.store.games_with_native().unwrap_or_default();
            let games = state.library.games.iter();
            let dear: Vec<_> = games
                .filter(|g| engine.is_dear(&state, &native, &g.id))
                .cloned()
                .collect();
            drop(state);
            engine.remember(dear);
        });
    }

    fn lost(&self, state: &State) -> Vec<Known> {
        // A console without any games is most often a drive that is not
        // connected, and its games are not lost.
        let here: HashSet<_> = state.library.games.iter().map(|g| &*g.console).collect();
        let native = state.store.games_with_native().unwrap_or_default();
        let known = state.store.known().unwrap_or_default().into_iter();
        known
            .filter(|k| here.contains(&*k.console) && state.library.game(&k.game).is_none())
            .filter(|k| {
                let console = state.library.console(&k.console);
                console.is_some_and(|c| c.problem.is_empty())
            })
            .filter(|k| self.is_dear(state, &native, &k.game))
            // A file that is there was left out on purpose.
            .filter(|k| !k.file.exists())
            .collect()
    }

    pub(super) fn count_lost(&self, state: &State) -> u32 {
        self.lost(state).len() as u32
    }

    /// Blocks while it compares files. Nothing is changed.
    pub fn lost_games(&self) -> Vec<LostGame> {
        let state = self.state();
        let lost = self.lost(&state);
        let mut candidates = HashMap::<String, Vec<Game>>::new();
        for game in &state.library.games {
            if lost.iter().any(|k| k.console == game.console) {
                let of = candidates.entry(game.console.clone()).or_default();
                of.push(game.clone());
            }
        }
        drop(state);

        let sizes: HashMap<_, _> = candidates
            .values()
            .flatten()
            .filter_map(|g| Some((g.id.clone(), stamp(&g.file)?.0)))
            .collect();
        let mut prints = HashMap::<String, String>::new();
        let mut found = Vec::new();
        for known in lost {
            let mut matches = Vec::new();
            for game in candidates.get(&known.console).into_iter().flatten() {
                let same_file = sizes.get(&game.id) == Some(&known.size) && {
                    let print = prints.entry(game.id.clone());
                    *print.or_insert_with(|| fingerprint(&game.file).unwrap_or_default())
                        == known.fingerprint
                };
                let similar = comparable(&full_title(game)) == comparable(&known.title);
                if same_file || similar {
                    matches.push((game.clone(), same_file));
                }
            }
            matches.sort_by_key(|(_, same_file)| !same_file);
            found.push((known, matches));
        }

        let state = self.state();
        let found = found.into_iter().map(|(known, matches)| {
            let progress = state.store.progress(&known.game);
            LostGame {
                file: shown(&state, &known.console, &known.file),
                favorite: progress.favorite,
                status: progress.status(),
                play_time: progress.play_time,
                last_played: progress.last_played,
                matches: matches
                    .into_iter()
                    .map(|(game, same_file)| FileMatch {
                        file: shown(&state, &game.console, &game.file),
                        game: game.id,
                        same_file,
                    })
                    .collect(),
                id: known.game,
                title: known.title,
                console: known.console,
            }
        });
        found.collect()
    }

    /// Give what you did with a lost game to one in the library.
    pub fn reconnect(&self, from: &str, to: &str) -> Result<(), String> {
        let mut state = self.state();
        if state.active.is_some() {
            return Err("Close the game you are playing first.".into());
        }
        if state.refreshing {
            return Err("The library is being refreshed. Try again in a moment.".into());
        }
        let known = self.lost(&state).into_iter().find(|k| k.game == from);
        let known = known.ok_or("This game is no longer missing.")?;
        let game = state
            .library
            .game(to)
            .filter(|g| g.console == known.console);
        let game = game
            .cloned()
            .ok_or("This game is no longer in the library.")?;
        let moved = state.store.reconnect(from, to);
        state.seen = modified(&self.config.join("state.json"));
        drop(state);
        if let Err(e) = self.covers.hand_over(from, to) {
            log::warn!("the cover of {}: {e}", known.title);
        }
        let waiting = self.move_saves(&known, &game);
        self.remember_one(to);
        self.emit(Event::LibraryChanged);
        match moved {
            Ok(()) => self.notice(format!("{} has its progress again{waiting}", game.title)),
            Err(e) => self.report(&e),
        }
        Ok(())
    }

    /// For an emulator that keeps saves beside each game. Backups get the new
    /// name. The save itself is yours, so this only says what it is called.
    fn move_saves(&self, known: &Known, game: &Game) -> String {
        let beside = registry::emulator(&game.emulator).is_some_and(|e| e.saves_beside_game);
        let Some(place) = self.emulator_place(game).filter(|_| beside) else {
            return String::new();
        };
        let stem = |p: &Path| {
            let stem = p.file_stem().unwrap_or_default();
            stem.to_string_lossy().into_owned()
        };
        let (old, new) = (stem(&known.file), stem(&game.file));
        let from = format!("game:{}", known.game);
        self.saves.hand_over(&from, &place, &old, &new);
        let mut before = game.clone();
        before.file.clone_from(&known.file);
        let left = self.emulator_place(&before);
        let left = left.and_then(|p| Some(p.roots[0].folder.join(&p.files().first()?.1)));
        match left {
            Some(save) if place.files().is_empty() => {
                let ending = save.extension().unwrap_or_default().to_string_lossy();
                let target = place.roots[0].folder.join(format!("{new}.{ending}"));
                format!(
                    ". Its save is still at {}. To go on playing from it, move it to {}",
                    save.display(),
                    target.display()
                )
            }
            _ => String::new(),
        }
    }

    /// Do not list it any more. What you did with it is kept.
    pub fn forget_lost(&self, id: &str) -> Result<(), String> {
        let forgotten = self.state().store.forget_file(id);
        forgotten.map_err(|e| e.to_string())?;
        self.emit(Event::LibraryChanged);
        Ok(())
    }
}

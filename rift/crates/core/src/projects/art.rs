//! Covers for projects whose game is not in the library, from SteamGridDB
//! with your own key, or libretro's scan of the box. The names a project may mean are tried in turn, and one
//! counts only when a game of that name exists there. Answers are kept, found
//! or not, and one picture serves every project of the same game.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use chrono::Utc;
use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use super::naming::Name;
use crate::covers::Covers;
use crate::portraits::Finder;

/// Of the JPEG. There are thousands, 92 like in the library would be twice as much.
const QUALITY: u8 = 82;
/// For covers on the screen. The rest are looked for one or two at a time.
const AT_ONCE: usize = 4;
/// How long to leave SteamGridDB alone after it could not or would not answer.
const REST: Duration = Duration::from_secs(5 * 60);
/// How long nothing found stays nothing, in seconds.
const RETRY_AFTER: i64 = 30 * 24 * 60 * 60;

/// What a name led to, and when.
#[derive(Clone, Copy)]
struct Answer {
    /// The game at SteamGridDB, or 0.
    game: i64,
    /// There is a picture of it.
    cover: bool,
    at: i64,
}

impl Answer {
    fn stands(self) -> bool {
        self.cover || (0..RETRY_AFTER).contains(&(Utc::now().timestamp() - self.at))
    }
}

#[derive(Default)]
struct State {
    answers: HashMap<String, Answer>,
    /// Kept beside the pictures. Without it answers last until Rift closes.
    store: Option<Connection>,
    resting: Option<Instant>,
}

pub struct Art {
    kept: Arc<Covers>,
    finder: Arc<Finder>,
    turns: Semaphore,
    /// Requests for the screen that are waiting or running.
    urgent: AtomicUsize,
    /// Projects of one game wait for each other.
    lanes: [tokio::sync::Mutex<()>; 16],
    state: Mutex<State>,
}

fn open(folder: &Path) -> rusqlite::Result<(Connection, HashMap<String, Answer>)> {
    let store = Connection::open(folder.join("answers.db"))?;
    store.pragma_update(None, "journal_mode", "WAL")?;
    store.execute_batch(
        "CREATE TABLE IF NOT EXISTS answers (
             name TEXT PRIMARY KEY, game INTEGER NOT NULL,
             cover INTEGER NOT NULL, at INTEGER NOT NULL);",
    )?;
    let mut rows = store.prepare("SELECT name, game, cover, at FROM answers")?;
    let answers = rows.query_map([], |row| {
        let answer = Answer {
            game: row.get(1)?,
            cover: row.get(2)?,
            at: row.get(3)?,
        };
        Ok((row.get(0)?, answer))
    })?;
    let answers = answers.collect::<Result<_, _>>()?;
    drop(rows);
    Ok((store, answers))
}

fn file_of(game: i64) -> String {
    if game < 0 {
        return format!("libretro:{}", -game);
    }
    format!("steamgriddb:{game}")
}

impl Art {
    pub fn new(cache: &Path, finder: Arc<Finder>) -> Self {
        let folder = cache.join("rift/project-art");
        // Its covers were kept by name, and found without knowing the console.
        let _ = std::fs::remove_dir_all(cache.join("rift/project-covers"));
        let mut state = State::default();
        let opened = std::fs::create_dir_all(&folder)
            .map_err(|e| e.to_string())
            .and_then(|()| {
                open(&folder).or_else(|_| {
                    // It can all be found again.
                    let _ = std::fs::remove_file(folder.join("answers.db"));
                    open(&folder).map_err(|e| e.to_string())
                })
            });
        match opened {
            Ok((store, answers)) => (state.store, state.answers) = (Some(store), answers),
            Err(e) => log::warn!("{}: {e}", folder.display()),
        }
        Self {
            kept: Arc::new(Covers::new(folder, cache.join("rift/covers"))),
            finder,
            turns: Semaphore::new(AT_ONCE),
            urgent: AtomicUsize::new(0),
            lanes: Default::default(),
            state: Mutex::new(state),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn has_key(&self) -> bool {
        self.finder.has_key()
    }

    /// The game one of these names turned out to be.
    fn found(&self, names: &[Name]) -> Option<i64> {
        let state = self.state();
        let answers = names.iter().filter_map(|n| state.answers.get(&n.key));
        answers.filter(|a| a.cover).map(|a| a.game).next()
    }

    pub fn file(&self, names: &[Name]) -> Option<PathBuf> {
        self.kept.portrait(&file_of(self.found(names)?))
    }

    /// Nothing is known yet for one of these.
    pub fn open(&self, names: &[Name]) -> bool {
        let state = self.state();
        let answer = |n: &Name| state.answers.get(&n.key).copied();
        !names.iter().filter_map(answer).any(|a| a.cover)
            && names.iter().any(|n| !answer(n).is_some_and(Answer::stands))
    }

    /// Changes with the cover. "wanted" says that asking may find one, empty
    /// that there is none.
    pub fn version(&self, names: &[Name]) -> String {
        match self.found(names) {
            Some(game) => format!("g{game}"),
            None if (self.has_key() || self.finder.is_free()) && self.open(names) => {
                "wanted".into()
            }
            None => String::new(),
        }
    }

    /// The console and title of the game these names mean.
    pub async fn original(&self, names: &[Name]) -> Option<(String, String)> {
        self.finder.original(names).await.ok().flatten()
    }

    /// Still leaving SteamGridDB alone?
    pub fn rests(&self) -> bool {
        self.state()
            .resting
            .is_some_and(|since| since.elapsed() < REST)
    }

    /// With another key it may answer at once.
    pub fn wake(&self) {
        let mut state = self.state();
        state.resting = None;
        state.answers.retain(|_, answer| answer.cover);
        if let Some(store) = &state.store
            && let Err(e) = store.execute("DELETE FROM answers WHERE cover = 0", [])
        {
            log::warn!("answers.db: {e}");
        }
    }

    /// Someone is looking at a cover that is not there yet.
    pub fn is_urgent(&self) -> bool {
        self.urgent.load(Ordering::Relaxed) > 0
    }

    fn answer(&self, name: &Name, game: i64, cover: bool) {
        let at = Utc::now().timestamp();
        let mut state = self.state();
        if let Some(store) = &state.store {
            let saved = store.execute(
                "INSERT OR REPLACE INTO answers VALUES (?1, ?2, ?3, ?4)",
                params![name.key, game, cover, at],
            );
            if let Err(e) = saved {
                log::warn!("answers.db: {e}");
            }
        }
        let answer = Answer { game, cover, at };
        state.answers.insert(name.key.clone(), answer);
    }

    /// Look for a cover for the screen, before all others.
    pub async fn find(&self, names: &[Name]) -> Option<PathBuf> {
        if let Some(file) = self.file(names) {
            return Some(file);
        }
        struct Waiting<'a>(&'a AtomicUsize);
        impl Drop for Waiting<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::Relaxed);
            }
        }
        self.urgent.fetch_add(1, Ordering::Relaxed);
        let _waiting = Waiting(&self.urgent);
        let _turn = self.turns.acquire().await.ok()?;
        self.look(names).await;
        self.file(names)
    }

    /// Look for a cover, unless there is one or nothing was found before.
    /// False when asking for more makes no sense now.
    pub async fn look(&self, names: &[Name]) -> bool {
        let Some(first) = names.first() else {
            return true;
        };
        let lane = first.key.bytes().map(usize::from).sum::<usize>() % self.lanes.len();
        // Another project of the same game may be first.
        let _lane = self.lanes[lane].lock().await;
        if self.file(names).is_some() {
            return true;
        }
        for name in names {
            let known = self.state().answers.get(&name.key).copied();
            let lost = known.is_some_and(|a| a.cover);
            if !lost && known.is_some_and(Answer::stands) {
                continue;
            }
            if self.rests() {
                return false;
            }
            match self.ask(name, known.filter(|a| a.cover)).await {
                Ok(true) => return true,
                Ok(false) => {}
                Err(()) => {
                    self.state().resting = Some(Instant::now());
                    return false;
                }
            }
        }
        true
    }

    async fn ask(&self, name: &Name, known: Option<Answer>) -> Result<bool, ()> {
        if !self.has_key() || known.is_some_and(|a| a.game < 0) {
            return self.ask_freely(name).await;
        }
        let game = match known {
            Some(answer) => Some(answer.game),
            None => self.finder.game_of(&name.title, name.years).await?,
        };
        let Some(game) = game else {
            return self.ask_freely(name).await;
        };
        let place = file_of(game);
        let mut cover = self.kept.portrait(&place).is_some();
        if !cover && let Some(bytes) = self.finder.cover_of(game).await? {
            let kept = self.kept.clone();
            let write = move || kept.write_portrait_at(&place, &bytes, QUALITY);
            cover = tokio::task::spawn_blocking(write).await.unwrap_or(false);
        }
        if !cover {
            return self.ask_freely(name).await;
        }
        self.answer(name, game, cover);
        Ok(cover)
    }

    /// Without a key. The box is of another shape for some consoles.
    async fn ask_freely(&self, name: &Name) -> Result<bool, ()> {
        if !self.finder.is_free() {
            self.answer(name, 0, false);
            return Ok(false);
        }
        let Some(original) = self.finder.original(std::slice::from_ref(name)).await? else {
            self.answer(name, 0, false);
            return Ok(false);
        };
        let hash = Sha256::digest(format!("{}\0{}", original.0, original.1));
        let number = i64::from_le_bytes(hash[..8].try_into().expect("eight bytes"));
        let game = -(number & i64::MAX).max(1);
        let place = file_of(game);
        let mut cover = self.kept.portrait(&place).is_some();
        if !cover && let Some(bytes) = self.finder.box_of(&original).await? {
            let kept = self.kept.clone();
            let write = move || {
                kept.write_portrait_at(&place, &bytes, QUALITY) || kept.write_box(&place, &bytes)
            };
            cover = tokio::task::spawn_blocking(write).await.unwrap_or(false);
        }
        self.answer(name, game, cover);
        Ok(cover)
    }
}

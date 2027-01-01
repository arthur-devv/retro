//! What you have done with your games.
//!
//! SQLite holds what only Rift knows: native versions, the preferred way to
//! play each game and a log of sessions. Progress is still shared with the
//! Qt application through its `state.json`, which stays the record both
//! trust until that application is retired; SQLite keeps a copy to fall back
//! on. Each change is queued in SQLite before it is merged into the file, so
//! a file that cannot be written now never costs you progress.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use ts_rs::TS;

use crate::library::OwnGame;
use crate::native::{NativeVersion, Runner};
use crate::performance::Performance;
use crate::state_file::{self, Object};

/// A shorter session is a launch that failed or a mistake, not play.
pub const MINIMUM_SESSION: u32 = 5;

/// A program that fails can show why for a while. After this long, the game
/// was being played when it crashed.
pub const MINIMUM_CRASHED_SESSION: u32 = 60;

const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE progress (
        game_id TEXT PRIMARY KEY,
        state   TEXT NOT NULL
    ) WITHOUT ROWID;
    CREATE TABLE outbox (
        id      INTEGER PRIMARY KEY,
        game_id TEXT NOT NULL,
        change  TEXT NOT NULL
    );
    CREATE TABLE native_versions (
        id        INTEGER PRIMARY KEY AUTOINCREMENT,
        game_id   TEXT NOT NULL,
        name      TEXT NOT NULL,
        program   TEXT NOT NULL,
        arguments TEXT NOT NULL,
        runner    TEXT NOT NULL,
        proton    TEXT NOT NULL
    );
    CREATE INDEX native_versions_game ON native_versions (game_id);
    CREATE TABLE preferences (
        game_id   TEXT PRIMARY KEY,
        native_id INTEGER NOT NULL REFERENCES native_versions (id) ON DELETE CASCADE
    ) WITHOUT ROWID;
    CREATE TABLE sessions (
        id        INTEGER PRIMARY KEY,
        game_id   TEXT NOT NULL,
        native_id INTEGER,
        name      TEXT NOT NULL,
        started   INTEGER NOT NULL,
        seconds   INTEGER NOT NULL,
        outcome   TEXT NOT NULL
    );
    CREATE INDEX sessions_game ON sessions (game_id, started);
",
    "
    ALTER TABLE native_versions ADD COLUMN port TEXT NOT NULL DEFAULT '';
    ALTER TABLE sessions ADD COLUMN processor REAL;
    ALTER TABLE sessions ADD COLUMN memory INTEGER;
    ALTER TABLE sessions ADD COLUMN graphics REAL;
",
    "
    CREATE TABLE files (
        game_id     TEXT PRIMARY KEY,
        title       TEXT NOT NULL,
        console     TEXT NOT NULL,
        file        TEXT NOT NULL,
        size        INTEGER NOT NULL,
        modified    INTEGER NOT NULL,
        fingerprint TEXT NOT NULL
    ) WITHOUT ROWID;
",
    "
    CREATE TABLE own_games (
        id    TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        added INTEGER NOT NULL
    ) WITHOUT ROWID;
    CREATE TABLE discs (
        game_id TEXT PRIMARY KEY,
        label   TEXT NOT NULL
    ) WITHOUT ROWID;
",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    // In the order the library sorts them.
    Playing,
    Unplayed,
    Beaten,
    Completed,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub favorite: bool,
    /// What you chose; without it the status follows your play history.
    pub chosen: Option<Status>,
    pub play_count: u32,
    pub play_time: u32,
    /// Seconds since 1970, or 0.
    pub last_played: i64,
    pub time_to_beat: u32,
}

impl Progress {
    pub fn status(&self) -> Status {
        self.chosen.unwrap_or(if self.play_count > 0 {
            Status::Playing
        } else {
            Status::Unplayed
        })
    }

    fn read(state: &Value) -> Self {
        let number =
            |field: &str| state[field].as_i64().unwrap_or(0).clamp(0, i32::MAX.into()) as u32;
        let chosen = match state.get("status") {
            Some(status) => serde_json::from_value(status.clone()).ok(),
            None => state["completed"]
                .as_bool()
                .unwrap_or(false)
                .then_some(Status::Completed),
        };
        Self {
            favorite: state["favorite"].as_bool().unwrap_or(false),
            chosen,
            play_count: number("playCount"),
            play_time: number("playTime"),
            last_played: state["lastPlayed"]
                .as_str()
                .and_then(parse_time)
                .map_or(0, |t| t.timestamp()),
            time_to_beat: number("timeToBeat"),
        }
    }
}

/// Qt writes local time without an offset.
fn parse_time(text: &str) -> Option<DateTime<Local>> {
    if let Ok(time) = DateTime::parse_from_rfc3339(text) {
        return Some(time.into());
    }
    Local
        .from_local_datetime(&text.parse::<NaiveDateTime>().ok()?)
        .earliest()
}

#[derive(Debug, Serialize, Deserialize)]
enum Change {
    /// Fields to set, or to remove when null.
    Fields(Map<String, Value>),
    Session {
        seconds: u32,
        ended: String,
    },
    /// Add the progress of a game whose file got another name or folder.
    Moved {
        from: String,
    },
}

/// For a game that was counted twice. What you chose yourself wins over what
/// follows from playing, and the further of two choices wins.
fn join(old: &Object, new: &mut Object) {
    let sum = |a: u32, b: u32| a.saturating_add(b).min(i32::MAX as u32);
    let (a, b) = (
        Progress::read(&Value::Object(old.clone())),
        Progress::read(&Value::Object(new.clone())),
    );
    for (key, value) in old {
        new.entry(key.clone()).or_insert_with(|| value.clone());
    }
    new.insert("favorite".into(), (a.favorite || b.favorite).into());
    new.insert("playCount".into(), sum(a.play_count, b.play_count).into());
    new.insert("playTime".into(), sum(a.play_time, b.play_time).into());
    if a.last_played > b.last_played {
        new.insert("lastPlayed".into(), old["lastPlayed"].clone());
    }
    if b.time_to_beat == 0 && a.time_to_beat > 0 {
        new.insert("timeToBeat".into(), a.time_to_beat.into());
    }
    let order = [
        Status::Unplayed,
        Status::Playing,
        Status::Beaten,
        Status::Completed,
    ];
    let chosen = [a.chosen, b.chosen].into_iter().flatten();
    let chosen = chosen.max_by_key(|s| order.iter().position(|o| o == s));
    match chosen {
        Some(status) => drop(new.insert("status".into(), json!(status))),
        None => drop(new.remove("status")),
    }
    new.insert(
        "completed".into(),
        (chosen == Some(Status::Completed)).into(),
    );
}

impl Change {
    fn apply(&self, root: &mut Object, game: &str) {
        if let Change::Moved { from } = self {
            // Without it, this was done already.
            let Some(Value::Object(old)) = root.remove(from) else {
                return;
            };
            let entry = root.entry(game).or_insert_with(|| json!({}));
            match entry.as_object_mut() {
                Some(new) => join(&old, new),
                None => *entry = Value::Object(old),
            }
            return;
        }
        let entry = root.entry(game).or_insert_with(|| json!({}));
        if !entry.is_object() {
            *entry = json!({});
        }
        let before = Progress::read(entry);
        let state = entry.as_object_mut().expect("made one above");
        match self {
            Change::Moved { .. } => unreachable!("done above"),
            Change::Fields(fields) => {
                for (key, value) in fields {
                    if value.is_null() {
                        state.remove(key);
                    } else {
                        state.insert(key.clone(), value.clone());
                    }
                }
            }
            Change::Session { seconds, ended } => {
                let sum = |a: u32, b: u32| a.saturating_add(b).min(i32::MAX as u32);
                state.insert("playCount".into(), sum(before.play_count, 1).into());
                state.insert("playTime".into(), sum(before.play_time, *seconds).into());
                if parse_time(ended).is_some_and(|t| t.timestamp() > before.last_played) {
                    state.insert("lastPlayed".into(), ended.clone().into());
                }
                // Playing a game set back to "not started" starts it.
                if before.chosen == Some(Status::Unplayed) {
                    state.remove("status");
                    state.insert("completed".into(), false.into());
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Finished,
    Stopped,
    Failed,
}

pub struct Session<'a> {
    pub game: &'a str,
    pub native: Option<i64>,
    pub name: &'a str,
    pub started: DateTime<Local>,
    pub seconds: u32,
    pub outcome: Outcome,
    pub performance: Option<Performance>,
}

/// The file of a game you did something with, to know it by later.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    pub game: String,
    pub title: String,
    pub console: String,
    pub file: PathBuf,
    pub size: u64,
    pub modified: i64,
    pub fingerprint: String,
}

/// How a game ran the last time it was measured.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct LastSession {
    pub name: String,
    #[ts(type = "number")]
    pub started: i64,
    pub seconds: u32,
    pub performance: Performance,
}

pub struct Store {
    db: Connection,
    state_path: PathBuf,
    progress: HashMap<String, Progress>,
}

type Result<T> = std::result::Result<T, StoreError>;

#[derive(Debug)]
pub enum StoreError {
    Database(rusqlite::Error),
    /// Kept in the outbox, but not in `state.json` yet.
    Shared(io::Error),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Database(e) => write!(f, "Rift's database: {e}"),
            Self::Shared(e) => write!(f, "state.json: {e}"),
        }
    }
}
impl std::error::Error for StoreError {}
impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Database(e)
    }
}

impl Store {
    /// Also returns why shared progress could not be read, if it could not.
    pub fn open(database: &Path, state_path: &Path) -> Result<(Self, Option<StoreError>)> {
        if let Some(folder) = database.parent() {
            std::fs::create_dir_all(folder).map_err(StoreError::Shared)?;
        }
        let mut db = Connection::open(database)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.busy_timeout(std::time::Duration::from_secs(2))?;
        migrate(&mut db)?;
        let mut store = Self {
            db,
            state_path: state_path.into(),
            progress: HashMap::new(),
        };
        let problem = store.sync().err();
        Ok((store, problem))
    }

    pub fn progress(&self, game: &str) -> Progress {
        self.progress.get(game).cloned().unwrap_or_default()
    }

    /// Send queued changes to `state.json` and read back what is there,
    /// including anything the other application wrote.
    pub fn sync(&mut self) -> Result<()> {
        let mut pending = Vec::new();
        {
            let mut query = self
                .db
                .prepare("SELECT id, game_id, change FROM outbox ORDER BY id")?;
            let rows =
                query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
            for row in rows {
                let (id, game, change): (i64, String, String) = row?;
                match serde_json::from_str::<Change>(&change) {
                    Ok(change) => pending.push((id, game, change)),
                    Err(e) => log::error!("skipping an unreadable change to {game}: {e}"),
                }
            }
        }
        let apply = |root: &mut Object| {
            pending
                .iter()
                .for_each(|(_, game, change)| change.apply(root, game))
        };
        let shared = if pending.is_empty() {
            state_file::read(&self.state_path)
        } else {
            state_file::update(&self.state_path, apply)
        };
        match shared {
            Ok(root) => {
                self.remember(&root)?;
                for (_, _, change) in &pending {
                    if let Change::Moved { from } = change {
                        self.db
                            .execute("DELETE FROM progress WHERE game_id = ?1", [from])?;
                    }
                }
                if let Some((last, ..)) = pending.last() {
                    self.db
                        .execute("DELETE FROM outbox WHERE id <= ?1", [last])?;
                }
                Ok(())
            }
            Err(e) => {
                // Show the last known progress with the queue on top.
                let mut root = state_file::read(&self.state_path).or_else(|_| self.remembered())?;
                apply(&mut root);
                self.show(&root);
                Err(StoreError::Shared(e))
            }
        }
    }

    fn show(&mut self, root: &Object) {
        self.progress = root
            .iter()
            .map(|(id, state)| (id.clone(), Progress::read(state)))
            .collect();
    }

    fn remember(&mut self, root: &Object) -> Result<()> {
        self.show(root);
        let old = self.remembered()?;
        let change = self.db.transaction()?;
        for (id, state) in root {
            if old.get(id) != Some(state) {
                change.execute(
                    "REPLACE INTO progress (game_id, state) VALUES (?1, ?2)",
                    params![id, state.to_string()],
                )?;
            }
        }
        Ok(change.commit()?)
    }

    fn remembered(&self) -> Result<Object> {
        let mut query = self.db.prepare("SELECT game_id, state FROM progress")?;
        let rows = query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.map(|row| {
            row.map(|(id, state)| (id, serde_json::from_str(&state).unwrap_or_default()))
        })
        .collect::<std::result::Result<_, _>>()
        .map_err(Into::into)
    }

    fn change(&mut self, game: &str, change: &Change) -> Result<()> {
        let text = serde_json::to_string(change).expect("plain data");
        self.db.execute(
            "INSERT INTO outbox (game_id, change) VALUES (?1, ?2)",
            [game, &text],
        )?;
        self.sync()
    }

    fn set(&mut self, game: &str, fields: Value) -> Result<()> {
        let Value::Object(fields) = fields else {
            unreachable!("called with literals")
        };
        self.change(game, &Change::Fields(fields))
    }

    pub fn set_favorite(&mut self, game: &str, on: bool) -> Result<()> {
        self.set(game, json!({ "favorite": on }))
    }

    pub fn set_status(&mut self, game: &str, status: Status) -> Result<()> {
        let mut progress = self.progress(game);
        if progress.status() == status {
            return Ok(());
        }
        progress.chosen = None;
        let chosen = (progress.status() != status).then_some(status);
        // "completed" is what earlier versions read.
        self.set(
            game,
            json!({ "status": chosen, "completed": chosen == Some(Status::Completed) }),
        )
    }

    pub fn set_time_to_beat(&mut self, game: &str, seconds: u32) -> Result<()> {
        let seconds = seconds.min(i32::MAX as u32);
        self.set(
            game,
            json!({ "timeToBeat": (seconds > 0).then_some(seconds) }),
        )
    }

    pub fn record(&mut self, session: &Session) -> Result<()> {
        let measured = session.performance;
        self.db.execute(
            "INSERT INTO sessions
             (game_id, native_id, name, started, seconds, outcome, processor, memory, graphics)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                session.game,
                session.native,
                session.name,
                session.started.timestamp(),
                session.seconds,
                match session.outcome {
                    Outcome::Finished => "finished",
                    Outcome::Stopped => "stopped",
                    Outcome::Failed => "failed",
                },
                measured.map(|p| p.processor),
                measured.map(|p| p.memory as i64),
                measured.and_then(|p| p.graphics),
            ],
        )?;
        let minimum = match session.outcome {
            Outcome::Failed => MINIMUM_CRASHED_SESSION,
            Outcome::Finished | Outcome::Stopped => MINIMUM_SESSION,
        };
        if session.seconds < minimum {
            return Ok(());
        }
        let ended = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        self.change(
            session.game,
            &Change::Session {
                seconds: session.seconds,
                ended,
            },
        )
    }

    pub fn last_session(&self, game: &str) -> Result<Option<LastSession>> {
        let mut query = self.db.prepare(
            "SELECT name, started, seconds, processor, memory, graphics FROM sessions
             WHERE game_id = ?1 AND processor IS NOT NULL ORDER BY started DESC, id DESC LIMIT 1",
        )?;
        let session = query.query_row([game], |r| {
            Ok(LastSession {
                name: r.get(0)?,
                started: r.get(1)?,
                seconds: r.get(2)?,
                performance: Performance {
                    processor: r.get(3)?,
                    memory: r.get::<_, i64>(4)? as u64,
                    graphics: r.get(5)?,
                    temperature: None,
                },
            })
        });
        Ok(session.optional()?)
    }

    /// Seconds played with each version, by its name.
    pub fn played(&self, game: &str) -> Result<HashMap<String, u32>> {
        // What counts here is what `record` counts.
        let mut query = self.db.prepare(
            "SELECT name, SUM(seconds) FROM sessions WHERE game_id = ?1
             AND seconds >= CASE outcome WHEN 'failed' THEN ?2 ELSE ?3 END GROUP BY name",
        )?;
        let least = params![game, MINIMUM_CRASHED_SESSION, MINIMUM_SESSION];
        let rows = query.query_map(least, |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ── files that got another name ──────────────────────────────────

    pub fn known(&self) -> Result<Vec<Known>> {
        let mut query = self.db.prepare("SELECT * FROM files ORDER BY title")?;
        let rows = query.query_map([], |r| {
            Ok(Known {
                game: r.get("game_id")?,
                title: r.get("title")?,
                console: r.get("console")?,
                file: r.get::<_, String>("file")?.into(),
                size: r.get::<_, i64>("size")? as u64,
                modified: r.get("modified")?,
                fingerprint: r.get("fingerprint")?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn remember_files(&mut self, files: &[Known]) -> Result<()> {
        let change = self.db.transaction()?;
        for f in files {
            change.execute(
                "REPLACE INTO files (game_id, title, console, file, size, modified, fingerprint)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    f.game,
                    f.title,
                    f.console,
                    f.file.to_string_lossy(),
                    f.size as i64,
                    f.modified,
                    f.fingerprint
                ],
            )?;
        }
        Ok(change.commit()?)
    }

    pub fn forget_file(&mut self, game: &str) -> Result<()> {
        self.db
            .execute("DELETE FROM files WHERE game_id = ?1", [game])?;
        Ok(())
    }

    /// Give everything that is kept about one game to another.
    pub fn reconnect(&mut self, from: &str, to: &str) -> Result<()> {
        let moved = Change::Moved { from: from.into() };
        let text = serde_json::to_string(&moved).expect("plain data");
        let change = self.db.transaction()?;
        for step in [
            "UPDATE native_versions SET game_id = ?2 WHERE game_id = ?1",
            "UPDATE sessions SET game_id = ?2 WHERE game_id = ?1",
            // What the other one starts as is the later choice.
            "UPDATE OR IGNORE preferences SET game_id = ?2 WHERE game_id = ?1",
        ] {
            change.execute(step, [from, to])?;
        }
        for table in ["preferences", "files"] {
            change.execute(&format!("DELETE FROM {table} WHERE game_id = ?1"), [from])?;
        }
        change.execute(
            "INSERT INTO outbox (game_id, change) VALUES (?1, ?2)",
            [to, &text],
        )?;
        change.commit()?;
        self.sync()
    }

    // ── native versions ──────────────────────────────────────────────

    pub fn native_versions(&self, game: &str) -> Result<Vec<NativeVersion>> {
        let mut query = self
            .db
            .prepare("SELECT * FROM native_versions WHERE game_id = ?1 ORDER BY id")?;
        let rows = query.query_map([game], native_version)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn native_version(&self, id: i64) -> Result<Option<NativeVersion>> {
        Ok(self
            .db
            .query_row(
                "SELECT * FROM native_versions WHERE id = ?1",
                [id],
                native_version,
            )
            .optional()?)
    }

    /// Every link to a project Rift installed.
    pub fn versions_of_port(&self, port: &str) -> Result<Vec<NativeVersion>> {
        let mut query = self
            .db
            .prepare("SELECT * FROM native_versions WHERE port = ?1 ORDER BY id")?;
        let rows = query.query_map([port], native_version)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn games_with_native(&self) -> Result<std::collections::HashSet<String>> {
        let mut query = self
            .db
            .prepare("SELECT DISTINCT game_id FROM native_versions")?;
        let rows = query.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ── games you added yourself ─────────────────────────────────────

    pub fn own_games(&self) -> Result<Vec<OwnGame>> {
        let mut query = self
            .db
            .prepare("SELECT id, title, added FROM own_games ORDER BY added, id")?;
        let rows = query.query_map([], |r| {
            Ok(OwnGame {
                id: r.get(0)?,
                title: r.get(1)?,
                added: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Both or neither: a game without a version could not be played.
    pub fn add_own(&mut self, game: &OwnGame, version: &NativeVersion) -> Result<()> {
        let change = self.db.transaction()?;
        change.execute(
            "INSERT INTO own_games (id, title, added) VALUES (?1, ?2, ?3)",
            params![game.id, game.title, game.added],
        )?;
        insert_native(&change, version)?;
        Ok(change.commit()?)
    }

    pub fn rename_own(&mut self, id: &str, title: &str) -> Result<()> {
        self.db
            .execute("UPDATE own_games SET title = ?2 WHERE id = ?1", [id, title])?;
        Ok(())
    }

    pub fn remove_own(&mut self, id: &str) -> Result<()> {
        let change = self.db.transaction()?;
        change.execute("DELETE FROM native_versions WHERE game_id = ?1", [id])?;
        change.execute("DELETE FROM own_games WHERE id = ?1", [id])?;
        Ok(change.commit()?)
    }

    /// The disc a game was last started with.
    pub fn disc(&self, game: &str) -> Result<Option<String>> {
        let mut query = self
            .db
            .prepare("SELECT label FROM discs WHERE game_id = ?1")?;
        Ok(query.query_row([game], |r| r.get(0)).optional()?)
    }

    pub fn set_disc(&mut self, game: &str, label: &str) -> Result<()> {
        self.db.execute(
            "REPLACE INTO discs (game_id, label) VALUES (?1, ?2)",
            [game, label],
        )?;
        Ok(())
    }

    pub fn add_native(&mut self, version: &NativeVersion) -> Result<i64> {
        insert_native(&self.db, version)
    }

    /// Forgets the link only. The program and its saves are not Rift's.
    pub fn remove_native(&mut self, id: i64) -> Result<()> {
        self.db
            .execute("DELETE FROM native_versions WHERE id = ?1", [id])?;
        Ok(())
    }

    /// The native version a game starts as, or `None` for emulation.
    pub fn preferred(&self, game: &str) -> Result<Option<i64>> {
        Ok(self
            .db
            .query_row(
                "SELECT native_id FROM preferences WHERE game_id = ?1",
                [game],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_preferred(&mut self, game: &str, native: Option<i64>) -> Result<()> {
        match native {
            Some(id) => self.db.execute(
                "REPLACE INTO preferences (game_id, native_id)
                 SELECT game_id, id FROM native_versions WHERE id = ?2 AND game_id = ?1",
                params![game, id],
            )?,
            None => self
                .db
                .execute("DELETE FROM preferences WHERE game_id = ?1", [game])?,
        };
        Ok(())
    }
}

fn insert_native(db: &Connection, version: &NativeVersion) -> Result<i64> {
    db.execute(
        "INSERT INTO native_versions (game_id, name, program, arguments, runner, proton, port)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            version.game,
            version.name,
            version.program,
            serde_json::to_string(&version.arguments).expect("plain data"),
            version.runner.key(),
            version.proton,
            version.port,
        ],
    )?;
    Ok(db.last_insert_rowid())
}

fn native_version(row: &Row) -> rusqlite::Result<NativeVersion> {
    Ok(NativeVersion {
        id: row.get("id")?,
        game: row.get("game_id")?,
        name: row.get("name")?,
        program: row.get("program")?,
        arguments: serde_json::from_str(&row.get::<_, String>("arguments")?).unwrap_or_default(),
        runner: Runner::from_key(&row.get::<_, String>("runner")?),
        proton: row.get("proton")?,
        port: row.get("port")?,
    })
}

fn migrate(db: &mut Connection) -> rusqlite::Result<()> {
    let version: usize = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > MIGRATIONS.len() {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
            Some("it was written by a newer version of Rift".into()),
        ));
    }
    for (i, step) in MIGRATIONS.iter().enumerate().skip(version) {
        let change = db.transaction()?;
        change.execute_batch(step)?;
        change.pragma_update(None, "user_version", i + 1)?;
        change.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Fixture {
        dir: tempfile::TempDir,
    }
    impl Fixture {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
            }
        }
        fn state(&self) -> PathBuf {
            self.dir.path().join("state.json")
        }
        fn open(&self) -> (Store, Option<StoreError>) {
            Store::open(&self.dir.path().join("rift.db"), &self.state()).unwrap()
        }
    }

    fn session(seconds: u32, outcome: Outcome) -> Session<'static> {
        Session {
            game: "a",
            native: None,
            name: "RMG",
            started: Local::now(),
            seconds,
            outcome,
            performance: None,
        }
    }

    #[test]
    fn reads_and_extends_the_qt_file() {
        let f = Fixture::new();
        fs::write(
            f.state(),
            r#"{"a": {"completed": false, "future": 7, "lastPlayed": "2026-11-09T23:46:32",
            "playCount": 1, "playTime": 16, "status": "unplayed"}, "b": {"completed": true}}"#,
        )
        .unwrap();
        let (mut store, problem) = f.open();
        assert!(problem.is_none());
        assert_eq!(store.progress("a").status(), Status::Unplayed);
        assert_eq!(store.progress("b").status(), Status::Completed);

        store.record(&session(100, Outcome::Finished)).unwrap();
        let a = store.progress("a");
        assert_eq!(
            (a.play_count, a.play_time, a.status()),
            (2, 116, Status::Playing)
        );
        let root = state_file::read(&f.state()).unwrap();
        assert_eq!(root["a"]["future"], 7, "fields Rift does not know are kept");
        assert!(root["a"].get("status").is_none());
        assert_eq!(root["b"]["completed"], true);
    }

    #[test]
    fn short_and_failed_sessions_do_not_count() {
        let f = Fixture::new();
        let (mut store, _) = f.open();
        store.record(&session(4, Outcome::Finished)).unwrap();
        store.record(&session(59, Outcome::Failed)).unwrap();
        assert_eq!(store.progress("a"), Progress::default());
        assert!(store.played("a").unwrap().is_empty());
        store.record(&session(9, Outcome::Stopped)).unwrap();
        assert_eq!(store.progress("a").play_time, 9);
    }

    #[test]
    fn a_long_session_counts_when_it_ends_in_a_crash() {
        let f = Fixture::new();
        let (mut store, _) = f.open();
        store.record(&session(7200, Outcome::Failed)).unwrap();
        let progress = store.progress("a");
        assert_eq!((progress.play_count, progress.play_time), (1, 7200));
        assert!(progress.last_played > 0);
        assert_eq!(store.played("a").unwrap().values().sum::<u32>(), 7200);
    }

    #[test]
    fn a_choice_that_matches_history_is_not_stored() {
        let f = Fixture::new();
        let (mut store, _) = f.open();
        store.set_status("a", Status::Beaten).unwrap();
        assert_eq!(
            state_file::read(&f.state()).unwrap()["a"]["status"],
            "beaten"
        );
        store.set_status("a", Status::Unplayed).unwrap();
        assert!(
            state_file::read(&f.state()).unwrap()["a"]
                .get("status")
                .is_none()
        );
    }

    #[test]
    fn queues_progress_while_the_file_cannot_be_written() {
        let f = Fixture::new();
        fs::write(f.state(), r#"{"a": {"playCount": 1, "playTime": 60}}"#).unwrap();
        let (mut store, _) = f.open();
        fs::write(f.state(), "{ damaged").unwrap();
        assert!(matches!(
            store.record(&session(40, Outcome::Finished)),
            Err(StoreError::Shared(_))
        ));
        assert_eq!(store.progress("a").play_time, 100, "shown from the copy");
        assert_eq!(
            fs::read_to_string(f.state()).unwrap(),
            "{ damaged",
            "left for recovery"
        );
        drop(store);

        fs::write(f.state(), r#"{"a": {"playCount": 1, "playTime": 60}}"#).unwrap();
        let (mut store, problem) = f.open();
        assert!(problem.is_none());
        store.sync().unwrap();
        assert_eq!(store.progress("a").play_time, 100, "applied exactly once");
        assert_eq!(state_file::read(&f.state()).unwrap()["a"]["playTime"], 100);
    }

    #[test]
    fn sees_what_the_other_application_wrote() {
        let f = Fixture::new();
        let (mut store, _) = f.open();
        state_file::update(&f.state(), |r| {
            drop(r.insert("x".into(), json!({"favorite": true})))
        })
        .unwrap();
        store.sync().unwrap();
        assert!(store.progress("x").favorite);
    }

    #[test]
    fn native_versions_and_preferences() {
        let f = Fixture::new();
        let (mut store, _) = f.open();
        let version = NativeVersion {
            id: 0,
            game: "a".into(),
            name: "Port".into(),
            program: "/p".into(),
            arguments: vec!["--x y".into()],
            runner: Runner::Proton,
            proton: "/proton".into(),
            port: "soh".into(),
        };
        let id = store.add_native(&version).unwrap();
        assert_eq!(
            store.native_versions("a").unwrap(),
            [NativeVersion { id, ..version }]
        );
        assert_eq!(store.versions_of_port("soh").unwrap().len(), 1);
        store.set_preferred("b", Some(id)).unwrap();
        assert_eq!(
            store.preferred("b").unwrap(),
            None,
            "belongs to another game"
        );
        store.set_preferred("a", Some(id)).unwrap();
        assert_eq!(store.preferred("a").unwrap(), Some(id));
        store.remove_native(id).unwrap();
        assert_eq!(store.preferred("a").unwrap(), None);
    }

    #[test]
    fn remembers_how_a_game_ran() {
        let f = Fixture::new();
        let (mut store, _) = f.open();
        let performance = Performance {
            processor: 12.5,
            memory: 3 << 30,
            graphics: None,
            temperature: None,
        };
        let measured = Session {
            performance: Some(performance),
            ..session(60, Outcome::Finished)
        };
        store.record(&measured).unwrap();
        store.record(&session(70, Outcome::Finished)).unwrap();
        let last = store.last_session("a").unwrap().unwrap();
        assert_eq!((last.seconds, last.performance), (60, performance));
        assert_eq!(store.last_session("b").unwrap(), None);
    }

    #[test]
    fn brings_an_older_database_up_to_date() {
        let f = Fixture::new();
        let db = Connection::open(f.dir.path().join("rift.db")).unwrap();
        db.execute_batch(MIGRATIONS[0]).unwrap();
        db.execute_batch(
            "INSERT INTO native_versions VALUES (4, 'a', 'Port', '/p', '[]', 'linux', '');
             PRAGMA user_version = 1",
        )
        .unwrap();
        drop(db);
        let (store, _) = f.open();
        let version = &store.native_versions("a").unwrap()[0];
        assert_eq!((version.id, version.port.as_str()), (4, ""));
    }

    #[test]
    fn a_game_that_got_another_name_keeps_everything() {
        let f = Fixture::new();
        fs::write(
            f.state(),
            r#"{"old": {"completed": false, "favorite": true, "future": 7, "playCount": 3,
                "lastPlayed": "2026-11-09T23:46:32", "playTime": 9000, "status": "beaten"},
            "new": {"playCount": 1, "playTime": 60, "lastPlayed": "2026-12-01T10:00:00"}}"#,
        )
        .unwrap();
        let (mut store, _) = f.open();
        let version = NativeVersion {
            id: 0,
            game: "old".into(),
            name: "Port".into(),
            program: "/p".into(),
            arguments: vec![],
            runner: Runner::Linux,
            proton: String::new(),
            port: String::new(),
        };
        let native = store.add_native(&version).unwrap();
        store.set_preferred("old", Some(native)).unwrap();
        store.reconnect("old", "new").unwrap();

        let progress = store.progress("new");
        assert!(progress.favorite);
        assert_eq!(progress.chosen, Some(Status::Beaten));
        assert_eq!((progress.play_count, progress.play_time), (4, 9060));
        assert_eq!(store.progress("old"), Progress::default());
        assert_eq!(store.preferred("new").unwrap(), Some(native));
        let state = state_file::read(&f.state()).unwrap();
        assert!(!state.contains_key("old"));
        assert_eq!(state["new"]["future"], 7, "what a later version wrote");
        assert_eq!(state["new"]["lastPlayed"], "2026-12-01T10:00:00");
        // Asked twice, nothing counts twice.
        store.reconnect("old", "new").unwrap();
        assert_eq!(store.progress("new").play_time, 9060);
    }

    #[test]
    fn refuses_a_newer_database() {
        let f = Fixture::new();
        drop(f.open());
        let path = f.dir.path().join("rift.db");
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 99)
            .unwrap();
        assert!(Store::open(&path, &f.state()).is_err());
    }
}

//! What was found on GitHub. A cache: deleting it loses nothing but the time
//! to look again. It is apart from the database with your progress.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use super::classify::is_something_else;
use super::github::Repository;

/// Goes up when what is kept, or what counts as a project, changes.
const VERSION: i32 = 3;

/// Kept among the searches while one run lasts.
const RUN: &str = "";

pub struct Index(Connection);

/// What is remembered of a repository to see whether it changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub node: String,
    pub released: String,
    pub accepted: bool,
    /// When this run looked at it, in seconds since 1970, or 0.
    pub checked: i64,
}

impl Index {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        match Self::prepare(path) {
            // A damaged one is replaced. Nothing in it is yours.
            Err(e)
                if !matches!(
                    e.sqlite_error_code(),
                    Some(rusqlite::ErrorCode::DatabaseBusy)
                ) =>
            {
                log::warn!("{}: {e}", path.display());
                let _ = std::fs::remove_file(path);
                Self::prepare(path)
            }
            other => other,
        }
    }

    fn prepare(path: &Path) -> rusqlite::Result<Self> {
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        let version: i32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == 2 {
            db.execute_batch(
                "ALTER TABLE repositories ADD COLUMN checked INTEGER NOT NULL DEFAULT 0;",
            )?;
            db.pragma_update(None, "user_version", VERSION)?;
        } else if version != VERSION {
            db.execute_batch(
                "DROP TABLE IF EXISTS repositories; DROP TABLE IF EXISTS searches;
                 CREATE TABLE repositories (
                     id INTEGER PRIMARY KEY, node TEXT NOT NULL, released TEXT NOT NULL,
                     about TEXT, checked INTEGER NOT NULL DEFAULT 0);
                 CREATE TABLE searches (words TEXT PRIMARY KEY, until INTEGER NOT NULL);",
            )?;
            db.pragma_update(None, "user_version", VERSION)?;
        }
        Ok(Self(db))
    }

    pub fn seen(&self) -> rusqlite::Result<HashMap<u64, Seen>> {
        let mut rows = self
            .0
            .prepare("SELECT id, node, released, about IS NOT NULL, checked FROM repositories")?;
        let seen = rows.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)? as u64,
                Seen {
                    node: r.get(1)?,
                    released: r.get(2)?,
                    accepted: r.get(3)?,
                    checked: r.get(4)?,
                },
            ))
        })?;
        seen.collect()
    }

    /// Remember these at once. Only accepted ones are kept whole.
    pub fn store(&mut self, all: &[(u64, Seen, Option<&Repository>)]) -> rusqlite::Result<()> {
        let change = self.0.transaction()?;
        for (id, seen, whole) in all {
            let about = whole.and_then(|r| serde_json::to_string(r).ok());
            change.execute(
                "INSERT OR REPLACE INTO repositories (id, node, released, about, checked)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![*id as i64, seen.node, seen.released, about, seen.checked],
            )?;
        }
        change.commit()
    }

    /// These were looked at again and are as they were.
    pub fn unchanged(&mut self, ids: &[u64], checked: i64) -> rusqlite::Result<()> {
        let change = self.0.transaction()?;
        for id in ids {
            change.execute(
                "UPDATE repositories SET checked = ?2 WHERE id = ?1",
                params![*id as i64, checked],
            )?;
        }
        change.commit()
    }

    /// When the run began that was cut short, if one was.
    pub fn unfinished(&self) -> rusqlite::Result<Option<i64>> {
        self.searched(RUN)
    }

    /// Everything has to be looked at again.
    pub fn begin(&self, now: i64) -> rusqlite::Result<()> {
        self.0.execute("UPDATE repositories SET checked = 0", [])?;
        // Times are whole seconds, and the last run can have ended in this one.
        self.0
            .execute("UPDATE searches SET until = ?1 WHERE until > ?1", [now - 1])?;
        self.set_searched(RUN, now)
    }

    pub fn finish(&self) -> rusqlite::Result<()> {
        self.0
            .execute("DELETE FROM searches WHERE words = ?1", [RUN])
            .map(drop)
    }

    pub fn accepted(&self) -> rusqlite::Result<Vec<Repository>> {
        let mut rows = self
            .0
            .prepare("SELECT about FROM repositories WHERE about IS NOT NULL ORDER BY id")?;
        let found = rows.query_map([], |r| r.get::<_, String>(0))?;
        let found: Vec<String> = found.collect::<rusqlite::Result<_>>()?;
        let found = found.iter();
        let found = found.filter_map(|t| serde_json::from_str(t).ok());
        // Kept by an earlier version of Rift, which knew less.
        Ok(found.filter(|r| !is_something_else(r)).collect())
    }

    /// Up to when a search has seen everything, in seconds since 1970.
    pub fn searched(&self, words: &str) -> rusqlite::Result<Option<i64>> {
        self.0
            .query_row(
                "SELECT until FROM searches WHERE words = ?1",
                [words],
                |r| r.get(0),
            )
            .optional()
    }

    pub fn set_searched(&self, words: &str, until: i64) -> rusqlite::Result<()> {
        self.0
            .execute(
                "INSERT OR REPLACE INTO searches VALUES (?1, ?2)",
                params![words, until],
            )
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_and_survives_damage() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/index.db");
        let mut index = Index::open(&path).unwrap();
        let repository = Repository {
            id: 5,
            name: "a/b".into(),
            ..Default::default()
        };
        let seen = |accepted| Seen {
            node: "n".into(),
            released: "2026".into(),
            accepted,
            checked: 0,
        };
        index
            .store(&[(5, seen(true), Some(&repository)), (6, seen(false), None)])
            .unwrap();
        index.set_searched("x", 9).unwrap();
        // As the version before this one kept it.
        let old = "ALTER TABLE repositories DROP COLUMN checked; PRAGMA user_version = 2;";
        index.0.execute_batch(old).unwrap();
        drop(index);
        let index = Index::open(&path).unwrap();
        assert_eq!(index.accepted().unwrap(), [repository]);
        assert_eq!(index.seen().unwrap()[&6], seen(false));
        assert_eq!(index.searched("x").unwrap(), Some(9));
        assert_eq!(index.searched("y").unwrap(), None);
        drop(index);
        std::fs::write(&path, "not a database, but long enough to be looked at").unwrap();
        for end in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", path.display()));
        }
        assert!(Index::open(&path).unwrap().accepted().unwrap().is_empty());
    }
}

//! The central catalogue: hands what a search finds to the database while the
//! search goes on. `rift/catalogue` runs it; Rift itself does not.
//!
//! What was sent is written down only after the database has it. Stopped at
//! any point it sends at most the same again, which changes nothing there.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::time::timeout;
use url::Url;

use super::index::Index;
use super::shared;
use crate::account::Project;
use crate::network::{Network, Request, Sent};

/// How many projects are sent at once.
const BATCH: usize = 100;
/// As many may always go at once.
const FEW: usize = 50;
const PATIENCE: Duration = Duration::from_secs(60);

/// How far the search is, for everyone to read.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Progress {
    /// `searching`, `waiting` or `trouble`.
    pub state: String,
    pub note: String,
    pub searches: usize,
    pub done: usize,
    pub looked_at: usize,
    pub found: usize,
    pub published: usize,
    pub began: i64,
}

/// The database, with the key that may write the catalogue and nothing else.
pub struct Central {
    network: Arc<dyn Network>,
    project: Project,
    key: String,
}

impl Central {
    pub fn new(network: Arc<dyn Network>, project: Project, key: String) -> Result<Self, String> {
        // One of Supabase's own could do far more than this needs.
        if key.starts_with("sb_") || key.starts_with("eyJ") {
            return Err("This is a key of Supabase. The service has one of its own.".into());
        }
        if key.len() < 32 {
            return Err("The key of the service is too short.".into());
        }
        Ok(Self {
            network,
            project,
            key,
        })
    }

    async fn call(&self, function: &str, body: Value) -> Result<(), String> {
        let url = format!("{}/rest/v1/rpc/{function}", self.project.url);
        let headers = vec![
            ("apikey", self.project.key.clone()),
            ("x-catalogue-key", self.key.clone()),
        ];
        let request = Request {
            url: Url::parse(&url).map_err(|e| e.to_string())?,
            headers,
            redirects: false,
            send: Some(Sent::json("POST", body.to_string())),
        };
        let whole = async {
            let mut reply = self.network.get(request).await?;
            let mut said = Vec::new();
            while let Some(piece) = reply.body.recv().await {
                said.extend(piece?);
                if said.len() > 2000 {
                    break;
                }
            }
            Ok((reply.status, said))
        };
        match timeout(PATIENCE, whole).await {
            Ok(Ok((200 | 204, _))) => Ok(()),
            Ok(Ok((status, said))) => {
                let said = String::from_utf8_lossy(&said);
                let said: String = said.chars().take(300).collect();
                Err(format!("The database answered {status}: {said}"))
            }
            Ok(Err(why)) => Err(crate::emulators::releases::explain(why, "the database")),
            Err(_) => Err("The database did not answer in time.".into()),
        }
    }

    pub async fn progress(&self, progress: &Progress) -> Result<(), String> {
        self.call("catalogue_progress", json!({ "progress": progress }))
            .await
    }
}

/// What the database has, so that only changes are sent.
pub struct Ledger(Connection);

/// What is to be sent, and how it is written down.
type Change = (u64, String, Value);

impl Ledger {
    pub fn open(path: &Path) -> Result<Self, String> {
        let open = || -> rusqlite::Result<Connection> {
            let db = Connection::open(path)?;
            db.pragma_update(None, "journal_mode", "WAL")?;
            // Nothing for a project that is not listed any more.
            db.execute_batch(
                "CREATE TABLE IF NOT EXISTS sent (id INTEGER PRIMARY KEY, print TEXT NOT NULL);",
            )?;
            Ok(db)
        };
        open().map(Self).map_err(|e| e.to_string())
    }

    fn sent(&self) -> rusqlite::Result<HashMap<u64, String>> {
        let mut rows = self.0.prepare("SELECT id, print FROM sent")?;
        let all = rows.query_map([], |r| Ok((r.get::<_, i64>(0)? as u64, r.get(1)?)))?;
        all.collect()
    }

    fn note(&mut self, batch: &[Change]) -> rusqlite::Result<()> {
        let change = self.0.transaction()?;
        for (id, print, _) in batch {
            change.execute(
                "INSERT OR REPLACE INTO sent VALUES (?1, ?2)",
                params![*id as i64, print],
            )?;
        }
        change.commit()
    }

    /// How many projects the database lists.
    pub fn published(&self) -> usize {
        let count = "SELECT count(*) FROM sent WHERE print <> ''";
        let count = self.0.query_row(count, [], |r| r.get::<_, i64>(0));
        count.unwrap_or(0) as usize
    }

    fn changes(&self, index: &Index) -> Result<Vec<Change>, String> {
        let sent = self.sent().map_err(|e| e.to_string())?;
        let mut changes = Vec::new();
        let mut listed = HashSet::new();
        for entry in shared::entries(index)? {
            let id = entry.repository.id;
            listed.insert(id);
            let text = serde_json::to_string(&entry.repository).map_err(|e| e.to_string())?;
            let print: String = Sha256::digest(&text)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            if sent.get(&id) != Some(&print) {
                let body = json!({ "id": id, "node": entry.node, "released": entry.released,
                    "checked": entry.checked, "repository": entry.repository });
                changes.push((id, print, body));
            }
        }
        // Only what was looked at and rejected. One that is merely not known
        // here stays listed.
        let seen = index.seen().map_err(|e| e.to_string())?;
        for (id, _) in sent.iter().filter(|(_, print)| !print.is_empty()) {
            if let Some(seen) = seen.get(id).filter(|_| !listed.contains(id)) {
                let body = json!({ "id": id, "node": seen.node, "released": "",
                    "checked": seen.checked, "repository": null });
                changes.push((*id, String::new(), body));
            }
        }
        // A few go every day. Many at once are a mistake, here or at GitHub.
        let gone = changes.iter().filter(|c| c.1.is_empty()).count();
        let listed = sent.values().filter(|print| !print.is_empty()).count();
        if gone > FEW && gone > listed / 10 {
            return Err(format!(
                "{gone} of {listed} projects would go at once. Nothing was sent."
            ));
        }
        Ok(changes)
    }
}

/// Send what changed since the last time. Says how many projects that were.
pub async fn publish(
    central: &Central,
    index: &Path,
    ledger: &mut Ledger,
) -> Result<usize, String> {
    let changes = {
        let index = Index::open(index).map_err(|e| e.to_string())?;
        ledger.changes(&index)?
    };
    for batch in changes.chunks(BATCH) {
        let entries: Vec<_> = batch.iter().map(|(_, _, body)| body).collect();
        central
            .call("catalogue_put", json!({ "entries": entries }))
            .await?;
        ledger.note(batch).map_err(|e| e.to_string())?;
    }
    Ok(changes.len())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::super::github::{File, Release, Repository};
    use super::super::index::Seen;
    use super::*;
    use crate::network::{Answer, Reply};

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    /// Keeps what it is sent, unless it is told to refuse.
    #[derive(Default)]
    struct Database {
        got: Mutex<Vec<Vec<(u64, bool)>>>,
        /// Refuses from this batch on.
        refuses: Mutex<Option<usize>>,
    }

    impl Network for Database {
        fn get(&self, request: Request) -> Answer<'_> {
            assert_eq!(request.url.path(), "/rest/v1/rpc/catalogue_put");
            assert!(request.headers.contains(&("x-catalogue-key", KEY.into())));
            let body: Value = serde_json::from_slice(&request.send.unwrap().body).unwrap();
            let entries = body["entries"].as_array().unwrap().iter();
            let entries = entries.map(|e| (e["id"].as_u64().unwrap(), e["repository"].is_object()));
            let mut got = self.got.lock().unwrap();
            let refuse = self.refuses.lock().unwrap().is_some_and(|n| got.len() >= n);
            if !refuse {
                got.push(entries.collect());
            }
            Box::pin(async move {
                let (_, body) = tokio::sync::mpsc::channel(1);
                Ok(Reply {
                    status: if refuse { 503 } else { 200 },
                    wait: None,
                    spent: false,
                    body,
                })
            })
        }
    }

    fn keep(index: &mut Index, id: u64, about: &str, accepted: bool) {
        let name = format!("a/star-{id}");
        let repository = Repository {
            id,
            about: about.into(),
            releases: vec![Release {
                tag: "1".into(),
                files: vec![File {
                    name: "star-linux-x64.zip".into(),
                    url: format!(
                        "https://github.com/{name}/releases/download/1/star-linux-x64.zip"
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            name,
            ..Default::default()
        };
        let seen = Seen {
            node: "n".into(),
            released: "1".into(),
            accepted,
            checked: 5,
        };
        let entry = (id, seen, accepted.then_some(&repository));
        index.store(&[entry]).unwrap();
    }

    #[tokio::test]
    async fn sends_changes_once_and_goes_on_after_trouble() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.db");
        let mut index = Index::open(&path).unwrap();
        for id in 1..=250 {
            keep(&mut index, id, "Star recomp", true);
        }
        let database = Arc::new(Database::default());
        let project = Project {
            url: "https://x.supabase.co".into(),
            key: "sb_publishable_x".into(),
        };
        let new = |key: &str| Central::new(database.clone(), project.clone(), key.into());
        let supabase = format!("sb_secret_{KEY}");
        assert!(new(&supabase).is_err() && new("").is_err());
        let central = new(KEY).unwrap();
        let open = || Ledger::open(&dir.path().join("sent.db")).unwrap();
        let sizes = || -> Vec<usize> {
            let got = std::mem::take(&mut *database.got.lock().unwrap());
            got.iter().map(Vec::len).collect()
        };

        // The second batch does not get through, and the service is restarted.
        *database.refuses.lock().unwrap() = Some(1);
        assert!(publish(&central, &path, &mut open()).await.is_err());
        assert_eq!(open().published(), 100);
        *database.refuses.lock().unwrap() = None;
        assert_eq!(publish(&central, &path, &mut open()).await, Ok(150));
        assert_eq!(sizes(), [100, 100, 50]);
        assert_eq!(publish(&central, &path, &mut open()).await, Ok(0));

        keep(&mut index, 1, "Star recomp, now with sound", true);
        keep(&mut index, 2, "", false);
        keep(&mut index, 300, "", false);
        assert_eq!(publish(&central, &path, &mut open()).await, Ok(2));
        let got = std::mem::take(&mut *database.got.lock().unwrap());
        assert_eq!(got, [[(1, true), (2, false)]]);
        assert_eq!(publish(&central, &path, &mut open()).await, Ok(0));
        assert_eq!(open().published(), 249);

        // Nor does a search that went wrong.
        for id in 10..=70 {
            keep(&mut index, id, "", false);
        }
        let why = publish(&central, &path, &mut open()).await.unwrap_err();
        assert!(why.contains("61 of 249"), "{why}");
        assert_eq!(open().published(), 249);

        // A lost search does not empty the catalogue.
        drop(index);
        let empty = dir.path().join("new.db");
        assert_eq!(publish(&central, &empty, &mut open()).await, Ok(0));
    }
}

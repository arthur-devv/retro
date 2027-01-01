//! Rift's own catalogue: what there is to know about every project, so that
//! nobody has to ask GitHub for all of it. It is made once a day from a search
//! of GitHub (`.github/workflows/catalogue.yml`) and is only a list.
//!
//! The games stay with their developers. Nothing is installed from what this
//! says: the release is asked for at GitHub first, by `Manager::confirmed`.

use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::time::Duration;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use url::Url;

use super::builds::{self, System};
use super::github::Repository;
use super::index::{Index, Seen};
use crate::account::Project;
use crate::network::{Network, ask};

const ADDRESS: &str =
    "https://raw.githubusercontent.com/arthur-devv/rift/catalogue/projects.json.gz";
/// Goes up when an older Rift could not read it any more.
const FORMAT: u32 = 1;
const PACKED: usize = 32 * 1024 * 1024;
const UNPACKED: u64 = 256 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
pub struct Catalogue {
    format: u32,
    /// How new it is among the changes in the database, or 0 when it was not
    /// made from there.
    #[serde(default)]
    pub revision: u64,
    pub projects: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub(super) node: String,
    pub(super) released: String,
    pub(super) checked: i64,
    pub(super) repository: Repository,
}

/// Only what Rift shows: the present release, and where its builds are.
fn trimmed(mut repository: Repository) -> Repository {
    let Some(mut release) = builds::current(&repository.releases).cloned() else {
        return repository;
    };
    let kept =
        [System::Linux, System::Windows].map(|s| builds::best(&release, s).map(|f| f.name.clone()));
    for file in &mut release.files {
        if !kept.iter().flatten().any(|name| *name == file.name) {
            file.sha256.clear();
            file.url.clear();
        }
    }
    repository.releases = vec![release];
    repository
}

/// Is this what Rift would have found by itself?
fn is_sound(repository: &Repository) -> bool {
    let part = |s: &str| {
        !matches!(s, "" | "." | "..")
            && s.len() <= 100
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    let named = repository.name.split_once('/');
    let home = format!("https://github.com/{}/", repository.name).to_lowercase();
    let files = repository.releases.iter().flat_map(|r| &r.files);
    repository.id > 0
        && named.is_some_and(|(owner, name)| part(owner) && part(name))
        && files
            .filter(|f| !f.url.is_empty())
            .all(|f| f.url.to_lowercase().starts_with(&home))
}

/// Everything that was found and may be handed on.
pub(super) fn entries(index: &Index) -> Result<Vec<Entry>, String> {
    let seen = index.seen().map_err(|e| e.to_string())?;
    let found = index.accepted().map_err(|e| e.to_string())?;
    let entries = found.into_iter().filter_map(|repository| {
        let seen = seen.get(&repository.id)?.clone();
        Some(Entry {
            node: seen.node,
            released: seen.released,
            checked: seen.checked,
            repository: trimmed(repository),
        })
    });
    Ok(entries.filter(|e| is_sound(&e.repository)).collect())
}

/// The file that is published: everything that was found, and what was
/// published before unless a look at it said no. So one can be made at any
/// time, also in the middle of a search.
pub fn pack(index: &Index, before: Option<Catalogue>) -> Result<Vec<u8>, String> {
    let seen = index.seen().map_err(|e| e.to_string())?;
    let projects = entries(index)?.into_iter();
    let mut projects: BTreeMap<u64, Entry> = projects.map(|e| (e.repository.id, e)).collect();
    // Who starts with this still hears of later changes in the database.
    let revision = before.as_ref().map_or(0, |c| c.revision);
    for old in before.into_iter().flat_map(|c| c.projects) {
        let id = old.repository.id;
        match projects.get_mut(&id) {
            // A new run has yet to look at it, so this says when it did last.
            Some(now) => now.checked = now.checked.max(old.checked),
            None if seen.contains_key(&id) || !is_sound(&old.repository) => {}
            None => drop(projects.insert(id, old)),
        }
    }
    write(&Catalogue {
        format: FORMAT,
        revision,
        projects: projects.into_values().collect(),
    })
}

fn write(catalogue: &Catalogue) -> Result<Vec<u8>, String> {
    let text = serde_json::to_vec(catalogue).map_err(|e| e.to_string())?;
    let mut packed = GzEncoder::new(Vec::new(), Compression::best());
    packed.write_all(&text).map_err(|e| e.to_string())?;
    packed.finish().map_err(|e| e.to_string())
}

pub fn unpack(packed: &[u8]) -> Result<Catalogue, String> {
    let strange = || "Rift's catalogue could not be read.".to_owned();
    let mut text = Vec::new();
    let mut reader = GzDecoder::new(packed).take(UNPACKED + 1);
    reader.read_to_end(&mut text).map_err(|_| strange())?;
    if text.len() as u64 > UNPACKED {
        return Err(strange());
    }
    #[derive(Deserialize)]
    struct Head {
        format: u32,
    }
    let head: Head = serde_json::from_slice(&text).map_err(|_| strange())?;
    if head.format != FORMAT {
        return Err("Rift's catalogue needs a newer version of Rift.".into());
    }
    serde_json::from_slice(&text).map_err(|_| strange())
}

pub async fn fetch(network: &dyn Network) -> Result<Catalogue, String> {
    let url = Url::parse(ADDRESS).expect("a fixed address");
    let wait = Duration::from_secs(120);
    match ask(network, url, vec![], PACKED, wait).await {
        Ok((200, packed)) => unpack(&packed),
        Ok((status, _)) => Err(format!("Rift's catalogue is not there ({status}).")),
        Err(why) => Err(crate::emulators::releases::explain(
            why,
            "raw.githubusercontent.com",
        )),
    }
}

/// One change in the database.
#[derive(Debug, Deserialize)]
struct Row {
    id: u64,
    node: String,
    released: String,
    checked: i64,
    repository: Option<Repository>,
}

/// What changed in the database, oldest first.
#[derive(Debug, Default)]
pub struct Changes {
    pub revision: u64,
    pub projects: Vec<Entry>,
    /// Not listed any more.
    pub gone: Vec<u64>,
    /// There is more to ask for.
    pub more: bool,
}

/// How many changes are asked for at once.
const PAGE: usize = 500;

/// Ask the database for what changed after `revision`.
pub async fn changes(
    network: &dyn Network,
    project: &Project,
    revision: u64,
) -> Result<Changes, String> {
    let url = format!(
        "{}/rest/v1/catalogue?select=id,node,released,checked,revision,repository\
         &revision=gt.{revision}&order=revision.asc&limit={PAGE}",
        project.url
    );
    let url = Url::parse(&url).map_err(|e| e.to_string())?;
    let headers = vec![
        ("apikey", project.key.clone()),
        ("accept-encoding", "gzip".into()),
    ];
    let wait = Duration::from_secs(60);
    let bytes = match ask(network, url, headers, PACKED, wait).await {
        Ok((200, bytes)) => bytes,
        Ok((status, _)) => return Err(format!("The catalogue's database answered {status}.")),
        Err(why) => return Err(crate::emulators::releases::explain(why, "Supabase")),
    };
    read_changes(&bytes, revision)
}

fn read_changes(bytes: &[u8], revision: u64) -> Result<Changes, String> {
    let strange = || "The catalogue's database gave a strange answer.".to_owned();
    let mut text = Vec::new();
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut reader = GzDecoder::new(bytes).take(UNPACKED + 1);
        reader.read_to_end(&mut text).map_err(|_| strange())?;
    } else {
        text.extend(bytes);
    }
    if text.len() as u64 > UNPACKED {
        return Err(strange());
    }
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&text).map_err(|_| strange())?;
    let mut changes = Changes {
        revision,
        more: rows.len() == PAGE,
        ..Default::default()
    };
    for row in rows {
        let number = row["revision"].as_u64().ok_or_else(strange)?;
        changes.revision = changes.revision.max(number);
        // One that this Rift cannot read does not stop the others.
        let Ok(row) = serde_json::from_value::<Row>(row) else {
            continue;
        };
        match row.repository {
            None => changes.gone.push(row.id),
            Some(repository) if repository.id == row.id => changes.projects.push(Entry {
                node: row.node,
                released: row.released,
                checked: row.checked,
                repository,
            }),
            Some(_) => {}
        }
    }
    Ok(changes)
}

/// How many seconds ago the service said that it is there.
pub async fn last_heard(network: &dyn Network, project: &Project) -> Result<i64, String> {
    let url = format!("{}/rest/v1/catalogue_status?select=updated_at", project.url);
    let url = Url::parse(&url).map_err(|e| e.to_string())?;
    let headers = vec![("apikey", project.key.clone())];
    let wait = Duration::from_secs(30);
    let bytes = match ask(network, url, headers, 10_000, wait).await {
        Ok((200, bytes)) => bytes,
        Ok((status, _)) => return Err(format!("The catalogue's database answered {status}.")),
        Err(why) => return Err(crate::emulators::releases::explain(why, "Supabase")),
    };
    let rows: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
    let last = rows[0]["updated_at"].as_str().unwrap_or_default();
    let last = chrono::DateTime::parse_from_rfc3339(last)
        .map_err(|_| "The service has never been there.".to_owned())?;
    Ok(chrono::Utc::now().timestamp() - last.timestamp())
}

/// The whole database as the file that Rift starts with. What was published
/// `before` stays, unless the database says that it is gone: the service may
/// not have come to it yet.
pub async fn export(
    network: &dyn Network,
    project: &Project,
    before: Option<Catalogue>,
) -> Result<Vec<u8>, String> {
    let mut all = Changes::default();
    loop {
        let more = changes(network, project, all.revision).await?;
        if more.more && more.revision <= all.revision {
            return Err("The catalogue's database does not go on.".into());
        }
        let goes_on = more.more;
        all.revision = more.revision;
        all.projects.extend(more.projects);
        all.gone.extend(more.gone);
        if !goes_on {
            break;
        }
    }
    write(&whole(all, before))
}

fn whole(database: Changes, before: Option<Catalogue>) -> Catalogue {
    // A project that was deleted and made again has another id.
    let name = |e: &Entry| e.repository.name.to_lowercase();
    let names: HashSet<_> = database.projects.iter().map(name).collect();
    let before = before.into_iter().flat_map(|c| c.projects);
    let before = before.filter(|e| !names.contains(&name(e)));
    let mut all: BTreeMap<u64, Entry> = before.map(|e| (e.repository.id, e)).collect();
    for id in &database.gone {
        all.remove(id);
    }
    // An id is in there once, unless it changed between two pages: then the
    // later one counts.
    all.extend(database.projects.into_iter().map(|e| (e.repository.id, e)));
    all.retain(|_, e| is_sound(&e.repository));
    Catalogue {
        format: FORMAT,
        revision: database.revision,
        projects: all.into_values().collect(),
    }
}

/// Stop listing what is gone, but not what is in `keep`.
pub fn drop_gone(index: &mut Index, gone: &[u64], keep: &HashSet<u64>) -> Result<(), String> {
    let seen = index.seen().map_err(|e| e.to_string())?;
    let entries: Vec<_> = gone
        .iter()
        .filter(|id| !keep.contains(id))
        .filter_map(|id| Some((*id, seen.get(id)?.clone())))
        .filter(|(_, seen)| seen.accepted)
        .map(|(id, mut seen)| {
            seen.accepted = false;
            seen.released.clear();
            (id, seen, None)
        })
        .collect();
    index.store(&entries).map_err(|e| e.to_string())
}

/// Take in what is newer than what is known here. Says how many there were.
pub fn merge(index: &mut Index, projects: &[Entry]) -> Result<usize, String> {
    let known = index.seen().map_err(|e| e.to_string())?;
    let news: Vec<_> = projects
        .iter()
        .filter(|e| is_sound(&e.repository))
        .filter(|e| {
            let known = known.get(&e.repository.id);
            known.is_none_or(|k| k.checked < e.checked)
        })
        .map(|e| {
            let seen = Seen {
                node: e.node.clone(),
                released: e.released.clone(),
                accepted: true,
                checked: e.checked,
            };
            (e.repository.id, seen, Some(&e.repository))
        })
        .collect();
    index.store(&news).map_err(|e| e.to_string())?;
    Ok(news.len())
}

#[cfg(test)]
mod tests {
    use super::super::github::{File, Release};
    use super::*;

    fn file(name: &str, url: &str) -> File {
        File {
            name: name.into(),
            size: 5,
            sha256: "a".repeat(64),
            url: url.into(),
        }
    }

    fn project(id: u64, name: &str, tag: &str) -> Repository {
        let url = |file: &str| format!("https://github.com/{name}/releases/download/{tag}/{file}");
        let release = |tag: &str| Release {
            tag: tag.into(),
            files: ["star-linux-x64.zip", "star-windows-x64.zip", "star-mac.zip"]
                .map(|f| file(f, &url(f)))
                .into(),
            ..Default::default()
        };
        Repository {
            id,
            name: name.into(),
            about: "Star recomp".into(),
            releases: vec![release(tag), release("old")],
            ..Default::default()
        }
    }

    fn index(all: &[(Repository, i64)]) -> (tempfile::TempDir, Index) {
        let dir = tempfile::tempdir().unwrap();
        let mut index = Index::open(&dir.path().join("index.db")).unwrap();
        for (repository, checked) in all {
            let seen = Seen {
                node: "n".into(),
                released: repository.releases[0].tag.clone(),
                accepted: true,
                checked: *checked,
            };
            index
                .store(&[(repository.id, seen, Some(repository))])
                .unwrap();
        }
        (dir, index)
    }

    #[test]
    fn hands_on_what_was_found_and_keeps_what_is_newer_here() {
        let mut elsewhere = project(3, "a/three", "v1");
        elsewhere.releases[0].files[0].url = "https://github.com/evil/x/releases/x.zip".into();
        let (_made, made) = index(&[
            (project(1, "a/one", "v2"), 20),
            (project(2, "a/two", "v2"), 20),
            (elsewhere, 20),
        ]);
        let catalogue = unpack(&pack(&made, None).unwrap()).unwrap();
        assert_eq!(
            catalogue.projects.len(),
            2,
            "files only from their own home"
        );
        let releases = &catalogue.projects[0].repository.releases;
        assert_eq!(releases.len(), 1);
        let hashes = releases[0].files.iter().map(|f| f.sha256.len());
        assert_eq!(hashes.collect::<Vec<_>>(), [64, 64, 0]);

        let (_here, mut here) = index(&[
            (project(1, "a/one", "v1"), 10),
            (project(2, "a/two", "v3"), 30),
        ]);
        assert_eq!(merge(&mut here, &catalogue.projects), Ok(1));
        let tags: Vec<_> = here.accepted().unwrap();
        let tags: Vec<_> = tags.iter().map(|r| r.releases[0].tag.as_str()).collect();
        assert_eq!(tags, ["v2", "v3"]);
        assert_eq!(merge(&mut here, &catalogue.projects), Ok(0), "nothing new");
    }

    #[test]
    fn what_was_published_stays_until_a_look_says_no() {
        let published = |all: &[(Repository, i64)]| {
            let (_dir, index) = index(all);
            unpack(&pack(&index, None).unwrap()).unwrap()
        };
        let before = published(&[
            (project(1, "a/one", "v1"), 10),
            (project(2, "a/two", "v1"), 10),
            (project(3, "a/three", "v1"), 10),
        ]);
        // A search that has just begun: one is known, one is gone, one is new.
        let (_dir, mut now) = index(&[
            (project(1, "a/one", "v1"), 0),
            (project(4, "a/four", "v1"), 20),
        ]);
        let gone = Seen {
            node: "n".into(),
            released: String::new(),
            accepted: false,
            checked: 20,
        };
        now.store(&[(2, gone, None)]).unwrap();
        let after = unpack(&pack(&now, Some(before)).unwrap()).unwrap();
        let after: Vec<_> = after.projects.iter().collect();
        let after: Vec<_> = after.iter().map(|e| (e.repository.id, e.checked)).collect();
        assert_eq!(after, [(1, 10), (3, 10), (4, 20)]);
    }

    #[test]
    fn reads_changes_and_drops_what_is_gone() {
        let star = project(1, "a/one", "v2");
        let rows = serde_json::json!([
            { "id": 1, "node": "n", "released": "v2", "checked": 20, "revision": 7, "repository": star },
            { "id": 2, "node": "n", "released": "", "checked": 20, "revision": 8, "repository": null },
            { "id": 3, "node": "n", "released": "", "checked": 20, "revision": 9, "repository": null },
            { "id": 4, "revision": 10, "repository": "from a later Rift" },
        ]);
        let text = rows.to_string();
        let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
        packed.write_all(text.as_bytes()).unwrap();
        for bytes in [text.into_bytes(), packed.finish().unwrap()] {
            let changes = read_changes(&bytes, 5).unwrap();
            assert_eq!((changes.revision, changes.more), (10, false));
            assert_eq!(changes.gone, [2, 3]);
            let (_dir, mut here) = index(&[
                (project(1, "a/one", "v1"), 10),
                (project(2, "a/two", "v1"), 10),
                (project(3, "a/three", "v1"), 10),
            ]);
            assert_eq!(merge(&mut here, &changes.projects), Ok(1));
            // You installed the third.
            drop_gone(&mut here, &changes.gone, &HashSet::from([3])).unwrap();
            let left: Vec<_> = here.accepted().unwrap().iter().map(|r| r.id).collect();
            assert_eq!(left, [1, 3]);
        }
        assert!(read_changes(b"{}", 5).is_err());
        assert_eq!(read_changes(b"[]", 5).unwrap().revision, 5);
    }

    #[test]
    fn a_copy_of_the_database_loses_nothing_it_has_not_heard_of() {
        let entry = |id, name: &str, tag: &str| Entry {
            node: "n".into(),
            released: tag.into(),
            checked: 10,
            repository: project(id, name, tag),
        };
        let before = Catalogue {
            format: FORMAT,
            revision: 0,
            projects: vec![
                entry(1, "a/one", "v1"),
                entry(2, "a/two", "v1"),
                entry(3, "a/three", "v1"),
                entry(5, "a/Four", "v1"),
            ],
        };
        let database = Changes {
            revision: 9,
            projects: vec![entry(1, "a/one", "v2"), entry(4, "a/four", "v1")],
            gone: vec![2],
            more: false,
        };
        let copy = whole(database, Some(before));
        let left = copy.projects.iter();
        let left: Vec<_> = left.map(|e| (e.repository.id, &*e.released)).collect();
        assert_eq!(left, [(1, "v2"), (3, "v1"), (4, "v1")]);
        assert_eq!(copy.revision, 9);
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        let packed = |text: &str| {
            let mut out = GzEncoder::new(Vec::new(), Compression::fast());
            out.write_all(text.as_bytes()).unwrap();
            out.finish().unwrap()
        };
        assert!(unpack(b"<html>").is_err());
        assert!(unpack(&packed("{}")).is_err());
        let newer = unpack(&packed(r#"{"format":2,"projects":"other"}"#));
        assert!(newer.unwrap_err().contains("newer version"));
        for name in ["a/..", "a", "a/b/c", "https://x"] {
            assert!(!is_sound(&project(1, name, "v1")), "{name}");
        }
    }
}

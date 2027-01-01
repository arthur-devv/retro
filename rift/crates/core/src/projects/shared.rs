//! Rift's own catalogue: what there is to know about every project, so that
//! nobody has to ask GitHub for all of it. It is made once a day from a search
//! of GitHub (`.github/workflows/catalogue.yml`) and is only a list.
//!
//! The games stay with their developers. Nothing is installed from what this
//! says: the release is asked for at GitHub first, by `Manager::confirmed`.

use std::collections::BTreeMap;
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
    pub projects: Vec<Entry>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Entry {
    node: String,
    released: String,
    checked: i64,
    repository: Repository,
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

/// The file that is published: everything that was found, and what was
/// published before unless a look at it said no. So one can be made at any
/// time, also in the middle of a search.
pub fn pack(index: &Index, before: Option<Catalogue>) -> Result<Vec<u8>, String> {
    let seen = index.seen().map_err(|e| e.to_string())?;
    let found = index.accepted().map_err(|e| e.to_string())?;
    let projects = found.into_iter().filter_map(|repository| {
        let seen = seen.get(&repository.id)?.clone();
        Some(Entry {
            node: seen.node,
            released: seen.released,
            checked: seen.checked,
            repository: trimmed(repository),
        })
    });
    let mut projects: BTreeMap<u64, Entry> = projects
        .filter(|e: &Entry| is_sound(&e.repository))
        .map(|e| (e.repository.id, e))
        .collect();
    for old in before.into_iter().flat_map(|c| c.projects) {
        let id = old.repository.id;
        match projects.get_mut(&id) {
            // A new run has yet to look at it, so this says when it did last.
            Some(now) => now.checked = now.checked.max(old.checked),
            None if seen.contains_key(&id) || !is_sound(&old.repository) => {}
            None => drop(projects.insert(id, old)),
        }
    }
    let catalogue = Catalogue {
        format: FORMAT,
        projects: projects.into_values().collect(),
    };
    let text = serde_json::to_vec(&catalogue).map_err(|e| e.to_string())?;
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

/// Take in what is newer than what is known here. Says how many there were.
pub fn merge(index: &mut Index, catalogue: &Catalogue) -> Result<usize, String> {
    let known = index.seen().map_err(|e| e.to_string())?;
    let news: Vec<_> = catalogue
        .projects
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
        assert_eq!(merge(&mut here, &catalogue), Ok(1));
        let tags: Vec<_> = here.accepted().unwrap();
        let tags: Vec<_> = tags.iter().map(|r| r.releases[0].tag.as_str()).collect();
        assert_eq!(tags, ["v2", "v3"]);
        assert_eq!(merge(&mut here, &catalogue), Ok(0), "nothing new");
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

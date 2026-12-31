//! Covers for projects whose game is not in the library, from SteamGridDB
//! with your own key. Looked for only when one is about to be shown, by the
//! name the project gives its game, and kept in the cache.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use crate::covers::{self, Covers};
use crate::library::hex;
use crate::portraits::Finder;
use crate::titles::comparable;

const AT_ONCE: usize = 3;
/// How long to leave SteamGridDB alone after it could not or would not answer.
const REST: Duration = Duration::from_secs(5 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(30 * 24 * 60 * 60);

pub struct Art {
    folder: PathBuf,
    kept: Covers,
    finder: Arc<Finder>,
    turns: Semaphore,
    resting: Mutex<Option<Instant>>,
}

impl Art {
    pub fn new(cache: &Path, finder: Arc<Finder>) -> Self {
        let folder = cache.join("rift/project-covers");
        Self {
            kept: Covers::new(folder.clone(), cache.join("rift/covers")),
            folder,
            finder,
            turns: Semaphore::new(AT_ONCE),
            resting: Mutex::default(),
        }
    }

    pub fn file(&self, names: &[String]) -> Option<PathBuf> {
        names
            .iter()
            .find_map(|n| self.kept.portrait(&comparable(n)))
    }

    /// Marks a name nothing was found for.
    fn miss(&self, name: &str) -> PathBuf {
        let name = hex(&Sha256::digest(comparable(name)));
        self.folder.join(format!("missing/{name}"))
    }

    fn missed(&self, name: &str) -> bool {
        let time = self.miss(name).metadata().and_then(|m| m.modified());
        let age = time
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok());
        age.is_some_and(|age| age < RETRY_AFTER)
    }

    fn rests(&self) -> bool {
        let resting = self.resting.lock().unwrap_or_else(PoisonError::into_inner);
        resting.is_some_and(|since| since.elapsed() < REST)
    }

    /// Changes with the cover. "wanted" says that asking may find one, empty
    /// that there is none.
    pub fn version(&self, names: &[String]) -> String {
        if let Some(file) = self.file(names) {
            return covers::version(&file);
        }
        let hope = self.finder.has_key() && names.iter().any(|n| !self.missed(n));
        if hope { "wanted" } else { "" }.into()
    }

    /// Look for a cover, unless there is one or nothing was found before.
    pub async fn find(&self, names: &[String]) {
        if self.file(names).is_some() || names.iter().all(|n| self.missed(n)) {
            return;
        }
        let Ok(_turn) = self.turns.acquire().await else {
            return;
        };
        for name in names {
            // Another project of the same game may have been first.
            if self.rests() || self.file(names).is_some() {
                return;
            }
            if self.missed(name) {
                continue;
            }
            match self.finder.cover_of(name).await {
                Ok(Some(bytes)) if self.kept.write_portrait(&comparable(name), &bytes) => return,
                Ok(_) => {
                    let miss = self.miss(name);
                    let folder = miss.parent().expect("inside the cache");
                    let noted = std::fs::create_dir_all(folder);
                    if let Err(e) = noted.and_then(|()| std::fs::write(&miss, "")) {
                        log::warn!("{}: {e}", miss.display());
                    }
                }
                Err(()) => {
                    let mut resting = self.resting.lock().unwrap_or_else(PoisonError::into_inner);
                    *resting = Some(Instant::now());
                    return;
                }
            }
        }
    }
}

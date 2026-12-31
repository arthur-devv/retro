//! Fetches 2:3 covers from SteamGridDB, with your own key, for games whose
//! artwork is another shape. One game at a time, each at most once: what was
//! found is kept beside your own covers, and what was not is remembered and
//! left alone for a while.

use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Datelike, Utc};
use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value};
use tokio::task::{AbortHandle, spawn_blocking};
use tokio::time::sleep;
use ts_rs::TS;
use url::Url;

use crate::artwork::MAX_INPUT_BYTES;
use crate::covers::Covers;
use crate::library::Game;
use crate::network::{Network, ask};
use crate::state_file;
use crate::titles::folded;

const API: &str = "https://www.steamgriddb.com/api/v2";
const JSON_LIMIT: usize = 1024 * 1024;
const RETRY_AFTER: i64 = 30 * 24 * 60 * 60;
const PATIENCE: Duration = Duration::from_secs(20);
/// Between games, to be a polite guest.
const PAUSE: Duration = Duration::from_millis(150);

/// How the search is going.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Portraits {
    pub has_key: bool,
    pub busy: bool,
    /// From 0 to 1.
    pub progress: f64,
    pub status: String,
}

#[derive(Default)]
struct State {
    key: String,
    shown: Portraits,
    task: Option<AbortHandle>,
    /// Of the current search, so that an old one cannot speak for it.
    run: u64,
}

pub struct Finder {
    key_path: PathBuf,
    misses_path: PathBuf,
    covers: Arc<Covers>,
    network: Arc<dyn Network>,
    tell: Box<dyn Fn(Portraits) + Send + Sync>,
    /// A game got a cover.
    found: Box<dyn Fn(&str) + Send + Sync>,
    state: Mutex<State>,
}

enum Problem {
    /// Trying other games makes no sense.
    Refused(&'static str),
    Unreachable,
}

/// How titles are compared: only certain matches are used.
pub fn comparable(title: &str) -> String {
    static NOTES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([^)]*\)|\[[^\]]*\]").unwrap());
    let text = folded(&NOTES.replace_all(title, "").replace('&', " and "));
    // Words one catalogue writes and another leaves out.
    let words = text
        .split(' ')
        .filter(|w| !["the", "a", "an", "version"].contains(w));
    let text = words.collect::<Vec<_>>().join(" ");
    // The same game under the name SteamGridDB lists it by.
    match text.as_str() {
        "luigis mansion 2" => "luigis mansion dark moon".into(),
        "mario and luigi paper jam bros" => "mario and luigi paper jam".into(),
        "pokemon yellow special pikachu edition" => "pokemon yellow".into(),
        _ => text,
    }
}

fn is_trusted_image(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url
            .host_str()
            .is_some_and(|h| h.ends_with(".steamgriddb.com"))
}

/// The name has to be the same, and when both years are known they have to
/// agree: one name is often used for more than one game.
fn best_match(json: &Value, wanted: &str, year: i32) -> Option<i64> {
    let mut best = None;
    let mut closest = 4;
    for entry in json["data"].as_array().into_iter().flatten() {
        let id = entry["id"].as_i64().unwrap_or_default();
        if id <= 0 || comparable(entry["name"].as_str().unwrap_or_default()) != wanted {
            continue;
        }
        let released = entry["release_date"].as_i64().filter(|r| *r != 0);
        let distance = released
            .and_then(DateTime::<Utc>::from_timestamp_secs)
            .filter(|_| year > 0)
            .map_or(3, |date| (date.year() - year).abs());
        if distance < closest {
            closest = distance;
            best = Some(id);
        }
    }
    best
}

/// Best rated first. English, or art without words, over the rest.
fn best_cover(json: &Value) -> Option<Url> {
    let mut best = None;
    for entry in json["data"].as_array().into_iter().flatten() {
        let flagged = |name: &str| entry[name].as_bool().unwrap_or(false);
        let url = Url::parse(entry["url"].as_str().unwrap_or_default()).ok();
        let Some(url) = url.filter(is_trusted_image) else {
            continue;
        };
        if flagged("nsfw") || flagged("humor") {
            continue;
        }
        if ["", "en"].contains(&entry["language"].as_str().unwrap_or_default()) {
            return Some(url);
        }
        best = best.or(Some(url));
    }
    best
}

impl Finder {
    pub fn new(
        config: &std::path::Path,
        covers: Arc<Covers>,
        network: Arc<dyn Network>,
        tell: Box<dyn Fn(Portraits) + Send + Sync>,
        found: Box<dyn Fn(&str) + Send + Sync>,
    ) -> Arc<Self> {
        let key_path = config.join("steamgriddb.json");
        let saved = state_file::read(&key_path).unwrap_or_default();
        let key = saved.get("key").and_then(Value::as_str).unwrap_or_default();
        let key = if is_key(key) { key } else { "" }.to_owned();
        Arc::new(Self {
            state: Mutex::new(State {
                shown: Portraits {
                    has_key: !key.is_empty(),
                    ..Default::default()
                },
                key,
                ..Default::default()
            }),
            key_path,
            misses_path: config.join("portraits.json"),
            covers,
            network,
            tell,
            found,
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn view(&self) -> Portraits {
        self.state().shown.clone()
    }

    /// Saved for next time, readable only by you. Empty forgets it.
    pub fn set_key(&self, key: &str) -> Result<(), String> {
        let key = key.trim();
        if !key.is_empty() && !is_key(key) {
            return Err("That does not look like a SteamGridDB key.".into());
        }
        state_file::update(&self.key_path, |values| {
            values.insert("key".into(), key.into());
        })
        .map_err(|e| {
            log::error!("steamgriddb.json: {e}");
            "Could not save the key."
        })?;
        self.stop();
        let mut state = self.state();
        state.key = key.into();
        state.shown = Portraits {
            has_key: !key.is_empty(),
            ..Default::default()
        };
        let shown = state.shown.clone();
        drop(state);
        (self.tell)(shown);
        Ok(())
    }

    /// Look for what is missing. Must be called inside a Tokio runtime.
    pub fn start(self: &Arc<Self>, games: Vec<Game>) {
        let mut state = self.state();
        if state.shown.busy || state.key.is_empty() {
            return;
        }
        state.run += 1;
        state.shown.busy = true;
        state.shown.progress = 0.0;
        state.shown.status = "Checking your covers…".into();
        let (run, key, shown) = (state.run, state.key.clone(), state.shown.clone());
        let finder = self.clone();
        let task = tokio::spawn(async move {
            let status = finder.search(run, key, games).await;
            finder.change(run, |shown| {
                shown.busy = false;
                shown.progress = 0.0;
                shown.status = status;
            });
        });
        state.task = Some(task.abort_handle());
        drop(state);
        (self.tell)(shown);
    }

    pub fn stop(&self) {
        let mut state = self.state();
        if !state.shown.busy {
            return;
        }
        if let Some(task) = state.task.take() {
            task.abort();
        }
        let run = state.run;
        drop(state);
        self.change(run, |shown| {
            shown.busy = false;
            shown.progress = 0.0;
            shown.status = "Stopped.".into();
        });
    }

    fn change(&self, run: u64, edit: impl FnOnce(&mut Portraits)) {
        let mut state = self.state();
        if state.run != run || !state.shown.busy {
            return;
        }
        edit(&mut state.shown);
        let shown = state.shown.clone();
        drop(state);
        (self.tell)(shown);
    }

    /// Go through them all. Returns what to say at the end.
    async fn search(self: &Arc<Self>, run: u64, key: String, games: Vec<Game>) -> String {
        let misses = state_file::read(&self.misses_path).unwrap_or_default();
        let now = Utc::now().timestamp();
        let recent = |misses: &Map<String, Value>, id: &str| {
            let missed = misses.get(id).and_then(Value::as_i64);
            missed.is_some_and(|at| now - at < RETRY_AFTER)
        };
        let count = games.len();
        let (mut found, mut missing, mut failures) = (0, 0, 0);
        for (at, game) in games.into_iter().enumerate() {
            if recent(&misses, &game.id) {
                continue;
            }
            let covers = self.covers.clone();
            let looked = spawn_blocking(move || (covers.needs_portrait(&game), game)).await;
            let Ok((true, game)) = looked else { continue };
            self.change(run, |shown| {
                shown.progress = at as f64 / count as f64;
                shown.status = format!("Looking for {}", game.title);
            });
            match self.fetch(&key, &game).await {
                Ok(true) => {
                    failures = 0;
                    found += 1;
                }
                Ok(false) => {
                    failures = 0;
                    missing += 1;
                    let saved = state_file::update(&self.misses_path, |values| {
                        values.insert(game.id.clone(), now.into());
                    });
                    if let Err(e) = saved {
                        log::warn!("portraits.json: {e}");
                    }
                }
                Err(Problem::Refused(why)) => return why.into(),
                Err(Problem::Unreachable) => {
                    // This game is tried again next time.
                    failures += 1;
                    if failures >= 3 {
                        return "SteamGridDB could not be reached. Try again later.".into();
                    }
                    sleep(Duration::from_secs(1)).await;
                }
            }
            sleep(PAUSE).await;
        }
        match (found, missing) {
            (0, 0) => "Your covers are up to date.".into(),
            (1, _) => format!("1 new portrait cover, {missing} not found."),
            _ => format!("{found} new portrait covers, {missing} not found."),
        }
    }

    /// Get one game its cover. False when there is none to be had.
    async fn fetch(self: &Arc<Self>, key: &str, game: &Game) -> Result<bool, Problem> {
        let found = self.look(key, &game.title, game.release_year).await?;
        let Some(bytes) = found else { return Ok(false) };
        let (finder, id) = (self.clone(), game.id.clone());
        // Told from here, so that stopping cannot come between the two.
        let kept = spawn_blocking(move || {
            let kept = finder.covers.write_portrait(&id, &bytes);
            if kept {
                (finder.found)(&id);
            }
            kept
        });
        Ok(kept.await.unwrap_or(false))
    }

    pub fn has_key(&self) -> bool {
        !self.state().key.is_empty()
    }

    /// The cover of something that is not in the library, or `None` when
    /// there is none. An error says that asking for more makes no sense now.
    pub async fn cover_of(&self, title: &str) -> Result<Option<Vec<u8>>, ()> {
        let key = self.state().key.clone();
        if key.is_empty() {
            return Err(());
        }
        self.look(&key, title, 0).await.map_err(drop)
    }

    async fn look(&self, key: &str, title: &str, year: i32) -> Result<Option<Vec<u8>>, Problem> {
        let wanted = comparable(title);
        if wanted.is_empty() {
            return Ok(None);
        }
        let mut url = Url::parse(API).expect("a fixed address");
        url.path_segments_mut()
            .expect("an address with a path")
            .extend(["search", "autocomplete", title]);
        let json = self.ask(url, Some(key), JSON_LIMIT).await?;
        let json = serde_json::from_slice(&json).unwrap_or_default();
        let Some(id) = best_match(&json, &wanted, year) else {
            return Ok(None);
        };

        let mut url = Url::parse(&format!("{API}/grids/game/{id}")).expect("a number in a path");
        url.query_pairs_mut().extend_pairs([
            ("dimensions", "600x900"),
            ("types", "static"),
            ("mimes", "image/png,image/jpeg"),
            ("nsfw", "false"),
            ("humor", "false"),
        ]);
        let json = self.ask(url, Some(key), JSON_LIMIT).await?;
        let json = serde_json::from_slice(&json).unwrap_or_default();
        let Some(url) = best_cover(&json) else {
            return Ok(None);
        };

        let bytes = self.ask(url, None, MAX_INPUT_BYTES as usize).await?;
        Ok(Some(bytes))
    }

    /// The key goes to the API only. Nothing there is an empty answer.
    async fn ask(&self, url: Url, key: Option<&str>, limit: usize) -> Result<Vec<u8>, Problem> {
        let headers = key.map(|k| ("Authorization", format!("Bearer {k}")));
        let headers = headers.into_iter().collect();
        match ask(&*self.network, url, headers, limit, PATIENCE).await {
            Ok((200 | 404, body)) => Ok(body),
            Ok((401 | 403, _)) if key.is_some() => {
                Err(Problem::Refused("SteamGridDB rejected the key."))
            }
            Ok((429, _)) => Err(Problem::Refused(
                "SteamGridDB asked to slow down. Try again later.",
            )),
            _ => Err(Problem::Unreachable),
        }
    }
}

fn is_key(text: &str) -> bool {
    let fits = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    (16..=128).contains(&text.len()) && text.bytes().all(fits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compares_titles_as_catalogues_write_them() {
        for (a, b) in [
            (
                "Pokémon - Yellow Version - Special Pikachu Edition (SGB)",
                "Pokemon Yellow Version",
            ),
            ("The Legend of X", "Legend of X, The [!]"),
            ("Mario & Luigi", "Mario and Luigi"),
            ("Yoshi’s Island", "Yoshi's Island"),
        ] {
            assert_eq!(comparable(a), comparable(b));
        }
        assert_ne!(comparable("Comet 2"), comparable("Comet"));
        assert_eq!(comparable("(Demo)"), "");
    }

    #[test]
    fn matches_name_and_year() {
        let found = json!({ "data": [
            { "id": 4, "name": "Paper Comet Dusk 2" },
            { "id": 5, "name": "PAPER COMET - Dusk", "release_date": 1420070400 },
            { "id": 6, "name": "Paper Comet Dusk", "release_date": 788918400 },
        ]});
        assert_eq!(best_match(&found, "paper comet dusk", 1995), Some(6));
        assert_eq!(best_match(&found, "paper comet dusk", 2004), None);
        assert_eq!(best_match(&found, "paper comet dusk", 0), Some(5));
        assert_eq!(best_match(&Value::Null, "x", 0), None);
    }

    #[test]
    fn takes_art_only_from_its_own_servers() {
        let entry = |url: &str, language: &str| json!({ "url": url, "language": language });
        let good = "https://cdn2.steamgriddb.com/grid/en.png";
        let french = "https://cdn2.steamgriddb.com/grid/fr.png";
        let pick = |entries: Vec<Value>| best_cover(&json!({ "data": entries }));
        let picked = pick(vec![entry(french, "fr"), entry(good, "en")]);
        assert_eq!(picked.unwrap().as_str(), good);
        assert_eq!(pick(vec![entry(french, "fr")]).unwrap().as_str(), french);
        for bad in [
            "http://cdn2.steamgriddb.com/a.png",
            "https://example.org/a.png",
            "https://steamgriddb.com.example.org/a.png",
            "https://me@cdn2.steamgriddb.com/a.png",
            "https://cdn2.steamgriddb.com:8443/a.png",
        ] {
            assert_eq!(pick(vec![entry(bad, "en")]), None, "{bad}");
        }
        let flagged = json!({ "url": good, "nsfw": true });
        assert_eq!(pick(vec![flagged]), None);
    }
}

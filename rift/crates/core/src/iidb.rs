//! Covers from iiDB, through its documented API. Nothing is sent until you
//! search, and your key is forgotten when Rift closes.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::task::{AbortHandle, spawn_blocking};
use ts_rs::TS;
use url::Url;

use crate::artwork::MAX_INPUT_BYTES;
use crate::covers::{Covers, Picture, preview};
use crate::network::{Network, ask};

const API: &str = "https://iidb-api.iisu.network/api/v1";
const JSON_LIMIT: usize = 512 * 1024;
const PREVIEW_LIMIT: usize = 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(15);
const TITLES: usize = 8;
const COVERS: usize = 12;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ArtKind {
    #[default]
    Iisu,
    OriginalBox,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IidbResult {
    pub title: String,
    pub note: String,
    /// Names its preview, or empty while there is none.
    pub preview: String,
}

/// A search for one game's cover: first which title, then which cover.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Iidb {
    pub has_key: bool,
    pub busy: bool,
    pub status: String,
    pub art: ArtKind,
    pub choosing_title: bool,
    pub results: Vec<IidbResult>,
}

#[derive(Default)]
struct State {
    key: String,
    shown: Iidb,
    game: String,
    task: Option<AbortHandle>,
    /// Of the current request, so that an old one cannot speak for it.
    run: u64,
    titles: Vec<i64>,
    covers: Vec<Cover>,
}

struct Cover {
    original: Url,
    thumbnail: Option<Url>,
    preview: Option<Picture>,
}

type Outcome = Box<dyn Fn(&str, Result<(), String>) + Send + Sync>;

pub struct Search {
    covers: Arc<Covers>,
    network: Arc<dyn Network>,
    tell: Box<dyn Fn(Iidb) + Send + Sync>,
    /// A game got the cover you chose, or did not.
    chosen: Outcome,
    state: Mutex<State>,
}

fn cut(value: &Value, length: usize) -> String {
    value
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(length)
        .collect()
}

fn asset(value: &Value) -> Option<Url> {
    Url::parse(value.as_str()?).ok().filter(|url| {
        url.scheme() == "https"
            && url.host_str() == Some("assets.iisu.network")
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
    })
}

fn parse_titles(json: &Value) -> Vec<(i64, IidbResult)> {
    let entries = json["results"].as_array().into_iter().flatten();
    entries
        .filter_map(|entry| {
            let id = entry["parent_id"].as_i64().filter(|id| *id > 0)?;
            let title = cut(&entry["name"], 200);
            (!title.is_empty()).then(|| {
                let result = IidbResult {
                    title,
                    note: cut(&entry["primary_platform"], 100),
                    preview: String::new(),
                };
                (id, result)
            })
        })
        .take(TITLES)
        .collect()
}

fn parse_covers(json: &Value, title: &str) -> Vec<(Cover, IidbResult)> {
    let entries = json["items"].as_array().into_iter().flatten();
    entries
        .filter_map(|item| {
            let original = asset(&item["url"])?;
            let size = item["file_size_bytes"].as_u64().unwrap_or(0);
            if size > MAX_INPUT_BYTES {
                return None;
            }
            // It can come without a thumbnail. A small original will do.
            let small = (1..=PREVIEW_LIMIT as u64).contains(&size);
            let thumbnail = match &item["thumbnail_url"] {
                Value::Null => small.then(|| original.clone()),
                url => asset(url),
            };
            let name = cut(&item["display_name"], 200);
            let places = [cut(&item["platform_name"], 100), cut(&item["region"], 50)];
            let places: Vec<_> = places.into_iter().filter(|p| !p.is_empty()).collect();
            let result = IidbResult {
                title: if name.is_empty() { title.into() } else { name },
                note: places.join(" · "),
                preview: String::new(),
            };
            let cover = Cover {
                original,
                thumbnail,
                preview: None,
            };
            Some((cover, result))
        })
        .take(COVERS)
        .collect()
}

impl Search {
    pub fn new(
        covers: Arc<Covers>,
        network: Arc<dyn Network>,
        tell: Box<dyn Fn(Iidb) + Send + Sync>,
        chosen: Outcome,
    ) -> Arc<Self> {
        Arc::new(Self {
            covers,
            network,
            tell,
            chosen,
            state: Mutex::default(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn view(&self) -> Iidb {
        self.state().shown.clone()
    }

    /// Change it and tell the interface.
    fn change(&self, edit: impl FnOnce(&mut State)) {
        let mut state = self.state();
        edit(&mut state);
        state.shown.has_key = !state.key.is_empty();
        let shown = state.shown.clone();
        drop(state);
        (self.tell)(shown);
    }

    /// As `change`, unless something else has been asked for since.
    fn answer(&self, run: u64, edit: impl FnOnce(&mut State)) {
        self.change(|state| {
            if state.run == run {
                edit(state);
            }
        });
    }

    pub fn clear(&self) {
        self.change(State::forget);
    }

    pub fn set_key(&self, key: &str) -> Result<(), String> {
        let key = key.trim();
        if key.len() > 1024 || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("That does not look like an iiDB key.".into());
        }
        self.change(|state| {
            if state.key != key {
                state.forget();
                state.key = key.into();
            }
        });
        Ok(())
    }

    pub fn set_art(&self, art: ArtKind) {
        self.change(|state| {
            if state.shown.art != art {
                state.forget();
                state.shown.art = art;
                state.shown.status = "Search again to see covers of this type.".into();
            }
        });
    }

    /// Ask, and hand the answer to `then`. Returns at once.
    fn request(
        self: &Arc<Self>,
        url: Url,
        then: impl FnOnce(&Arc<Self>, u64, Value) + Send + 'static,
    ) {
        let mut state = self.state();
        state.run += 1;
        state.shown.busy = true;
        let (run, key) = (state.run, state.key.clone());
        let search = self.clone();
        let task = tokio::spawn(async move {
            let headers = vec![("Accept", "application/json".into()), ("X-API-Key", key)];
            let reply = ask(&*search.network, url, headers, JSON_LIMIT, PATIENCE).await;
            let status = match reply {
                Ok((200, body)) => {
                    let json = serde_json::from_slice(&body).unwrap_or_default();
                    return then(&search, run, json);
                }
                Ok((401, _)) => "iiDB rejected the key. Enter a valid key to retry.",
                Ok((403, _)) => "iiDB does not allow this operation for your account.",
                Ok((429, _)) => "iiDB's usage limit was reached. Try again later.",
                _ => "The iiDB request failed. Check your connection and try again.",
            };
            search.answer(run, |state| {
                if matches!(reply, Ok((401, _))) {
                    state.forget();
                    state.key.clear();
                }
                state.shown.busy = false;
                state.shown.status = status.into();
            });
        });
        state.task = Some(task.abort_handle());
        let shown = state.shown.clone();
        drop(state);
        (self.tell)(shown);
    }

    /// Look a title up for this game. Must be called inside a Tokio runtime.
    pub fn search(self: &Arc<Self>, game: &str, title: &str) {
        let title = title.trim();
        let problem = if title.is_empty() || title.chars().count() > 200 {
            "Enter a title of up to 200 characters."
        } else if self.state().key.is_empty() {
            "Enter your individual iiDB API key."
        } else {
            ""
        };
        self.change(|state| {
            state.forget();
            state.game = game.into();
            state.shown.status = problem.into();
        });
        if !problem.is_empty() {
            return;
        }
        let mut url = Url::parse(&format!("{API}/search/parents")).expect("a fixed address");
        url.query_pairs_mut().extend_pairs([
            ("q", title),
            ("limit", &TITLES.to_string()),
            ("assets_only", "true"),
        ]);
        self.request(url, |search, run, json| {
            search.answer(run, |state| {
                let found = parse_titles(&json);
                state.shown.busy = false;
                state.shown.choosing_title = !found.is_empty();
                state.shown.status = if found.is_empty() {
                    "No matching titles with artwork."
                } else {
                    "Select a matching title."
                }
                .into();
                (state.titles, state.shown.results) = found.into_iter().unzip();
            });
        });
    }

    /// Show the covers of a title that was found.
    pub fn open(self: &Arc<Self>, index: usize) {
        let state = self.state();
        let id = state.titles.get(index).filter(|_| !state.shown.busy);
        let (Some(id), Some(result)) = (id, state.shown.results.get(index)) else {
            return;
        };
        let title = result.title.clone();
        let kind = match state.shown.art {
            ArtKind::Iisu => "iisu_boxart",
            ArtKind::OriginalBox => "boxart",
        };
        let address = format!("{API}/assets/parents/{id}/gallery");
        drop(state);
        let mut url = Url::parse(&address).expect("a number in a path");
        url.query_pairs_mut()
            .extend_pairs([("asset_type", kind), ("limit", &COVERS.to_string())]);
        self.request(url, move |search, run, json| {
            search.answer(run, |state| {
                let found = parse_covers(&json, &title);
                state.titles.clear();
                state.shown.busy = false;
                state.shown.choosing_title = false;
                state.shown.status = if found.is_empty() {
                    "No covers of this type. Try the other cover type."
                } else {
                    "Select a cover to download."
                }
                .into();
                (state.covers, state.shown.results) = found.into_iter().unzip();
            });
            let task = tokio::spawn(search.clone().load_previews(run));
            // Forgotten together with the covers.
            let mut state = search.state();
            if state.run == run {
                state.task = Some(task.abort_handle());
            }
        });
    }

    async fn load_previews(self: Arc<Self>, run: u64) {
        let wanted: Vec<_> = {
            let state = self.state();
            let covers = state.covers.iter();
            covers.map(|c| c.thumbnail.clone()).collect()
        };
        for (index, url) in wanted.into_iter().enumerate() {
            let Some(url) = url else { continue };
            let reply = ask(&*self.network, url, vec![], PREVIEW_LIMIT, PATIENCE).await;
            let Ok((200, bytes)) = reply else { continue };
            let Ok(Some(picture)) = spawn_blocking(move || preview(&bytes)).await else {
                continue;
            };
            self.answer(run, |state| {
                if let Some(cover) = state.covers.get_mut(index) {
                    cover.preview = Some(picture);
                    state.shown.results[index].preview = format!("{run}-{index}");
                }
            });
        }
    }

    pub fn preview(&self, name: &str) -> Option<Picture> {
        let state = self.state();
        let index = state.shown.results.iter().position(|r| r.preview == name)?;
        state.covers.get(index)?.preview.clone()
    }

    /// Download a cover at full size and use it. It goes on when the search
    /// is closed.
    pub fn choose(self: &Arc<Self>, index: usize) {
        let state = self.state();
        let Some(cover) = state.covers.get(index) else {
            return;
        };
        let (url, game) = (cover.original.clone(), state.game.clone());
        drop(state);
        let search = self.clone();
        tokio::spawn(async move {
            let limit = MAX_INPUT_BYTES as usize;
            let reply = ask(&*search.network, url, vec![], limit, 4 * PATIENCE).await;
            let Ok((200, bytes)) = reply else {
                let why = "Could not download the iiDB cover.".into();
                return (search.chosen)(&game, Err(why));
            };
            let _ = spawn_blocking(move || {
                let saved = search.covers.write_own(&game, &bytes);
                (search.chosen)(&game, saved);
            })
            .await;
        });
    }
}

impl State {
    /// End what is going on and drop what was found.
    fn forget(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        self.run += 1;
        self.game.clear();
        self.titles.clear();
        self.covers.clear();
        self.shown = Iidb {
            art: self.shown.art,
            ..Default::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn uses_only_its_own_pictures() {
        let good = "https://assets.iisu.network/sample.png";
        let json = json!({ "items": [
            { "url": "https://example.org/a.png" },
            { "url": good, "file_size_bytes": 40_000_000 },
            { "url": "https://assets.iisu.network/large.png", "file_size_bytes": 1_048_577 },
            { "url": "https://assets.iisu.network/unknown.png" },
            { "url": good, "file_size_bytes": 1200, "thumbnail_url": "https://example.org/bad.png" },
            { "url": good, "file_size_bytes": 1200, "platform_name": "NES", "region": "EU" },
        ]});
        let found = parse_covers(&json, "Sample");
        let thumbnails: Vec<_> = found.iter().map(|(c, _)| c.thumbnail.is_some()).collect();
        assert_eq!(thumbnails, [false, false, false, true]);
        assert_eq!(found[3].1.title, "Sample");
        assert_eq!(found[3].1.note, "NES · EU");
        assert!(parse_covers(&Value::Null, "").is_empty());
        assert!(parse_titles(&json!({ "results": [{ "parent_id": 0, "name": "x" }] })).is_empty());
    }
}

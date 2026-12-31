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
use crate::covers::{Covers, is_takedown};
use crate::library::Game;
use crate::network::{Network, ask};
use crate::projects::naming::{Years, alike};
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

/// Covers of one game, when the first were taken down.
const MOST_TRIED: usize = 4;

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

/// One letter is different, missing or too many. A digit makes another game.
fn one_slip(a: &str, b: &str) -> bool {
    let (long, short) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    let start = long.bytes().zip(short.bytes()).take_while(|(x, y)| x == y);
    let start = start.count();
    let (l, s) = (&long.as_bytes()[start..], &short.as_bytes()[start..]);
    let rest = match (l.len(), s.len()) {
        (0, _) => return false,
        (x, y) if x == y => &s[1..],
        (x, y) if x == y + 1 => s,
        _ => return false,
    };
    // "Star Quest V" is not "Star Quest", but "Star Quests" may be.
    let number = |b: Option<&u8>| b.is_some_and(|b| b.is_ascii_digit() || b"vxi".contains(b));
    l[1..] == *rest && !number(l.first()) && !number(s.first())
}

/// The game a project is of. There is only its name to go by, and when that
/// console was sold, so what is not certain is no match at all.
fn the_game(json: &Value, title: &str, years: Years) -> Option<i64> {
    static OWNER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:[\w.]+ )?[\w.]+(?:'|’)s ").unwrap());
    let wanted = alike(title);
    let words = comparable(title).split(' ').count();
    let mut found: Vec<(u8, bool, i32, i64, String)> = Vec::new();
    for entry in json["data"].as_array().into_iter().flatten() {
        let id = entry["id"].as_i64().unwrap_or_default();
        let name = entry["name"].as_str().unwrap_or_default();
        if id <= 0 || name.is_empty() {
            continue;
        }
        let whole = alike(name);
        // "Tears of the Kingdom" is "The Legend of Zelda: Tears of the
        // Kingdom", and "Fear Effect 2" has only one subtitle.
        let parts = [": ", " - ", " – "].iter().find_map(|d| name.split_once(d));
        let numbered = title.ends_with(|c: char| c.is_ascii_digit() || "IVX".contains(c));
        // "Quest: The Third One" is "Quest Future: The Third One".
        let same = |series: &str, own: &str| {
            title.split_once(": ").is_some_and(|(s, o)| {
                let (series, s) = (alike(series), alike(s));
                o.contains(' ')
                    && alike(o) == alike(own)
                    && (series.starts_with(&s) || s.starts_with(&series))
            })
        };
        let ends = parts
            .is_some_and(|(series, own)| same(series, own) || (words >= 2 && alike(own) == wanted))
            || (words >= 3 && whole.ends_with(&wanted))
            || (words >= 2
                && OWNER
                    .find(name)
                    .is_some_and(|m| alike(&name[m.end()..]) == wanted));
        let slip = wanted.len() >= 12 && one_slip(&whole, &wanted);
        let long = numbered || (words >= 4 && name.contains(": "));
        let starts = long && parts.is_some_and(|(series, _)| alike(series) == wanted);
        let remake = |t: &str| t.to_lowercase().contains("remake");
        // A name begins with a capital, half a sentence may not.
        let ends = ends && !title.starts_with(char::is_lowercase);
        let base = match (whole == wanted, remake(name) == remake(title)) {
            (true, _) => 0,
            (_, true) if ends => 3,
            (_, true) if slip => 3,
            (_, true) if starts => 6,
            _ => continue,
        };
        let released = entry["release_date"].as_i64().filter(|r| *r != 0);
        let released = released.and_then(DateTime::<Utc>::from_timestamp_secs);
        if let (Some(date), Some((from, to))) = (released, years) {
            // Another game that took the name long after. Longer names are the
            // same game sold again.
            let other = date.year() > to + 8 && words < 3;
            if other || (slip && base == 3 && !(from..=to).contains(&date.year())) {
                continue;
            }
        }
        // Nothing older was ever brought to a PC.
        if released.is_some_and(|r| r.year() < 1972) {
            continue;
        }
        // One word is the name of many games, also of small new ones. Steam
        // gives those with the minute they appeared.
        let small = |r: DateTime<Utc>| r.year() > 2012 && r.timestamp() % 86_400 != 0;
        if words < 2 && base == 0 && released.is_some_and(small) {
            continue;
        }
        let away = match (released, years) {
            (Some(date), Some((from, to))) if (from..=to).contains(&date.year()) => 0,
            // One word is the name of many games.
            (Some(_), Some(_)) if words < 2 && whole.len() < 8 => continue,
            (Some(_), Some(_)) => 2,
            _ => 1,
        };
        // What is brought to the PC is mostly the first of that name.
        let year = released.map_or(2010, |r| r.year());
        let other = comparable(name) != comparable(title);
        found.push((base + away, other, year, id, whole));
    }
    let (best, _, _, id, name) = found.iter().min()?;
    // Two games it could be a part of: neither.
    let alike = |rank: &u8| rank / 3 == best / 3;
    let mut close = found.iter().filter(|(rank, ..)| alike(rank));
    let doubt = *best >= 3 && close.any(|(.., other)| other != name);
    (!doubt).then_some(*id)
}

/// Best rated first. English, or art without words, over the rest.
fn best_covers(json: &Value) -> Vec<Url> {
    let mut found = Vec::new();
    for entry in json["data"].as_array().into_iter().flatten() {
        let flagged = |name: &str| entry[name].as_bool().unwrap_or(false);
        let url = Url::parse(entry["url"].as_str().unwrap_or_default()).ok();
        let Some(url) = url.filter(is_trusted_image) else {
            continue;
        };
        if flagged("nsfw") || flagged("humor") {
            continue;
        }
        let foreign = !["", "en"].contains(&entry["language"].as_str().unwrap_or_default());
        found.push((foreign, url));
    }
    found.sort_by_key(|(foreign, _)| *foreign);
    found.into_iter().map(|(_, url)| url).collect()
}

/// What it sends when it cannot answer is no answer, whatever the status.
fn parsed(json: &[u8]) -> Result<Value, Problem> {
    serde_json::from_slice(json).map_err(|_| Problem::Unreachable)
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

    /// The number of the game with this name, for something that is not in
    /// the library. An error says that asking for more makes no sense now.
    pub async fn game_of(&self, title: &str, years: Years) -> Result<Option<i64>, ()> {
        let json = self.named(&self.key()?, title).await.map_err(drop)?;
        Ok(the_game(&json, title, years))
    }

    /// The cover of a game by its number.
    pub async fn cover_of(&self, game: i64) -> Result<Option<Vec<u8>>, ()> {
        self.cover(&self.key()?, game).await.map_err(drop)
    }

    fn key(&self) -> Result<String, ()> {
        let key = self.state().key.clone();
        if key.is_empty() { Err(()) } else { Ok(key) }
    }

    async fn look(&self, key: &str, title: &str, year: i32) -> Result<Option<Vec<u8>>, Problem> {
        let wanted = comparable(title);
        if wanted.is_empty() {
            return Ok(None);
        }
        let json = self.named(key, title).await?;
        match best_match(&json, &wanted, year) {
            Some(id) => self.cover(key, id).await,
            None => Ok(None),
        }
    }

    /// The games a name brings up.
    async fn named(&self, key: &str, title: &str) -> Result<Value, Problem> {
        let mut url = Url::parse(API).expect("a fixed address");
        url.path_segments_mut()
            .expect("an address with a path")
            .extend(["search", "autocomplete", title]);
        let json = self.ask(url, Some(key), JSON_LIMIT).await?;
        parsed(&json)
    }

    async fn cover(&self, key: &str, id: i64) -> Result<Option<Vec<u8>>, Problem> {
        let mut url = Url::parse(&format!("{API}/grids/game/{id}")).expect("a number in a path");
        url.query_pairs_mut().extend_pairs([
            ("dimensions", "600x900"),
            ("types", "static"),
            ("mimes", "image/png,image/jpeg"),
            ("nsfw", "false"),
            ("humor", "false"),
        ]);
        let json = parsed(&self.ask(url, Some(key), JSON_LIMIT).await?)?;
        for url in best_covers(&json).into_iter().take(MOST_TRIED) {
            let bytes = self.ask(url, None, MAX_INPUT_BYTES as usize).await?;
            let look = bytes.clone();
            let gone = tokio::task::spawn_blocking(move || is_takedown(&look));
            if !gone.await.unwrap_or(false) {
                return Ok(Some(bytes));
            }
        }
        Ok(None)
    }

    /// The key goes to the API only. Nothing there is an empty answer.
    async fn ask(&self, url: Url, key: Option<&str>, limit: usize) -> Result<Vec<u8>, Problem> {
        let headers = key.map(|k| ("Authorization", format!("Bearer {k}")));
        let headers = headers.into_iter().collect();
        match ask(&*self.network, url, headers, limit, PATIENCE).await {
            Ok((200, body)) => Ok(body),
            Ok((404, _)) => Ok(b"{}".to_vec()),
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
    fn a_game_known_only_by_its_name() {
        let day = |year: i64| (year - 1970) * 31_557_600 / 86_400 * 86_400;
        let found = json!({ "data": [
            { "id": 1, "name": "Star Quest: The Dark Moon", "release_date": day(1999) },
            { "id": 2, "name": "Star Quest II", "release_date": day(2001) },
            { "id": 3, "name": "Star Quest", "release_date": day(1998) },
            { "id": 4, "name": "Star Quest", "release_date": day(2018) },
            { "id": 5, "name": "Moon Racer 3: Lap One", "release_date": day(2005) },
            { "id": 6, "name": "Tom Clancy's Night Watch", "release_date": day(2005) },
            { "id": 7, "name": "Night Watch: Red Sun" },
            { "id": 8, "name": "Day Watch: Red Sun" },
            { "id": 12, "name": "Moon Racer 4: Lap Two Remake", "release_date": day(2024) },
            { "id": 9, "name": "Ember", "release_date": day(2016) + 4_321 },
            { "id": 10, "name": "Ember", "release_date": day(2007) },
            { "id": 11, "name": "Moon Racer Future: The Long Way" },
        ]});
        for (title, years, id) in [
            ("star quest 2", None, Some(2)),
            ("Star Quest", Some((1996, 2002)), Some(3)),
            // The first of that name.
            ("Star Quest", None, Some(3)),
            ("Ember", Some((1983, 1996)), None),
            ("Star Quest: The Darc Moon", Some((2010, 2012)), None),
            ("Star Quest", Some((2017, 2040)), Some(4)),
            ("The Dark Moon", None, Some(1)),
            ("Moon Racer 3", None, Some(5)),
            ("Night Watch", None, Some(6)),
            // Of two games, so of neither.
            ("Red Sun", None, None),
            // A part of the series is not the whole of it, and the reverse.
            ("Moon Racer", None, None),
            ("Star Quest III", None, None),
            ("The Star Quest V", None, None),
            ("Moon Racer 4", None, None),
            ("Moon Racer: The Long Way", None, Some(11)),
            // A slip of the pen.
            ("Star Quest: The Darc Moon", None, Some(1)),
            // Not the small new one of that name.
            ("Ember", None, Some(10)),
            ("Ember", Some((1990, 2000)), None),
        ] {
            assert_eq!(the_game(&found, title, years), id, "{title} {years:?}");
        }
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
        let pick =
            |entries: Vec<Value>| best_covers(&json!({ "data": entries })).into_iter().next();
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

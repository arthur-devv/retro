//! Fetches what the library lacks: covers, backgrounds and logos. `lookup`
//! recognises the games and has art that needs no key; with your own key
//! SteamGridDB is asked as well. Each game at most once: what was found is kept
//! beside your own covers, and what was not is left alone for a while.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Datelike, Utc};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::task::{AbortHandle, JoinSet, spawn_blocking};
use tokio::time::sleep;
use ts_rs::TS;
use url::Url;

use crate::artwork::MAX_INPUT_BYTES;
use crate::covers::{Covers, is_takedown};
use crate::library::Game;
use crate::lookup::{Lookup, NoAnswer, RETRY_AFTER, Thumbnail};
use crate::network::{Network, ask};
use crate::projects::naming::{Name, Years, alike};
use crate::state_file;
use crate::titles::folded;

const API: &str = "https://www.steamgriddb.com/api/v2";
const JSON_LIMIT: usize = 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(20);
/// Between games, to be a polite guest.
const PAUSE: Duration = Duration::from_millis(150);
/// Games whose art is fetched at the same time.
const AT_ONCE: usize = 4;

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
    /// Whether you let it ask the services that need no key.
    free: AtomicBool,
    covers: Arc<Covers>,
    lookup: Arc<Lookup>,
    network: Arc<dyn Network>,
    tell: Box<dyn Fn(Portraits) + Send + Sync>,
    /// A game got other art.
    found: Box<dyn Fn(&str) + Send + Sync>,
    /// More is known about the games.
    described: Box<dyn Fn() + Send + Sync>,
    state: Mutex<State>,
}

enum Problem {
    /// Trying other games makes no sense.
    Refused(&'static str),
    Unreachable,
}

impl From<NoAnswer> for Problem {
    fn from(NoAnswer: NoAnswer) -> Self {
        Self::Unreachable
    }
}

/// What one search found, and what stands in its way.
#[derive(Default)]
struct Tally {
    covers: AtomicU32,
    heroes: AtomicU32,
    logos: AtomicU32,
    /// Why SteamGridDB is not asked any more.
    refused: Mutex<Option<&'static str>>,
}

impl Tally {
    fn refused(&self) -> Option<&'static str> {
        *self.refused.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn says(&self) -> String {
        let of = |count: &AtomicU32, one: &str| match count.load(Relaxed) {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {one}s")),
        };
        let found: Vec<_> = [
            of(&self.covers, "cover"),
            of(&self.heroes, "background"),
            of(&self.logos, "logo"),
        ]
        .into_iter()
        .flatten()
        .collect();
        match &found[..] {
            [] => "Your artwork is up to date.".into(),
            [all] => format!("Found {all}."),
            [most @ .., last] => format!("Found {} and {last}.", most.join(", ")),
        }
    }
}

/// What a game still lacks.
#[derive(Clone, Copy, PartialEq)]
struct Wanted {
    cover: bool,
    hero: bool,
    /// Only for a game without a background.
    scene: bool,
    logo: bool,
}

impl Wanted {
    fn any(self) -> bool {
        self.cover || self.hero || self.logo
    }
}

/// Puts one kind of art where it belongs.
type Write = fn(&Covers, &str, &[u8]) -> bool;

/// A kind of art, as SteamGridDB calls it.
struct Kind {
    path: &'static str,
    dimensions: &'static str,
    mimes: &'static str,
}
const COVERS: Kind = Kind {
    path: "grids",
    dimensions: "600x900",
    mimes: "image/png,image/jpeg",
};
const HEROES: Kind = Kind {
    path: "heroes",
    dimensions: "1920x620,3840x1240",
    mimes: "image/png,image/jpeg",
};
const LOGOS: Kind = Kind {
    path: "logos",
    dimensions: "",
    mimes: "image/png",
};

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
        lookup: Arc<Lookup>,
        network: Arc<dyn Network>,
        tell: Box<dyn Fn(Portraits) + Send + Sync>,
        found: Box<dyn Fn(&str) + Send + Sync>,
        described: Box<dyn Fn() + Send + Sync>,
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
            free: AtomicBool::new(true),
            covers,
            lookup,
            network,
            tell,
            found,
            described,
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
        if state.shown.busy {
            return;
        }
        state.run += 1;
        state.shown.busy = true;
        state.shown.progress = 0.0;
        state.shown.status = "Checking your artwork…".into();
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
    async fn search(self: &Arc<Self>, run: u64, key: String, mut games: Vec<Game>) -> String {
        let count = games.len().max(1);
        let shelves = Lookup::shelves(std::mem::take(&mut games));
        // One console ahead, so that a slow service holds up no art.
        let (sender, mut ready) = mpsc::channel::<Vec<Game>>(2);
        let finder = self.clone();
        let mut reading = JoinSet::new();
        reading.spawn(async move {
            let mut failures = 0;
            let mut complete = true;
            for mut shelf in shelves {
                // Offline, or asked too often: what is known has to do.
                if failures < 3 {
                    match finder.lookup.recognise(&shelf).await {
                        Ok(news) => {
                            failures = 0;
                            if news {
                                finder.save().await;
                                (finder.described)();
                            }
                        }
                        Err(NoAnswer) => {
                            failures += 1;
                            complete = false;
                            log::warn!("not all is known of {}", shelf[0].console);
                        }
                    }
                } else {
                    complete = false;
                }
                // The year decides between games of one name.
                finder.lookup.describe(&mut shelf);
                if sender.send(shelf).await.is_err() {
                    break;
                }
            }
            complete
        });

        let tally = Arc::new(Tally::default());
        let mut failures = 0;
        let mut done = 0;
        let mut running = JoinSet::new();
        while let Some(shelf) = ready.recv().await {
            let mut games = shelf.into_iter();
            loop {
                while running.len() < AT_ONCE
                    && let Some(game) = games.next()
                {
                    let (finder, tally, key) = (self.clone(), tally.clone(), key.clone());
                    done += 1;
                    let progress = f64::from(done) / count as f64;
                    running.spawn(async move {
                        let (wanted, game) = finder.wanted(game, !key.is_empty()).await?;
                        finder.change(run, |shown| {
                            shown.progress = shown.progress.max(progress);
                            shown.status = format!("Looking for {}", game.title);
                        });
                        let done = finder.complete(&game, wanted, &key, &tally).await;
                        sleep(PAUSE).await;
                        Some(done)
                    });
                }
                let Some(done) = running.join_next().await else {
                    break;
                };
                match done {
                    Ok(Some(true)) => failures = 0,
                    // This game is tried again next time.
                    Ok(Some(false)) => failures += 1,
                    _ => {}
                }
                if failures >= 2 * AT_ONCE {
                    running.shutdown().await;
                    reading.shutdown().await;
                    self.finish().await;
                    return "The artwork services could not be reached. Try again later.".into();
                }
            }
            self.save().await;
        }
        let all_known = matches!(reading.join_next().await, Some(Ok(true)));
        self.finish().await;
        let says = tally.says();
        match tally.refused() {
            Some(why) => format!("{says} {why}"),
            None if !all_known => format!("{says} Some games could not be looked up yet."),
            None => says,
        }
    }

    async fn finish(&self) {
        self.lookup.forget_lists().await;
        self.save().await;
    }

    async fn save(&self) {
        let lookup = self.lookup.clone();
        let _ = spawn_blocking(move || lookup.save()).await;
    }

    /// What this game lacks, or nothing when it has it all or was looked for
    /// lately.
    async fn wanted(self: &Arc<Self>, game: Game, keyed: bool) -> Option<(Wanted, Game)> {
        let finder = self.clone();
        let looked = spawn_blocking(move || {
            let facts = finder.lookup.facts(&game).unwrap_or_default();
            let recent = Utc::now().timestamp() - facts.art < RETRY_AFTER;
            // With a key there is more to find than before.
            if recent && (facts.keyed || !keyed) {
                return None;
            }
            let wanted = Wanted {
                cover: finder.covers.needs_portrait(&game),
                hero: finder.covers.hero(&game.id).is_none(),
                scene: finder.covers.hero(&game.id).is_none()
                    && finder.covers.scene(&game.id).is_none(),
                logo: finder.covers.logo(&game).is_none(),
            };
            wanted.any().then_some((wanted, game))
        });
        looked.await.ok().flatten()
    }

    /// Get a game what it lacks. False when a service did not answer.
    async fn complete(
        self: &Arc<Self>,
        game: &Game,
        wanted: Wanted,
        key: &str,
        tally: &Tally,
    ) -> bool {
        let mut left = wanted;
        let mut answered = self.without_key(game, &mut left).await;
        if left.any() && !key.is_empty() && tally.refused().is_none() {
            match self.with_key(key, game, &mut left).await {
                Ok(()) => {}
                Err(Problem::Refused(why)) => {
                    *tally.refused.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
                    answered = false;
                }
                Err(Problem::Unreachable) => answered = false,
            }
        }
        if left.hero && left.scene {
            match self.lookup.thumbnail(game, Thumbnail::Scene).await {
                Ok(Some(bytes)) => left.scene = !self.keep(game, bytes, Covers::write_scene).await,
                Ok(None) => {}
                Err(NoAnswer) => answered = false,
            }
        }
        // A cover of any shape is better than none.
        if left.cover && self.covers.poster_file(game).is_none() {
            match self.any_cover(game).await {
                Ok(found) => left.cover = !found,
                Err(NoAnswer) => answered = false,
            }
        }
        for (count, before, after) in [
            (&tally.covers, wanted.cover, left.cover),
            (
                &tally.heroes,
                wanted.hero && wanted.scene,
                left.hero && left.scene,
            ),
            (&tally.logos, wanted.logo, left.logo),
        ] {
            count.fetch_add(u32::from(before && !after), Relaxed);
        }
        if answered {
            self.lookup
                .looked(game, !key.is_empty() && tally.refused().is_none());
        }
        // A key that was refused is not the fault of this game.
        answered || tally.refused().is_some()
    }

    /// The scan of its box first, as that is the one you have.
    async fn without_key(self: &Arc<Self>, game: &Game, left: &mut Wanted) -> bool {
        let mut answered = true;
        for (kind, wanted, write) in [
            (
                Thumbnail::Box,
                &mut left.cover,
                Covers::write_portrait as Write,
            ),
            (Thumbnail::Logo, &mut left.logo, Covers::write_logo),
        ] {
            if !*wanted {
                continue;
            }
            match self.lookup.thumbnail(game, kind).await {
                Ok(Some(bytes)) => *wanted = !self.keep(game, bytes, write).await,
                Ok(None) => {}
                Err(NoAnswer) => answered = false,
            }
        }
        let facts = self.lookup.facts(game).unwrap_or_default();
        // The one that was sold first comes first.
        for app in facts.steam.into_iter().take(2) {
            if !left.any() {
                break;
            }
            let Ok(art) = self.lookup.steam_art(app).await else {
                answered = false;
                continue;
            };
            for (url, wanted, write) in [
                (art.cover, &mut left.cover, Covers::write_portrait as Write),
                (art.hero, &mut left.hero, Covers::write_hero),
                (art.logo, &mut left.logo, Covers::write_logo),
            ] {
                let Some(url) = url.filter(|_| *wanted) else {
                    continue;
                };
                match self.lookup.picture(url).await {
                    Ok(Some(bytes)) => *wanted = !self.keep(game, bytes, write).await,
                    Ok(None) => {}
                    Err(NoAnswer) => answered = false,
                }
            }
        }
        answered
    }

    async fn any_cover(self: &Arc<Self>, game: &Game) -> Result<bool, NoAnswer> {
        if let Some(bytes) = self.lookup.thumbnail(game, Thumbnail::Box).await?
            && self.keep(game, bytes, Covers::write_box).await
        {
            return Ok(true);
        }
        let facts = self.lookup.facts(game).unwrap_or_default();
        match self.lookup.page_image(&facts).await? {
            Some(bytes) => Ok(self.keep(game, bytes, Covers::write_box).await),
            None => Ok(false),
        }
    }

    async fn with_key(
        self: &Arc<Self>,
        key: &str,
        game: &Game,
        left: &mut Wanted,
    ) -> Result<(), Problem> {
        let title = crate::lookup::title(game);
        let wanted = comparable(title);
        if wanted.is_empty() {
            return Ok(());
        }
        let json = self.named(key, title).await?;
        let id = best_match(&json, &wanted, game.release_year);
        if let Some(id) = id {
            for (kind, wanted, write) in [
                (&COVERS, &mut left.cover, Covers::write_portrait as Write),
                (&HEROES, &mut left.hero, Covers::write_hero),
                (&LOGOS, &mut left.logo, Covers::write_logo),
            ] {
                if *wanted && let Some(bytes) = self.art(key, id, kind).await? {
                    *wanted = !self.keep(game, bytes, write).await;
                }
            }
        }
        if left.cover {
            // The Qt application asks no more for a while either.
            let (path, id) = (self.misses_path.clone(), game.id.clone());
            let now = Utc::now().timestamp();
            let saved = spawn_blocking(move || {
                state_file::update(&path, |values| {
                    values.insert(id, now.into());
                })
            });
            if let Ok(Err(e)) = saved.await {
                log::warn!("portraits.json: {e}");
            }
        }
        Ok(())
    }

    /// Whether it could be used.
    async fn keep(self: &Arc<Self>, game: &Game, bytes: Vec<u8>, write: Write) -> bool {
        let (finder, id) = (self.clone(), game.id.clone());
        // Told from here, so that stopping cannot come between the two.
        let kept = spawn_blocking(move || {
            let kept = write(&finder.covers, &id, &bytes);
            if kept {
                (finder.found)(&id);
            }
            kept
        });
        kept.await.unwrap_or(false)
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
        self.art(&self.key()?, game, &COVERS).await.map_err(drop)
    }

    pub fn is_free(&self) -> bool {
        self.free.load(Relaxed)
    }

    pub fn set_free(&self, free: bool) {
        self.free.store(free, Relaxed);
    }

    /// The same without a key: a game is known by its console and title.
    pub async fn original(&self, names: &[Name]) -> Result<Option<(String, String)>, ()> {
        self.lookup.original(names).await.map_err(drop)
    }

    pub async fn box_of(&self, original: &(String, String)) -> Result<Option<Vec<u8>>, ()> {
        self.lookup.cover_of(original).await.map_err(drop)
    }

    fn key(&self) -> Result<String, ()> {
        let key = self.state().key.clone();
        if key.is_empty() { Err(()) } else { Ok(key) }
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

    async fn art(&self, key: &str, id: i64, kind: &Kind) -> Result<Option<Vec<u8>>, Problem> {
        let address = format!("{API}/{}/game/{id}", kind.path);
        let mut url = Url::parse(&address).expect("a number in a path");
        if !kind.dimensions.is_empty() {
            url.query_pairs_mut()
                .append_pair("dimensions", kind.dimensions);
        }
        url.query_pairs_mut().extend_pairs([
            ("types", "static"),
            ("mimes", kind.mimes),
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

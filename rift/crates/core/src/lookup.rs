//! Recognises games and finds what belongs to them, without a key.
//!
//! Wikidata says which game it is, by its name and console, Wikipedia describes
//! it, and libretro and Steam have the art. The lists of names are fetched for
//! a whole console, so neither Wikidata nor libretro is sent your file names.
//! What is not certain is no match: nothing is better than another game.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::task::spawn_blocking;
use tokio::time::sleep;
use url::Url;

use crate::artwork::MAX_INPUT_BYTES;
use crate::library::{Game, OWN_CONSOLE};
use crate::network::{Network, ask};
use crate::projects::naming::alike;
use crate::state_file::{self, write_atomic};
use crate::titles;

const WIKIDATA: &str = "https://www.wikidata.org/w/api.php";
const SPARQL: &str = "https://query.wikidata.org/sparql";
const WIKIPEDIA: &str = "https://en.wikipedia.org/w/api.php";
const LIBRETRO: &str = "https://thumbnails.libretro.com";
const STEAM_SEARCH: &str = "https://store.steampowered.com/api/storesearch/";
const STEAM_ITEMS: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/";
const STEAM_ART: &str = "https://shared.steamstatic.com/store_item_assets/";

/// The names of a large console take Wikidata up to a minute.
const PATIENCE: Duration = Duration::from_secs(70);
const LIST_LIMIT: usize = 24 * 1024 * 1024;
/// Between requests to one service, to be a polite guest.
const PAUSE: Duration = Duration::from_millis(250);
/// How long to wait when a service is busy, each time it says so.
const BUSY: [u64; 3] = [5, 20, 60];
/// Lists are fetched again, and games without a match tried again, after this.
pub const RETRY_AFTER: i64 = 30 * 24 * 60 * 60;

/// Rift's name of a console, Wikidata's, and libretro's.
const CONSOLES: [(&str, &str, &str); 22] = [
    ("nes", "Q172742", "Nintendo - Nintendo Entertainment System"),
    (
        "snes",
        "Q183259",
        "Nintendo - Super Nintendo Entertainment System",
    ),
    ("n64", "Q184839", "Nintendo - Nintendo 64"),
    ("gamecube", "Q182172", "Nintendo - GameCube"),
    ("wii", "Q8079", "Nintendo - Wii"),
    ("wiiu", "Q56942", "Nintendo - Wii U"),
    ("switch", "Q19610114", ""),
    ("gb", "Q186437", "Nintendo - Game Boy"),
    ("gbc", "Q203992", "Nintendo - Game Boy Color"),
    ("gba", "Q188642", "Nintendo - Game Boy Advance"),
    ("nds", "Q170323", "Nintendo - Nintendo DS"),
    ("n3ds", "Q203597", "Nintendo - Nintendo 3DS"),
    ("ps1", "Q10677", "Sony - PlayStation"),
    ("ps2", "Q10680", "Sony - PlayStation 2"),
    ("ps3", "Q10683", "Sony - PlayStation 3"),
    ("ps4", "Q5014725", "Sony - PlayStation 4"),
    ("psp", "Q170325", "Sony - PlayStation Portable"),
    ("psvita", "Q188808", "Sony - PlayStation Vita"),
    ("xbox", "Q132020", "Microsoft - Xbox"),
    ("xbox360", "Q48263", "Microsoft - Xbox 360"),
    ("megadrive", "Q10676", "Sega - Mega Drive - Genesis"),
    ("arcade", "Q192851", "MAME"),
];

fn console(id: &str) -> Option<(&'static str, &'static str)> {
    let found = CONSOLES.iter().find(|(own, ..)| *own == id);
    found.map(|(_, platform, system)| (*platform, *system))
}

/// What was found about a game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Facts {
    /// Which title this is about. A renamed game is looked for again.
    pub title: String,
    /// When it was looked for, in seconds since 1970.
    pub checked: i64,
    /// Whether it was recognised.
    pub known: bool,
    /// When its art was looked for.
    pub art: i64,
    /// Whether SteamGridDB was asked too.
    pub keyed: bool,
    pub release: String,
    pub year: i32,
    pub developer: String,
    pub publisher: String,
    pub genre: String,
    pub description: String,
    /// The number of its page on Wikipedia, or 0.
    pub page: u64,
    /// The picture on that page.
    pub image: String,
    pub steam: Vec<u32>,
}

/// A service did not answer. What was asked is not known to be missing.
#[derive(Debug)]
pub struct NoAnswer;

/// Names as they are compared, and what has them.
type Names = HashMap<String, Vec<String>>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Thumbnail {
    Box,
    Logo,
}

pub struct Lookup {
    path: PathBuf,
    cache: PathBuf,
    network: Arc<dyn Network>,
    facts: Mutex<HashMap<String, Facts>>,
    /// Changed since they were last written.
    unsaved: Mutex<HashSet<String>>,
    thumbnails: tokio::sync::Mutex<HashMap<(String, Thumbnail), Arc<Names>>>,
}

impl Lookup {
    /// What was found is kept in `path`, lists of names in the folder `cache`.
    pub fn new(path: PathBuf, cache: PathBuf, network: Arc<dyn Network>) -> Arc<Self> {
        let saved = state_file::read(&path).unwrap_or_else(|e| {
            log::warn!("{}: {e}", path.display());
            Default::default()
        });
        let facts = saved.into_iter();
        let facts = facts.filter_map(|(id, f)| Some((id, serde_json::from_value(f).ok()?)));
        Arc::new(Self {
            facts: Mutex::new(facts.collect()),
            path,
            cache,
            network,
            unsaved: Mutex::default(),
            thumbnails: Default::default(),
        })
    }

    fn all(&self) -> MutexGuard<'_, HashMap<String, Facts>> {
        self.facts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn facts(&self, game: &Game) -> Option<Facts> {
        let facts = self.all().get(&game.id).cloned();
        facts.filter(|f| f.title == game.title)
    }

    /// Fill in what the library does not say itself.
    pub fn describe(&self, games: &mut [Game]) {
        let all = self.all();
        for game in games {
            let Some(facts) = all.get(&game.id).filter(|f| f.title == game.title) else {
                continue;
            };
            let fill = |own: &mut String, found: &String| {
                if own.is_empty() {
                    own.clone_from(found);
                }
            };
            if game.release_year == 0 {
                game.release_year = facts.year;
                fill(&mut game.release, &facts.release);
            }
            fill(&mut game.developer, &facts.developer);
            fill(&mut game.publisher, &facts.publisher);
            fill(&mut game.genre, &facts.genre);
            if game.summary.is_empty() && game.description.is_empty() {
                game.description.clone_from(&facts.description);
                game.page = facts.page;
            }
        }
    }

    fn change(&self, game: &Game, edit: impl FnOnce(&mut Facts)) {
        let mut all = self.all();
        let facts = all.entry(game.id.clone()).or_default();
        if facts.title != game.title {
            *facts = Facts {
                title: game.title.clone(),
                ..Default::default()
            };
        }
        edit(facts);
        let mut unsaved = self.unsaved.lock().unwrap_or_else(PoisonError::into_inner);
        unsaved.insert(game.id.clone());
    }

    /// Its art was looked for everywhere.
    pub fn looked(&self, game: &Game, keyed: bool) {
        self.change(game, |f| {
            f.art = Utc::now().timestamp();
            f.keyed = keyed;
        });
    }

    /// Write down what is new. Blocks for a moment.
    pub fn save(&self) {
        let ids = std::mem::take(&mut *self.unsaved.lock().unwrap_or_else(PoisonError::into_inner));
        if ids.is_empty() {
            return;
        }
        let changed: Vec<_> = {
            let all = self.all();
            let facts = ids.into_iter().filter_map(|id| {
                let facts = serde_json::to_value(all.get(&id)?).ok()?;
                Some((id, facts))
            });
            facts.collect()
        };
        if let Err(e) = state_file::update(&self.path, |saved| saved.extend(changed)) {
            log::warn!("{}: {e}", self.path.display());
        }
    }

    // ── which game it is ─────────────────────────────────────────────

    /// Find out about the games that were not looked for lately. `step` hears
    /// how far it is, and that something is new. False when a service did not
    /// answer, and some have to wait for the next time.
    pub async fn recognise(self: &Arc<Self>, games: &[Game], step: impl Fn(f64, bool)) -> bool {
        let now = Utc::now().timestamp();
        let mut shelves: HashMap<&str, Vec<&Game>> = HashMap::new();
        for game in games {
            let done = self.facts(game);
            let done = done.is_some_and(|f| f.known || now - f.checked < RETRY_AFTER);
            let can = console(&game.console).is_some() || game.console == OWN_CONSOLE;
            if !done && can && !alike(&game.title).is_empty() {
                shelves.entry(&game.console).or_default().push(game);
            }
        }
        let count = shelves.len();
        let (mut failures, mut missed) = (0, false);
        for (at, (id, shelf)) in shelves.into_iter().enumerate() {
            step(at as f64 / count as f64, false);
            let found = match console(id) {
                Some((platform, _)) => self.by_console(platform, &shelf).await,
                None => self.by_steam(&shelf).await,
            };
            let known = match found {
                Ok(found) => self.learn(&shelf, found).await,
                Err(NoAnswer) => Err(NoAnswer),
            };
            if known.is_err() {
                log::warn!("the games of {id} were not looked up");
                failures += 1;
                // Offline, or asked too often.
                missed = true;
                if failures >= 3 {
                    return false;
                }
                continue;
            }
            failures = 0;
            let lookup = self.clone();
            let _ = spawn_blocking(move || lookup.save()).await;
            step((at + 1) as f64 / count as f64, true);
        }
        !missed
    }

    /// What may be each game: entities of Wikidata by their number.
    async fn by_console(&self, platform: &str, shelf: &[&Game]) -> Result<Vec<Found>, NoAnswer> {
        let query = format!(
            "SELECT ?k ?g ?l WHERE {{ ?g wdt:P400 wd:{platform} . \
             {{ ?g rdfs:label ?l BIND(1 AS ?k) }} UNION {{ ?g skos:altLabel ?l BIND(0 AS ?k) }} \
             FILTER(LANG(?l) IN (\"en\",\"mul\")) }}"
        );
        let csv = self.list(platform, || self.sparql(&query)).await?;
        let wanted: HashSet<_> = shelf.iter().flat_map(|g| called(&g.title)).collect();
        let (names, others) = spawn_blocking(move || {
            let (mut names, mut others) = (Names::new(), Names::new());
            for (own, entity, name) in csv.lines().skip(1).filter_map(row) {
                let name = alike(&name);
                if !wanted.contains(&name) {
                    continue;
                }
                let names = if own { &mut names } else { &mut others };
                let found = names.entry(name).or_default();
                if !found.contains(&entity) {
                    found.push(entity);
                }
            }
            (names, others)
        })
        .await
        .map_err(|_| NoAnswer)?;
        let candidates = shelf.iter().map(|game| {
            let titles = called(&game.title);
            let found = titles
                .iter()
                .find_map(|title| names.get(title).or_else(|| others.get(title)));
            Found {
                entities: found.cloned().unwrap_or_default(),
                platform: platform.to_owned(),
                steam: vec![],
            }
        });
        Ok(candidates.collect())
    }

    /// Games for the PC are the ones Steam sells by that very name.
    async fn by_steam(&self, shelf: &[&Game]) -> Result<Vec<Found>, NoAnswer> {
        let mut found = Vec::new();
        for game in shelf {
            let query = [("term", &*game.title), ("cc", "us"), ("l", "en")];
            let json = self.json(STEAM_SEARCH, &query).await?;
            let title = alike(&game.title);
            let items = json["items"].as_array().into_iter().flatten();
            let same = items
                .filter(|i| i["type"] == "app")
                .find(|i| alike(i["name"].as_str().unwrap_or_default()) == title);
            let id = same.and_then(|i| u32::try_from(i["id"].as_u64()?).ok());
            found.push(Found {
                platform: "Q1406".into(),
                steam: id.into_iter().collect(),
                ..Default::default()
            });
            sleep(PAUSE).await;
        }
        let ids: Vec<_> = found
            .iter()
            .flat_map(|f| &f.steam)
            .map(|id| format!("\"{id}\""))
            .collect();
        if !ids.is_empty() {
            let query = format!(
                "SELECT ?k ?g ?s WHERE {{ VALUES ?s {{ {} }} ?g wdt:P1733 ?s BIND(1 AS ?k) }}",
                ids.join(" ")
            );
            let csv = self.sparql(&query).await?;
            for (_, entity, id) in csv.lines().skip(1).filter_map(row) {
                let game = found
                    .iter_mut()
                    .find(|f| f.steam.iter().any(|s| s.to_string() == id));
                if let Some(game) = game {
                    game.entities.push(entity);
                }
            }
        }
        Ok(found)
    }

    /// Read about what was found, and keep it.
    async fn learn(&self, shelf: &[&Game], found: Vec<Found>) -> Result<(), NoAnswer> {
        let ids: BTreeSet<_> = found.iter().flat_map(|f| f.entities.clone()).collect();
        let entities = self.entities(ids, "claims|sitelinks").await?;
        let chosen: Vec<_> = shelf
            .iter()
            .zip(&found)
            .map(|(game, found)| {
                let all = found.entities.iter();
                let candidates: Vec<_> = all
                    .filter_map(|id| entities.get_key_value(id))
                    .filter(|(_, entity)| !is_series(entity))
                    .collect();
                the_one(&candidates, &found.platform, game.release_year).map(|(_, e)| e)
            })
            .collect();

        let mut names = BTreeSet::new();
        let mut pages = BTreeSet::new();
        for entity in chosen.iter().flatten() {
            for property in ["P178", "P123", "P136"] {
                names.extend(first(entity, property));
            }
            pages.extend(page(entity));
        }
        let names = self.entities(names, "labels").await?;
        let pages = self.pages(pages).await?;

        let now = Utc::now().timestamp();
        for ((game, found), entity) in shelf.iter().zip(found).zip(chosen) {
            let name = |property: &str| {
                let labels = &names.get(&first(entity?, property)?)?["labels"];
                let label = [&labels["en"], &labels["mul"]];
                let label = label.iter().find_map(|l| l["value"].as_str())?;
                Some(label.to_owned())
            };
            let (year, release) = entity
                .and_then(|e| released(e, &found.platform))
                .unwrap_or_default();
            let about = entity.and_then(page).and_then(|p| pages.get(&p));
            let about = about.cloned().unwrap_or_default();
            let mut steam = found.steam;
            for id in entity.into_iter().flat_map(|e| values(e, "P1733")) {
                let id = id.as_str().and_then(|id| id.parse().ok());
                steam.extend(id.filter(|id| !steam.contains(id)));
            }
            self.change(game, |facts| {
                // With other facts, other art may be found.
                *facts = Facts {
                    title: game.title.clone(),
                    checked: now,
                    known: entity.is_some() || !steam.is_empty(),
                    release,
                    year,
                    developer: name("P178").unwrap_or_default(),
                    publisher: name("P123").unwrap_or_default(),
                    genre: name("P136").map(|g| genre(&g)).unwrap_or_default(),
                    description: about.text,
                    page: about.number,
                    image: about.image,
                    steam,
                    ..Default::default()
                };
            });
        }
        Ok(())
    }

    async fn entities(
        &self,
        ids: BTreeSet<String>,
        props: &str,
    ) -> Result<HashMap<String, Value>, NoAnswer> {
        let mut found = HashMap::new();
        for some in ids.into_iter().collect::<Vec<_>>().chunks(50) {
            let query = [
                ("action", "wbgetentities"),
                ("format", "json"),
                ("props", props),
                ("languages", "en|mul"),
                ("sitefilter", "enwiki"),
                ("ids", &some.join("|")),
            ];
            let mut json = self.json(WIKIDATA, &query).await?;
            let Some(entities) = json["entities"].as_object_mut() else {
                return Err(NoAnswer);
            };
            found.extend(std::mem::take(entities));
            sleep(PAUSE).await;
        }
        Ok(found)
    }

    async fn pages(&self, titles: BTreeSet<String>) -> Result<HashMap<String, Page>, NoAnswer> {
        let mut found = HashMap::new();
        for some in titles.into_iter().collect::<Vec<_>>().chunks(20) {
            let query = [
                ("action", "query"),
                ("format", "json"),
                ("prop", "extracts|pageimages"),
                ("exintro", "1"),
                ("explaintext", "1"),
                ("exlimit", "20"),
                ("piprop", "original"),
                ("pilimit", "20"),
                // Covers are not free, and the page shows them all the same.
                ("pilicense", "any"),
                // "Pokémon Blue" is described on a page for two games.
                ("redirects", "1"),
                ("titles", &some.join("|")),
            ];
            let json = self.json(WIKIPEDIA, &query).await?;
            let Some(pages) = json["query"]["pages"].as_object() else {
                return Err(NoAnswer);
            };
            let mut names: HashMap<&str, Vec<&str>> = HashMap::new();
            for from in json["query"]["redirects"].as_array().into_iter().flatten() {
                if let (Some(from), Some(to)) = (from["from"].as_str(), from["to"].as_str()) {
                    names.entry(to).or_default().push(from);
                }
            }
            for page in pages.values() {
                let title = page["title"].as_str().unwrap_or_default();
                let image = page["original"]["source"].as_str().unwrap_or_default();
                let about = Page {
                    number: page["pageid"].as_u64().unwrap_or_default(),
                    text: opening(page["extract"].as_str().unwrap_or_default()),
                    image: image.to_owned(),
                };
                for name in names.remove(title).into_iter().flatten().chain([title]) {
                    found.insert(name.to_owned(), about.clone());
                }
            }
            sleep(PAUSE).await;
        }
        Ok(found)
    }

    // ── art ──────────────────────────────────────────────────────────

    /// The art libretro has under this name, or the nearest release of it.
    pub async fn thumbnail(
        &self,
        game: &Game,
        kind: Thumbnail,
    ) -> Result<Option<Vec<u8>>, NoAnswer> {
        let Some((_, system)) = console(&game.console).filter(|(_, s)| !s.is_empty()) else {
            return Ok(None);
        };
        let folder = match kind {
            Thumbnail::Box => "Named_Boxarts",
            Thumbnail::Logo => "Named_Logos",
        };
        let names = {
            // Held meanwhile, so that a list is fetched only once.
            let mut lists = self.thumbnails.lock().await;
            let key = (game.console.clone(), kind);
            match lists.get(&key) {
                Some(names) => names.clone(),
                None => {
                    let url = address(LIBRETRO, &[system, folder, ""]);
                    let name = format!("{}-{folder}", game.console);
                    let page = self.list(&name, || self.text(url)).await?;
                    let names = spawn_blocking(move || listed(&page)).await;
                    let names = Arc::new(names.map_err(|_| NoAnswer)?);
                    lists.insert(key, names.clone());
                    names
                }
            }
        };
        let titles = called(&game.title);
        let Some(releases) = titles.iter().find_map(|title| names.get(title)) else {
            return Ok(None);
        };
        let Some(name) = nearest(releases, game) else {
            return Ok(None);
        };
        let url = address(LIBRETRO, &[system, folder, &format!("{name}.png")]);
        self.picture(url).await
    }

    /// The lists are large, and not needed after the search.
    pub async fn forget_lists(&self) {
        self.thumbnails.lock().await.clear();
    }

    /// Where Steam keeps the cover, the background and the logo of a game.
    pub async fn steam_art(&self, app: u32) -> Result<SteamArt, NoAnswer> {
        let input = json!({
            "ids": [{ "appid": app }],
            "context": { "language": "english", "country_code": "US" },
            "data_request": { "include_assets": true },
        });
        let json = self
            .json(STEAM_ITEMS, &[("input_json", &input.to_string())])
            .await?;
        let assets = &json["response"]["store_items"][0]["assets"];
        let format = assets["asset_url_format"].as_str().unwrap_or_default();
        let at = |file: &str| {
            let url = Url::parse(STEAM_ART).ok()?;
            let url = url.join(&format.replace("${FILENAME}", file)).ok()?;
            (!format.is_empty() && url.as_str().starts_with(STEAM_ART)).then_some(url)
        };
        let named = |name: &str| at(assets[name].as_str()?);
        Ok(SteamArt {
            cover: named("library_capsule_2x").or_else(|| named("library_capsule")),
            hero: named("library_hero"),
            // It does not say where that is, but most have it here.
            logo: at("logo.png"),
        })
    }

    /// The cover that Wikipedia shows.
    pub async fn page_image(&self, facts: &Facts) -> Result<Option<Vec<u8>>, NoAnswer> {
        // What is kept there and not with the free pictures is mostly a cover.
        const COVERS: &str = "https://upload.wikimedia.org/wikipedia/en/";
        match Url::parse(&facts.image) {
            Ok(url) if url.as_str().starts_with(COVERS) => self.picture(url).await,
            _ => Ok(None),
        }
    }

    /// A picture, or nothing when there is none.
    pub async fn picture(&self, url: Url) -> Result<Option<Vec<u8>>, NoAnswer> {
        let limit = MAX_INPUT_BYTES as usize;
        match self.patiently(url, vec![], limit).await? {
            (200, bytes) => Ok(Some(bytes)),
            (403 | 404 | 410, _) => Ok(None),
            _ => Err(NoAnswer),
        }
    }

    // ── asking ───────────────────────────────────────────────────────

    /// Ask again when a service is only busy.
    async fn patiently(
        &self,
        url: Url,
        headers: Vec<(&'static str, String)>,
        limit: usize,
    ) -> Result<(u16, Vec<u8>), NoAnswer> {
        let mut waits = BUSY.into_iter();
        loop {
            let ask = ask(
                &*self.network,
                url.clone(),
                headers.clone(),
                limit,
                PATIENCE,
            );
            let (status, bytes) = ask.await.map_err(|e| {
                log::warn!("{}: {e:?}", url.host_str().unwrap_or_default());
                NoAnswer
            })?;
            match waits.next().filter(|_| matches!(status, 429 | 502..=504)) {
                Some(wait) => sleep(Duration::from_secs(wait)).await,
                None => return Ok((status, bytes)),
            }
        }
    }

    async fn sparql(&self, query: &str) -> Result<String, NoAnswer> {
        let mut url = Url::parse(SPARQL).expect("a fixed address");
        url.query_pairs_mut().append_pair("query", query);
        let headers = vec![("Accept", "text/csv".to_owned())];
        let (200, bytes) = self.patiently(url, headers, LIST_LIMIT).await? else {
            return Err(NoAnswer);
        };
        let text = String::from_utf8(bytes).map_err(|_| NoAnswer)?;
        // When it gives up half way, it says so at the end of what it sent.
        let whole = text.starts_with("k,g,") && !text.contains("TimeoutException");
        if whole { Ok(text) } else { Err(NoAnswer) }
    }

    async fn text(&self, url: Url) -> Result<String, NoAnswer> {
        match self.patiently(url, vec![], LIST_LIMIT).await? {
            (200, bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
            (404, _) => Ok(String::new()),
            _ => Err(NoAnswer),
        }
    }

    async fn json(&self, url: &str, query: &[(&str, &str)]) -> Result<Value, NoAnswer> {
        let mut url = Url::parse(url).expect("a fixed address");
        url.query_pairs_mut().extend_pairs(query);
        match self.patiently(url, vec![], LIST_LIMIT).await? {
            (200, bytes) => serde_json::from_slice(&bytes).map_err(|_| NoAnswer),
            _ => Err(NoAnswer),
        }
    }

    /// A list from the cache, or a new one. An old one is better than none.
    async fn list<F>(&self, name: &str, fetch: impl FnOnce() -> F) -> Result<String, NoAnswer>
    where
        F: Future<Output = Result<String, NoAnswer>>,
    {
        let file = self.cache.join(format!("{name}.txt"));
        let (kept, fresh) = kept(&file);
        if fresh && let Some(kept) = kept {
            return Ok(kept);
        }
        let text = match (fetch().await, kept) {
            (Ok(text), _) => text,
            (Err(_), Some(kept)) => return Ok(kept),
            (Err(e), None) => return Err(e),
        };
        let saved = fs::create_dir_all(&self.cache)
            .and_then(|()| write_atomic(&file, text.as_bytes(), 0o644));
        if let Err(e) = saved {
            log::warn!("{}: {e}", file.display());
        }
        Ok(text)
    }
}

#[derive(Default)]
struct Found {
    entities: Vec<String>,
    platform: String,
    steam: Vec<u32>,
}

#[derive(Debug, Clone, Default)]
struct Page {
    number: u64,
    text: String,
    image: String,
}

#[derive(Debug, Default)]
pub struct SteamArt {
    pub cover: Option<Url>,
    pub hero: Option<Url>,
    pub logo: Option<Url>,
}

fn kept(file: &Path) -> (Option<String>, bool) {
    let age = file.metadata().and_then(|m| m.modified()).ok();
    let age = age.and_then(|t| SystemTime::now().duration_since(t).ok());
    let fresh = age.is_some_and(|a| a.as_secs() < RETRY_AFTER as u64);
    let text = state_file::read_limited(file, LIST_LIMIT as u64).ok();
    (text.and_then(|b| String::from_utf8(b).ok()), fresh)
}

fn address(start: &str, parts: &[&str]) -> Url {
    let mut url = Url::parse(start).expect("a fixed address");
    url.path_segments_mut()
        .expect("an address with a path")
        .extend(parts);
    url
}

/// `1,http://www.wikidata.org/entity/Q1,"A name, with a comma"`
fn row(line: &str) -> Option<(bool, String, String)> {
    let mut parts = line.trim_end().splitn(3, ',');
    let own = parts.next()? == "1";
    let entity = parts.next()?.rsplit('/').next()?;
    let name = parts.next()?;
    let quoted = name.strip_prefix('"').and_then(|n| n.strip_suffix('"'));
    let name = quoted.map_or_else(|| name.to_owned(), |n| n.replace("\"\"", "\""));
    let is_entity = entity
        .strip_prefix('Q')?
        .bytes()
        .all(|b| b.is_ascii_digit());
    is_entity.then(|| (own, entity.to_owned(), name))
}

/// The names a game may be listed by, the whole title first: sets may number
/// their files, and give a game both of the names it was sold by.
fn called(title: &str) -> Vec<String> {
    let mut names = vec![alike(title)];
    let numbered = title.split_once(" - ");
    let numbered = numbered.filter(|(n, _)| n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit()));
    names.extend(numbered.map(|(_, rest)| alike(rest)));
    if title.contains(" ~ ") {
        names.extend(title.split(" ~ ").map(alike));
    }
    names.retain(|n| !n.is_empty());
    names
}

// ── reading Wikidata ─────────────────────────────────────────────────

fn claims<'a>(entity: &'a Value, property: &str) -> impl Iterator<Item = &'a Value> {
    let all = entity["claims"][property].as_array().into_iter().flatten();
    all.filter(|c| c["rank"] != "deprecated")
}

fn values<'a>(entity: &'a Value, property: &str) -> impl Iterator<Item = &'a Value> {
    claims(entity, property).map(|c| &c["mainsnak"]["datavalue"]["value"])
}

fn first(entity: &Value, property: &str) -> Option<String> {
    values(entity, property).find_map(|v| Some(v["id"].as_str()?.to_owned()))
}

fn page(entity: &Value) -> Option<String> {
    Some(entity["sitelinks"]["enwiki"]["title"].as_str()?.to_owned())
}

/// "Metroid" is a game, and the series of it has the same name.
fn is_series(entity: &Value) -> bool {
    let is = |kind: &str| values(entity, "P31").any(|v| v["id"] == kind);
    is("Q7058673") && !is("Q7889")
}

/// The first day it came out for this console, or at all.
fn released(entity: &Value, platform: &str) -> Option<(i32, String)> {
    let mut dates: Vec<(bool, i32, String)> = Vec::new();
    for claim in claims(entity, "P577") {
        let value = &claim["mainsnak"]["datavalue"]["value"];
        let Some(time) = value["time"].as_str().and_then(|t| t.strip_prefix('+')) else {
            continue;
        };
        let (Some(day), Some(Ok(year))) = (time.get(..10), time.get(..4).map(str::parse)) else {
            continue;
        };
        let consoles = claim["qualifiers"]["P400"].as_array();
        let here = consoles.into_iter().flatten();
        let here = here
            .into_iter()
            .any(|q| q["datavalue"]["value"]["id"] == platform);
        // 11 is a day, 10 a month and 9 a year.
        let exact = value["precision"].as_i64().unwrap_or_default() >= 11;
        let day = if exact { day } else { "" };
        dates.push((!here, year, day.to_owned()));
    }
    // A year alone says less than a day in it.
    let order =
        |(away, year, day): &(bool, i32, String)| (*away, *year, day.is_empty(), day.clone());
    dates.sort_by_key(order);
    let (_, year, day) = dates.into_iter().next()?;
    Some((year, day))
}

/// Several games may have a name on one console. The one with a page of its
/// own is meant, and of two such only the one of the right year.
fn the_one<'a>(
    candidates: &[(&'a String, &'a Value)],
    platform: &str,
    year: i32,
) -> Option<(&'a String, &'a Value)> {
    if let [one] = candidates {
        return Some(*one);
    }
    let known: Vec<_> = candidates
        .iter()
        .filter(|(_, e)| page(e).is_some())
        .collect();
    if let [one] = known[..] {
        return Some(*one);
    }
    let pool: Vec<_> = if known.is_empty() {
        candidates.iter().collect()
    } else {
        known
    };
    let mut same = pool.into_iter().filter(|(_, e)| {
        let came = released(e, platform);
        year > 0 && came.is_some_and(|(y, _)| (y - year).abs() <= 1)
    });
    match (same.next(), same.next()) {
        (Some(one), None) => Some(*one),
        _ => None,
    }
}

/// "3D platform game" is "3D platform".
fn genre(name: &str) -> String {
    let short = [" video game", " game"]
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(name);
    let mut letters = short.chars();
    letters.next().map_or_else(String::new, |c| {
        c.to_uppercase().chain(letters).collect::<String>()
    })
}

/// The first paragraph, and no more of it than fits a page.
fn opening(text: &str) -> String {
    const MOST: usize = 700;
    let text = text.trim().lines().next().unwrap_or_default().trim();
    // What was in these was not text, such as how a name is pronounced.
    let text = text
        .replace(" ()", "")
        .replace("( ", "(")
        .replace("  ", " ");
    if text.len() <= MOST {
        return text;
    }
    let cut = (0..=MOST)
        .rev()
        .find(|i| text.is_char_boundary(*i))
        .unwrap_or(0);
    let end = text[..cut].rfind(". ").map_or(cut, |i| i + 1);
    text[..end].to_owned()
}

// ── libretro's lists ─────────────────────────────────────────────────

fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The pictures a folder lists, by the title they are of.
fn listed(page: &str) -> Names {
    let mut names = Names::new();
    for link in page.split("href=\"").skip(1) {
        let link = link.split('"').next().unwrap_or_default();
        let Some(name) = link.strip_suffix(".png") else {
            continue;
        };
        let name = decoded(&name.replace("&amp;", "&"));
        let title = alike(&titles::from_file_name(&name).title);
        if !title.is_empty() && !name.contains('/') {
            names.entry(title).or_default().push(name);
        }
    }
    names
}

/// The release with the name of the file, then of its region, then one most
/// people know.
fn nearest<'a>(releases: &'a [String], game: &Game) -> Option<&'a String> {
    let stem = game.file.file_stem().unwrap_or_default().to_string_lossy();
    let file = titles::thumbnail_name(&titles::without_disc(&stem));
    releases.iter().min_by_key(|name| {
        let tags = titles::from_file_name(name).tags;
        let has = |words: &[&str]| tags.iter().any(|t| words.iter().any(|w| t.contains(w)));
        let unfinished = has(&["Beta", "Proto", "Demo", "Sample", "Hack", "Pirate", "Unl"]);
        let same = tags.first().is_some_and(|t| game.tags.contains(t));
        let known = ["USA", "World", "Europe"].iter().position(|r| has(&[r]));
        (
            **name != file,
            unfinished,
            !same,
            known.unwrap_or(3),
            name.len(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(page: &str, dates: &[(&str, i64, &str)]) -> Value {
        let dates: Vec<_> = dates
            .iter()
            .map(|(time, precision, platform)| {
                json!({
                    "mainsnak": { "datavalue": { "value": { "time": time, "precision": precision } } },
                    "qualifiers": { "P400": [{ "datavalue": { "value": { "id": platform } } }] },
                })
            })
            .collect();
        let links = if page.is_empty() {
            json!({})
        } else {
            json!({ "enwiki": { "title": page } })
        };
        json!({ "claims": { "P577": dates }, "sitelinks": links })
    }

    #[test]
    fn reads_the_rows_of_a_list() {
        let row = |line: &str| row(line).map(|(own, id, name)| (own, id, name));
        assert_eq!(
            row("1,http://www.wikidata.org/entity/Q12,\"Say \"\"hi\"\", now\"\r"),
            Some((true, "Q12".into(), "Say \"hi\", now".into()))
        );
        assert_eq!(row("0,http://www.wikidata.org/entity/L12,x"), None);
        assert_eq!(row("nonsense"), None);
    }

    #[test]
    fn a_console_has_a_date_of_its_own() {
        let game = entity(
            "",
            &[
                ("+1997-01-31T00:00:00Z", 11, "Q1"),
                ("+2013-00-00T00:00:00Z", 9, "Q2"),
                ("+2013-07-04T00:00:00Z", 11, "Q2"),
            ],
        );
        assert_eq!(released(&game, "Q2"), Some((2013, "2013-07-04".into())));
        assert_eq!(released(&game, "Q3"), Some((1997, "1997-01-31".into())));
        assert_eq!(released(&Value::Null, "Q3"), None);
    }

    #[test]
    fn two_games_of_one_name_need_a_year() {
        let old = entity("Comet (1993)", &[("+1993-12-10T00:00:00Z", 11, "Q1")]);
        let new = entity("Comet (2016)", &[("+2016-05-13T00:00:00Z", 11, "Q1")]);
        let port = entity("", &[]);
        let ids = ["Q7", "Q8", "Q9"].map(String::from);
        let pick = |of: &[(usize, &Value)], year| {
            let of: Vec<_> = of.iter().map(|(i, e)| (&ids[*i], *e)).collect();
            the_one(&of, "Q1", year).map(|(id, _)| id.clone())
        };
        assert_eq!(pick(&[(0, &old), (1, &new)], 0), None);
        assert_eq!(pick(&[(0, &old), (1, &new)], 2016).as_deref(), Some("Q8"));
        assert_eq!(pick(&[(0, &old), (2, &port)], 0).as_deref(), Some("Q7"));
        assert_eq!(pick(&[(2, &port)], 0).as_deref(), Some("Q9"));
        assert_eq!(pick(&[], 0), None);
    }

    #[test]
    fn takes_the_release_you_have() {
        let page = "<a href=\"../\">..</a><a href=\"Comet%20%26%20Co%20(Japan).png\">x</a>\
                    <a href=\"Comet%20%26%20Co%20(Europe).png\">x</a>\
                    <a href=\"Comet%20%26%20Co%20(USA)%20(Beta).png\">x</a>\
                    <a href=\"Comet &amp; Co (USA).png\">x</a>";
        let names = listed(page);
        let releases = &names[&alike("Comet and Co")];
        let pick = |file: &str, tag: &str| {
            let game = Game {
                file: file.into(),
                tags: vec![tag.into()],
                ..Default::default()
            };
            nearest(releases, &game).unwrap().clone()
        };
        assert_eq!(pick("x.z64", "Japan"), "Comet & Co (Japan)");
        assert_eq!(pick("x.z64", ""), "Comet & Co (USA)");
        assert_eq!(pick("x.z64", "Korea"), "Comet & Co (USA)");
    }

    #[test]
    fn knows_a_game_by_each_of_its_names() {
        assert_eq!(called("1942 - Comet"), ["1942comet", "comet"]);
        assert_eq!(called("Bare Moon ~ Comet")[1..], ["baremoon", "comet"]);
        assert_eq!(called("Comet - Dusk"), ["cometdusk"]);
        let kinds = |ids: &[&str]| {
            let of = |id: &&str| json!({ "mainsnak": { "datavalue": { "value": { "id": id } } } });
            json!({ "claims": { "P31": ids.iter().map(of).collect::<Vec<_>>() } })
        };
        assert!(is_series(&kinds(&["Q7058673"])));
        assert!(!is_series(&kinds(&["Q7058673", "Q7889"])));
        assert!(!is_series(&kinds(&[])));
    }

    #[test]
    fn says_it_briefly() {
        assert_eq!(genre("3D platform game"), "3D platform");
        assert_eq!(genre("action-adventure game"), "Action-adventure");
        assert_eq!(opening("One () two.\nThree."), "One two.");
        let long = opening(&"Ünder a sentence. ".repeat(80));
        assert!(long.len() <= 700 && long.ends_with('.'));
    }
}

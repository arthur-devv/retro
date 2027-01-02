//! Recognises games and finds what belongs to them, without a key.
//!
//! `gamedb` says which game a file is. Wikidata knows more about it, Wikipedia
//! describes it, and libretro and Steam have the art. The lists of names are
//! fetched for a whole console, so nobody is sent your file names.
//! What is not certain is no match: nothing is better than another game.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Read;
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
use crate::gamedb::{self, By, Database, Entry, names_of, nearest};
use crate::library::{Game, OWN_CONSOLE};
use crate::network::{Network, ask_politely};
use crate::projects::naming::{Name, Years, alike};
use crate::state_file::{self, write_atomic};
use crate::titles;

const SPARQL: &str = "https://query.wikidata.org/sparql";
const WIKIPEDIA: &str = "https://en.wikipedia.org/w/api.php";
const DATABASE: &str =
    "https://raw.githubusercontent.com/libretro/libretro-database/master/metadat/";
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
const BUSY: [u64; 4] = [3, 5, 20, 60];
/// Lists are fetched again, and games without a match tried again, after this.
pub const RETRY_AFTER: i64 = 30 * 24 * 60 * 60;
/// Raise it when more can be found, so that everything is looked for again.
const REVISION: u32 = 2;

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

/// Whether a console was sold in the years a project gives.
fn sold(id: &str, years: Years) -> bool {
    let (from, to) = match id {
        "nes" => (1983, 1996),
        "snes" => (1990, 2000),
        "n64" => (1996, 2002),
        "gb" => (1989, 2001),
        "gbc" => (1998, 2003),
        "gba" => (2001, 2008),
        "nds" => (2004, 2014),
        "n3ds" => (2011, 2020),
        "gamecube" => (2001, 2007),
        "wii" => (2006, 2015),
        "wiiu" => (2012, 2018),
        "ps1" => (1994, 2004),
        "ps2" => (2000, 2013),
        "ps3" => (2004, 2015),
        "ps4" => (2013, 2040),
        "psp" => (2004, 2015),
        "psvita" => (2011, 2022),
        "xbox" => (2001, 2008),
        "xbox360" => (2005, 2017),
        "megadrive" => (1988, 1999),
        _ => return false,
    };
    // A project that names its console gives exactly its years.
    years.is_none_or(|(first, last)| {
        let one = last - first <= 4;
        (from, to) == (first, last) || (one && from <= last && first <= to)
    })
}

/// What was found about a game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Facts {
    /// Which title this is about. A renamed game is looked for again.
    pub title: String,
    pub revision: u32,
    /// The name its release has in the databases, or empty.
    pub name: String,
    /// What it is called in other countries.
    pub others: Vec<String>,
    /// What to call it, when its file says something else.
    pub called: String,
    /// When it was looked for, in seconds since 1970.
    pub checked: i64,
    /// Whether it was recognised.
    pub known: bool,
    /// Its number at Wikidata, or empty.
    pub entity: String,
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

/// What its file or its library calls it, or the game it is a version of.
pub fn title(game: &Game) -> &str {
    if let Some((_, title)) = &game.original {
        return title;
    }
    if game.listed.is_empty() {
        &game.title
    } else {
        &game.listed
    }
}

/// Where that game is from.
fn shelf_of(game: &Game) -> &str {
    let original = game.original.as_ref();
    original.map_or(&game.console, |(console, _)| console)
}

impl Facts {
    fn is_about(&self, game: &Game) -> bool {
        self.revision == REVISION && self.title == title(game)
    }
}

impl Facts {
    /// Fill in what the databases say of its release.
    fn take(&mut self, game: &Game, entry: &Entry, by: By) {
        self.name.clone_from(&entry.name);
        self.others.clone_from(&entry.others);
        // They are about this very release, and Wikidata about the first.
        if entry.year > 0 && self.year != entry.year {
            (self.year, self.release) = (entry.year, entry.release.clone());
        }
        for (own, listed) in [
            (&mut self.developer, &entry.developer),
            (&mut self.publisher, &entry.publisher),
            (&mut self.genre, &entry.genre),
        ] {
            if !listed.is_empty() {
                own.clone_from(listed);
            }
        }
        // "dkong" says little, but a name of your own stays.
        let names = names_of(&entry.name);
        let other = !names_of(title(game)).iter().any(|n| names.contains(n));
        if by == By::Content && other {
            self.called = titles::from_file_name(&entry.name).title;
        }
    }
}

/// A release, and how it was recognised.
type Known = (Entry, By);

/// A service did not answer. What was asked is not known to be missing.
#[derive(Debug)]
pub struct NoAnswer;

/// Names as they are compared, and what has them.
type Names = HashMap<String, Vec<String>>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Thumbnail {
    Box,
    Logo,
    /// A picture of the game being played.
    Scene,
}

impl Thumbnail {
    fn folder(self) -> &'static str {
        match self {
            Self::Box => "Named_Boxarts",
            Self::Logo => "Named_Logos",
            Self::Scene => "Named_Snaps",
        }
    }
}

pub struct Lookup {
    path: PathBuf,
    cache: PathBuf,
    network: Arc<dyn Network>,
    facts: Mutex<HashMap<String, Facts>>,
    /// Changed since they were last written.
    unsaved: Mutex<HashSet<String>>,
    thumbnails: tokio::sync::Mutex<HashMap<(String, Thumbnail), Arc<Names>>>,
    /// Of the console that is looked at.
    database: tokio::sync::Mutex<Option<(String, Arc<Database>)>>,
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
            database: Default::default(),
        })
    }

    fn all(&self) -> MutexGuard<'_, HashMap<String, Facts>> {
        self.facts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn facts(&self, game: &Game) -> Option<Facts> {
        let facts = self.all().get(&game.id).cloned();
        facts.filter(|f| f.is_about(game))
    }

    /// Fill in what the library does not say itself.
    pub fn describe(&self, games: &mut [Game]) {
        let all = self.all();
        for game in games {
            let Some(facts) = all.get(&game.id).filter(|f| f.is_about(game)) else {
                continue;
            };
            let fill = |own: &mut String, found: &String| {
                if own.is_empty() {
                    own.clone_from(found);
                }
            };
            if !facts.called.is_empty() && game.from_file && game.listed.is_empty() {
                game.listed = std::mem::replace(&mut game.title, facts.called.clone());
                game.sort_by = titles::sort_title(&game.title);
            }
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
        if !facts.is_about(game) {
            *facts = Facts {
                title: title(game).to_owned(),
                revision: REVISION,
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

    /// The games by console, with those first that have the most.
    pub fn shelves(games: Vec<Game>) -> Vec<Vec<Game>> {
        let mut shelves: HashMap<String, Vec<Game>> = HashMap::new();
        for game in games {
            shelves
                .entry(shelf_of(&game).to_owned())
                .or_default()
                .push(game);
        }
        let mut shelves: Vec<_> = shelves.into_values().collect();
        shelves.sort_by_key(|s| (std::cmp::Reverse(s.len()), shelf_of(&s[0]).to_owned()));
        shelves
    }

    /// Find out about the games of one console that were not looked for
    /// lately. An error says that a service did not answer, and that there may
    /// be more to know the next time.
    pub async fn recognise(self: &Arc<Self>, shelf: &[Game]) -> Result<bool, NoAnswer> {
        let now = Utc::now().timestamp();
        let open = |game: &&Game| {
            let facts = self.facts(game);
            let done = facts.is_some_and(|f| f.known || now - f.checked < RETRY_AFTER);
            !done && !alike(title(game)).is_empty()
        };
        let shelf: Vec<_> = shelf.iter().filter(open).collect();
        let Some(id) = shelf.first().map(|g| shelf_of(g).to_owned()) else {
            return Ok(false);
        };
        let found = match console(&id) {
            Some((platform, _)) => {
                let entries = self.identify(&id, &shelf).await;
                // Kept at once: it is enough for the art of the box.
                if let Ok(entries) = &entries {
                    self.name(&shelf, entries);
                }
                let (entries, missed) = match entries {
                    Ok(entries) => (entries, false),
                    Err(NoAnswer) => (vec![None; shelf.len()], true),
                };
                let found = self.by_console(platform, &shelf, entries).await?;
                self.learn(&shelf, found, !missed).await?;
                if missed { Err(NoAnswer) } else { Ok(()) }
            }
            None if id == OWN_CONSOLE => {
                let found = self.by_steam(&shelf).await?;
                self.learn(&shelf, found, true).await
            }
            None => return Ok(false),
        };
        found.map(|()| true)
    }

    /// The release each file is, by the databases of its console.
    async fn identify(&self, id: &str, shelf: &[&Game]) -> Result<Vec<Option<Known>>, NoAnswer> {
        let all = self.database(id).await?;
        let games: Vec<Game> = shelf.iter().map(|&g| g.clone()).collect();
        let found = spawn_blocking(move || {
            let of = |game: &Game| {
                let (entry, by) = all.identify(game)?;
                Some((entry.clone(), by))
            };
            games.iter().map(of).collect()
        });
        found.await.map_err(|_| NoAnswer)
    }

    /// The games of a console that were ever sold.
    pub async fn database(&self, id: &str) -> Result<Arc<Database>, NoAnswer> {
        // Held meanwhile, so that it is fetched only once.
        let mut open = self.database.lock().await;
        if let Some((of, all)) = &*open
            && of == id
        {
            return Ok(all.clone());
        }
        let codes = gamedb::has_codes(id);
        let mut texts = Vec::new();
        for list in gamedb::lists(id) {
            let url = Url::parse(DATABASE).expect("a fixed address");
            let url = url.join(&format!("{list}.dat")).map_err(|_| NoAnswer)?;
            let name = format!("{id}-{}", list.replace('/', "-"));
            texts.push(self.list(&name, || self.text(url)).await?);
        }
        let all = spawn_blocking(move || Database::read(texts.iter().map(String::as_str), codes));
        let all = Arc::new(all.await.map_err(|_| NoAnswer)?);
        *open = Some((id.to_owned(), all.clone()));
        Ok(all)
    }

    fn name(&self, shelf: &[&Game], entries: &[Option<Known>]) {
        for (game, entry) in shelf.iter().zip(entries) {
            if let Some((entry, by)) = entry {
                self.change(game, |facts| facts.take(game, entry, *by));
            }
        }
    }

    /// What may be each game: entities of Wikidata by their number.
    async fn by_console(
        &self,
        platform: &str,
        shelf: &[&Game],
        entries: Vec<Option<Known>>,
    ) -> Result<Vec<Found>, NoAnswer> {
        let query = format!(
            "SELECT ?k ?g ?l WHERE {{ ?g wdt:P400 wd:{platform} . \
             {{ ?g rdfs:label ?l BIND(1 AS ?k) }} UNION {{ ?g skos:altLabel ?l BIND(0 AS ?k) }} \
             FILTER(LANG(?l) IN (\"en\",\"mul\")) }}"
        );
        let csv = self.list(platform, || self.sparql(&query)).await?;
        let titles: Vec<_> = shelf
            .iter()
            .zip(&entries)
            .map(|(game, entry)| match entry {
                // The file may have the name of another game.
                Some((entry, By::Content)) => names_of(&entry.name),
                Some((entry, By::Name)) => {
                    let mut names = names_of(title(game));
                    names.extend(names_of(&entry.name));
                    names
                }
                None => names_of(title(game)),
            })
            .collect();
        let mut wanted: HashSet<_> = titles.iter().flatten().cloned().collect();
        let abroad = entries.iter().flatten().flat_map(|(e, _)| &e.others);
        wanted.extend(abroad.flat_map(|o| names_of(o)));
        let (names, others) = spawn_blocking(move || {
            let (mut names, mut others) = (Names::new(), Names::new());
            for (kind, entity, name) in csv.lines().skip(1).filter_map(row) {
                let own = match &*kind {
                    "1" => true,
                    "0" => false,
                    _ => continue,
                };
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
        let of = |titles: &[String]| {
            let mut all = titles.iter();
            let found = all.find_map(|t| names.get(t).or_else(|| others.get(t)));
            found.cloned().unwrap_or_default()
        };
        let candidates = titles.iter().zip(entries).map(|(titles, mut entry)| {
            let mut entities = of(titles);
            if let Some((entry, _)) = &mut entry {
                // A name that is known as another game is none of this one.
                entry.others.retain(|other| {
                    let theirs = of(&names_of(other));
                    if entities.is_empty() {
                        entities = theirs;
                        return true;
                    }
                    theirs.is_empty() || theirs.iter().any(|e| entities.contains(e))
                });
            }
            Found {
                entities,
                platform: platform.to_owned(),
                steam: vec![],
                entry,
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
    async fn learn(
        &self,
        shelf: &[&Game],
        found: Vec<Found>,
        complete: bool,
    ) -> Result<(), NoAnswer> {
        let ids: BTreeSet<_> = found.iter().flat_map(|f| f.entities.clone()).collect();
        let entities = self.entities(ids).await?;
        let chosen: Vec<_> = shelf
            .iter()
            .zip(&found)
            .map(|(game, found)| {
                let all = found.entities.iter();
                let candidates: Vec<_> = all
                    .filter_map(|id| entities.get_key_value(id))
                    .filter(|(_, entity)| !entity.is_series())
                    .collect();
                let listed = found.entry.as_ref().map_or(0, |(e, _)| e.year);
                let year = if game.release_year > 0 {
                    game.release_year
                } else {
                    listed
                };
                let one = the_one(&candidates, &found.platform, year);
                one.filter(|(_, e)| e.fits(year))
            })
            .collect();
        let pages = chosen.iter().flatten().map(|(_, e)| e.page.clone());
        let pages = self
            .pages(pages.filter(|p| !p.is_empty()).collect())
            .await?;

        let now = Utc::now().timestamp();
        for ((game, found), chosen) in shelf.iter().zip(found).zip(chosen) {
            let (number, entity) = chosen.unzip();
            let nothing = Entity::default();
            let entity = entity.unwrap_or(&nothing);
            let (year, release) = entity.released(&found.platform).unwrap_or_default();
            let about = pages.get(&entity.page).cloned().unwrap_or_default();
            let mut steam = found.steam.clone();
            steam.extend(entity.steam.iter().filter(|id| !found.steam.contains(id)));
            self.change(game, |facts| {
                let known = number.is_some() || !steam.is_empty() || found.entry.is_some();
                // With other facts, other art may be found.
                *facts = Facts {
                    title: title(game).to_owned(),
                    revision: REVISION,
                    // Otherwise it is asked about again.
                    checked: if complete { now } else { 0 },
                    known: complete && known,
                    entity: number.cloned().unwrap_or_default(),
                    release,
                    year,
                    developer: some(&entity.developers),
                    publisher: some(&entity.publishers),
                    genre: some(&entity.genres),
                    description: about.text,
                    page: about.number,
                    image: about.image,
                    steam,
                    ..Default::default()
                };
                if let Some((entry, by)) = &found.entry {
                    facts.take(game, entry, *by);
                }
            });
        }
        Ok(())
    }

    async fn entities(&self, ids: BTreeSet<String>) -> Result<HashMap<String, Entity>, NoAnswer> {
        let mut found: HashMap<String, Entity> = HashMap::new();
        for some in ids.into_iter().collect::<Vec<_>>().chunks(60) {
            let ids: Vec<_> = some.iter().map(|id| format!("wd:{id}")).collect();
            let named = |property: &str| {
                format!(
                    "{{ ?g wdt:{property} ?x . ?x rdfs:label ?l \
                     FILTER(LANG(?l) IN (\"en\",\"mul\")) BIND(\"{property}\" AS ?k) }} UNION "
                )
            };
            let query = format!(
                "SELECT DISTINCT ?k ?g ?l WHERE {{ VALUES ?g {{ {} }} {}{}{}\
                 {{ ?g p:P577 ?s . ?s psv:P577 [ wikibase:timeValue ?t ; \
                 wikibase:timePrecision ?e ] . MINUS {{ ?s wikibase:rank wikibase:DeprecatedRank }} \
                 OPTIONAL {{ ?s pq:P400 ?c }} \
                 BIND(CONCAT(STR(?t),\" \",STR(?e),\" \",COALESCE(STR(?c),\"\")) AS ?l) \
                 BIND(\"P577\" AS ?k) }} UNION \
                 {{ ?g wdt:P1733 ?l BIND(\"P1733\" AS ?k) }} UNION \
                 {{ ?g wdt:P31 ?l BIND(\"P31\" AS ?k) }} UNION \
                 {{ ?a schema:about ?g ; schema:isPartOf <https://en.wikipedia.org/> ; \
                 schema:name ?l BIND(\"page\" AS ?k) }} }}",
                ids.join(" "),
                named("P178"),
                named("P123"),
                named("P136"),
            );
            let csv = self.sparql(&query).await?;
            for (kind, id, value) in csv.lines().skip(1).filter_map(row) {
                found.entry(id).or_default().learn(&kind, value);
            }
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
        let Some((_, system)) = console(shelf_of(game)).filter(|(_, s)| !s.is_empty()) else {
            return Ok(None);
        };
        let names = self.thumbnails(shelf_of(game), system, kind).await?;
        let Some(name) = pick(&names, game, &self.facts(game).unwrap_or_default()) else {
            return Ok(None);
        };
        let url = address(LIBRETRO, &[system, kind.folder(), &format!("{name}.png")]);
        self.picture(url).await
    }

    /// Whether libretro has art of a game, by its list alone.
    pub async fn has_thumbnail(
        &self,
        game: &Game,
        kind: Thumbnail,
    ) -> Result<Option<String>, NoAnswer> {
        let Some((_, system)) = console(shelf_of(game)).filter(|(_, s)| !s.is_empty()) else {
            return Ok(None);
        };
        let names = self.thumbnails(shelf_of(game), system, kind).await?;
        Ok(pick(&names, game, &self.facts(game).unwrap_or_default()).cloned())
    }

    async fn thumbnails(
        &self,
        id: &str,
        system: &str,
        kind: Thumbnail,
    ) -> Result<Arc<Names>, NoAnswer> {
        // Held meanwhile, so that a list is fetched only once.
        let mut lists = self.thumbnails.lock().await;
        let key = (id.to_owned(), kind);
        if let Some(names) = lists.get(&key) {
            return Ok(names.clone());
        }
        let folder = kind.folder();
        let url = address(LIBRETRO, &[system, folder, ""]);
        let name = format!("{id}-{folder}");
        let page = self.list(&name, || self.text(url)).await?;
        let names = spawn_blocking(move || listed(&page)).await;
        let names = Arc::new(names.map_err(|_| NoAnswer)?);
        lists.insert(key, names.clone());
        Ok(names)
    }

    /// The game one of these names is, as its console and the name of its box.
    /// A project says little about its game, so the name has to be that of one
    /// game only, among the consoles of the years it gives.
    pub async fn original(&self, names: &[Name]) -> Result<Option<(String, String)>, NoAnswer> {
        for name in names {
            let wanted = alike(&name.title);
            let words = name.title.split_whitespace().count();
            if wanted.is_empty() {
                continue;
            }
            let (mut whole, mut parts) = (Vec::new(), Vec::new());
            for (id, _, system) in CONSOLES {
                if system.is_empty() || id == "arcade" || !sold(id, name.years) {
                    continue;
                }
                let boxes = self.thumbnails(id, system, Thumbnail::Box).await?;
                if let Some(releases) = boxes.get(&wanted) {
                    let all: Vec<_> = releases.iter().map(String::as_str).collect();
                    whole.extend(nearest(&all, "", &[]).map(|i| (id, releases[i].clone())));
                } else if words >= 2 && whole.is_empty() {
                    // "Dusk of the Moon" is "Comet Quest - Dusk of the Moon".
                    let ends = boxes.iter().filter(|(title, releases)| {
                        title.ends_with(&wanted)
                            && releases.iter().any(|r| {
                                let title = titles::from_file_name(r).title;
                                title
                                    .split_once(" - ")
                                    .is_some_and(|(_, own)| alike(own) == wanted)
                            })
                    });
                    parts.extend(ends.map(|(_, releases)| {
                        let all: Vec<_> = releases.iter().map(String::as_str).collect();
                        let best = nearest(&all, "", &[]).unwrap_or_default();
                        (id, releases[best].clone())
                    }));
                }
            }
            let found = if whole.is_empty() { parts } else { whole };
            if let [(id, name)] = &found[..] {
                return Ok(Some((id.to_string(), titles::from_file_name(name).title)));
            }
        }
        Ok(None)
    }

    /// The box of a game, in any shape.
    pub async fn cover_of(&self, original: &(String, String)) -> Result<Option<Vec<u8>>, NoAnswer> {
        let game = Game {
            original: Some(original.clone()),
            ..Default::default()
        };
        self.thumbnail(&game, Thumbnail::Box).await
    }

    /// The lists are large, and not needed after the search.
    pub async fn forget_lists(&self) {
        self.thumbnails.lock().await.clear();
        *self.database.lock().await = None;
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
            let ask = ask_politely(
                &*self.network,
                url.clone(),
                headers.clone(),
                limit,
                PATIENCE,
            );
            let (status, asked, bytes) = ask.await.map_err(|e| {
                log::warn!("{}: {e:?}", url.host_str().unwrap_or_default());
                NoAnswer
            })?;
            let busy = matches!(status, 429 | 502..=504);
            match waits.next().filter(|_| busy) {
                // Longer than that is for another day.
                Some(wait) => sleep(Duration::from_secs(asked.unwrap_or(wait).min(90))).await,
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
        // These are long, and a fifth of it when they are packed.
        let headers = vec![("Accept-Encoding", "gzip".to_owned())];
        match self.patiently(url, headers, LIST_LIMIT).await? {
            (200, bytes) => unpacked(bytes).ok_or(NoAnswer),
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
    entry: Option<Known>,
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

fn unpacked(bytes: Vec<u8>) -> Option<String> {
    if !bytes.starts_with(&[0x1F, 0x8B]) {
        return Some(String::from_utf8_lossy(&bytes).into_owned());
    }
    let mut text = Vec::new();
    let mut packed = flate2::read::GzDecoder::new(&bytes[..]).take(LIST_LIMIT as u64 + 1);
    packed.read_to_end(&mut text).ok()?;
    (text.len() <= LIST_LIMIT).then(|| String::from_utf8_lossy(&text).into_owned())
}

fn address(start: &str, parts: &[&str]) -> Url {
    let mut url = Url::parse(start).expect("a fixed address");
    url.path_segments_mut()
        .expect("an address with a path")
        .extend(parts);
    url
}

/// `1,http://www.wikidata.org/entity/Q1,"A name, with a comma"`
fn row(line: &str) -> Option<(String, String, String)> {
    let mut parts = line.trim_end().splitn(3, ',');
    let kind = parts.next()?;
    let entity = parts.next()?.rsplit('/').next()?;
    let name = parts.next()?;
    let quoted = name.strip_prefix('"').and_then(|n| n.strip_suffix('"'));
    let name = quoted.map_or_else(|| name.to_owned(), |n| n.replace("\"\"", "\""));
    let is_entity = entity
        .strip_prefix('Q')?
        .bytes()
        .all(|b| b.is_ascii_digit());
    is_entity.then(|| (kind.to_owned(), entity.to_owned(), name))
}

// ── reading Wikidata ─────────────────────────────────────────────────

/// What Wikidata says of a game.
#[derive(Debug, Clone, Default)]
struct Entity {
    /// The day, how exact it is, and for which console or an empty one.
    dates: Vec<(String, i64, String)>,
    kinds: Vec<String>,
    developers: BTreeSet<String>,
    publishers: BTreeSet<String>,
    genres: BTreeSet<String>,
    steam: BTreeSet<u32>,
    /// The title of its page on Wikipedia, or empty.
    page: String,
}

impl Entity {
    fn learn(&mut self, kind: &str, value: String) {
        let last = |of: &str| of.rsplit('/').next().unwrap_or_default().to_owned();
        match kind {
            "P178" => drop(self.developers.insert(value)),
            "P123" => drop(self.publishers.insert(value)),
            "P136" => drop(self.genres.insert(genre(&value))),
            "P1733" => self.steam.extend(value.parse::<u32>()),
            "P31" => self.kinds.push(last(&value)),
            "page" => self.page = value,
            "P577" => {
                let mut parts = value.splitn(3, ' ');
                let time = parts.next().unwrap_or_default().trim_start_matches('+');
                let exact = parts.next().and_then(|e| e.parse().ok());
                if let (Some(day), Some(exact)) = (time.get(..10), exact) {
                    let console = last(parts.next().unwrap_or_default());
                    self.dates.push((day.to_owned(), exact, console));
                }
            }
            _ => {}
        }
    }

    /// "Metroid" is a game, and the series of it has the same name.
    fn is_series(&self) -> bool {
        let is = |kind: &str| self.kinds.iter().any(|k| k == kind);
        is("Q7058673") && !is("Q7889")
    }

    /// The first day it came out for this console, or at all.
    fn released(&self, platform: &str) -> Option<(i32, String)> {
        let dates = self.dates.iter().filter_map(|(day, exact, console)| {
            let year: i32 = day.get(..4)?.parse().ok()?;
            // 11 is a day, 10 a month and 9 a year. A year alone says less
            // than a day in it.
            let day = if *exact >= 11 { day.as_str() } else { "" };
            Some((console != platform, year, day.is_empty(), day))
        });
        dates.min().map(|(_, year, _, day)| (year, day.to_owned()))
    }

    /// Whether it can be the game of this year, when that is known. It may
    /// have come out in other countries and for other consoles at other times.
    fn fits(&self, year: i32) -> bool {
        let years = || {
            self.dates
                .iter()
                .filter_map(|(d, ..)| d.get(..4)?.parse::<i32>().ok())
        };
        match (years().min(), years().max()) {
            (Some(first), Some(last)) if year > 0 => (first - 2..=last + 3).contains(&year),
            _ => true,
        }
    }
}

/// As many as say what it is.
fn some(names: &BTreeSet<String>) -> String {
    let names: Vec<_> = names.iter().take(2).map(String::as_str).collect();
    names.join(", ")
}

/// Several games may have a name on one console. The one with a page of its
/// own is meant, and of two such only the one of the right year.
fn the_one<'a>(
    candidates: &[(&'a String, &'a Entity)],
    platform: &str,
    year: i32,
) -> Option<(&'a String, &'a Entity)> {
    if let [one] = candidates {
        return Some(*one);
    }
    let known: Vec<_> = candidates
        .iter()
        .filter(|(_, e)| !e.page.is_empty())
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
        let came = e.released(platform);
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
        if name.contains('/') {
            continue;
        }
        for title in names_of(&name) {
            names.entry(title).or_default().push(name.clone());
        }
    }
    names
}

/// The picture of this very release, or of the nearest one of the game.
fn pick<'a>(names: &'a Names, game: &Game, facts: &Facts) -> Option<&'a String> {
    let stem = game.file.file_stem().unwrap_or_default().to_string_lossy();
    let (stem, mut titles) = if facts.name.is_empty() {
        (stem.into_owned(), vec![])
    } else {
        (facts.name.clone(), names_of(&facts.name))
    };
    if facts.called.is_empty() {
        titles.extend(names_of(title(game)));
    }
    titles.extend(facts.others.iter().flat_map(|o| names_of(o)));
    let releases = titles.iter().find_map(|title| names.get(title))?;
    let all: Vec<_> = releases.iter().map(String::as_str).collect();
    let tags = titles::from_file_name(&stem).tags;
    nearest(&all, &stem, &tags).map(|i| &releases[i])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(page: &str, dates: &[&str]) -> Entity {
        let mut entity = Entity::default();
        entity.learn("page", page.into());
        for date in dates {
            entity.learn("P577", date.to_string());
        }
        entity
    }

    #[test]
    fn reads_the_rows_of_a_list() {
        assert_eq!(
            row("1,http://www.wikidata.org/entity/Q12,\"Say \"\"hi\"\", now\"\r"),
            Some(("1".into(), "Q12".into(), "Say \"hi\", now".into()))
        );
        assert_eq!(row("0,http://www.wikidata.org/entity/L12,x"), None);
        assert_eq!(row("nonsense"), None);
    }

    #[test]
    fn a_console_has_a_date_of_its_own() {
        let game = entity(
            "",
            &[
                "1997-01-31T00:00:00Z 11 http://x/Q1",
                "2013-00-00T00:00:00Z 9 http://x/Q2",
                "2013-07-04T00:00:00Z 11 http://x/Q2",
            ],
        );
        assert_eq!(game.released("Q2"), Some((2013, "2013-07-04".into())));
        assert_eq!(game.released("Q3"), Some((1997, "1997-01-31".into())));
        assert_eq!(Entity::default().released("Q3"), None);
    }

    #[test]
    fn two_games_of_one_name_need_a_year() {
        let old = entity("Comet (1993)", &["1993-12-10T00:00:00Z 11 http://x/Q1"]);
        let new = entity("Comet (2016)", &["2016-05-13T00:00:00Z 11 http://x/Q1"]);
        let port = entity("", &[]);
        let ids = ["Q7", "Q8", "Q9"].map(String::from);
        let pick = |of: &[(usize, &Entity)], year| {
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
        let of = |file: &str, tag: &str| {
            let game = Game {
                title: "Comet and Co".into(),
                file: format!("Comet and Co ({tag}){file}").into(),
                ..Default::default()
            };
            let facts = Facts::default();
            pick(&names, &game, &facts).unwrap().clone()
        };
        assert_eq!(of(".z64", "Japan"), "Comet & Co (Japan)");
        assert_eq!(of(".z64", ""), "Comet & Co (USA)");
        assert_eq!(of(".z64", "Korea"), "Comet & Co (USA)");
    }

    #[test]
    fn a_series_is_no_game() {
        let is_series = |kinds: &[&str]| {
            let mut entity = Entity::default();
            for kind in kinds {
                entity.learn("P31", format!("http://www.wikidata.org/entity/{kind}"));
            }
            entity.is_series()
        };
        assert!(is_series(&["Q7058673"]));
        assert!(!is_series(&["Q7058673", "Q7889"]));
        assert!(!is_series(&[]));
    }

    #[test]
    fn a_year_far_away_is_another_game() {
        let game = entity(
            "",
            &[
                "1997-01-31T00:00:00Z 11 http://x/Q1",
                "2013-07-04T00:00:00Z 11 http://x/Q2",
            ],
        );
        assert!(game.fits(1998) && game.fits(2013) && game.fits(0));
        assert!(!game.fits(1990) && !game.fits(2020));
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

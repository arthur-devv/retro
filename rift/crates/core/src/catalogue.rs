//! What exists, as opposed to what you own.
//!
//! `catalogue.json`, beside the library, lists every release in the series
//! you collect. Which of them you own is worked out from the library each
//! time. Only the decisions that are yours to make are saved, in the
//! `collections.json` shared with the Qt application: this match is wrong, I
//! own this anyway, I want this one, this one does not count.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;
use url::Url;

use crate::artwork::raster;
use crate::library::Library;
use crate::state_file::{self, Object};
use crate::titles::folded;

/// One release, owned or not.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub id: String,
    pub name: String,
    pub series: String,
    pub console: String,
    pub platform: String,
    /// 0 when it is not known.
    pub year: i32,
    /// "game", "rerelease", "compilation" or "extra".
    pub kind: String,
    pub owned: bool,
    /// You said so; it was not found in the library.
    pub owned_by_hand: bool,
    pub wishlisted: bool,
    /// Towards completing the series.
    pub counts: bool,
    /// The game in the library that it is, or empty.
    pub game: String,
    /// Changes with the cover; empty when there is none.
    pub cover: String,
}

/// A series, and how far through it you are.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    pub name: String,
    pub total: u32,
    pub owned: u32,
    pub first_year: i32,
    /// The release whose cover stands for all of them, or empty.
    pub cover: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Collections {
    /// There is a catalogue.
    pub loaded: bool,
    /// When it was made.
    pub built: String,
    pub series: Vec<Series>,
    /// In the order of the catalogue.
    pub releases: Vec<Release>,
    pub total: u32,
    pub owned: u32,
    pub wishlisted: u32,
}

/// A decision about one release.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    Wishlist(bool),
    /// None leaves it to what is in the library.
    Owned(Option<bool>),
    Counts(bool),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Have {
    #[default]
    All,
    Missing,
    Owned,
    Wishlist,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ReleaseSort {
    #[default]
    Year,
    Title,
    Console,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct ReleaseQuery {
    pub search: String,
    /// Empty for all of them, as are the next two.
    pub series: String,
    pub console: String,
    pub decade: String,
    pub have: Have,
    /// Also ports, compilations and what is not a game.
    pub extras: bool,
    pub sort: ReleaseSort,
    pub descending: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ReleaseChoice {
    pub value: String,
    pub label: String,
    pub count: u32,
}

/// The matching releases in order, and what each filter could be changed to
/// without leaving nothing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct Releases {
    pub ids: Vec<String>,
    pub series: Vec<ReleaseChoice>,
    pub consoles: Vec<ReleaseChoice>,
    pub decades: Vec<ReleaseChoice>,
}

struct Entry {
    release: Release,
    /// Its title as titles are compared.
    key: String,
    /// The game in the library, whatever you say about it.
    found: Option<String>,
    /// A picture that came with the catalogue.
    cover: Option<PathBuf>,
}

pub struct Catalogue {
    file: PathBuf,
    choices: PathBuf,
    loaded: bool,
    built: String,
    pub error: String,
    entries: Vec<Entry>,
    index: HashMap<String, usize>,
}

/// As the tool that builds the catalogue compares titles: nothing from the
/// first bracket on.
fn comparable(title: &str) -> String {
    let end = title.find(['(', '[']).filter(|at| *at > 0);
    folded(&title[..end.unwrap_or(title.len())])
}

/// A picture inside the catalogue's folder, and nothing else.
fn local_cover(folder: &Path, name: &str) -> Option<PathBuf> {
    if name.is_empty() || Path::new(name).is_absolute() || Url::parse(name).is_ok() {
        return None;
    }
    let path = folder.join(name).canonicalize().ok()?;
    if !path.starts_with(folder.canonicalize().ok()?) {
        return None;
    }
    raster(path)
}

impl Entry {
    fn parse(json: &Value, series: &str, folder: &Path) -> Option<Self> {
        let text = |name: &str| json[name].as_str().unwrap_or_default().to_owned();
        let (id, name) = (text("id"), text("name"));
        if id.trim().is_empty() || name.trim().is_empty() {
            return None;
        }
        let key = Some(text("key")).filter(|k| !k.is_empty());
        let kind = Some(text("kind")).filter(|k| !k.is_empty());
        Some(Self {
            key: key.unwrap_or_else(|| comparable(&name)),
            cover: local_cover(folder, &text("cover")),
            found: None,
            release: Release {
                id,
                name,
                series: series.into(),
                console: text("console"),
                platform: text("platform"),
                year: json["year"].as_i64().unwrap_or(0).clamp(0, 9999) as i32,
                kind: kind.unwrap_or_else(|| "game".into()),
                owned: false,
                owned_by_hand: false,
                wishlisted: false,
                counts: false,
                game: String::new(),
                cover: String::new(),
            },
        })
    }

    fn is_game(&self) -> bool {
        self.release.kind == "game"
    }
}

fn decade(year: i32) -> String {
    format!("{}s", year / 10 * 10)
}

impl Catalogue {
    /// `file` need not exist.
    pub fn open(file: PathBuf, choices: PathBuf, library: &Library) -> Self {
        let mut catalogue = Self {
            file,
            choices,
            loaded: false,
            built: String::new(),
            error: String::new(),
            entries: vec![],
            index: HashMap::new(),
        };
        catalogue.reload(library);
        catalogue
    }

    /// Read the catalogue again. An unreadable one leaves the last in place.
    pub fn reload(&mut self, library: &Library) {
        let exists = self.file.symlink_metadata().is_ok();
        let root = state_file::read(&self.file).unwrap_or_default();
        let series = root.get("franchises").and_then(Value::as_object);
        self.error.clear();
        if exists && series.is_none() {
            self.error =
                "Could not read catalogue.json. It must contain a franchises object.".into();
        } else {
            let built = root.get("built").and_then(Value::as_str);
            self.built = built.unwrap_or_default().into();
            self.loaded = exists;
            self.entries.clear();
            self.index.clear();
            let folder = self.file.parent().unwrap_or(Path::new("/"));
            let mut series: Vec<_> = series.into_iter().flatten().collect();
            series.sort_by_cached_key(|(name, _)| name.to_lowercase());
            for (name, releases) in series {
                for json in releases.as_array().into_iter().flatten() {
                    let Some(entry) = Entry::parse(json, name, folder) else {
                        continue;
                    };
                    if !self.index.contains_key(&entry.release.id) {
                        self.index
                            .insert(entry.release.id.clone(), self.entries.len());
                        self.entries.push(entry);
                    }
                }
            }
        }
        self.find(library);
        let saved = state_file::read(&self.choices).unwrap_or_default();
        self.decide(&saved);
    }

    /// Find each release in the library, by console and title: the same name
    /// on two consoles is two releases.
    fn find(&mut self, library: &Library) {
        let mut games = HashMap::new();
        for game in &library.games {
            // The shown title, and the file name it may have been tidied from.
            let file = game.file.file_stem().unwrap_or_default().to_string_lossy();
            for key in [comparable(&game.title), comparable(&file)] {
                if !key.is_empty() {
                    games.entry((&game.console, key)).or_insert(&game.id);
                }
            }
        }
        for entry in &mut self.entries {
            let key = (&entry.release.console, entry.key.clone());
            entry.found = games.get(&key).map(|id| id.to_string());
        }
    }

    /// Take over what `collections.json` says.
    fn decide(&mut self, saved: &Object) {
        let list = |name: &str| -> HashSet<&str> {
            let ids = saved.get(name).and_then(Value::as_array);
            ids.into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect()
        };
        let (wishlist, owned, not_owned) = (list("wishlist"), list("owned"), list("notOwned"));
        let (excluded, included) = (list("excluded"), list("included"));
        for entry in &mut self.entries {
            let is_game = entry.is_game();
            let release = &mut entry.release;
            let id = release.id.as_str();
            // Later lists win, as in the Qt application.
            release.owned_by_hand = owned.contains(id) && !not_owned.contains(id);
            release.owned =
                release.owned_by_hand || (entry.found.is_some() && !not_owned.contains(id));
            release.wishlisted = wishlist.contains(id);
            release.counts = included.contains(id) || (is_game && !excluded.contains(id));
            let found = entry.found.clone().filter(|_| release.owned);
            release.game = found.unwrap_or_default();
        }
    }

    pub fn change(&mut self, id: &str, decision: Decision) -> io::Result<()> {
        let Some(entry) = self.index.get(id).map(|i| &self.entries[*i]) else {
            return Ok(());
        };
        let changes = match decision {
            Decision::Wishlist(on) => vec![("wishlist", on)],
            Decision::Owned(owned) => vec![
                ("owned", owned == Some(true)),
                ("notOwned", owned == Some(false)),
            ],
            Decision::Counts(on) => {
                vec![("included", on && !entry.is_game()), ("excluded", !on)]
            }
        };
        let saved = state_file::update(&self.choices, |root| {
            for (list, contains) in changes {
                let ids = root.get(list).and_then(Value::as_array);
                let mut ids: Vec<Value> = ids.cloned().unwrap_or_default();
                ids.retain(|v| v.as_str() != Some(id));
                if contains {
                    ids.push(id.into());
                }
                root.insert(list.into(), ids.into());
            }
        })?;
        self.decide(&saved);
        Ok(())
    }

    /// The game a release is, else the picture that came with it.
    pub fn picture(&self, id: &str) -> Option<(&str, Option<&PathBuf>)> {
        let entry = &self.entries[*self.index.get(id)?];
        Some((&entry.release.game, entry.cover.as_ref()))
    }

    /// Everything, with covers named by `version`: of a game in the library,
    /// or else of a file.
    pub fn view(&self, version: impl Fn(&str, Option<&PathBuf>) -> String) -> Collections {
        let releases: Vec<Release> = self
            .entries
            .iter()
            .map(|entry| Release {
                cover: version(&entry.release.game, entry.cover.as_ref()),
                ..entry.release.clone()
            })
            .collect();
        // Those of a series are together.
        let series: Vec<Series> = releases
            .chunk_by(|a, b| a.series == b.series)
            .map(|all| {
                let counted = all.iter().filter(|r| r.counts);
                let years = all.iter().map(|r| r.year).filter(|y| *y > 0);
                // Something you own if there is one: it is your shelf.
                let covered = |owned: bool| {
                    all.iter()
                        .find(|r| !r.cover.is_empty() && (r.owned || !owned))
                };
                Series {
                    name: all[0].series.clone(),
                    total: counted.clone().count() as u32,
                    owned: counted.filter(|r| r.owned).count() as u32,
                    first_year: years.min().unwrap_or(0),
                    cover: covered(true)
                        .or_else(|| covered(false))
                        .map(|r| r.id.clone())
                        .unwrap_or_default(),
                }
            })
            .collect();
        let wanted = releases.iter().filter(|r| r.wishlisted && !r.owned);
        Collections {
            loaded: self.loaded,
            built: self.built.clone(),
            total: series.iter().map(|s| s.total).sum(),
            owned: series.iter().map(|s| s.owned).sum(),
            wishlisted: wanted.count() as u32,
            series,
            releases,
        }
    }

    pub fn query(&self, query: &ReleaseQuery) -> Releases {
        let search = query.search.trim().to_lowercase();
        let passes = |entry: &Entry, ignoring: &str| {
            let r = &entry.release;
            let is = |facet: &str, wanted: &str, value: &str| {
                facet == ignoring || wanted.is_empty() || wanted == value
            };
            (query.extras || entry.is_game())
                && match query.have {
                    Have::All => true,
                    Have::Missing => !r.owned,
                    Have::Owned => r.owned,
                    Have::Wishlist => r.wishlisted,
                }
                && is("series", &query.series, &r.series)
                && is("console", &query.console, &r.console)
                && is("decade", &query.decade, &decade(r.year))
                && (search.is_empty()
                    || r.name.to_lowercase().contains(&search)
                    || r.series.to_lowercase().contains(&search))
        };
        let choices = |facet: &str, of: &dyn Fn(&Release) -> (String, String)| {
            let mut counts = BTreeMap::new();
            for entry in self.entries.iter().filter(|e| passes(e, facet)) {
                let (value, label) = of(&entry.release);
                counts.entry(value).or_insert((label, 0)).1 += 1;
            }
            let choice = |(value, (label, count))| ReleaseChoice {
                value,
                label,
                count,
            };
            counts.into_iter().map(choice).collect::<Vec<_>>()
        };
        let mut decades = choices("decade", &|r| (decade(r.year), decade(r.year)));
        decades.retain(|c| c.value != "0s");
        let mut consoles = choices("console", &|r| (r.console.clone(), r.platform.clone()));
        consoles.sort_by_key(|c| c.label.to_lowercase());

        let mut found: Vec<_> = self
            .entries
            .iter()
            .filter(|e| passes(e, ""))
            .map(|e| &e.release)
            .collect();
        found.sort_by_cached_key(|r| {
            let first = match query.sort {
                ReleaseSort::Year => format!("{:04}", r.year),
                ReleaseSort::Title => String::new(),
                ReleaseSort::Console => r.platform.to_lowercase(),
            };
            (first, r.name.to_lowercase())
        });
        if query.descending {
            found.reverse();
        }
        if query.sort == ReleaseSort::Year {
            // Undated last, however the rest runs.
            found.sort_by_key(|r| r.year == 0);
        }
        Releases {
            ids: found.iter().map(|r| r.id.clone()).collect(),
            series: choices("series", &|r| (r.series.clone(), r.series.clone())),
            consoles,
            decades,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Game;
    use std::fs;

    struct Shelf {
        dir: tempfile::TempDir,
        library: Library,
    }

    impl Shelf {
        fn new(catalogue: &str, games: &[(&str, &str, &str, &str)]) -> Self {
            let dir = tempfile::tempdir().unwrap();
            fs::write(dir.path().join("catalogue.json"), catalogue).unwrap();
            let mut library = Library::default();
            library.games = games
                .iter()
                .map(|(id, title, console, file)| Game {
                    id: id.to_string(),
                    title: title.to_string(),
                    console: console.to_string(),
                    file: file.into(),
                    ..Default::default()
                })
                .collect();
            Self { dir, library }
        }
        fn open(&self) -> Catalogue {
            let at = |name: &str| self.dir.path().join(name);
            Catalogue::open(at("catalogue.json"), at("collections.json"), &self.library)
        }
        fn choices(&self) -> PathBuf {
            self.dir.path().join("collections.json")
        }
    }

    fn view(catalogue: &Catalogue) -> Collections {
        catalogue.view(|game, file| match (game, file) {
            ("", None) => String::new(),
            ("", Some(file)) => file.file_name().unwrap().to_str().unwrap().into(),
            (game, _) => game.into(),
        })
    }
    fn release(catalogue: &Catalogue, id: &str) -> Release {
        let view = view(catalogue);
        view.releases.into_iter().find(|r| r.id == id).unwrap()
    }

    const DEMO: &str = r#"{"built":"2026-01-02","franchises":{"Sample":[
        {"id":"blue","name":"Demo Race","console":"a","year":1991,"cover":"cover.png"},
        {"id":"red","name":"Demo Race","console":"b","cover":"https://example.org/remote.png"},
        {"id":"extra","name":"Bonus Disc","console":"a","year":2003,"kind":"extra"},
        {"id":"blue","name":"Twice"}, {"id":" ","name":"No ID"}
    ],"another":[{"id":"x","name":"X","console":"b","cover":"../outside.png","year":1998}],"Empty":[]}}"#;

    #[test]
    fn matches_the_console_and_keeps_corrections() {
        let shelf = Shelf::new(DEMO, &[("rom", "Démo Race (Test)", "a", "race.sample")]);
        let png = b"\x89PNG\r\n\x1a\nrest";
        fs::write(shelf.dir.path().join("cover.png"), png).unwrap();
        fs::write(
            shelf.choices(),
            r#"{"wishlist":["absent"],"extension":{"keep":true}}"#,
        )
        .unwrap();
        let mut first = shelf.open();
        let mut second = shelf.open();
        let blue = release(&first, "blue");
        assert!(blue.owned && !blue.owned_by_hand && blue.counts);
        assert_eq!((blue.game.as_str(), blue.cover.as_str()), ("rom", "rom"));
        let red = release(&first, "red");
        assert!(!red.owned && red.cover.is_empty());
        let names: Vec<_> = view(&first).series.into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["another", "Sample"]);

        first.change("red", Decision::Wishlist(true)).unwrap();
        second.change("extra", Decision::Counts(true)).unwrap();
        second.change("red", Decision::Owned(Some(true))).unwrap();
        assert!(release(&second, "red").wishlisted, "from the other window");
        first.reload(&shelf.library);
        let red = release(&first, "red");
        assert!(red.wishlisted && red.owned && red.owned_by_hand && red.game.is_empty());
        assert!(release(&first, "extra").counts);
        assert_eq!(view(&first).total, 4);
        assert_eq!(view(&first).wishlisted, 0, "it is owned");

        first.change("blue", Decision::Owned(Some(false))).unwrap();
        let blue = release(&first, "blue");
        assert!(!blue.owned && blue.game.is_empty());
        assert_eq!(blue.cover, "cover.png", "not that of the wrong game");
        first.change("blue", Decision::Owned(None)).unwrap();
        assert!(release(&first, "blue").owned);

        let saved = state_file::read(&shelf.choices()).unwrap();
        assert_eq!(saved["wishlist"], serde_json::json!(["absent", "red"]));
        assert_eq!(saved["extension"]["keep"], true);

        fs::write(shelf.choices(), "{not JSON").unwrap();
        assert!(first.change("red", Decision::Owned(None)).is_err());
        assert_eq!(fs::read_to_string(shelf.choices()).unwrap(), "{not JSON");
        assert!(release(&first, "red").owned_by_hand);
    }

    #[test]
    fn matches_tidied_and_file_titles() {
        // One entry written as the box reads, one as a dump set names it.
        let shelf = Shelf::new(
            r#"{"franchises":{"Sample":[
                {"id":"lantern","name":"The Lantern Keeper","console":"nes"},
                {"id":"kite","name":"Kite, The","console":"nes"}]}}"#,
            &[
                (
                    "1",
                    "The Lantern Keeper",
                    "nes",
                    "Lantern Keeper, The (Europe).nes",
                ),
                ("2", "The Kite", "nes", "Kite, The (USA).nes"),
            ],
        );
        let catalogue = shelf.open();
        assert!(release(&catalogue, "lantern").owned && release(&catalogue, "kite").owned);
    }

    #[test]
    fn a_broken_catalogue_leaves_the_last_one() {
        let shelf = Shelf::new(DEMO, &[]);
        let mut catalogue = shelf.open();
        let file = shelf.dir.path().join("catalogue.json");
        fs::write(&file, "[]").unwrap();
        catalogue.reload(&shelf.library);
        assert!(!catalogue.error.is_empty() && view(&catalogue).releases.len() == 4);
        fs::remove_file(&file).unwrap();
        catalogue.reload(&shelf.library);
        assert!(catalogue.error.is_empty());
        assert_eq!(view(&catalogue), Collections::default());
    }

    #[test]
    fn filters_and_counts_what_is_left() {
        let shelf = Shelf::new(DEMO, &[("rom", "Demo Race", "a", "race")]);
        let mut catalogue = shelf.open();
        let ask = |c: &Catalogue, edit: &dyn Fn(&mut ReleaseQuery)| {
            let mut query = ReleaseQuery {
                have: Have::Missing,
                ..Default::default()
            };
            edit(&mut query);
            c.query(&query)
        };
        let all = ask(&catalogue, &|_| {});
        assert_eq!(all.ids, ["x", "red"], "undated last");
        assert_eq!(all.decades.len(), 1);
        assert_eq!(ask(&catalogue, &|q| q.descending = true).ids, ["x", "red"]);
        assert_eq!(
            ask(&catalogue, &|q| q.extras = true).ids,
            ["x", "extra", "red"]
        );
        let some = ask(&catalogue, &|q| {
            q.series = "Sample".into();
            q.sort = ReleaseSort::Title;
        });
        assert_eq!(some.ids, ["red"]);
        assert_eq!(some.series.len(), 2, "the others are still offered");
        assert_eq!(ask(&catalogue, &|q| q.search = "ANOTHER".into()).ids, ["x"]);
        assert_eq!(ask(&catalogue, &|q| q.have = Have::Owned).ids, ["blue"]);
        assert!(ask(&catalogue, &|q| q.have = Have::Wishlist).ids.is_empty());
        catalogue.change("x", Decision::Wishlist(true)).unwrap();
        assert_eq!(ask(&catalogue, &|q| q.have = Have::Wishlist).ids, ["x"]);
    }
}

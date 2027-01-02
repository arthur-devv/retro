#![cfg(unix)]
//! Covers from elsewhere, against a pretend SteamGridDB and iiDB.

use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rift_core::catalogue::{Decision, Have, ReleaseQuery};
use rift_core::covers::Covers;
use rift_core::engine::{Engine, Event};
use rift_core::iidb::ArtKind;
use rift_core::library::Source;
use rift_core::lookup::Lookup;
use rift_core::network::{Answer, Network, Reply, Request};
use rift_core::pictures::Place;
use rift_core::portraits::Finder;
use rift_core::projects::art::Art;
use rift_core::projects::naming::{Name, alike};
use rift_core::{Host, state_file};
use serde_json::json;
use tokio::sync::mpsc;

const KEY: &str = "0123456789abcdef0123456789abcdef";
const GRID: &str = "https://www.steamgriddb.com/api/v2";
const IIDB: &str = "https://iidb-api.iisu.network/api/v1";

#[derive(Default)]
struct Pages {
    /// By address without its query.
    answers: Mutex<HashMap<String, Vec<u8>>>,
    /// Said instead of what is there.
    status: Mutex<Option<u16>>,
    /// Never answers, so that a search is still running when it is stopped.
    silent: AtomicBool,
    asked: Mutex<Vec<Request>>,
}

impl Pages {
    fn put(&self, url: impl Into<String>, body: impl Into<Vec<u8>>) {
        self.answers.lock().unwrap().insert(url.into(), body.into());
    }
    fn say(&self, status: Option<u16>) {
        *self.status.lock().unwrap() = status;
    }
    fn count(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
    /// Every request: does it carry this header, and was it to the API?
    fn check(&self, header: &str, value: &str, api: &str) {
        for request in &*self.asked.lock().unwrap() {
            let sent = request.headers.iter().find(|(name, _)| *name == header);
            let expected = request.url.as_str().starts_with(api).then_some(value);
            assert_eq!(sent.map(|(_, v)| v.as_str()), expected, "{}", request.url);
            assert_eq!(request.url.scheme(), "https");
            // Looking for a newer Rift may be sent elsewhere by GitHub.
            let github = request.url.host_str() == Some("api.github.com");
            assert!(!request.redirects || github, "{}", request.url);
        }
    }
}

impl Network for Pages {
    fn get(&self, request: Request) -> Answer<'_> {
        let mut url = request.url.clone();
        url.set_query(None);
        self.asked.lock().unwrap().push(request);
        let body = self.answers.lock().unwrap().get(url.as_str()).cloned();
        let status = self.status.lock().unwrap();
        let status = status.unwrap_or(if body.is_some() { 200 } else { 404 });
        let silent = self.silent.load(Relaxed);
        Box::pin(async move {
            if silent {
                std::future::pending::<()>().await;
            }
            let (sender, receiver) = mpsc::channel(1);
            let _ = sender.send(Ok(body.unwrap_or_default())).await;
            Ok(Reply {
                wait: None,
                spent: false,
                status,
                body: receiver,
            })
        })
    }
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(width, height, image::Rgb([200, 30, 30]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

struct App {
    engine: Arc<Engine>,
    network: Arc<Pages>,
    events: Arc<Mutex<Vec<Event>>>,
    root: PathBuf,
    _dir: Option<tempfile::TempDir>,
}

impl App {
    fn new(games: serde_json::Value) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::write(root.join("square.png"), png(30, 30)).unwrap();
        fs::write(root.join("tall.png"), png(16, 24)).unwrap();
        let library = json!({ "collections": [{ "shortname": "a", "name": "A" }], "games": games });
        fs::write(root.join("library.json"), library.to_string()).unwrap();
        Self::open(root, Arc::default(), Some(dir))
    }
    fn open(root: PathBuf, network: Arc<Pages>, dir: Option<tempfile::TempDir>) -> Self {
        let host = Host {
            home: root.join("home"),
            data_home: root.join("data"),
            cache_home: root.join("cache"),
            store: root.join("data/emulators"),
            ..Default::default()
        };
        let source = Source::Export {
            path: root.join("library.json"),
            trust_commands: false,
        };
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let tell = Arc::new(move |e| sink.lock().unwrap().push(e));
        let engine =
            Engine::open_with(host, root.join("config"), source, tell, network.clone()).unwrap();
        Self {
            engine,
            network,
            events,
            root,
            _dir: dir,
        }
    }
    fn cover(&self, id: &str) -> String {
        let games = self.engine.snapshot().games;
        games.into_iter().find(|g| g.id == id).unwrap().cover
    }
    fn has(&self, folder: &str) -> usize {
        fs::read_dir(self.root.join(folder)).map_or(0, |entries| entries.count())
    }
    async fn until(&self, what: &str, done: impl Fn() -> bool) {
        for _ in 0..500 {
            if done() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never {what}");
    }
    async fn portraits(&self) -> String {
        let finder = self.engine.portraits();
        self.until("finished", || !finder.view().busy).await;
        finder.view().status
    }
    async fn iidb(&self) {
        let search = self.engine.iidb();
        self.until("answered", || !search.view().busy).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn portraits_are_fetched_once_and_only_where_needed() {
    let app = App::new(json!([
        { "id": "square", "title": "Paper Comet: Dusk", "releaseYear": 1995, "collection": "a",
          "assets": { "boxFront": "square.png" } },
        { "id": "tall", "title": "Tall", "collection": "a",
          "assets": { "boxFront": "square.png", "boxArt": "tall.png" } },
        { "id": "unknown", "title": "Unknown", "collection": "a" },
    ]));
    app.network.put(
        format!("{GRID}/search/autocomplete/Paper%20Comet:%20Dusk"),
        r#"{"data":[{"id":6,"name":"Paper Comet Dusk","release_date":788918400}]}"#,
    );
    let art = "https://cdn2.steamgriddb.com/grid/en.png";
    let grids = json!({ "data": [{ "url": art, "language": "en" }] });
    app.network
        .put(format!("{GRID}/grids/game/6"), grids.to_string());
    app.network.put(art, png(600, 900));

    app.engine.begin();
    let to_steamgriddb = |r: &Request| r.url.as_str().contains("steamgriddb");
    assert!(
        !app.network.asked.lock().unwrap().iter().any(to_steamgriddb),
        "nothing is sent without a key"
    );
    assert!(app.engine.portraits().set_key("no good").is_err());
    app.engine.portraits().set_key(&format!(" {KEY} ")).unwrap();
    let key = app.root.join("config/steamgriddb.json");
    assert_eq!(key.metadata().unwrap().permissions().mode() & 0o077, 0);

    // The projects Rift knows of look for theirs meanwhile.
    let ours = || {
        let asked = app.network.asked.lock().unwrap();
        let of = |r: &&Request| {
            ["Comet", "Unknown", "game/6", "en.png"]
                .iter()
                .any(|n| r.url.as_str().contains(n))
        };
        asked.iter().filter(of).count()
    };
    let before = app.cover("square");
    app.engine.find_portraits();
    let status = app.portraits().await;
    assert_eq!(status, "Found 1 cover.");
    // For the one that was found its name, background, logo, and the cover in
    // two steps, and for the other its name.
    assert_eq!(ours(), 6);
    app.network
        .check("Authorization", &format!("Bearer {KEY}"), GRID);
    assert_ne!(app.cover("square"), before);
    assert_eq!(app.has("config/covers/portraits"), 1);
    let told = app.events.lock().unwrap().iter().any(
        |e| matches!(e, Event::GamesChanged { games } if games.iter().any(|g| g.id == "square")),
    );
    assert!(told, "the interface hears of the new cover");

    // Neither is asked for again, in this run or the next.
    let again = App::open(app.root.clone(), app.network.clone(), None);
    again.engine.begin();
    assert_eq!(again.portraits().await, "Your artwork is up to date.");
    assert_eq!(ours(), 6);
    assert!(!format!("{:?}", again.engine.snapshot()).contains(KEY));
}

fn clear_png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(width, height, image::Rgba([200, 30, 30, 90]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

/// What the free services say of two games.
fn free_services(network: &Pages) {
    let entity = "http://www.wikidata.org/entity";
    // One answer for both questions, as the query is not looked at here.
    let rows = [
        ("1", "Q10", "Paper Comet: Dusk"),
        ("0", "Q11", "Moon Golf"),
        ("1", "Q12", "Something Else"),
        ("P577", "Q10", "1998-11-21T00:00:00Z 11 "),
        ("P178", "Q10", "Dusk Works"),
        ("P136", "Q10", "platform game"),
        ("P1733", "Q10", "77"),
        ("page", "Q10", "Paper Comet"),
    ];
    let rows = rows.map(|(kind, id, value)| format!("{kind},{entity}/{id},{value}\r\n"));
    let answer = format!("k,g,l\r\n{}", rows.concat());
    network.put("https://query.wikidata.org/sparql", answer);
    let pages = json!({ "query": { "pages": { "5": { "pageid": 5, "title": "Paper Comet",
        "extract": "Paper Comet is a game.\nMore." } } } });
    network.put("https://en.wikipedia.org/w/api.php", pages.to_string());

    let thumbnails = "https://thumbnails.libretro.com/Nintendo%20-%20Nintendo%2064";
    network.put(
        format!("{thumbnails}/Named_Boxarts/"),
        "<a href=\"Moon%20Golf%20(USA).png\">",
    );
    let golf = format!("{thumbnails}/Named_Boxarts/Moon%20Golf%20(USA).png");
    network.put(golf, png(512, 360));
    let items = json!({ "response": { "store_items": [{ "assets": {
        "asset_url_format": "steam/apps/77/${FILENAME}?t=1",
        "library_capsule_2x": "x/cover.jpg", "library_hero": "y/hero.jpg" } }] } });
    let steam = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/";
    network.put(steam, items.to_string());
    let art = "https://shared.steamstatic.com/store_item_assets/steam/apps/77";
    network.put(format!("{art}/x/cover.jpg"), png(600, 900));
    network.put(format!("{art}/y/hero.jpg"), png(1920, 620));
    network.put(format!("{art}/logo.png"), clear_png(1200, 400));
}

fn n64(extra: serde_json::Value) -> App {
    let mut games = vec![
        json!({ "id": "comet", "title": "Paper Comet - Dusk", "collection": "n64" }),
        json!({ "id": "golf", "title": "Moon Golf", "collection": "n64" }),
        json!({ "id": "own", "title": "My Own Game", "collection": "n64" }),
    ];
    games.extend(extra.as_array().unwrap().iter().cloned());
    let app = App::new(json!([]));
    let library = json!({ "games": games,
        "collections": [{ "shortname": "n64", "name": "Nintendo 64" }] });
    fs::write(app.root.join("library.json"), library.to_string()).unwrap();
    let App { root, _dir, .. } = app;
    App::open(root, Arc::default(), _dir)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_library_is_completed_without_a_key() {
    let app = n64(json!([
        { "id": "mine", "title": "Paper Comet: Dusk", "collection": "n64", "developer": "Me",
          "summary": "As I say.", "releaseYear": 1997 },
        // The same name, but years before: another game.
        { "id": "older", "title": "Paper Comet: Dusk", "collection": "n64", "releaseYear": 1990 },
    ]));
    free_services(&app.network);
    app.engine.begin();
    let status = app.portraits().await;
    assert_eq!(status, "Found 3 covers, 2 backgrounds and 2 logos.");

    let comet = app.engine.details("comet").unwrap();
    assert_eq!(comet.developer, "Dusk Works");
    assert_eq!(comet.genre, "Platform");
    assert_eq!(comet.release, "1998-11-21");
    assert_eq!(comet.description, "Paper Comet is a game.");
    assert_eq!(comet.page, 5);
    assert!(comet.has_logo);
    let genres = app.engine.snapshot().facets.genres;
    assert!(genres.iter().any(|g| g.name == "Platform"));
    let hero = app.engine.picture("backdrop", "comet", 0).unwrap();
    assert_eq!(image::load_from_memory(&hero.bytes).unwrap().width(), 1920);
    let logo = app.engine.picture("logo", "comet", 0).unwrap();
    let logo = image::load_from_memory(&logo.bytes).unwrap();
    assert!(logo.width() == 900 && logo.color().has_alpha());

    // What the library says itself is not replaced.
    let mine = app.engine.details("mine").unwrap();
    assert_eq!((&*mine.developer, mine.release_year), ("Me", 1997));
    assert_eq!((&*mine.description, mine.page), ("As I say.", 0));

    // A box of another shape is better than nothing, and nothing than a guess.
    assert!(!app.cover("golf").is_empty());
    assert!(app.cover("own").is_empty());
    assert!(app.cover("older").is_empty());
    assert!(app.engine.details("own").unwrap().developer.is_empty());

    // No service but the store is sent anything of yours.
    for request in &*app.network.asked.lock().unwrap() {
        assert!(
            !request.url.as_str().contains("My%20Own"),
            "{}",
            request.url
        );
        assert!(!request.url.as_str().contains("steamgriddb"));
        assert!(
            request
                .headers
                .iter()
                .all(|(name, _)| name.starts_with("Accept"))
        );
    }

    // It is all still there the next time, and nobody is asked again.
    let count = app.network.count();
    let again = App::open(app.root.clone(), app.network.clone(), None);
    assert_eq!(again.engine.details("comet").unwrap().genre, "Platform");
    again.engine.find_portraits();
    assert_eq!(again.portraits().await, "Your artwork is up to date.");
    assert_eq!(app.network.count(), count);
}

/// Releases with one product code are one game, unless they are known as two.
#[tokio::test(flavor = "multi_thread")]
async fn a_game_has_the_art_of_its_other_countries() {
    let app = n64(json!([
        { "id": "suisei", "title": "Kami no Suisei", "collection": "n64" },
        { "id": "tsuki", "title": "Tsuki", "collection": "n64" },
    ]));
    free_services(&app.network);
    let entity = "http://www.wikidata.org/entity";
    let rows = format!(
        "k,g,l\r\n1,{entity}/Q10,Paper Comet: Dusk\r\n1,{entity}/Q11,Moon Golf\r\n\
         1,{entity}/Q12,Tsuki\r\nP178,{entity}/Q10,Dusk Works\r\n"
    );
    app.network.put("https://query.wikidata.org/sparql", rows);
    let list = [
        ("Paper Comet - Dusk (USA)", "NUS-NPCE-USA"),
        ("Kami no Suisei (Japan)", "NUS-NPCJ-JPN"),
        ("Moon Golf (USA)", "NUS-NMGE-USA"),
        ("Tsuki (Japan)", "NUS-NMGJ-JPN"),
    ]
    .map(|(name, code)| format!("\ngame (\n\tname \"{name}\"\n\tserial \"{code}\"\n)"));
    app.network.put(
        "https://raw.githubusercontent.com/libretro/libretro-database/master/metadat/\
         no-intro/Nintendo%20-%20Nintendo%2064.dat",
        list.concat(),
    );
    app.engine.begin();
    app.portraits().await;
    let developer = |id: &str| app.engine.details(id).unwrap().developer;
    assert_eq!(developer("suisei"), "Dusk Works");
    assert!(!app.cover("golf").is_empty());
    assert!(app.cover("tsuki").is_empty());
}

/// A native version is known by the game it is made from, also without it.
#[tokio::test(flavor = "multi_thread")]
async fn a_port_has_the_art_of_its_game() {
    let dir = tempfile::tempdir().unwrap();
    let network = Arc::new(Pages::default());
    let list = |system: &str, names: &[&str]| {
        let links = names.iter().map(|n| format!("<a href=\"{n}.png\">"));
        let address = format!("https://thumbnails.libretro.com/{system}/Named_Boxarts/");
        network.put(address, links.collect::<String>());
    };
    let n64 = "Nintendo%20-%20Nintendo%2064";
    list(
        n64,
        &[
            "Moon%20Golf%20(USA)",
            "Comet%20Quest%20-%20Mask%20of%20Dusk%20(USA)",
        ],
    );
    list("Microsoft%20-%20Xbox", &["Moon%20Golf%20(USA)"]);
    let boxed = "Comet%20Quest%20-%20Mask%20of%20Dusk%20(USA)";
    let boxed = format!("https://thumbnails.libretro.com/{n64}/Named_Boxarts/{boxed}.png");
    network.put(boxed, png(512, 360));

    let lookup = Lookup::new(
        dir.path().join("d.json"),
        dir.path().join("n"),
        network.clone(),
    );
    let of = async |title: &str, years| {
        let name = Name {
            years,
            ..name(title)
        };
        lookup.original(&[name]).await.unwrap()
    };
    let game = |console: &str, title: &str| Some((console.to_owned(), title.to_owned()));
    let mask = game("n64", "Comet Quest - Mask of Dusk");
    assert_eq!(of("Mask of Dusk", None).await, mask);
    assert_eq!(
        of("Comet Quest: Mask of Dusk", Some((1996, 2002))).await,
        mask
    );
    // Two games of one name, until the console is known.
    assert_eq!(of("Moon Golf", None).await, None);
    assert_eq!(
        of("Moon Golf", Some((2001, 2008))).await,
        game("xbox", "Moon Golf")
    );
    // A part of the name is not enough.
    assert_eq!(of("Dusk", None).await, None);
    assert_eq!(of("Comet Quest", None).await, None);

    let art = art_in(dir.path(), &network);
    let names = [name("Mask of Dusk")];
    assert!(art.find(&names).await.is_some(), "no match at SteamGridDB");
    assert!(art.version(&names).starts_with("g-"));
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_asked_when_it_is_turned_off() {
    let app = n64(json!([]));
    app.engine.set_preference("findArtwork", false.into());
    app.engine.begin();
    assert!(!app.engine.portraits().view().busy);
    // By hand it still can be.
    free_services(&app.network);
    app.engine.find_portraits();
    assert!(app.portraits().await.starts_with("Found"));
}

#[tokio::test(flavor = "multi_thread")]
async fn no_answer_is_not_a_miss() {
    let app = n64(json!([]));
    app.network.say(Some(500));
    app.engine.find_portraits();
    assert!(app.portraits().await.contains("could not be"));
    app.network.say(None);
    free_services(&app.network);
    app.engine.find_portraits();
    assert!(app.portraits().await.starts_with("Found 2 covers"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_ends_the_search_and_blames_no_game() {
    let app = App::new(json!([
        { "id": "one", "title": "One", "collection": "a" },
        { "id": "two", "title": "Two", "collection": "a" },
    ]));
    app.engine.portraits().set_key(KEY).unwrap();
    for (status, says) in [(401, "rejected"), (429, "slow down")] {
        app.network.say(Some(status));
        app.engine.find_portraits();
        assert!(app.portraits().await.contains(says));
    }
    // They may have gone at the same time, but each only once.
    assert!((2..=4).contains(&app.network.count()));
    assert!(!app.root.join("config/portraits.json").exists());

    app.network.silent.store(true, Relaxed);
    app.engine.find_portraits();
    app.engine.portraits().stop();
    assert_eq!(app.engine.portraits().view().status, "Stopped.");
    app.engine.portraits().set_key("").unwrap();
    app.engine.find_portraits();
    // Nobody else knows this console, so without a key nobody is asked.
    assert_eq!(app.portraits().await, "Your artwork is up to date.");
}

#[tokio::test(flavor = "multi_thread")]
async fn iidb_is_asked_only_when_you_search() {
    let app = App::new(json!([{ "id": "sample", "title": "Sample", "collection": "a" }]));
    let search = app.engine.iidb();
    search.search("sample", "Sample");
    assert!(search.view().status.contains("key"));
    assert!(search.set_key("invalid key").is_err());
    search.set_key("sample-session-key").unwrap();
    assert_eq!(app.network.count(), 0);

    let results = r#"{"results":[{"parent_id":7,"name":"Sample","primary_platform":"NES"}]}"#;
    app.network.put(format!("{IIDB}/search/parents"), results);
    let art = "https://assets.iisu.network/sample.png";
    let items =
        json!({ "items": [{ "url": "http://x/" }, { "url": art, "file_size_bytes": 1200 }] });
    let gallery = format!("{IIDB}/assets/parents/7/gallery");
    app.network.put(gallery, items.to_string());
    app.network.put(art, png(16, 24));

    search.search("sample", "Name + Demo & Test");
    app.iidb().await;
    assert!(search.view().choosing_title && search.view().results.len() == 1);
    let asked = app.network.asked.lock().unwrap()[0].url.clone();
    let title = asked.query_pairs().find(|(k, _)| k == "q").unwrap().1;
    assert_eq!(title, "Name + Demo & Test");

    search.open(0);
    app.iidb().await;
    assert!(!search.view().choosing_title);
    app.until("previewed", || !search.view().results[0].preview.is_empty())
        .await;
    let preview = search.view().results[0].preview.clone();
    assert!(app.engine.picture("iidb", &preview, 0).is_some());
    assert_eq!(app.network.count(), 3);

    search.choose(0);
    // Closing the picker must not lose the cover that was chosen.
    search.clear();
    app.until("saved", || {
        app.engine.details("sample").is_some_and(|d| d.own_cover)
    })
    .await;
    assert_eq!(app.network.count(), 4);
    app.network.check("X-API-Key", "sample-session-key", IIDB);
    assert!(app.engine.picture("iidb", &preview, 0).is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn iidb_explains_a_refusal() {
    let app = App::new(json!([{ "id": "sample", "title": "Sample", "collection": "a" }]));
    let search = app.engine.iidb();
    search.set_key("fixture-only").unwrap();
    app.network.say(Some(403));
    search.search("sample", "Sample");
    app.iidb().await;
    assert!(search.view().has_key && search.view().status.contains("account"));
    search.set_art(ArtKind::OriginalBox);
    assert_eq!(search.view().art, ArtKind::OriginalBox);
    app.network.say(Some(401));
    search.search("sample", "Sample");
    app.iidb().await;
    let shown = search.view();
    assert!(!shown.has_key && shown.results.is_empty() && shown.status.contains("rejected"));
    search.open(0);
    assert_eq!(app.network.count(), 2);
    // The key is never written down, and neither is anything else.
    assert!(!app.root.join("config").exists());
}

#[test]
fn your_own_picture_becomes_the_cover_and_back() {
    let app = App::new(json!([
        { "id": "one", "title": "One", "collection": "a", "assets": { "boxFront": "tall.png" } },
    ]));
    let downloads = app.root.join("home/Downloads");
    fs::create_dir_all(&downloads).unwrap();
    fs::write(downloads.join("mine.png"), png(20, 30)).unwrap();
    fs::write(downloads.join("fake.png"), "<svg/>").unwrap();
    let folder = app.engine.pictures().browse(Some(Place::Downloads));
    let row = |name: &str| folder.entries.iter().position(|e| e.name == name).unwrap();
    let file = |row: usize| format!("{}/{row}", folder.token);
    assert!(
        app.engine
            .picture("file", &file(row("mine.png")), 0)
            .is_some()
    );
    assert!(
        app.engine
            .picture("file", &file(row("fake.png")), 0)
            .is_none()
    );
    assert!(app.engine.picture("file", "../../etc/passwd", 0).is_none());

    let before = app.cover("one");
    app.engine
        .set_cover("one", folder.token, row("mine.png"))
        .unwrap();
    assert_ne!(app.cover("one"), before);
    let refused = app.engine.set_cover("one", folder.token, row("fake.png"));
    assert!(refused.unwrap_err().contains("corrupt"));
    assert!(app.engine.set_cover("one", folder.token + 1, 0).is_err());
    assert!(app.engine.details("one").unwrap().own_cover);
    app.engine.reset_cover("one").unwrap();
    assert_eq!(app.cover("one"), before);
    assert_eq!(fs::read(downloads.join("mine.png")).unwrap(), png(20, 30));
}

#[test]
fn collections_follow_the_library() {
    let app = App::new(json!([
        { "id": "one", "title": "One", "collection": "a", "assets": { "boxFront": "tall.png" } },
    ]));
    assert!(!app.engine.collections().loaded);
    let catalogue = r#"{"franchises":{"S":[{"id":"1","name":"One","console":"a"},
        {"id":"2","name":"Two","console":"a","cover":"square.png"}]}}"#;
    fs::write(app.root.join("catalogue.json"), catalogue).unwrap();
    app.engine.refresh();
    let shown = app.engine.collections();
    assert_eq!((shown.owned, shown.total), (1, 2));
    assert_eq!(shown.releases[0].game, "one");
    assert_eq!(shown.releases[0].cover, app.cover("one"));
    for id in ["1", "2"] {
        assert!(app.engine.picture("release", id, 100).is_some());
    }
    app.engine.decide("2", Decision::Wishlist(true));
    let wanted = app.engine.releases(&ReleaseQuery {
        have: Have::Wishlist,
        ..Default::default()
    });
    assert_eq!(wanted.ids, ["2"]);
    let saved = state_file::read(&app.root.join("config/collections.json")).unwrap();
    assert_eq!(saved["wishlist"], json!(["2"]));
}

fn name(title: &str) -> Name {
    Name {
        title: title.into(),
        key: alike(title),
        years: None,
    }
}

fn art_in(root: &std::path::Path, network: &Arc<Pages>) -> Art {
    let covers = Arc::new(Covers::new(root.join("own"), root.join("drawn")));
    let silent = || Box::new(|_| ());
    let finder = Finder::new(
        root,
        covers,
        Lookup::new(
            root.join("details.json"),
            root.join("names"),
            network.clone(),
        ),
        network.clone(),
        silent(),
        Box::new(|_| ()),
        Box::new(|| ()),
    );
    finder.set_key(KEY).unwrap();
    Art::new(&root.join("cache"), finder)
}

#[tokio::test(flavor = "multi_thread")]
async fn projects_of_one_game_share_its_cover() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("cache/rift/project-covers");
    fs::create_dir_all(&old).unwrap();
    let network = Arc::new(Pages::default());
    let found = r#"{"data":[{"id":6,"name":"Star Quest: Dusk"},{"id":7,"name":"Star Quest"}]}"#;
    network.put(
        format!("{GRID}/search/autocomplete/Star%20Quest:%20Dusk"),
        found,
    );
    network.put(format!("{GRID}/search/autocomplete/Dusk%20Quest"), found);
    let page = "https://cdn2.steamgriddb.com/grid/en.png";
    let grids = json!({ "data": [{ "url": page, "language": "en" }] });
    network.put(format!("{GRID}/grids/game/6"), grids.to_string());
    network.put(page, png(600, 900));

    let art = art_in(dir.path(), &network);
    assert!(!old.exists(), "the covers of before are gone");
    let names = [name("Dusk Quest"), name("Star Quest: Dusk")];
    assert_eq!(art.version(&names), "wanted");
    // At once, from several projects of the same game.
    let (a, b, c) = tokio::join!(art.find(&names), art.find(&names), art.look(&names));
    assert!(a.is_some() && a == b && c);
    assert_eq!(art.version(&names), "g6");
    // Two searches, the list of covers and the cover.
    let to_steamgriddb = || {
        let asked = network.asked.lock().unwrap();
        let to = |r: &&Request| r.url.as_str().contains("steamgriddb");
        asked.iter().filter(to).count()
    };
    assert_eq!(to_steamgriddb(), 4);
    assert_eq!(art.find(&names[1..]).await, a, "another name for it");
    assert_eq!(to_steamgriddb(), 4);

    // Without a match there is no cover, least of all one of another game.
    assert_eq!(art.find(&names[..1]).await, None);
    assert_eq!(art.version(&names[..1]), "");
    assert_eq!(art.version(&[]), "");
    // The next run knows all of this.
    let art = art_in(dir.path(), &network);
    assert_eq!(art.version(&names), "g6");
    assert_eq!(art.find(&names).await, a);
    assert_eq!(art.find(&names[..1]).await, None);
    assert_eq!(to_steamgriddb(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_gives_steamgriddb_a_rest_and_is_no_answer() {
    let dir = tempfile::tempdir().unwrap();
    let network = Arc::new(Pages::default());
    let art = art_in(dir.path(), &network);
    let names = [name("Star Quest"), name("Quest")];
    network.say(Some(429));
    assert!(!art.look(&names).await);
    assert!(!art.look(&names).await && art.find(&names).await.is_none());
    assert_eq!(network.count(), 1, "nothing more is asked");
    assert_eq!(art.version(&names), "wanted", "it may still exist");
    // An empty page, or one of whoever stands in front, is no answer either.
    network.say(Some(200));
    art.wake();
    assert!(!art.look(&names).await);
    assert_eq!((network.count(), &*art.version(&names)), (2, "wanted"));
    network.say(None);
    network.put(format!("{GRID}/search/autocomplete/Star%20Quest"), "{}");
    network.put(format!("{GRID}/search/autocomplete/Quest"), "{}");
    art.wake();
    assert!(art.look(&names).await);
    assert_eq!(art.version(&names), "");
}

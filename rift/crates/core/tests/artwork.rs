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
    assert_eq!(status, "1 new portrait cover, 1 not found.");
    // Three for the one that was found, one for the one that was not.
    assert_eq!(ours(), 4);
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
    assert_eq!(again.portraits().await, "Your covers are up to date.");
    assert_eq!(ours(), 4);
    assert!(!format!("{:?}", again.engine.snapshot()).contains(KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_ends_the_search_and_blames_no_game() {
    let app = App::new(json!([
        { "id": "one", "title": "One", "collection": "a" },
        { "id": "two", "title": "Two", "collection": "a" },
    ]));
    app.engine.portraits().set_key(KEY).unwrap();
    for (n, status, says) in [(1, 401, "rejected"), (2, 429, "slow down")] {
        app.network.say(Some(status));
        app.engine.find_portraits();
        assert!(app.portraits().await.contains(says));
        assert_eq!(app.network.count(), n);
    }
    assert!(!app.root.join("config/portraits.json").exists());

    app.network.silent.store(true, Relaxed);
    app.engine.find_portraits();
    app.engine.portraits().stop();
    assert_eq!(app.engine.portraits().view().status, "Stopped.");
    app.engine.portraits().set_key("").unwrap();
    app.engine.find_portraits();
    assert!(!app.engine.portraits().view().busy);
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
    let finder = Finder::new(root, covers, network.clone(), silent(), Box::new(|_| ()));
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
    assert_eq!(network.count(), 4);
    assert_eq!(art.find(&names[1..]).await, a, "another name for it");
    assert_eq!(network.count(), 4);

    // Without a match there is no cover, least of all one of another game.
    assert_eq!(art.find(&names[..1]).await, None);
    assert_eq!(art.version(&names[..1]), "");
    assert_eq!(art.version(&[]), "");
    // The next run knows all of this.
    let art = art_in(dir.path(), &network);
    assert_eq!(art.version(&names), "g6");
    assert_eq!(art.find(&names).await, a);
    assert_eq!(art.find(&names[..1]).await, None);
    assert_eq!(network.count(), 4);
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

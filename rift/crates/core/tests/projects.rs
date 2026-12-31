#![cfg(unix)]
//! Finding a project nobody told Rift about, setting it up the way its own
//! file asks for, playing, updating and removing it. GitHub is pretended.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rift_core::Host;
use rift_core::engine::{Engine, Event};
use rift_core::library::Source;
use rift_core::network::{Answer, Network, Reply, Request};
use rift_core::projects::builds::System;
use rift_core::projects::manager::{
    Account, ProjectChange, ProjectDetails, ProjectQuery, Scope, Work,
};
use rift_core::projects::matching::Evidence;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

const TOKEN: &str = "ghp_0123456789abcdefghij";
const GAME: &str = "#!/bin/sh
echo \"$@\" > \"$RECOMPLAUNCHER_DATA/told\"
mkdir -p \"$RECOMPLAUNCHER_DATA/saves\"
echo progress >> \"$RECOMPLAUNCHER_DATA/saves/1\"
exit 7
";
/// Tries to leave its sandbox before it does what it is there for.
const SETUP: &str = "#!/bin/sh
echo broken > \"$2\"
echo out > \"$HOME/escaped\"
if [ -e \"$RECOMPLAUNCHER_DATA/refuse\" ]; then
    echo \"wrong-input game This one is too old.\"
    exit 1
fi
echo \"progress 0.5 Halfway\"
mkdir -p \"$RECOMPLAUNCHER_DATA/build\"
cat \"$2\" > \"$RECOMPLAUNCHER_DATA/build/made\"
echo \"$@\" > \"$RECOMPLAUNCHER_DATA/build/words\"
";

fn manifest() -> Value {
    json!({
        "format": 1, "name": "Star Port", "unknown": [1, 2],
        "inputs": [
            { "id": "game", "label": "Your cartridge", "formats": [{ "type": "file", "extensions": ["gba"] }],
              "check": { "ids": ["BSTE"] } },
            { "id": "dlc", "label": "The add-on", "role": "dlc", "optional": true, "into": "extra" },
        ],
        "start": { "program": ["star.exe", "star.sh"], "args": ["--rom={input:game}", "--dlc={input:dlc}"],
                   "env": { "LD_PRELOAD": "/evil.so" } },
        "prepare": { "program": ["setup.sh"], "args": ["--game", "{input:game}"],
                     "done": ["{data}/build/made"],
                     "options": [{ "id": "extra", "label": "Extra", "args": ["--extra"],
                                   "license": { "name": "Its licence", "url": "https://example.com" } }] },
        "config": [{ "format": "ini", "file": [{ "path": "star.ini" }], "always": { "Main/launcher": "1" },
                     "game_path": "Main/rom" }],
        "settings": [
            { "id": "size", "label": "Size", "choices": [
                { "label": "Small", "set": { "Main/size": "1" } }, { "label": "Large", "set": { "Main/size": "2" } }] },
            { "id": "skip", "label": "Skip", "in": "args", "choices": [
                { "label": "No", "args": [] }, { "label": "Yes", "args": ["--skip"] }] },
        ],
        "saves": ["{data}/saves"],
        "exit_codes": { "7": "ok" },
    })
}

#[derive(Default)]
struct GitHub {
    node: Mutex<Value>,
    file: Mutex<(String, Vec<u8>)>,
    asked: Mutex<Vec<String>>,
}

impl GitHub {
    /// Publish a release with these files in one folder.
    fn publish(&self, tag: &str, published: &str, files: &[(&str, &str)], digest: bool) {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().join("Star");
        for (name, text) in files {
            let path = top.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let archive = dir.path().join("a.tar.gz");
        let mut tar = Command::new("tar");
        tar.arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(dir.path())
            .arg("Star");
        assert!(tar.status().unwrap().success());
        let bytes = fs::read(archive).unwrap();
        let hash: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let url = format!(
            "https://github.com/someone/StarPort/releases/download/{tag}/star-linux-x64.tar.gz"
        );
        *self.node.lock().unwrap() = json!({
            "id": "R_1", "databaseId": 77, "nameWithOwner": "someone/StarPort",
            "description": "Native port of Star Game (GBA)", "stargazerCount": 3,
            "repositoryTopics": { "nodes": [] }, "licenseInfo": { "spdxId": "MIT" },
            "manifest": { "text": manifest().to_string() },
            "releases": { "nodes": [{ "tagName": tag, "publishedAt": published, "isPrerelease": false,
                "releaseAssets": { "nodes": [{ "name": "star-linux-x64.tar.gz", "size": bytes.len(),
                    "digest": digest.then(|| format!("sha256:{hash}")), "downloadUrl": url }] } }] },
        });
        *self.file.lock().unwrap() = (url, bytes);
    }

    fn answer(&self, request: &Request) -> Option<Vec<u8>> {
        let url = request.url.as_str();
        let file = self.file.lock().unwrap().clone();
        if url == file.0 {
            // The token is for GitHub's questions only.
            assert!(!request.headers.iter().any(|(n, _)| *n == "authorization"));
            return Some(file.1);
        }
        if let Some((_, words)) = request.url.query_pairs().find(|(name, _)| name == "q") {
            let node = self.node.lock().unwrap().clone();
            let hit = words.contains("\"native port\"") && !words.contains("fork:only");
            self.asked.lock().unwrap().push(words.into_owned());
            let item = json!({ "id": 77, "node_id": "R_1", "full_name": "someone/StarPort",
                "description": node["description"], "fork": false });
            let items = if hit { vec![item] } else { vec![] };
            return Some(
                json!({ "total_count": items.len(), "items": items })
                    .to_string()
                    .into(),
            );
        }
        let token = format!("Bearer {TOKEN}");
        let signed = request
            .headers
            .iter()
            .any(|(n, v)| *n == "authorization" && *v == token);
        if url != "https://api.github.com/graphql" || !signed {
            return Some(b"{\"items\":[]}".to_vec());
        }
        let node = self.node.lock().unwrap().clone();
        Some(json!({ "data": { "nodes": [node] } }).to_string().into())
    }
}

impl Network for GitHub {
    fn get(&self, request: Request) -> Answer<'_> {
        let page = self.answer(&request);
        Box::pin(async move {
            let (sender, body) = mpsc::channel(1);
            let status = if page.is_some() { 200 } else { 404 };
            tokio::spawn(async move { sender.send(Ok(page.unwrap_or_default())).await });
            Ok(Reply {
                status,
                wait: None,
                body,
            })
        })
    }
}

struct Setup {
    engine: Arc<Engine>,
    events: Arc<Mutex<Vec<Event>>>,
    network: Arc<GitHub>,
    root: PathBuf,
    game: String,
    _dir: tempfile::TempDir,
}

async fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for folder in ["roms", "config"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    let mut rom = vec![0; 0xAC];
    rom.extend(b"BSTE01\x96");
    rom.resize(0x400, 0);
    fs::write(root.join("roms/Star Game (USA).gba"), rom).unwrap();
    let config = json!({ "systems": [{ "id": "gba", "name": "GBA", "directory": root.join("roms"),
        "extensions": ["gba"], "emulator": { "program": "/bin/true", "arguments": ["{file.path}"] } }]});
    let library = root.join("config/library.json");
    fs::write(&library, config.to_string()).unwrap();
    let data = root.join(".local/share");
    let host = Host {
        home: root.clone(),
        config_home: root.join(".config"),
        cache_home: root.join(".cache"),
        store: data.join("emulators"),
        data_home: data,
        path: vec!["/usr/bin".into()],
        proc: "/proc".into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        ..Default::default()
    };
    let network = Arc::new(GitHub::default());
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let engine = Engine::open_with(
        host,
        root.join("config"),
        Source::Config(library),
        Arc::new(move |e| sink.lock().unwrap().push(e)),
        network.clone(),
    )
    .unwrap();
    let game = engine.snapshot().games[0].id.clone();
    let s = Setup {
        engine,
        events,
        network,
        root,
        game,
        _dir: dir,
    };
    s.publish("v1", "2026-01-01T00:00:00Z", true);
    let revision = s.engine.projects().view().revision;
    s.engine.begin();
    s.until("the library is known", |s| {
        s.engine.projects().view().revision >= revision + 2
    })
    .await;
    s
}

impl Setup {
    fn publish(&self, tag: &str, published: &str, digest: bool) {
        let file = manifest().to_string();
        let files = [
            ("recomplauncher.json", &*file),
            ("star.sh", GAME),
            ("setup.sh", SETUP),
            ("star.ini", "[Main]\nsize=1\n"),
        ];
        self.network.publish(tag, published, &files, digest);
    }
    fn heard(&self, text: &str) -> bool {
        self.events.lock().unwrap().iter().any(|e| match e {
            Event::Notice { text: t } => t.contains(text),
            Event::LaunchProblem { problem, .. } => problem.message.contains(text),
            _ => false,
        })
    }
    async fn until(&self, what: &str, test: impl Fn(&Self) -> bool) {
        for _ in 0..500 {
            if test(self) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let events = self.events.lock().unwrap();
        let notices: Vec<_> = events
            .iter()
            .filter(|e| matches!(e, Event::Notice { .. } | Event::LaunchProblem { .. }))
            .collect();
        panic!(
            "never happened: {what}; {:?} {notices:?}",
            self.engine.projects().view()
        );
    }
    async fn discover(&self) {
        self.engine
            .projects()
            .sign_in(Account::Token, TOKEN)
            .unwrap();
        self.until("the search", |s| !s.engine.projects().view().searching)
            .await;
        assert_eq!(self.engine.projects().view().error, "");
    }
    fn details(&self) -> ProjectDetails {
        self.engine.project_details("77", &self.game).unwrap()
    }
    async fn work(&self, work: Work) {
        self.engine.projects().start("77", work);
        self.until("the change", |s| !s.engine.projects().busy("77"))
            .await;
    }
    async fn install(&self) {
        let game = self.game.clone();
        self.work(Work::Install {
            system: System::Linux,
            game,
        })
        .await;
    }
    fn home(&self) -> PathBuf {
        self.root.join(".local/share/rift/projects/starport-77")
    }
    async fn play(&self) {
        self.engine.launch(&self.game, None, false);
        self.until("the end", |s| !s.engine.is_playing()).await;
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default().trim().into()
}

#[tokio::test(flavor = "multi_thread")]
async fn discovers_sets_up_plays_updates_and_removes() {
    let s = setup().await;
    s.discover().await;
    let list = s.engine.query_projects(&ProjectQuery::default());
    assert_eq!(list.total, 1);
    let row = &list.items[0];
    assert_eq!(
        (row.title.as_str(), row.refusal.as_str()),
        ("Star Port", "")
    );
    assert_eq!(row.games[0].evidence, Evidence::Id);
    assert!(s.details().inputs[0].required && s.details().installed_version.is_empty());

    // Nothing has to be asked, so it is ready at once.
    s.install().await;
    s.until("it is ready", |s| s.heard("ready to play")).await;
    let details = s.details();
    assert!(!details.needs_setup, "{details:?}");
    assert_eq!(details.installed_version, "v1");
    let game = s.engine.details(&s.game).unwrap();
    assert_eq!(game.preferred, details.option);
    assert_eq!(game.options[1].problem, "");
    assert_eq!(s.engine.snapshot().games.len(), 1);
    // The setup step had your copy, and could change nothing outside.
    let rom = s.root.join("roms/Star Game (USA).gba");
    assert_eq!(
        fs::read(&rom).unwrap(),
        fs::read(s.home().join("data/build/made")).unwrap()
    );
    assert!(!s.root.join("escaped").exists());
    assert!(
        !read(&s.home().join("data/build/words")).contains("--extra"),
        "nobody agreed"
    );

    // Settings go to its file, or along with the start.
    let change = |c| s.engine.projects().change("77", c).unwrap();
    change(ProjectChange::Setting {
        id: "size".into(),
        value: "Large".into(),
    });
    change(ProjectChange::Setting {
        id: "skip".into(),
        value: "Yes".into(),
    });
    assert_eq!(s.details().settings[0].value, "Large");
    s.play().await;
    let told = read(&s.home().join("data/told"));
    assert_eq!(told, format!("--rom={} --skip", rom.display()));
    let ini = read(&s.home().join("app/star.ini"));
    assert!(
        ini.contains("size=2") && ini.contains("launcher=1"),
        "{ini}"
    );
    assert!(!s.heard("status 7"), "that is how it ends");
    assert_eq!(s.details().saves, 1);
    assert_eq!(s.details().backups[0].reason, "After playing");

    // An update keeps settings, saves and files, and sets up again.
    s.publish("v2", "2026-02-01T00:00:00Z", true);
    s.engine.projects().search();
    s.until("the update", |s| s.engine.projects().view().updates == 1)
        .await;
    s.until("the search", |s| !s.engine.projects().view().searching)
        .await;
    // What was looked at before is only asked for what is new.
    let asked = s.network.asked.lock().unwrap().clone();
    assert!(asked.iter().any(|q| q.contains("pushed:>=")), "{asked:?}");
    s.work(Work::Update).await;
    let details = s.details();
    assert_eq!(
        (details.installed_version.as_str(), details.needs_setup),
        ("v2", true)
    );
    assert_eq!(details.settings[0].value, "Large");
    assert_eq!(read(&s.home().join("data/saves/1")), "progress");
    assert!(
        s.engine.details(&s.game).unwrap().options[1]
            .problem
            .contains("set up")
    );
    let game = s.game.clone();
    s.work(Work::SetUp {
        game,
        edition: String::new(),
    })
    .await;
    assert!(!s.details().needs_setup);

    s.work(Work::Uninstall).await;
    assert_eq!(s.engine.details(&s.game).unwrap().options.len(), 1);
    assert_eq!(read(&s.home().join("data/saves/1")), "progress");
    assert!(rom.exists() && !s.home().join("app/star.sh").exists());
    // Installed again, it goes on where it was.
    s.install().await;
    s.until("the end", |s| !s.details().needs_setup).await;
    assert_eq!(read(&s.home().join("data/saves/1")), "progress");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_can_refuse_a_file() {
    let s = setup().await;
    s.discover().await;
    fs::create_dir_all(s.home().join("data")).unwrap();
    fs::write(s.home().join("data/refuse"), "").unwrap();
    s.install().await;
    let details = s.details();
    assert!(details.needs_setup);
    let check = details.inputs[0].check.clone().unwrap();
    assert_eq!(check.text, "This one is too old.");
    // A file of another kind does not get that far.
    let other = s.root.join("save");
    fs::write(&other, "x").unwrap();
    let path = Some(other.to_string_lossy().into_owned());
    let refused = s.engine.projects().change(
        "77",
        ProjectChange::Input {
            id: "game".into(),
            path,
        },
    );
    assert!(refused.unwrap_err().contains(".gba"));
    // Files that belong inside are copied there.
    let extra = s.root.join("addon.bin");
    fs::write(&extra, "more").unwrap();
    let path = Some(extra.to_string_lossy().into_owned());
    let change = ProjectChange::Input {
        id: "dlc".into(),
        path,
    };
    s.engine.projects().change("77", change).unwrap();
    fs::remove_file(s.home().join("data/refuse")).unwrap();
    let game = s.game.clone();
    s.work(Work::SetUp {
        game,
        edition: String::new(),
    })
    .await;
    assert_eq!(read(&s.home().join("app/extra/addon.bin")), "more");
    assert!(!s.details().needs_setup);
    s.play().await;
    assert!(read(&s.home().join("data/told")).contains("--dlc=/"));
}

#[tokio::test(flavor = "multi_thread")]
async fn does_not_install_what_cannot_be_trusted() {
    let s = setup().await;
    s.publish("v1", "2026-01-01T00:00:00Z", false);
    s.discover().await;
    let list = s.engine.query_projects(&ProjectQuery {
        scope: Scope::All,
        text: "someone/starport".into(),
        ..Default::default()
    });
    assert!(list.items[0].refusal.contains("no checksum"));
    s.install().await;
    assert!(s.heard("no checksum") && !s.home().join("app").exists());

    // The right name and size, but other contents.
    s.publish("v2", "2026-02-01T00:00:00Z", true);
    s.network.file.lock().unwrap().1[20] ^= 1;
    s.engine.projects().search();
    s.until("the search", |s| !s.engine.projects().view().searching)
        .await;
    s.install().await;
    assert!(s.heard("does not match its published checksum"));

    // Nothing in it is a program for this computer.
    s.network.publish(
        "v3",
        "2026-03-01T00:00:00Z",
        &[("star", "text"), ("b/readme", "x")],
        true,
    );
    s.engine.projects().search();
    s.until("the search", |s| !s.engine.projects().view().searching)
        .await;
    s.install().await;
    assert!(s.heard("no program for this computer"));
    assert!(s.engine.projects().installed("77").is_none());
}

#![cfg(unix)]
//! The whole core together, against a library in a temporary folder.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rift_core::engine::{Engine, Event};
use rift_core::library::Source;
use rift_core::native::{NativeVersion, Runner};
use rift_core::query::GameQuery;
use rift_core::store::Status;
use rift_core::{Host, state_file};
use serde_json::json;

struct Setup {
    engine: Arc<Engine>,
    events: Arc<Mutex<Vec<Event>>>,
    root: PathBuf,
    _dir: tempfile::TempDir,
}

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn setup(emulator: &str) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for folder in ["roms", "config", "data", "cache"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    for rom in ["Alpha (USA).bin", "Beta.bin"] {
        fs::write(root.join("roms").join(rom), "rom").unwrap();
    }
    script(&root.join("emulator"), emulator);
    let config = json!({ "systems": [{
        "id": "test", "name": "Test", "directory": "roms", "extensions": ["bin"],
        "emulator": { "program": root.join("emulator"), "arguments": ["{file.path}"] },
    }]});
    fs::write(
        root.join("config/library.json"),
        config
            .to_string()
            .replace("\"roms\"", &format!("{:?}", root.join("roms"))),
    )
    .unwrap();
    let host = Host {
        home: root.clone(),
        config_home: root.join("config"),
        data_home: root.join("data"),
        cache_home: root.join("cache"),
        store: root.join("data/emulators"),
        ..Default::default()
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let engine = Engine::open(
        host,
        root.join("config"),
        Source::Config(root.join("config/library.json")),
        Arc::new(move |e| sink.lock().unwrap().push(e)),
    )
    .unwrap();
    Setup {
        engine,
        events,
        root,
        _dir: dir,
    }
}

impl Setup {
    fn id(&self, title: &str) -> String {
        let snapshot = self.engine.snapshot();
        assert_eq!(snapshot.error, "");
        snapshot
            .games
            .into_iter()
            .find(|g| g.title == title)
            .expect(title)
            .id
    }

    async fn closed(&self) {
        for _ in 0..200 {
            if !self.engine.is_playing() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the game is still open");
    }

    fn problems(&self) -> Vec<String> {
        let events = self.events.lock().unwrap();
        events
            .iter()
            .filter_map(|e| match e {
                Event::LaunchProblem { problem, .. } => Some(problem.message.clone()),
                _ => None,
            })
            .collect()
    }
}

#[tokio::test]
async fn plays_one_game_at_a_time_and_keeps_the_time() {
    let s = setup("echo \"$1\" > \"${1%/roms/*}/played\"; exec sleep 60");
    let alpha = s.id("Alpha");
    s.engine.launch(&alpha, None, false);
    s.engine.launch(&s.id("Beta"), None, false);
    tokio::time::sleep(Duration::from_millis(5200)).await;
    assert_eq!(s.engine.snapshot().running.unwrap().game, alpha);
    let played = fs::read_to_string(s.root.join("played")).unwrap();
    assert!(played.trim().ends_with("/roms/Alpha (USA).bin"), "{played}");

    s.engine.stop();
    s.closed().await;
    assert_eq!(
        s.problems(),
        Vec::<String>::new(),
        "closing a game is not an error"
    );
    let game = s
        .engine
        .snapshot()
        .games
        .into_iter()
        .find(|g| g.id == alpha)
        .unwrap();
    assert_eq!((game.play_count, game.status), (1, Status::Playing));
    assert!(game.play_time >= 5 && game.last_played > 0);
    // The Qt application reads the same.
    let state = state_file::read(&s.root.join("config/state.json")).unwrap();
    assert_eq!(state[&alpha]["playCount"], 1);
}

#[tokio::test]
async fn explains_a_launch_that_fails() {
    let s = setup("exit 4");
    s.engine.launch(&s.id("Alpha"), None, false);
    s.closed().await;
    assert_eq!(s.problems(), ["emulator exited with status 4."]);
    assert_eq!(s.engine.snapshot().games[0].play_count, 0);

    fs::remove_file(s.root.join("roms/Beta.bin")).unwrap();
    s.engine.launch(&s.id("Beta"), None, false);
    assert!(!s.engine.is_playing());
    assert!(
        s.problems()[1].contains("missing or unreadable"),
        "{:?}",
        s.problems()
    );
}

#[tokio::test]
async fn native_versions_share_the_entry() {
    let s = setup("exit 1");
    let alpha = s.id("Alpha");
    let port = s.root.join("port");
    script(&port, "echo \"$@\" > \"$(dirname \"$0\")/native\"");
    let version = |program: &Path| NativeVersion {
        id: 0,
        game: alpha.clone(),
        name: " Alpha port ".into(),
        program: program.to_string_lossy().into(),
        arguments: vec!["--two words".into()],
        runner: Runner::Linux,
        proton: String::new(),
        port: String::new(),
    };
    assert!(
        s.engine
            .add_native(version(&s.root.join("missing")))
            .is_err()
    );
    s.engine.add_native(version(&port)).unwrap();
    let details = s.engine.details(&alpha).unwrap();
    assert_eq!(details.options.len(), 2);
    assert_eq!(details.options[1].name, "Alpha port");
    assert_eq!(
        details.preferred, "emulation",
        "adding a version changes nothing yet"
    );
    assert_eq!(s.engine.snapshot().games.len(), 2, "no second entry");

    s.engine
        .set_preferred(&alpha, &details.options[1].key)
        .unwrap();
    s.engine.launch(&alpha, None, false);
    s.closed().await;
    assert_eq!(
        fs::read_to_string(s.root.join("native")).unwrap(),
        "--two words\n"
    );

    let id = details.options[1].version.as_ref().unwrap().id;
    s.engine.remove_native(id).unwrap();
    assert!(port.exists(), "only the link goes");
    assert_eq!(s.engine.details(&alpha).unwrap().preferred, "emulation");
}

#[tokio::test]
async fn refreshing_keeps_the_library_when_it_fails() {
    let s = setup("exit 0");
    let alpha = s.id("Alpha");
    s.engine.set_favorite(&alpha, true);
    fs::write(s.root.join("roms/Gamma.bin"), "rom").unwrap();
    s.engine.refresh();
    let favourites = GameQuery {
        favourites: Some(true),
        ..Default::default()
    };
    assert_eq!(s.engine.query(&favourites), std::slice::from_ref(&alpha));
    assert_eq!(s.engine.snapshot().games.len(), 3);

    fs::write(s.root.join("config/library.json"), "{ nonsense").unwrap();
    s.engine.refresh();
    let after = s.engine.snapshot();
    assert_eq!(after.games.len(), 3);
    assert!(after.error.contains("not valid JSON"), "{}", after.error);
}

#[tokio::test]
async fn shares_preferences_and_progress_with_the_qt_application() {
    let s = setup("exit 0");
    let config = s.root.join("config");
    let alpha = s.id("Alpha");
    fs::write(
        config.join("memory.json"),
        r#"{ "coverSize": 3, "theirs": [1] }"#,
    )
    .unwrap();
    s.engine.set_preference("sortMode", "Title".into());
    let memory = state_file::read(&config.join("memory.json")).unwrap();
    assert_eq!(
        (&memory["coverSize"], &memory["theirs"], &memory["sortMode"]),
        (&json!(3), &json!([1]), &json!("Title"))
    );

    fs::write(
        config.join("state.json"),
        json!({ &alpha: { "favorite": true, "playCount": 9 } }).to_string(),
    )
    .unwrap();
    s.engine.sync_progress();
    let game = s
        .engine
        .snapshot()
        .games
        .into_iter()
        .find(|g| g.id == alpha)
        .unwrap();
    assert_eq!((game.favorite, game.play_count), (true, 9));
}

#[tokio::test]
async fn serves_pictures_by_name_only() {
    let s = setup("exit 0");
    let alpha = s.id("Alpha");
    for name in [
        "poster",
        "backdrop",
        "logo",
        "box",
        "shot/0",
        "shot/../../etc/passwd",
        "icon",
        "",
    ] {
        assert!(s.engine.picture(name, &alpha, 200).is_none(), "{name}");
    }
}

#[tokio::test]
async fn adds_the_games_of_a_folder() {
    let s = setup("true");
    for file in ["more/gba/Metroid.gba", "more/nes/Mario.nes"] {
        let file = s.root.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "rom").unwrap();
    }
    assert!(s.engine.add_games(&[]).is_err(), "nothing was chosen");
    let found = s.engine.find_games(&s.root.join("more")).unwrap();
    assert_eq!(found.consoles.len(), 2);
    let skip = ["nes".to_string()];
    // This computer can install nothing, and the plan says why.
    let plan = s.engine.plan_games(&skip).unwrap();
    assert!(plan.button.is_empty() && plan.body.contains("mGBA"));
    assert!(!plan.body.contains("Mesen"));
    s.engine.add_games(&skip).unwrap();
    s.id("Metroid");
    s.id("Alpha");
    assert_eq!(s.engine.snapshot().games.len(), 3);
}

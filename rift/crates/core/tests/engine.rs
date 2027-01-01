#![cfg(unix)]
//! The whole core together, against a library in a temporary folder.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rift_core::engine::{Engine, Event, Report};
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
    setup_with(emulator, None)
}

/// With `managed`, the emulator is one Rift knows, under this ID and name.
fn setup_with(emulator: &str, managed: Option<(&str, &str)>) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for folder in ["roms", "config", "data", "cache"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    for rom in ["Alpha (USA).bin", "Beta.bin"] {
        fs::write(root.join("roms").join(rom), "rom").unwrap();
    }
    let (id, program, player) = match managed {
        Some((id, name)) => (id, name, json!({ "id": id })),
        None => {
            let program = root.join("emulator");
            let player = json!({ "program": program, "arguments": ["{file.path}"] });
            ("test", "emulator", player)
        }
    };
    script(&root.join(program), emulator);
    let config = json!({ "systems": [{
        "id": id, "name": "Test", "directory": "roms", "extensions": ["bin", "gba", "iso"],
        "emulator": player,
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
        path: vec![root.clone()],
        proc: "/proc".into(),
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

    fn reports(&self) -> Vec<Option<Report>> {
        let events = self.events.lock().unwrap();
        let reports = events.iter().filter_map(|e| match e {
            Event::LaunchProblem { report, .. } => Some(report.clone()),
            _ => None,
        });
        reports.collect()
    }

    fn notices(&self) -> Vec<String> {
        let events = self.events.lock().unwrap();
        let notices = events.iter().filter_map(|e| match e {
            Event::Notice { text } => Some(text.clone()),
            _ => None,
        });
        notices.collect()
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
    let s = setup("echo starting; echo 'no graphics' >&2; exit 4");
    s.engine.launch(&s.id("Alpha"), None, false);
    s.closed().await;
    assert_eq!(s.problems(), ["emulator exited with status 4."]);
    assert_eq!(s.engine.snapshot().games[0].play_count, 0);
    let report = s.reports().remove(0).expect("it ran");
    assert!(report.command.ends_with("/roms/Alpha (USA).bin'"));
    assert!(report.output.contains("starting") && report.output.contains("no graphics"));

    fs::remove_file(s.root.join("roms/Beta.bin")).unwrap();
    s.engine.launch(&s.id("Beta"), None, false);
    assert!(!s.engine.is_playing());
    assert!(
        s.problems()[1].contains("missing or unreadable"),
        "{:?}",
        s.problems()
    );
    assert_eq!(s.reports()[1], None, "nothing was started");
}

/// A game for Rift's own mGBA, which adds a line to its save.
fn with_saves() -> (Setup, PathBuf, String) {
    let writes = "for last; do :; done; echo played >> \"${last%.gba}.sav\"";
    let s = setup_with(writes, Some(("mgba", "mgba-qt")));
    fs::write(s.root.join("roms/Saved (USA).gba"), "rom").unwrap();
    let save = s.root.join("roms/Saved (USA).sav");
    fs::write(&save, "start\n").unwrap();
    s.engine.refresh();
    let id = s.id("Saved");
    (s, save, id)
}

#[tokio::test]
async fn saves_are_backed_up_around_playing_when_you_ask() {
    let (s, save, id) = with_saves();
    let reasons = || -> Vec<String> {
        let backups = s.engine.game_saves(&id).unwrap().backups.into_iter();
        backups.map(|b| b.reason).collect()
    };
    s.engine.launch(&id, None, false);
    s.closed().await;
    assert_eq!(s.problems(), Vec::<String>::new());
    assert_eq!(reasons(), Vec::<String>::new(), "off until you turn it on");

    s.engine.emulators().set_back_up_saves(true);
    s.engine.launch(&id, None, false);
    s.closed().await;
    assert_eq!(reasons(), ["After playing", "Before playing"]);
    let found = s.engine.game_saves(&id).unwrap();
    assert!(!found.shared && found.files == 1, "{found:?}");

    s.engine
        .restore_game(&id, &found.backups[1].id)
        .await
        .unwrap();
    assert_eq!(fs::read_to_string(&save).unwrap(), "start\nplayed\n");
    s.engine
        .restore_game(&id, &found.backups[0].id)
        .await
        .unwrap();
    let text = fs::read_to_string(&save).unwrap();
    assert_eq!(text, "start\nplayed\nplayed\n", "a restore can be undone");
}

#[tokio::test]
async fn you_decide_when_saves_cannot_be_backed_up() {
    let (s, save, id) = with_saves();
    s.engine.emulators().set_back_up_saves(true);
    fs::create_dir_all(s.root.join("data/rift")).unwrap();
    fs::write(s.root.join("data/rift/backups"), "in the way").unwrap();
    s.engine.launch(&id, None, false);
    assert!(!s.engine.is_playing());
    assert!(s.problems()[0].contains("Could not back up the saves of Saved"));
    assert_eq!(fs::read_to_string(&save).unwrap(), "start\n");
    s.engine.launch(&id, None, true);
    s.closed().await;
    assert_eq!(fs::read_to_string(&save).unwrap(), "start\nplayed\n");
}

#[tokio::test]
async fn saves_stay_while_their_emulator_is_open() {
    let s = setup_with("exec sleep 60", Some(("ppsspp", "PPSSPPSDL")));
    let memory = s.root.join("config/ppsspp/PSP/SAVEDATA/GAME");
    fs::create_dir_all(&memory).unwrap();
    fs::write(memory.join("DATA"), "one").unwrap();
    fs::write(s.root.join("roms/Saved.iso"), "rom").unwrap();
    s.engine.refresh();
    let id = s.id("Saved");
    s.engine.back_up_game(&id).unwrap();
    let found = s.engine.game_saves(&id).unwrap();
    assert!(found.shared && found.backups.len() == 1, "{found:?}");
    let backup = &found.backups[0].id;

    fs::write(memory.join("DATA"), "two").unwrap();
    s.engine.launch(&id, None, false);
    assert!(s.engine.is_playing(), "{:?}", s.problems());
    let refused = s.engine.restore_game(&id, backup).await.unwrap_err();
    assert_eq!(refused, "Close PPSSPP first.");
    s.engine.stop();
    s.closed().await;
    s.engine.restore_game(&id, backup).await.unwrap();
    assert_eq!(fs::read_to_string(memory.join("DATA")).unwrap(), "one");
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
async fn a_missing_folder_leaves_the_other_consoles_alone() {
    let s = setup("exit 0");
    let alpha = s.id("Alpha");
    s.engine.set_favorite(&alpha, true);
    let file = s.root.join("config/library.json");
    let mut config: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let mut other = config["systems"][0].clone();
    other["id"] = "other".into();
    other["name"] = "Other".into();
    other["directory"] = s.root.join("drive").to_string_lossy().into();
    config["systems"].as_array_mut().unwrap().insert(0, other);
    fs::write(&file, config.to_string()).unwrap();

    s.engine.refresh();
    let snapshot = s.engine.snapshot();
    assert_eq!((snapshot.error.as_str(), snapshot.games.len()), ("", 2));
    assert!(snapshot.consoles[0].problem.contains("no such file"));
    assert_eq!(snapshot.consoles[1].problem, "");
    assert_eq!(
        s.notices().pop().unwrap(),
        "Could not open the games of Other"
    );

    // The drive is connected, and then the other one is not.
    fs::create_dir(s.root.join("drive")).unwrap();
    fs::write(s.root.join("drive/Delta.bin"), "rom").unwrap();
    s.engine.refresh();
    assert_eq!(s.engine.snapshot().games.len(), 3);
    assert_eq!(s.notices().pop().unwrap(), "Library refreshed");
    fs::rename(s.root.join("roms"), s.root.join("away")).unwrap();
    s.engine.refresh();
    assert_eq!(s.engine.snapshot().games.len(), 1);
    fs::rename(s.root.join("away"), s.root.join("roms")).unwrap();
    s.engine.refresh();
    let games = s.engine.snapshot().games;
    assert!(games.iter().any(|g| g.id == alpha && g.favorite));
}

/// Two files that differ, so each is known by its contents.
fn with_contents() -> Setup {
    let s = setup("exit 0");
    fs::write(s.root.join("roms/Alpha (USA).bin"), "alpha").unwrap();
    fs::write(s.root.join("roms/Beta.bin"), "other").unwrap();
    s
}

#[tokio::test]
async fn a_renamed_game_gets_its_progress_back() {
    let s = with_contents();
    let old = s.id("Alpha");
    s.engine.set_status(&old, Status::Beaten);
    s.engine.set_favorite(&old, true);
    let own = s
        .root
        .join("config/covers")
        .join(format!("{}.png", cover_name(&old)));
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, "picture").unwrap();

    fs::create_dir(s.root.join("roms/A")).unwrap();
    let file = s.root.join("roms/A/First (USA).bin");
    fs::rename(s.root.join("roms/Alpha (USA).bin"), &file).unwrap();
    s.engine.refresh();
    let new = s.id("First");
    assert_eq!(s.engine.snapshot().lost, 1);
    let before = fs::read(s.root.join("config/state.json")).unwrap();
    let lost = s.engine.lost_games().remove(0);
    assert_eq!(
        (lost.title.as_str(), lost.file.as_str()),
        ("Alpha (USA)", "Alpha (USA).bin")
    );
    assert!(lost.favorite && lost.status == Status::Beaten);
    assert_eq!(lost.matches.len(), 1);
    assert!(lost.matches[0].same_file && lost.matches[0].game == new);
    assert_eq!(lost.matches[0].file, "A/First (USA).bin");
    // Looking changes nothing.
    assert_eq!(fs::read(s.root.join("config/state.json")).unwrap(), before);
    assert!(s.engine.reconnect(&old, "scan:gone").is_err());
    assert_eq!(fs::read(s.root.join("config/state.json")).unwrap(), before);

    s.engine.reconnect(&old, &new).unwrap();
    let after = s.engine.snapshot();
    let game = after.games.iter().find(|g| g.id == new).unwrap();
    assert!(game.favorite && game.status == Status::Beaten);
    assert_eq!(after.lost, 0);
    let handed = own.with_file_name(format!("{}.png", cover_name(&new)));
    assert!(!own.exists() && handed.exists());
    // It is known by its new name now.
    fs::rename(&file, s.root.join("roms/Second.bin")).unwrap();
    s.engine.refresh();
    assert_eq!(s.engine.lost_games()[0].id, new);
}

fn cover_name(id: &str) -> String {
    use sha2::{Digest, Sha256};
    rift_core::library::hex(&Sha256::digest(id))
}

#[tokio::test]
async fn copies_of_a_game_are_all_proposed() {
    let s = with_contents();
    let old = s.id("Alpha");
    s.engine.set_favorite(&old, true);
    let roms = s.root.join("roms");
    fs::copy(roms.join("Alpha (USA).bin"), roms.join("One.bin")).unwrap();
    fs::rename(roms.join("Alpha (USA).bin"), roms.join("Two.bin")).unwrap();
    fs::write(roms.join("Alpha (Europe).bin"), "alph2").unwrap();
    s.engine.refresh();
    let lost = s.engine.lost_games().remove(0);
    let files = lost.matches.iter().map(|m| (&*m.file, m.same_file));
    assert_eq!(
        files.collect::<Vec<_>>(),
        [
            ("One.bin", true),
            ("Two.bin", true),
            ("Alpha (Europe).bin", false)
        ]
    );
    assert!(s.engine.snapshot().games.iter().all(|g| !g.favorite));
    // You may have deleted it.
    s.engine.forget_lost(&old).unwrap();
    assert!(s.engine.lost_games().is_empty());
}

#[tokio::test]
async fn games_of_a_drive_that_is_not_connected_are_not_lost() {
    let s = with_contents();
    let alpha = s.id("Alpha");
    s.engine.set_favorite(&alpha, true);
    let (roms, away) = (s.root.join("roms"), s.root.join("away"));
    fs::rename(&roms, &away).unwrap();
    s.engine.refresh();
    assert_eq!(s.engine.snapshot().lost, 0, "the folder is gone");
    fs::create_dir(&roms).unwrap();
    s.engine.refresh();
    assert_eq!(s.engine.snapshot().lost, 0, "an empty place to mount it");
    assert!(s.engine.lost_games().is_empty());
    fs::remove_dir(&roms).unwrap();
    fs::rename(&away, &roms).unwrap();
    s.engine.refresh();
    assert!(
        s.engine
            .snapshot()
            .games
            .iter()
            .any(|g| g.id == alpha && g.favorite)
    );
}

#[tokio::test]
async fn backups_follow_a_renamed_game() {
    let (s, save, old) = with_saves();
    s.engine.set_favorite(&old, true);
    s.engine.back_up_game(&old).unwrap();
    fs::rename(save.with_extension("gba"), s.root.join("roms/New.gba")).unwrap();
    s.engine.refresh();
    let new = s.id("New");
    s.engine.reconnect(&old, &new).unwrap();
    assert!(s.notices().pop().unwrap().contains("Its save is still at"));
    let found = s.engine.game_saves(&new).unwrap();
    assert_eq!((found.files, found.backups.len()), (0, 1));
    s.engine
        .restore_game(&new, &found.backups[0].id)
        .await
        .unwrap();
    assert_eq!(
        fs::read_to_string(s.root.join("roms/New.sav")).unwrap(),
        "start\n"
    );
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

fn pc_game(program: &Path) -> NativeVersion {
    NativeVersion {
        id: 0,
        game: String::new(),
        name: String::new(),
        program: program.to_string_lossy().into(),
        arguments: vec!["--windowed".into()],
        runner: Runner::Linux,
        proton: String::new(),
        port: String::new(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_game_without_a_rom_is_one_like_the_others() {
    let s = setup("exit 0");
    let program = s.root.join("port");
    script(
        &program,
        "echo \"$1\" > \"$(dirname \"$0\")/ran\"; sleep 5.2",
    );
    assert!(s.engine.add_own("  ", pc_game(&program)).is_err());
    assert!(
        s.engine
            .add_own("X", pc_game(&s.root.join("none")))
            .is_err()
    );
    let id = s.engine.add_own(" The  Port ", pc_game(&program)).unwrap();
    assert_eq!(s.id("The Port"), id);
    assert_eq!(
        s.engine.snapshot().consoles.last().unwrap().name,
        "PC Games"
    );
    let details = s.engine.details(&id).unwrap();
    assert_eq!(details.options.len(), 1, "there is nothing to emulate");
    assert_eq!(details.preferred, details.options[0].key);
    assert!(s.engine.query(&GameQuery::default()).contains(&id));

    s.engine.launch(&id, None, false);
    s.closed().await;
    assert_eq!(
        fs::read_to_string(s.root.join("ran")).unwrap(),
        "--windowed\n"
    );
    let view = |id: &str| {
        let games = s.engine.snapshot().games;
        games.into_iter().find(|g| g.id == id)
    };
    for _ in 0..100 {
        if view(&id).unwrap().play_count == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(view(&id).unwrap().play_time >= 5);

    // It stays when the folders are read again, and under another name.
    s.engine.refresh();
    s.engine.rename_own(&id, "Port II").unwrap();
    let game = view(&id).unwrap();
    assert_eq!((game.title.as_str(), game.play_count), ("Port II", 1));
    assert!(game.own && game.playable);

    let only = details.options[0].version.as_ref().unwrap().id;
    assert!(
        s.engine.remove_native(only).is_err(),
        "nothing would be left"
    );
    assert!(s.engine.remove_own(&s.id("Beta")).is_err());
    s.engine.remove_own(&id).unwrap();
    assert!(view(&id).is_none() && program.exists());
    assert_eq!(s.engine.snapshot().consoles.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn discs_are_one_game_that_starts_with_the_one_you_chose() {
    let s = setup("basename \"$1\" >> \"$(dirname \"$0\")/played\"");
    let roms = s.root.join("roms");
    for name in [
        "Saga (USA) (Disc 1).bin",
        "Saga (USA) (Disc 2).bin",
        "Saga (Europe) (Disc 1).bin",
    ] {
        fs::write(roms.join(name), "rom").unwrap();
    }
    s.engine.refresh();
    let games = s.engine.snapshot().games;
    let sagas: Vec<_> = games.iter().filter(|g| g.title == "Saga").collect();
    let mut versions: Vec<_> = sagas.iter().map(|g| g.version.as_str()).collect();
    versions.sort();
    assert_eq!(versions, ["Europe · Disc 1", "USA"]);
    let id = &sagas.iter().find(|g| g.version == "USA").unwrap().id;
    let details = s.engine.details(id).unwrap();
    assert_eq!(
        (details.discs, details.disc),
        (vec!["Disc 1".into(), "Disc 2".into()], 0)
    );

    s.engine.launch(id, None, false);
    s.closed().await;
    s.engine.set_disc(id, 1).unwrap();
    assert!(s.engine.set_disc(id, 2).is_err());
    assert_eq!(s.engine.details(id).unwrap().disc, 1);
    s.engine.launch(id, None, false);
    s.closed().await;
    assert_eq!(
        fs::read_to_string(s.root.join("played")).unwrap(),
        "Saga (USA) (Disc 1).bin\nSaga (USA) (Disc 2).bin\n"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_console_can_be_changed_without_an_editor() {
    let s = setup("exit 0");
    let file = s.root.join("config/library.json");
    state_file::update(&file, |l| drop(l.insert("mine".into(), json!("kept")))).unwrap();
    let id = s.id("Beta");
    s.engine.set_favorite(&id, true);
    let setup = || s.engine.console_setups().remove(0);
    assert_eq!(
        (setup().games, setup().arguments.as_str()),
        (2, "{file.path}")
    );

    // The same games in another place keep what you did with them.
    fs::rename(s.root.join("roms"), s.root.join("moved here")).unwrap();
    s.engine.refresh();
    assert!(!setup().problem.is_empty());
    s.engine
        .move_console("test", &s.root.join("moved here"))
        .unwrap();
    assert_eq!(setup().problem, "");
    assert_eq!(s.id("Beta"), id);
    assert!(s.engine.snapshot().games.iter().any(|g| g.favorite));
    assert!(s.engine.move_console("test", &s.root.join("none")).is_err());

    let other = s.root.join("other");
    script(&other, "exit 0");
    let program = other.to_str().unwrap();
    s.engine
        .set_console_program("test", program, "-L 'a core'")
        .unwrap();
    assert_eq!(setup().program, program);
    assert_eq!(setup().arguments, "-L 'a core' {file.path}");
    assert!(s.engine.set_console_program("test", "/none", "").is_err());
    assert!(s.engine.set_console_program("test", program, "'").is_err());
    assert!(
        s.engine.set_console_program("test", "", "").is_err(),
        "Rift has none for this one"
    );

    s.engine.remove_console("test").unwrap();
    assert!(s.engine.snapshot().games.is_empty());
    assert!(s.root.join("moved here/Beta.bin").exists());
    assert!(s.engine.remove_console("test").is_err());
    assert_eq!(state_file::read(&file).unwrap()["mine"], "kept");
}

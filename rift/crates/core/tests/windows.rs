#![cfg(windows)]
//! Windows filesystem, process and runner contracts. Uses only a disposable
//! library and the Rust test executable itself, never a user's saves or ROMs.
use rift_core::emulators::{installation, registry};
use rift_core::library::{Library, Source};
use rift_core::native::{self, NativeVersion, Runner};
use rift_core::projects::{
    builds::System,
    manifest::Manifest,
    setup::{Installed, Setup},
};
use rift_core::saves::{Reason, Saves};
use rift_core::{Host, launch, session, state_file};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::time::Duration;

#[test]
fn known_folders_and_executable_search() {
    let mut host = Host::current();
    assert_eq!(host.config_home, dirs::config_dir().unwrap());
    assert_eq!(host.data_home, dirs::data_local_dir().unwrap());
    assert_eq!(host.store, host.data_home.join("rift/emulators"));
    assert!(!host.store.to_string_lossy().contains('/'));
    let tmp = tempfile::tempdir().unwrap();
    host.path = vec![tmp.path().into()];
    fs::write(tmp.path().join("Player.EXE"), []).unwrap();
    assert!(host.find("Player").is_some());
    assert!(host.find("Player.exe").is_some());
    assert!(host.find(r"..\Player").is_none());
    assert!(host.find("C:Player").is_none());
    assert!(host.find("Player.cmd").is_none());
    assert_eq!(
        launch::tokenize(r#""D:\Game Files\App.exe" C:\games\file"#).unwrap(),
        [r"D:\Game Files\App.exe", r"C:\games\file"]
    );
}

#[test]
fn scans_rom_and_launches_native_emulator_with_one_file_argument() {
    let tmp = tempfile::tempdir().unwrap();
    let mut host = Host::current();
    host.store = tmp.path().join("emulators");
    let bin = host.store.join("dolphin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("Dolphin.exe"), []).unwrap();
    fs::write(bin.join("portable.txt"), []).unwrap();
    let roms = tmp.path().join("Game Files");
    fs::create_dir(&roms).unwrap();
    let game = roms.join("Étoile & Moon.iso");
    fs::write(&game, b"fixture").unwrap();
    let config = tmp.path().join("library.json");
    fs::write(
        &config,
        json!({"systems":[{"id":"gc","name":"GameCube",
        "directory":roms,"extensions":["iso"],"emulator":{"id":"dolphin"}}]})
        .to_string(),
    )
    .unwrap();
    let library = Library::load(&Source::Config(config)).unwrap();
    let command = launch::emulation(&library.games[0], &Default::default(), &host).unwrap();
    assert_eq!(command.program, bin.join("Dolphin.exe"));
    assert_eq!(command.arguments.last().unwrap(), game.to_str().unwrap());
    let player = registry::emulator("dolphin").unwrap();
    let installed = installation::locate(player, &host).unwrap();
    assert_eq!(
        installation::resolve(&player.saves[0], &installed, &host).unwrap(),
        bin.join("User/GC")
    );
    for player in registry::emulators() {
        assert!(player.executables.iter().all(|name| name.ends_with(".exe")));
        for method in &player.methods {
            let release = method.release.as_ref().unwrap();
            assert!(release.member.ends_with(".exe"));
            assert!(!release.asset.contains("AppImage"));
            regex::Regex::new(&release.asset).unwrap();
        }
    }
}

#[test]
fn recompilation_saves_and_configuration_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let mut host = Host::current();
    host.config_home = tmp.path().join("Roaming");
    host.data_home = tmp.path().join("Local");
    let project = Installed {
        slug: "fixture".into(),
        version: "1".into(),
        setup: Setup {
            system: System::Windows,
            repository: 42,
            ..Default::default()
        },
        manifest: Some(
            Manifest::parse(br#"{"format":1,"saves":["{appdata}/Game/Saves"]}"#).unwrap(),
        ),
        program: std::env::current_exe().unwrap(),
    };
    let paths = project.paths(&host);
    assert_eq!(
        paths.resolve(r"%LOCALAPPDATA%\Game").unwrap(),
        host.data_home.join("Game")
    );
    assert_eq!(
        paths.resolve(r"%APPDATA%\Game").unwrap(),
        host.config_home.join("Game")
    );
    assert_eq!(
        paths.fill("{appdata}").unwrap(),
        host.config_home.to_str().unwrap()
    );
    assert_eq!(project.command("", &host).unwrap().program, project.program);
    assert!(!project.prefix(&host).exists());
    let file = host.config_home.join("Game/Saves/Player One/slot.sav");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, b"original").unwrap();
    let saves = Saves::new(tmp.path().join("backups"));
    let place = project.saves(&host);
    let backup = saves.back_up(&place, Reason::Asked).unwrap().unwrap();
    fs::write(&file, b"changed").unwrap();
    saves.restore(&place, &backup.id).unwrap();
    assert_eq!(fs::read(file).unwrap(), b"original");
    let config = host.config_home.join("state.json");
    for n in 1..=2 {
        state_file::update(&config, |v| {
            v.insert("version".into(), n.into());
        })
        .unwrap();
    }
    assert_eq!(state_file::read(&config).unwrap()["version"], 2);
}

#[test]
fn child_fixture() {
    if std::env::var_os("RIFT_TEST_CHILD").is_some() {
        std::thread::sleep(Duration::from_secs(15));
    }
}

#[tokio::test]
async fn runs_and_stops_a_direct_executable() {
    let host = Host::current();
    let exe = std::env::current_exe().unwrap();
    let version = NativeVersion {
        id: 1,
        game: "fixture".into(),
        name: "Test".into(),
        program: exe.display().to_string(),
        arguments: vec!["--exact".into(), "child_fixture".into()],
        runner: Runner::Windows,
        proton: String::new(),
        port: String::new(),
    };
    let mut command = native::command(&version, Path::new("game.iso"), &host).unwrap();
    assert_eq!(command.program, exe);
    let (_, done) = session::start(&command, true).unwrap();
    assert_eq!(done.await.code, Some(0));
    command
        .environment
        .push(("RIFT_TEST_CHILD".into(), "1".into()));
    let (handle, done) = session::start(&command, true).unwrap();
    assert!(!handle.processes().is_empty());
    assert!(installation::program_runs(&exe, &host));
    handle.stop(true);
    let result = tokio::time::timeout(Duration::from_secs(5), done)
        .await
        .unwrap();
    assert_ne!(result.code, Some(0));
}

#[tokio::test]
async fn verifies_installs_and_removes_a_windows_release_without_losing_saves() {
    use rift_core::network::{Answer, Network, Reply, Request};
    use rift_core::projects::{
        Project,
        github::{File, Release, Repository},
        install, setup,
    };
    use sha2::{Digest, Sha256};

    // A real PE binary served from memory instead of contacting GitHub.
    struct Download(Vec<u8>);
    impl Network for Download {
        fn get(&self, request: Request) -> Answer<'_> {
            assert_eq!(request.url.host_str(), Some("github.com"));
            Box::pin(async {
                let (tx, body) = tokio::sync::mpsc::channel(1);
                tx.send(Ok(self.0.clone())).await.unwrap();
                Ok(Reply {
                    status: 200,
                    wait: None,
                    spent: false,
                    body,
                })
            })
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let mut host = Host::current();
    host.data_home = tmp.path().join("My Games");
    let download = Download(fs::read(std::env::current_exe().unwrap()).unwrap());
    let project = Project::new(Repository {
        name: "fixture/Game".into(),
        id: 7,
        releases: vec![Release {
            tag: "v1".into(),
            files: vec![File {
                name: "Game.exe".into(),
                url: "https://github.com/fixture/Game/releases/download/v1/Game.exe".into(),
                size: download.0.len() as u64,
                sha256: format!("{:x}", Sha256::digest(&download.0)),
            }],
            ..Default::default()
        }],
        ..Default::default()
    });
    assert!(project.refusal(System::Linux).is_some());
    let (_tx, cancel) = tokio::sync::watch::channel(false);
    install::install(
        &project,
        System::Windows,
        &host,
        &download,
        cancel.clone(),
        &|_| {},
    )
    .await
    .unwrap();
    let game = setup::installed(&host).remove(&7).unwrap();
    let mut command = game.command("", &host).unwrap();
    command.arguments = vec!["--exact".into(), "child_fixture".into()];
    let (_, done) = session::start(&command, true).unwrap();
    assert_eq!(done.await.code, Some(0));
    let save = game.data(&host).join("save.dat");
    fs::write(&save, "progress").unwrap();
    let mut bad = download;
    bad.0[0] = 0;
    assert!(
        install::install(&project, System::Windows, &host, &bad, cancel, &|_| {})
            .await
            .is_err()
    );
    assert!(game.program.exists());
    assert!(install::remove(&game, &host).unwrap());
    assert!(!game.program.exists());
    assert_eq!(fs::read_to_string(save).unwrap(), "progress");
}

#[tokio::test]
async fn sets_up_backs_up_and_removes_a_guided_project() {
    use rift_core::emulators::manager::Action;
    use rift_core::engine::Engine;
    use rift_core::network::{Answer, Network, Reply, Request};
    use sha2::{Digest, Sha256};
    use std::sync::Arc;

    // The layout of the real release, with this test as its program.
    let tmp = tempfile::tempdir().unwrap();
    let packed = tmp.path().join("packed");
    fs::create_dir_all(packed.join("res")).unwrap();
    fs::copy(
        std::env::current_exe().unwrap(),
        packed.join("dusklight.exe"),
    )
    .unwrap();
    fs::write(packed.join("res/logo.png"), "x").unwrap();
    let archive = tmp.path().join("a.zip");
    let mut tar = std::process::Command::new("tar.exe");
    tar.args(["-a", "-cf"]).arg(&archive);
    tar.arg("-C").arg(&packed).args(["dusklight.exe", "res"]);
    assert!(tar.status().unwrap().success());

    struct Release(Vec<u8>);
    impl Network for Release {
        fn get(&self, request: Request) -> Answer<'_> {
            let asset = "Dusklight-v2.0-win32-x86_64.zip";
            let url = format!("https://github.com/TwilitRealm/dusklight/releases/v2.0/{asset}");
            let about = "https://api.github.com/repos/TwilitRealm/dusklight/releases/latest";
            let page = match request.url.as_str() {
                u if u == url => Some(self.0.clone()),
                u if u == about => Some(
                    json!({ "tag_name": "v2.0", "published_at": "2026-01-01T00:00:00Z",
                        "assets": [{ "name": asset, "size": self.0.len(),
                            "browser_download_url": url,
                            "digest": format!("sha256:{:x}", Sha256::digest(&self.0)) }] })
                    .to_string()
                    .into(),
                ),
                _ => None,
            };
            Box::pin(async move {
                let (sender, body) = tokio::sync::mpsc::channel(1);
                let status = if page.is_some() { 200 } else { 404 };
                sender.send(Ok(page.unwrap_or_default())).await.unwrap();
                Ok(Reply {
                    status,
                    wait: None,
                    spent: false,
                    body,
                })
            })
        }
    }

    let root = tmp.path().join("Étoile Player");
    let roms = root.join("My Games");
    fs::create_dir_all(&roms).unwrap();
    let name = "The Legend of Zelda - Twilight Princess.iso";
    fs::write(roms.join(name), b"GZ2E01").unwrap();
    let config = root.join("config/library.json");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    let systems = json!({ "systems": [{ "id": "gamecube", "name": "GameCube",
        "directory": roms, "extensions": ["iso"], "emulator": { "id": "dolphin" } }] });
    fs::write(&config, systems.to_string()).unwrap();
    let mut host = Host::current();
    host.config_home = root.join("Roaming");
    host.data_home = root.join("Local");
    host.cache_home = root.join("cache");
    host.store = host.data_home.join("rift/emulators");
    let engine = Engine::open_with(
        host.clone(),
        root.join("config"),
        Source::Config(config),
        Arc::new(|_| {}),
        Arc::new(Release(fs::read(&archive).unwrap())),
    )
    .unwrap();
    let game = engine.snapshot().games[0].id.clone();
    let port = || {
        let items = engine.ports().view().items;
        items.into_iter().find(|p| p.id == "dusklight").unwrap()
    };
    assert!(port().guided);
    let settled = async |what: &str, test: &dyn Fn() -> bool| {
        for _ in 0..1500 {
            if test() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("never happened: {what}; {:?}", port());
    };
    engine.ports().change("dusklight", Action::Install, &game);
    settled("the install", &|| !port().busy).await;
    assert_eq!(
        (port().detail.as_str(), port().installed_version.as_str()),
        ("", "2.0")
    );
    let options = engine.details(&game).unwrap();
    assert_eq!(options.preferred, options.options[1].key);
    assert_eq!(options.options[1].problem, "");

    // It keeps its saves where the real one does on Windows.
    let save = host.config_home.join("TwilitRealm/Dusklight/a.gci");
    fs::create_dir_all(save.parent().unwrap()).unwrap();
    fs::write(&save, "first").unwrap();
    engine.launch(&game, None, false);
    settled("the end", &|| !engine.is_playing()).await;
    engine.back_up_saves("dusklight").unwrap();
    let details = engine.port_details("dusklight", &game).unwrap();
    assert_eq!(details.saves, 1);
    fs::write(&save, "second").unwrap();
    let oldest = details.backups.last().unwrap().id.clone();
    engine.restore_saves("dusklight", &oldest).unwrap();
    assert_eq!(fs::read_to_string(&save).unwrap(), "first");

    engine.ports().change("dusklight", Action::Uninstall, "");
    settled("the removal", &|| !port().busy).await;
    assert!(!port().installed, "{}", port().detail);
    assert_eq!(fs::read_to_string(&save).unwrap(), "first");
}

#[tokio::test]
async fn sameboy_manual_install_refresh_restart_and_game_boy_launch() {
    use rift_core::emulators::manager::Manager;
    use rift_core::network::Https;
    use std::sync::Arc;

    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("Test User/AppData/Local");
    let host = Host {
        store: data.join("rift/emulators"),
        data_home: data,
        os: "windows".into(),
        arch: "x86_64".into(),
        ..Default::default()
    };
    let start = || {
        Manager::new(
            host.clone(),
            tmp.path().join("settings.json"),
            Arc::new(Https::default()),
            Arc::new(|_| {}),
        )
    };
    let sameboy = |manager: &Manager| {
        manager
            .view()
            .items
            .into_iter()
            .find(|i| i.id == "sameboy")
            .unwrap()
    };
    let manager = start();
    let folder = host.store.join("sameboy");
    assert!(!sameboy(&manager).installed);
    assert!(!folder.exists());
    assert_eq!(manager.folder("sameboy", 0).unwrap(), folder);
    assert!(folder.is_dir());
    fs::write(folder.join("SDL2.dll"), []).unwrap();
    manager.refresh();
    assert!(!sameboy(&manager).installed);
    let program = folder.join("sameboy.exe");
    // The test runner accepts the ROM path as a test filter and exits cleanly.
    fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    manager.refresh();
    tokio::task::yield_now().await;
    for app in [manager, start()] {
        let item = sameboy(&app);
        assert!(item.installed && !item.can_uninstall);
        assert!(!item.installed_version.is_empty());
    }

    let roms = tmp.path().join("Games");
    fs::create_dir(&roms).unwrap();
    let rom = roms.join("Homebrew & Test.gb");
    fs::write(&rom, b"fixture").unwrap();
    let config = tmp.path().join("library.json");
    fs::write(
        &config,
        json!({"systems":[{"id":"gb","name":"Game Boy","directory":roms,
        "extensions":["gb"],"emulator":{"id":"sameboy"}}]})
        .to_string(),
    )
    .unwrap();
    let library = Library::load(&Source::Config(config)).unwrap();
    let command = launch::emulation(&library.games[0], &Default::default(), &host).unwrap();
    assert_eq!(command.program, program);
    assert_eq!(command.directory, folder);
    assert_eq!(command.arguments, [rom.to_str().unwrap()]);
    let (_, done) = session::start(&command, true).unwrap();
    assert_eq!(done.await.code, Some(0));
}

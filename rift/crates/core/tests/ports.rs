#![cfg(unix)]
//! Setting up a native version, playing it and keeping its saves, on a
//! pretend computer with a network that only knows one release.

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rift_core::Host;
use rift_core::emulators::manager::{Action, EmulatorStatus};
use rift_core::engine::{Engine, Event};
use rift_core::library::Source;
use rift_core::network::{Answer, Network, Reply, Request};
use rift_core::ports::copy::Verdict;
use rift_core::ports::manager::PortView;
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

const REPOSITORY: &str = "TwilitRealm/dusklight";
/// Saves what it was told, as a game would.
const PROGRAM: &str = "#!/bin/sh
echo \"$@\" > \"$HOME/told\"
echo \"$(cat \"$HOME/save\")\" > \"$HOME/.local/share/TwilitRealm/Dusklight/a.gci\"
if [ -e \"$HOME/wait\" ]; then exec sleep 60; fi
";

#[derive(Default)]
struct Pages(Mutex<HashMap<String, Vec<u8>>>);

impl Pages {
    fn release(&self, tag: &str, published: &str, body: &str, digest: Option<&str>) {
        let asset = format!("Dusklight-{tag}-linux-x86_64.AppImage");
        let url = format!("https://github.com/{REPOSITORY}/releases/download/{tag}/{asset}");
        let hash = Sha256::digest(body).into_iter().map(|b| format!("{b:02x}"));
        let hash = digest.map_or_else(|| hash.collect(), String::from);
        let release = json!({ "tag_name": tag, "published_at": published, "assets": [{
            "name": asset, "size": body.len(), "browser_download_url": url,
            "digest": format!("sha256:{hash}"),
        }]});
        let about = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
        let mut pages = self.0.lock().unwrap();
        pages.insert(url, body.into());
        pages.insert(about, release.to_string().into());
    }
}

impl Network for Pages {
    fn get(&self, request: Request) -> Answer<'_> {
        let page = self.0.lock().unwrap().get(request.url.as_str()).cloned();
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
    network: Arc<Pages>,
    root: PathBuf,
    game: String,
    _dir: tempfile::TempDir,
}

fn setup() -> Setup {
    setup_with(
        "gamecube",
        "The Legend of Zelda - Twilight Princess.iso",
        b"GZ2E01",
    )
}

fn setup_with(console: &str, name: &str, content: &[u8]) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for folder in ["roms", "config", "bin"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    fs::write(root.join("roms").join(name), content).unwrap();
    fs::write(root.join("save"), "first").unwrap();
    // The program finds the pretend home by itself.
    let config = json!({ "systems": [{
        "id": console, "name": console, "directory": root.join("roms"),
        "extensions": ["iso", "z64"], "emulator": { "program": "/bin/true", "arguments": ["{file.path}"] },
    }]});
    let library = root.join("config/library.json");
    fs::write(&library, config.to_string()).unwrap();
    let data = root.join(".local/share");
    let host = Host {
        home: root.clone(),
        config_home: root.join(".config"),
        cache_home: root.join(".cache"),
        store: data.join("emulators"),
        data_home: data,
        path: vec![root.join("bin")],
        proc: "/proc".into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        ..Default::default()
    };
    let network = Arc::new(Pages::default());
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
    let snapshot = engine.snapshot();
    assert_eq!(snapshot.error, "");
    let game = snapshot.games[0].id.clone();
    Setup {
        engine,
        events,
        network,
        root,
        game,
        _dir: dir,
    }
}

impl Setup {
    fn port(&self) -> PortView {
        let items = self.engine.ports().view().items;
        items.into_iter().find(|p| p.id == "dusklight").unwrap()
    }
    fn program(&self) -> String {
        PROGRAM.replace("$HOME", &self.root.to_string_lossy())
    }
    fn save(&self) -> PathBuf {
        let folder = ".local/share/TwilitRealm/Dusklight/a.gci";
        self.root.join(folder)
    }
    fn heard(&self, text: &str) -> bool {
        let events = self.events.lock().unwrap();
        events.iter().any(|e| match e {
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
        panic!("never happened: {what}; {:?}", self.port());
    }
    async fn change(&self, action: Action) {
        self.engine.ports().change("dusklight", action, &self.game);
        self.until("the change", |s| !s.port().busy).await;
    }
    async fn play(&self) {
        self.engine.launch(&self.game, None, false);
        self.until("the end", |s| !s.engine.is_playing()).await;
    }
    fn reasons(&self) -> Vec<String> {
        let details = self.engine.port_details("dusklight", &self.game).unwrap();
        details.backups.into_iter().map(|b| b.reason).collect()
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default().trim().into()
}

#[tokio::test]
async fn sets_up_plays_updates_and_removes() {
    let s = setup();
    assert_eq!(s.port().games, std::slice::from_ref(&s.game));
    assert_eq!(s.port().status, EmulatorStatus::Missing);
    let details = s.engine.port_details("dusklight", &s.game).unwrap();
    assert_eq!(details.copy.verdict, Verdict::Accepted);
    assert_eq!((details.saves, details.option.as_str()), (0, ""));

    let program = s.program();
    s.network
        .release("v1.0", "2026-01-01T00:00:00Z", &program, None);
    s.change(Action::Install).await;
    let port = s.port();
    assert_eq!(port.detail, "");
    assert_eq!(
        (port.status, port.installed_version.as_str()),
        (EmulatorStatus::Installed, "1.0")
    );
    // The game now starts with it, under the entry it had.
    let game = s.engine.details(&s.game).unwrap();
    assert_eq!(game.preferred, game.options[1].key);
    assert_eq!(s.engine.snapshot().games.len(), 1);

    s.play().await;
    let told = read(&s.root.join("told"));
    assert!(told.starts_with("--dvd /") && told.ends_with(".iso"));
    assert_eq!(read(&s.save()), "first");
    assert_eq!(s.reasons(), ["After playing"]);
    s.play().await;
    assert_eq!(s.reasons().len(), 1, "nothing new to keep");
    fs::write(s.root.join("save"), "second").unwrap();
    s.play().await;
    assert_eq!(s.reasons().len(), 2);

    // Back to the first, without losing the second.
    let details = s.engine.port_details("dusklight", &s.game).unwrap();
    let oldest = &details.backups.last().unwrap().id;
    s.engine.restore_saves("dusklight", oldest).unwrap();
    assert_eq!(read(&s.save()), "first");
    let newest = &details.backups[0].id;
    s.engine.restore_saves("dusklight", newest).unwrap();
    assert_eq!(read(&s.save()), "second");

    s.network
        .release("v1.1", "2026-02-01T00:00:00Z", &program, None);
    s.engine.ports().check_for_updates();
    s.until("the check", |s| {
        s.port().status == EmulatorStatus::UpdateAvailable
    })
    .await;
    s.change(Action::Update).await;
    assert_eq!(s.port().installed_version, "1.1");
    assert_eq!(read(&s.save()), "second");

    s.change(Action::Uninstall).await;
    assert!(!s.port().installed);
    assert_eq!(read(&s.save()), "second", "saves outlive the program");
    assert_eq!(s.engine.details(&s.game).unwrap().options.len(), 1);
    assert_eq!(s.engine.details(&s.game).unwrap().preferred, "emulation");
}

#[tokio::test]
async fn refuses_a_download_that_is_not_what_was_published() {
    let s = setup();
    let wrong = "0".repeat(64);
    let program = s.program();
    s.network
        .release("v1.0", "2026-01-01T00:00:00Z", &program, Some(&wrong));
    s.change(Action::Install).await;
    assert_eq!(s.port().status, EmulatorStatus::Failed);
    assert_eq!(s.engine.details(&s.game).unwrap().options.len(), 1);
    let app = s.root.join(".local/share/rift/ports/dusklight/app");
    assert!(!app.exists());
}

#[tokio::test]
async fn leaves_a_running_one_alone() {
    let s = setup();
    let program = s.program();
    s.network
        .release("v1.0", "2026-01-01T00:00:00Z", &program, None);
    s.change(Action::Install).await;
    s.play().await;
    let backup = s.engine.port_details("dusklight", &s.game).unwrap().backups[0]
        .id
        .clone();

    fs::write(s.root.join("wait"), "").unwrap();
    s.engine.launch(&s.game, None, false);
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let measured = |e: &Event| matches!(e, Event::PerformanceChanged { .. });
    assert!(s.events.lock().unwrap().iter().any(measured));
    assert!(s.engine.is_playing());
    let refused = s.engine.restore_saves("dusklight", &backup);
    assert!(refused.unwrap_err().contains("Close Dusklight"));
    s.change(Action::Uninstall).await;
    assert!(s.port().installed && s.port().detail.contains("Close Dusklight"));
    s.engine.stop();
    s.until("the end", |s| !s.engine.is_playing()).await;
    let last = s.engine.details(&s.game).unwrap().last_session.unwrap();
    assert_eq!(last.name, "Dusklight");
}

#[tokio::test]
async fn puts_an_overlay_over_a_game_only_when_asked() {
    let s = setup();
    let overlay = s.root.join("bin/mangohud");
    let text = format!(
        "#!/bin/sh\necho over > {}/over\nexec \"$@\"",
        s.root.display()
    );
    fs::write(&overlay, text).unwrap();
    fs::set_permissions(&overlay, fs::Permissions::from_mode(0o755)).unwrap();
    s.play().await;
    assert!(!s.root.join("over").exists());
    s.engine.set_preference("overlay", true.into());
    s.play().await;
    assert!(s.root.join("over").exists());
    assert!(!s.heard("exited"));
}

#[tokio::test]
async fn brings_over_the_save_of_an_emulator() {
    let rom = [&[0x80, 0x37, 0x12, 0x40][..], b"not the real one"].concat();
    let name = "The Legend of Zelda - Majora's Mask.z64";
    let s = setup_with("n64", name, &rom);
    let details = || s.engine.port_details("zelda64recomp", &s.game).unwrap();
    assert_eq!(details().copy.verdict, Verdict::Refused);
    assert!(details().importable.is_none());

    let emulator = s.root.join("bin/RMG");
    fs::write(&emulator, "").unwrap();
    fs::set_permissions(&emulator, fs::Permissions::from_mode(0o755)).unwrap();
    // One valid file in flash memory, in the byte order RMG has.
    let mut flash = vec![0u8; 0x20000];
    flash[0x24..0x2a].copy_from_slice(b"ZELDA3");
    let sum: u32 = flash[..0x100a].iter().map(|b| u32::from(*b)).sum();
    flash[0x100a..0x100c].copy_from_slice(&(sum as u16).to_be_bytes());
    let mut swapped = flash.clone();
    swapped
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .for_each(|word| word.reverse());
    let folder = s.root.join(".local/share/RMG/Save/Game");
    fs::create_dir_all(&folder).unwrap();
    let mark: String = md5::Md5::digest(&rom)[..4]
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    fs::write(folder.join("OTHER-00000000.fla"), "").unwrap();
    let save = folder.join(format!("ZELDA MAJORA'S MASK-{mark}.fla"));
    fs::write(&save, &swapped).unwrap();

    assert!(details().importable.is_some());
    let own = s.root.join(".config/Zelda64Recompiled/saves");
    fs::create_dir_all(&own).unwrap();
    let own = own.join("mm.n64.us.1.0.bin");
    fs::write(&own, "mine").unwrap();
    s.engine.import_save("zelda64recomp", &s.game).unwrap();
    assert_eq!(fs::read(&own).unwrap(), flash);
    assert_eq!(fs::read(&save).unwrap(), swapped, "only read");
    let backup = details().backups[0].clone();
    assert_eq!(backup.reason, "Before bringing in a save");
    s.engine.restore_saves("zelda64recomp", &backup.id).unwrap();
    assert_eq!(read(&own), "mine");
}

/// Downloads about 500 MB: `cargo test --test ports -- --ignored`.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn every_guided_project_can_be_installed_today() {
    use rift_core::emulators::jobs::{Job, Outcome};
    use rift_core::emulators::payload;
    let dir = tempfile::tempdir().unwrap();
    let host = Host {
        store: dir.path().into(),
        path: vec!["/usr/bin".into()],
        ..Default::default()
    };
    let network = rift_core::network::Https::default();
    for port in rift_core::ports::ports() {
        let Some(guide) = &port.guide else { continue };
        let id = port.id.clone();
        let release = guide.release.clone();
        let (_keep, cancel) = tokio::sync::watch::channel(false);
        let job = Job::Download { id, release };
        let outcome = job.run(&host, &network, cancel, &|_| ()).await;
        assert_eq!(outcome, Outcome::Done(String::new()), "{}", port.id);
        let app = payload::app(&host.store, &port.id);
        let found = payload::read(&app).expect(&port.id);
        println!("{} {}", port.id, found.version);
        assert_eq!(payload::remove(&host.store, &port.id), Ok(false));
    }
}

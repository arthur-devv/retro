#![cfg(unix)]
//! Installing, updating and removing emulators on a pretend computer: an
//! empty home, package managers that are shell scripts, and a network that
//! only knows what a test puts on it.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rift_core::Host;
use rift_core::emulators::installation::{identify, locate};
use rift_core::emulators::manager::{EmulatorStatus, EmulatorView, Manager, Wish};
use rift_core::emulators::payload;
use rift_core::emulators::registry::{Source, emulator, emulators};
use rift_core::engine::Event;
use rift_core::network::{Answer, Network, Reply, Request};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;
use url::Url;

use EmulatorStatus::*;

const PROGRAM: &str = "#!/bin/sh\nexit 0\n";
const MGBA: &str = "mgba-emu/mgba";

// ── the network ──────────────────────────────────────────────────────

#[derive(Clone)]
struct Page {
    status: u16,
    body: Vec<u8>,
    /// Says no more after the body, but does not end either.
    stall: bool,
}

#[derive(Default)]
struct Pages {
    /// By address without its query.
    answers: Mutex<HashMap<String, Page>>,
    requests: Mutex<Vec<Url>>,
}

impl Pages {
    fn put(&self, url: &str, body: impl Into<Vec<u8>>) {
        let page = Page {
            status: 200,
            body: body.into(),
            stall: false,
        };
        self.answers.lock().unwrap().insert(url.into(), page);
    }

    /// Publish an official release of one file. Returns its address.
    fn release(
        &self,
        repository: &str,
        tag: &str,
        published: &str,
        asset: &str,
        body: &[u8],
    ) -> String {
        let url = format!("https://github.com/{repository}/releases/download/{tag}/{asset}");
        let digest: String = Sha256::digest(body)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let release = json!({ "tag_name": tag, "name": tag, "published_at": published, "assets": [{
            "name": asset, "size": body.len(), "browser_download_url": url,
            "digest": format!("sha256:{digest}"),
        }]});
        self.put(&url, body);
        let about = format!("https://api.github.com/repos/{repository}/releases/latest");
        self.put(&about, release.to_string());
        url
    }

    fn mgba(&self, version: &str, published: &str, body: &str) -> String {
        let asset = format!("mGBA-{version}-appimage-x64.appimage");
        self.release(MGBA, version, published, &asset, body.as_bytes())
    }
}

impl Network for Pages {
    fn get(&self, request: Request) -> Answer<'_> {
        let mut url = request.url;
        self.requests.lock().unwrap().push(url.clone());
        url.set_query(None);
        let page = self.answers.lock().unwrap().get(url.as_str()).cloned();
        Box::pin(async move {
            let (sender, body) = mpsc::channel(4);
            let status = page.as_ref().map_or(404, |p| p.status);
            if let Some(page) = page {
                tokio::spawn(async move {
                    for piece in page.body.chunks(100) {
                        // Slowly enough for progress to be worth telling.
                        if page.stall {
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                        let _ = sender.send(Ok(piece.to_vec())).await;
                    }
                    if page.stall {
                        sender.closed().await;
                    }
                });
            }
            Ok(Reply {
                status,
                wait: None,
                spent: false,
                body,
            })
        })
    }
}

// ── the computer ─────────────────────────────────────────────────────

struct Machine {
    host: Host,
    root: PathBuf,
    network: Arc<Pages>,
    _dir: tempfile::TempDir,
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

impl Machine {
    fn new(distro: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for folder in ["bin", "home", "proc"] {
            fs::create_dir(root.join(folder)).unwrap();
        }
        let data = root.join("home/.local/share");
        let host = Host {
            home: root.join("home"),
            config_home: root.join("home/.config"),
            store: data.join("retro/retro/emulators"),
            flatpak_roots: vec![data.join("flatpak"), root.join("system-flatpak")],
            data_home: data,
            path: vec![root.join("bin")],
            proc: root.join("proc"),
            os: "linux".into(),
            arch: "x86_64".into(),
            distro: distro.into(),
            ..Default::default()
        };
        Self {
            host,
            root,
            network: Arc::default(),
            _dir: dir,
        }
    }

    fn program(&self, name: &str, script: &str) {
        let path = self.root.join("bin").join(name);
        write(&path, &format!("#!/bin/sh\n{script}\n"));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Pacman and pkexec that install empty programs into bin/. A file called
    /// "fail" makes the next transaction fail.
    fn add_pacman(&self) {
        let root = self.root.display();
        self.program(
            "pkexec",
            &format!("echo \"pkexec $*\" >> {root}/log\nexec \"$@\""),
        );
        self.program(
            "pacman",
            &(format!("root={root}\n")
                + r#"echo "pacman $*" >> $root/log
action=$1; shift
case $action in
-Qo) for f in "$@"; do case $f in /*) echo "$f is owned by ${f##*/} 1.0-1";; esac; done ;;
-Qmq) cat $root/foreign 2>/dev/null ;;
-S|-Rs)
    if [ -e $root/fail ]; then echo "error: target not found: thing"; exit 1; fi
    for p in "$@"; do case $p in
        -*) ;;
        *) if [ $action = -S ]; then printf '#!/bin/sh\n' > $root/bin/$p; chmod +x $root/bin/$p; else rm $root/bin/$p; fi ;;
    esac; done ;;
esac
exit 0"#),
        );
    }

    fn log(&self) -> String {
        text(&self.root.join("log"))
    }

    fn manager(&self) -> App {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let manager = Manager::new(
            self.host.clone(),
            self.root.join("emulators.json"),
            self.network.clone(),
            Arc::new(move |e| sink.lock().unwrap().push(e)),
        );
        App { manager, events }
    }
}

// ── the application ──────────────────────────────────────────────────

struct App {
    manager: Arc<Manager>,
    events: Arc<Mutex<Vec<Event>>>,
}

impl App {
    fn get(&self, id: &str) -> EmulatorView {
        let items = self.manager.view().items;
        items.into_iter().find(|e| e.id == id).unwrap()
    }
    fn status(&self, id: &str) -> EmulatorStatus {
        self.get(id).status
    }
    fn run(&self, wish: Wish, id: &str) {
        self.manager.run(&self.manager.plan(wish, id, None));
    }
    async fn until(&self, what: &str, test: impl Fn(&Self) -> bool) {
        for _ in 0..500 {
            if test(self) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never happened: {what}; {:?}", self.notices());
    }
    async fn idle(&self) {
        let busy = |a: &Self| a.manager.view().items.iter().any(|e| e.busy);
        self.until("everything is done", |a| !busy(a)).await;
    }
    fn notices(&self) -> Vec<String> {
        let events = self.events.lock().unwrap();
        let notice = |e: &Event| match e {
            Event::Notice { text } => Some(text.clone()),
            _ => None,
        };
        events.iter().filter_map(notice).collect()
    }
    fn heard(&self, text: &str) -> bool {
        self.notices().iter().any(|n| n.contains(text))
    }
}

fn required(ids: &[&str]) -> HashSet<String> {
    ids.iter().map(|i| (*i).into()).collect()
}

// ── choosing ─────────────────────────────────────────────────────────

#[tokio::test]
async fn picks_a_source_the_system_supports() {
    let source = |m: &Machine, id: &str| {
        let sources = m.manager().get(id).sources;
        sources.first().map(|s| s.source)
    };
    let arch = Machine::new("arch");
    arch.add_pacman();
    arch.program("flatpak", "");
    arch.program("yay", "");
    assert_eq!(source(&arch, "mgba"), Some(Source::System));
    assert_eq!(source(&arch, "duckstation"), Some(Source::Upstream));
    assert_eq!(source(&arch, "sameboy"), Some(Source::Flatpak));
    // The AUR is offered, but never picked while anything else works.
    for e in emulators() {
        assert_ne!(source(&arch, &e.id), Some(Source::Aur), "{}", e.id);
    }

    let debian = Machine::new("debian");
    debian.program("flatpak", "");
    assert_eq!(source(&debian, "mgba"), Some(Source::Upstream));
    assert_eq!(source(&debian, "dolphin"), Some(Source::Flatpak));

    // SteamOS says it is like Arch and must not be changed with pacman.
    let mut deck = Machine::new("steamos");
    deck.host.like = vec!["arch".into()];
    deck.add_pacman();
    assert!(deck.host.supports(Source::System).is_err());

    // A chosen source is used, and one that is not offered is refused.
    let manager = arch.manager().manager;
    let plan = |id, source| manager.plan(Wish::Install, id, source);
    assert!(plan("mgba", Some(Source::Flatpak)).body.contains("Flathub"));
    assert_eq!(plan("mesen", Some(Source::Flatpak)).button, "");
    // Anything that asks for administrator rights is confirmed first.
    assert!(plan("mgba", None).confirm);
    let aur = plan("sameboy", Some(Source::Aur));
    assert!(aur.confirm && aur.body.contains("build scripts"));
}

#[tokio::test]
async fn explains_unsupported_systems() {
    for (os, arch) in [("windows", "x86_64"), ("linux", "aarch64")] {
        let mut machine = Machine::new("arch");
        machine.host.os = os.into();
        machine.host.arch = arch.into();
        let app = machine.manager();
        for e in app.manager.view().items {
            assert_eq!(e.status, Unsupported);
            assert_ne!(e.detail, "");
        }
        let plan = app.manager.plan(Wish::AllMissing, "", None);
        assert!(plan.button.is_empty() && plan.ids.is_empty());
        app.manager.run(&plan);
        app.idle().await;
        assert!(machine.network.requests.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn consoles_share_an_emulator() {
    let machine = Machine::new("arch");
    machine.program("flatpak", "");
    let app = machine.manager();
    app.manager.set_required(&required(&["sameboy", "dolphin"]));
    assert_eq!(app.manager.view().required_missing, 2);
    let plan = app.manager.plan(Wish::AllRequired, "", None);
    assert_eq!(plan.ids, ["sameboy", "dolphin"]);
}

#[tokio::test]
async fn detects_installations() {
    let machine = Machine::new("arch");
    let (mgba, dolphin) = (emulator("mgba").unwrap(), emulator("dolphin").unwrap());
    let find = |e| locate(e, &machine.host);
    // KDE's file manager is not the emulator.
    machine.program("dolphin", "");
    assert!(find(mgba).is_none() && find(dolphin).is_none());

    machine.program(
        "flatpak",
        "printf 'org.DolphinEmu.dolphin-emu\\t2609\\tuser\\n'",
    );
    let app = "flatpak/app/org.DolphinEmu.dolphin-emu/current/x";
    write(&machine.host.data_home.join(app), "x");
    let mut found = [find(dolphin).unwrap()];
    assert!(found[0].source == Source::Flatpak && found[0].per_user);
    identify(&mut found, &machine.host).await;
    assert_eq!(found[0].version, "2609");

    // Something on PATH comes before a Flatpak.
    machine.program("dolphin-emu", "");
    assert_eq!(find(dolphin).unwrap().source, Source::External);

    // Pacman knows whose it is, and which packages are foreign.
    machine.add_pacman();
    machine.program("mgba-qt", "");
    write(&machine.root.join("foreign"), "mgba-qt\n");
    let mut found = [find(dolphin).unwrap(), find(mgba).unwrap()];
    identify(&mut found, &machine.host).await;
    assert_eq!(found[0].source, Source::System);
    assert_eq!(found[0].version, "1.0-1");
    assert_eq!(found[1].source, Source::Aur);
}

// ── official releases ────────────────────────────────────────────────

#[tokio::test]
async fn installs_updates_and_removes_an_official_release() {
    let machine = Machine::new("debian");
    machine
        .network
        .mgba("0.11.0", "2026-01-01T00:00:00Z", PROGRAM);
    let app = machine.manager();
    assert_eq!(app.status("mgba"), Missing);
    // User files that belong to the emulator, not to Rift.
    let config = machine.host.config_home.join("mgba/config.ini");
    write(&config, "mine");

    app.run(Wish::Install, "mgba");
    assert!(app.get("mgba").busy && app.manager.busy("mgba") == Some("mGBA"));
    app.idle().await;
    let mgba = app.get("mgba");
    assert_eq!((mgba.status, &*mgba.detail), (Installed, ""));
    assert_eq!(mgba.installed_version, "0.11.0");
    assert_eq!(mgba.source, "Official release");
    assert!(app.heard("mGBA was installed"));
    let program = locate(emulator("mgba").unwrap(), &machine.host)
        .unwrap()
        .program;
    assert_eq!(text(&program), PROGRAM);
    assert_eq!(
        program.metadata().unwrap().permissions().mode() & 0o111,
        0o111
    );

    // A save beside the program, as an emulator in portable mode does.
    let save = payload::app(&machine.host.store, "mgba").join("saves/game.sav");
    write(&save, "progress");

    machine
        .network
        .mgba("0.12.0", "2026-06-01T00:00:00Z", "#!/bin/sh\n# new\n");
    app.manager.check_for_updates();
    app.until("the update is found", |a| {
        a.status("mgba") == UpdateAvailable
    })
    .await;
    assert_eq!(app.get("mgba").latest_version, "0.12.0");
    app.run(Wish::Update, "mgba");
    app.idle().await;
    let mgba = app.get("mgba");
    assert_eq!(
        (mgba.status, &*mgba.installed_version),
        (Installed, "0.12.0")
    );
    assert_eq!(
        (text(&save), text(&config)),
        ("progress".into(), "mine".into())
    );
    let root = payload::root(&machine.host.store, "mgba");
    assert_eq!(
        fs::read_dir(&root).unwrap().count(),
        1,
        "nothing is left over"
    );

    assert!(app.manager.plan(Wish::Uninstall, "mgba", None).confirm);
    app.run(Wish::Uninstall, "mgba");
    app.idle().await;
    assert_eq!(app.status("mgba"), Missing);
    assert!(app.heard("Files it saved were kept"));
    assert!(!program.exists());
    assert_eq!(
        (text(&save), text(&config)),
        ("progress".into(), "mine".into())
    );

    // Installing again picks the kept files up.
    app.run(Wish::Install, "mgba");
    app.idle().await;
    assert_eq!(app.status("mgba"), Installed);
    assert_eq!(text(&save), "progress");
}

#[tokio::test]
async fn cleans_up_a_failed_install_and_tries_again() {
    let machine = Machine::new("debian");
    let when = "2026-01-01T00:00:00Z";
    let url = machine.network.mgba("0.11.0", when, PROGRAM);
    let tampered = PROGRAM.replace("exit 0", "exit 1");
    machine.network.put(&url, tampered);
    let app = machine.manager();
    app.run(Wish::Install, "mgba");
    app.idle().await;
    let mgba = app.get("mgba");
    assert_eq!(mgba.status, Failed);
    assert!(
        mgba.detail.contains("checksum") && !mgba.installed,
        "{}",
        mgba.detail
    );
    assert!(!payload::root(&machine.host.store, "mgba").exists());

    for (body, why) in [("short", "incomplete"), (&*PROGRAM.repeat(2), "larger")] {
        machine.network.put(&url, body);
        app.manager.retry("mgba");
        app.idle().await;
        assert!(
            app.get("mgba").detail.contains(why),
            "{}",
            app.get("mgba").detail
        );
    }
    machine.network.answers.lock().unwrap().clear();
    app.manager.retry("mgba");
    app.idle().await;
    assert!(
        app.get("mgba")
            .detail
            .contains("no longer has this release")
    );

    machine.network.mgba("0.11.0", when, PROGRAM);
    app.manager.retry("mgba");
    app.idle().await;
    let mgba = app.get("mgba");
    assert_eq!((mgba.status, &*mgba.detail), (Installed, ""));
}

fn stalled_download(machine: &Machine) {
    let url = machine
        .network
        .mgba("0.11.0", "2026-01-01T00:00:00Z", &"x".repeat(1000));
    let mut answers = machine.network.answers.lock().unwrap();
    let page = answers.get_mut(&url).unwrap();
    page.body.truncate(400);
    page.stall = true;
}

#[tokio::test(flavor = "multi_thread")]
async fn cancels_downloads() {
    let machine = Machine::new("debian");
    machine.program("flatpak", "echo \"$*\" >> \"${0%/bin/*}/log\"");
    stalled_download(&machine);
    let app = machine.manager();
    app.run(Wish::Install, "mgba");
    app.run(Wish::Install, "sameboy");
    assert_eq!(app.status("sameboy"), Queued);
    let halfway = |a: &App| a.get("mgba").progress.is_some_and(|p| p > 0.0);
    app.until("progress is told", halfway).await;
    let mgba = app.get("mgba");
    assert!(mgba.status == Downloading && mgba.can_cancel && mgba.detail.contains("MB/s"));

    app.manager.cancel("sameboy");
    assert_eq!(app.status("sameboy"), Missing);
    app.manager.cancel("mgba");
    app.idle().await;
    assert_eq!(app.status("mgba"), Missing);
    assert!(!payload::root(&machine.host.store, "mgba").exists());
    assert_eq!(machine.log(), "");

    // Quitting halfway leaves nothing behind either.
    app.run(Wish::Install, "mgba");
    app.until("progress is told", halfway).await;
    app.manager.shut_down();
    assert!(!payload::root(&machine.host.store, "mgba").exists());
    assert!(!payload::lock_path(&machine.host.store).exists());
}

#[tokio::test]
async fn a_failed_update_keeps_the_old_version() {
    let machine = Machine::new("debian");
    machine
        .network
        .mgba("0.11.0", "2026-01-01T00:00:00Z", PROGRAM);
    let app = machine.manager();
    app.run(Wish::Install, "mgba");
    app.idle().await;
    let url = machine
        .network
        .mgba("0.12.0", "2026-06-01T00:00:00Z", "intact");
    machine.network.put(&url, "broken");
    app.manager.check_for_updates();
    app.until("the update is found", |a| {
        a.status("mgba") == UpdateAvailable
    })
    .await;
    app.run(Wish::Update, "mgba");
    app.idle().await;
    let mgba = app.get("mgba");
    assert_eq!((mgba.status, &*mgba.installed_version), (Failed, "0.11.0"));
}

#[tokio::test]
async fn one_window_changes_the_store_at_a_time() {
    let machine = Machine::new("debian");
    machine
        .network
        .mgba("0.11.0", "2026-01-01T00:00:00Z", PROGRAM);
    let app = machine.manager();
    fs::create_dir_all(&machine.host.store).unwrap();
    let held = payload::lock(&machine.host.store).unwrap();
    app.run(Wish::Install, "mgba");
    app.idle().await;
    assert!(app.get("mgba").detail.contains("Another Rift window"));
    drop(held);
    app.manager.retry("mgba");
    app.idle().await;
    assert_eq!(app.status("mgba"), Installed);
}

#[tokio::test]
async fn unpacks_archives() {
    let Some(bsdtar) = Host::current().find("bsdtar") else {
        return eprintln!("skipped: bsdtar is not installed");
    };
    let machine = Machine::new("debian");
    std::os::unix::fs::symlink(&bsdtar, machine.root.join("bin/bsdtar")).unwrap();
    write(&machine.root.join("zip/Mesen"), PROGRAM);
    let zip = machine.root.join("m.zip");
    let packed = std::process::Command::new(bsdtar)
        .args(["-a", "-cf"])
        .arg(&zip)
        .arg("-C")
        .arg(machine.root.join("zip"))
        .arg("Mesen")
        .status();
    assert!(packed.unwrap().success());
    let asset = "Mesen_2.2.1_Linux_x64.zip";
    let body = fs::read(zip).unwrap();
    let when = "2026-01-01T00:00:00Z";
    machine
        .network
        .release("nesdev-org/MesenCE", "2.2.1", when, asset, &body);
    let app = machine.manager();
    app.run(Wish::Install, "mesen");
    app.idle().await;
    let mesen = app.get("mesen");
    assert_eq!((mesen.status, &*mesen.detail), (Installed, ""));
}

// ── package managers ─────────────────────────────────────────────────

#[tokio::test]
async fn packages_share_one_permission() {
    let machine = Machine::new("arch");
    machine.add_pacman();
    let app = machine.manager();
    app.manager
        .set_required(&required(&["mgba", "ppsspp", "snes9x"]));
    app.run(Wish::AllRequired, "");
    app.idle().await;
    app.until("pacman is asked", |a| {
        a.get("mgba").source == "Arch package"
    })
    .await;
    assert_eq!(machine.log().matches("pkexec ").count(), 1);
    assert!(
        machine
            .log()
            .contains("-S --needed --noconfirm -- snes9x-gtk mgba-qt ppsspp")
    );
    assert!(app.heard("2 emulators were installed"));
    // The stand-in package has no PPSSPPSDL, which has to be noticed.
    let ppsspp = app.get("ppsspp");
    assert_eq!(ppsspp.status, Failed);
    assert!(ppsspp.detail.contains("not found afterwards"));

    app.run(Wish::Uninstall, "mgba");
    app.idle().await;
    assert!(!app.get("mgba").installed);
    assert!(machine.log().contains("-Rs --noconfirm -- mgba-qt"));
}

#[tokio::test]
async fn a_failed_transaction_can_be_retried() {
    let machine = Machine::new("arch");
    machine.add_pacman();
    write(&machine.root.join("fail"), "x");
    let app = machine.manager();
    app.run(Wish::Install, "mgba");
    app.idle().await;
    let mgba = app.get("mgba");
    assert_eq!(mgba.status, Failed);
    assert!(mgba.detail.contains("pacman -Syu"), "{}", mgba.detail);
    fs::remove_file(machine.root.join("fail")).unwrap();
    app.manager.retry("mgba");
    app.idle().await;
    assert!(app.get("mgba").installed);
}

#[tokio::test(flavor = "multi_thread")]
async fn quitting_lets_pacman_finish() {
    let machine = Machine::new("arch");
    machine.add_pacman();
    let done = machine.root.join("done");
    machine.program(
        "pacman",
        &format!(
            "sleep 0.5; echo output; echo more; touch '{}'",
            done.display()
        ),
    );
    let app = machine.manager();
    app.run(Wish::Install, "mgba");
    app.until("it runs", |a| a.status("mgba") == Installing)
        .await;
    let mgba = app.get("mgba");
    assert!(!mgba.can_cancel && mgba.detail.contains("cannot be interrupted"));
    app.manager.cancel("mgba");
    app.manager.shut_down();
    assert!(done.exists());
}

#[tokio::test]
async fn cancelling_reaches_what_a_command_started() {
    let machine = Machine::new("debian");
    let ended = machine.root.join("ended");
    let script = "case $1 in install) trap 'touch END; exit 1' INT; sleep 30 & wait;; esac";
    machine.program("flatpak", &script.replace("END", &ended.to_string_lossy()));
    let app = machine.manager();
    app.run(Wish::Install, "sameboy");
    app.until("it runs", |a| a.status("sameboy") == Installing)
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    app.manager.cancel("sameboy");
    app.idle().await;
    assert_eq!(app.status("sameboy"), Missing);
    assert!(ended.exists());
}

#[tokio::test]
async fn leaves_running_and_foreign_installations_alone() {
    let mut machine = Machine::new("arch");
    // Put there by hand: usable, but not Rift's to change.
    machine.program("mgba-qt", "");
    let app = machine.manager();
    assert!(app.status("mgba") == Installed && !app.get("mgba").can_uninstall);
    assert_eq!(app.manager.plan(Wish::Uninstall, "mgba", None).button, "");
    assert_eq!(app.manager.plan(Wish::Install, "mgba", None).button, "");
    fs::remove_file(machine.root.join("bin/mgba-qt")).unwrap();

    machine.host.distro = "debian".into();
    machine
        .network
        .mgba("0.11.0", "2026-01-01T00:00:00Z", PROGRAM);
    let app = machine.manager();
    app.run(Wish::Install, "mgba");
    app.idle().await;

    // An AppImage runs from a mount and names itself in the environment.
    let program = locate(emulator("mgba").unwrap(), &machine.host)
        .unwrap()
        .program;
    let environ = machine.root.join("proc/4242/environ");
    write(&environ, &format!("A=1\0APPIMAGE={}\0", program.display()));
    app.run(Wish::Uninstall, "mgba");
    app.idle().await;
    let mgba = app.get("mgba");
    assert!(mgba.status == Failed && mgba.detail.contains("running") && mgba.installed);

    fs::remove_file(environ).unwrap();
    app.manager.retry("mgba");
    app.idle().await;
    assert!(!app.get("mgba").installed);
}

// ── checks and settings ──────────────────────────────────────────────

#[tokio::test]
async fn checks_for_updates_once_a_day() {
    let machine = Machine::new("arch");
    machine.add_pacman();
    machine.program("mgba-qt", "");
    let search = "https://archlinux.org/packages/search/json/";
    let answer = r#"{"results":[{"repo":"extra","epoch":0,"pkgver":"2.0","pkgrel":"1"}]}"#;
    machine.network.put(search, answer);
    let requests = || machine.network.requests.lock().unwrap().len();

    let app = machine.manager();
    // Turned off, nothing is asked.
    app.manager.set_auto_check(false);
    app.manager.begin();
    app.until("pacman is asked", |a| {
        a.get("mgba").source == "Arch package"
    })
    .await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(requests(), 0);

    app.manager.set_auto_check(true);
    app.manager.begin();
    app.until("the update is found", |a| {
        a.status("mgba") == UpdateAvailable
    })
    .await;
    // Only what is installed.
    assert_eq!(requests(), 1);
    assert!(!app.manager.view().checking && app.notices().is_empty());

    // Arch packages are explained, not updated one by one.
    let plan = app.manager.plan(Wish::Update, "mgba", None);
    assert!(plan.button.is_empty() && plan.body.contains("pacman -Syu"));
    app.manager.run(&plan);
    assert!(!app.get("mgba").busy && !machine.log().contains("-S "));

    // The next start remembers, and does not ask again.
    let app = machine.manager();
    app.manager.begin();
    app.until("it is still known", |a| a.status("mgba") == UpdateAvailable)
        .await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(requests(), 1);
    // Unless told to, and then it answers.
    app.manager.check_for_updates();
    app.until("the check ends", |a| !a.notices().is_empty())
        .await;
}

#[tokio::test]
async fn keeps_settings_of_the_other_application() {
    let machine = Machine::new("arch");
    let path = machine.root.join("emulators.json");
    // As the Qt application writes it.
    write(
        &path,
        r#"{"autoCheck": true, "checked": "2026-12-01T08:00:00Z", "fullscreen": false, "new": 1,
            "latest": {"mgba": {"published": "2026", "source": "upstream", "version": "9"}}}"#,
    );
    let app = machine.manager();
    let view = app.manager.view();
    assert!(view.auto_check && !view.fullscreen);
    assert_eq!(app.get("mgba").latest_version, "9");

    app.manager.set_auto_check(false);
    let saved: serde_json::Value = serde_json::from_str(&text(&path)).unwrap();
    assert_eq!(saved["autoCheck"], false);
    assert_eq!(
        (&saved["fullscreen"], &saved["new"]),
        (&json!(false), &json!(1))
    );
    assert_eq!(saved["latest"]["mgba"]["version"], "9");
    assert!(!machine.manager().manager.view().auto_check);
}

// ── files of your own ────────────────────────────────────────────────

#[tokio::test]
async fn imports_firmware() {
    let machine = Machine::new("arch");
    let log = machine.root.join("log");
    machine.program("duckstation-qt", "");
    machine.program(
        "rpcs3",
        &format!("echo \"rpcs3 $*\" >> '{}'", log.display()),
    );
    machine.program("eden", "");
    let app = machine.manager();
    assert_eq!(app.get("duckstation").firmware_status, "Missing");

    let bios = machine.root.join("my bios.bin");
    write(&bios, "too small");
    app.manager.import_firmware("duckstation", 0, &bios);
    assert!(app.heard("does not look like"));
    write(&bios, &"x".repeat(0x80000));
    app.manager.import_firmware("duckstation", 0, &bios);
    assert_eq!(app.get("duckstation").firmware_status, "Ready");
    assert!(bios.exists());

    // RPCS3 installs its own system software from the file.
    let update = machine.root.join("PS3UPDAT.PUP");
    write(&update, "x");
    app.manager.import_firmware("rpcs3", 0, &update);
    let expected = format!("rpcs3 --installfw {}", update.display());
    app.until("RPCS3 gets the file", |_| machine.log().contains(&expected))
        .await;

    // A file that is there is never replaced.
    let keys = machine.host.data_home.join("eden/keys/prod.keys");
    write(&keys, "mine");
    app.manager.import_firmware("eden", 0, &update);
    assert!(app.heard("There is already a file"));
    assert_eq!(text(&keys), "mine");
}

#[tokio::test]
async fn hands_packages_to_their_emulator() {
    let machine = Machine::new("arch");
    let mut pkg = vec![0u8; 0x100];
    pkg[..4].copy_from_slice(b"\x7FPKG");
    pkg[7] = 1;
    pkg[0x30..0x54].copy_from_slice(b"EP0102-NPEB00037_00-ABCDEFGH00000000");
    let file = machine.root.join("game.pkg");
    fs::write(&file, pkg).unwrap();

    machine.program("rpcs3", "");
    let app = machine.manager();
    app.manager.install_package("rpcs3", &file);
    app.until("it closes", |a| a.heard("RPCS3 did not install game.pkg"))
        .await;

    let eboot = machine
        .host
        .config_home
        .join("rpcs3/dev_hdd0/game/NPEB00037/USRDIR/EBOOT.BIN");
    let script = format!(
        "[ \"$*\" = '--installpkg {}' ] && mkdir -p '{}' && touch '{}'",
        file.display(),
        eboot.parent().unwrap().display(),
        eboot.display()
    );
    machine.program("rpcs3", &script);
    app.manager.install_package("rpcs3", &file);
    app.until("it is installed", |a| a.heard("Installed in RPCS3"))
        .await;
}

#[tokio::test]
async fn opens_folders_that_exist() {
    let machine = Machine::new("arch");
    machine.program("rpcs3", "");
    let app = machine.manager();
    let folders = app.get("rpcs3").folders;
    let settings = folders.iter().position(|f| f.label == "Settings").unwrap();
    assert_eq!(folders[settings].note, "~/.config/rpcs3");
    assert!(app.manager.folder("rpcs3", settings).is_err());
    let config = machine.host.config_home.join("rpcs3");
    fs::create_dir_all(&config).unwrap();
    assert_eq!(app.manager.folder("rpcs3", settings), Ok(config));
    assert!(app.manager.folder("rpcs3", 99).is_err());
}

#[tokio::test]
async fn update_check_rescans_manual_emulators_without_treating_windows_files_as_linux_programs() {
    let machine = Machine::new("arch");
    machine.program("sameboy.exe", "");
    let app = machine.manager();
    assert!(!app.get("sameboy").installed);
    machine.program("sameboy", "");
    app.manager.check_for_updates();
    assert_eq!(app.status("sameboy"), Installed);
    assert!(!app.get("sameboy").can_uninstall);
    app.until("update check finishes", |a| !a.manager.view().checking)
        .await;
    fs::remove_file(machine.root.join("bin/sameboy")).unwrap();
    app.manager.check_for_updates();
    assert!(!app.get("sameboy").installed);
}

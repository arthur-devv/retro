//! How the rest of Rift uses the storage: the application, the discovery
//! engine, and later a home server.

mod common;

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use common::Home;
use rift_storage::migrate::Phase;
use rift_storage::provider::{Capabilities, Local, Provider, Stat};
use rift_storage::saves::Player;
use rift_storage::usage::NativeInstall;
use rift_storage::{Category, Error, GameRef, Kind, Lock, Manager, Result, StorageRef, Task};

fn manager(home: &Home) -> Manager {
    Manager::new(home.dirs(), Some(home.source()))
}

#[test]
fn an_application_needs_only_the_manager() {
    let home = Home::new().with_library();
    let rift = manager(&home);
    let quiet = Task::quiet();
    let start = rift.overview().unwrap();
    assert!(!start.ready && !start.working && start.unfinished.is_none());
    assert_eq!(rift.plan(vec![], true, &quiet).unwrap_err().kind, Kind::NotFound, "nothing is set up yet");
    assert!(rift.create(false).unwrap().ready);

    let preview = rift.plan(vec!["nds".into()], true, &quiet).unwrap();
    assert_eq!(preview.games, 2);
    assert_eq!(rift.apply(&preview.id, &quiet).unwrap().phase, Phase::Done);
    assert!(!rift.moving().unwrap());
    let old = home.path.join("ROMs/DS/Mario Kart.nds");
    let new = home.path.join("Rift/ROMs/nds/Mario Kart.nds");
    let plan = rift.migration(&preview.id).unwrap();
    assert_eq!((plan.moved(&old), plan.moved(Path::new("/usr/bin/x"))), (Some(new), None));

    let done = rift.overview().unwrap();
    assert_eq!((done.history.len(), done.working), (1, false));
    rift.undo(&preview.id, &quiet).unwrap();
    assert!(old.is_file());
}

#[test]
fn only_one_change_at_a_time() {
    let home = Home::new().with_library();
    let rift = manager(&home);
    rift.create(false).unwrap();
    let other = Lock::acquire(&home.dirs()).unwrap();
    assert!(rift.overview().unwrap().working);
    assert_eq!(rift.back_up("test", &Task::quiet()).unwrap_err().kind, Kind::InUse);
    assert!(rift.scan(&home.path, None, &Task::quiet()).is_ok(), "looking is always possible");
    drop(other);
    rift.back_up("test", &Task::quiet()).unwrap();
    // While it moves, no game may start.
    let preview = rift.plan(vec![], true, &Task::quiet()).unwrap();
    let (never, moving) = (AtomicBool::new(false), AtomicBool::new(false));
    let report = |what: &str, _: u64, _: u64| {
        if what.starts_with("Moving") {
            moving.fetch_or(rift.moving().unwrap(), Ordering::Relaxed);
        }
    };
    rift.apply(&preview.id, &Task::new(&never, &report)).unwrap();
    assert!(moving.into_inner() && !rift.moving().unwrap());
}

#[test]
fn the_discovery_engine_installs_and_reports_native_games() {
    let home = Home::new().with_library();
    let mut rift = manager(&home);
    rift.create(false).unwrap();
    let game = GameRef { console: "nds".into(), id: "nds/Mario Kart.nds".into(), title: "Mario Kart".into() };
    let port = Player::native("kart-recomp").unwrap();

    // Installed into the storage, and remembered without an absolute path.
    let storage = rift.storage().unwrap();
    let program = storage.game_dir(Category::Native, &game).unwrap().join("kart-recomp/kart");
    common::write(&program, "program");
    let reference = storage.reference(&program).unwrap();
    assert!(reference.to_string().starts_with("native/nds/mario-kart-"));
    assert_eq!(storage.resolve(&reference), program);

    // Its saves have a place of their own, and are in every backup.
    let saves = rift.save_dir(&game, "", &port).unwrap();
    assert_ne!(saves, rift.save_dir(&game, "", &Player::emulator("melonds").unwrap()).unwrap());
    common::write(&saves.join("cup.dat"), "gold");
    let backup = rift.back_up("test", &Task::quiet()).unwrap();
    assert!(common::tree(&backup.path).values().any(|v| v.ends_with(" gold")));

    // One that another program installed is counted, and its folder stays.
    home.write("ROMs/GB/Ports/tetris", "port");
    rift.installed =
        vec![NativeInstall { name: "Tetris DX".into(), path: home.path.join("ROMs/GB/Ports"), owner: "Another launcher".into() }];
    let usage = rift.usage(&Task::quiet()).unwrap();
    let native = usage.categories.iter().find(|r| r.key == Category::Native).unwrap();
    assert_eq!((native.bytes, native.elsewhere_bytes), (7, 4));
    let preview = rift.plan(vec![], true, &Task::quiet()).unwrap();
    let blocked: Vec<_> = preview.units.iter().filter_map(|u| u.blocked.as_deref()).collect();
    assert_eq!(blocked.len(), 1);
    assert!(blocked[0].contains("Another launcher keeps Tetris DX"), "{}", blocked[0]);
}

/// A server without local paths, to show that nothing in the interface needs
/// them. The real one would speak a network protocol here.
struct Server {
    files: Mutex<BTreeMap<StorageRef, Vec<u8>>>,
    connected: AtomicBool,
}

impl Server {
    fn files(&self) -> Result<std::sync::MutexGuard<'_, BTreeMap<StorageRef, Vec<u8>>>> {
        if self.connected.load(Ordering::Relaxed) {
            Ok(self.files.lock().unwrap())
        } else {
            Err(Error::new(Kind::Offline, "The server does not answer."))
        }
    }
}

impl Provider for Server {
    fn id(&self) -> &str {
        "home-server"
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities { local_paths: false, writable: true }
    }
    fn stat(&self, file: &StorageRef) -> Result<Option<Stat>> {
        Ok(self.files()?.get(file).map(|b| Stat { file: file.clone(), bytes: b.len() as u64, modified: 0 }))
    }
    fn list(&self, category: Category) -> Result<Vec<Stat>> {
        let files = self.files()?;
        let mine = files.iter().filter(|(f, _)| f.category() == category);
        Ok(mine.map(|(f, b)| Stat { file: f.clone(), bytes: b.len() as u64, modified: 0 }).collect())
    }
    fn open(&self, file: &StorageRef) -> Result<Box<dyn Read + Send>> {
        let bytes = self.files()?.get(file).cloned().ok_or_else(|| Error::new(Kind::NotFound, "No such file."))?;
        Ok(Box::new(Cursor::new(bytes)))
    }
    fn local_path(&self, _: &StorageRef) -> Option<PathBuf> {
        None
    }
    fn put(&self, file: &StorageRef, from: &Path, task: &Task) -> Result<String> {
        let mut files = self.files()?;
        if files.contains_key(file) {
            return Err(Error::new(Kind::Conflict, "It exists already."));
        }
        files.insert(file.clone(), std::fs::read(from).unwrap());
        rift_storage::files::hash_file(from, task, &mut |_| {})
    }
    fn space(&self, _: Category) -> Result<(u64, u64)> {
        Ok((1, 1))
    }
}

/// What a cache does before a game is played: only through the interface.
fn fetch(from: &dyn Provider, to: &dyn Provider, file: &StorageRef, scratch: &Path) -> Result<PathBuf> {
    if let Some(path) = from.local_path(file).or_else(|| to.local_path(file)) {
        return Ok(path);
    }
    let mut download = std::fs::File::create(scratch).unwrap();
    std::io::copy(&mut from.open(file)?, &mut download).unwrap();
    to.put(file, scratch, &Task::quiet())?;
    Ok(to.local_path(file).unwrap())
}

#[test]
fn a_server_fits_behind_the_same_interface() {
    let (here, there) = (Home::new(), Home::new());
    let (pc, laptop) = (Local::new(here.storage()), Local::new(there.storage()));
    let server = Server { files: Mutex::default(), connected: true.into() };
    let game = GameRef { console: "nds".into(), id: "nds/a.nds".into(), title: "A".into() };
    let rom: StorageRef = "roms/nds/a.nds".parse().unwrap();
    let update = StorageRef::for_game(Category::Updates, &game, "1.1.bin").unwrap();

    for file in [&rom, &update] {
        common::write(&here.storage().resolve(file), &format!("content of {file}"));
        server.put(file, &pc.local_path(file).unwrap(), &Task::quiet()).unwrap();
    }
    // Another device finds the same files under the same names.
    for file in [&rom, &update] {
        let path = fetch(&server, &laptop, file, &there.path.join("download")).unwrap();
        assert_eq!(path, there.storage().resolve(file));
        assert_eq!(std::fs::read_to_string(path).unwrap(), format!("content of {file}"));
    }
    assert_eq!(server.list(Category::Roms).unwrap().len(), 1);

    // Away: what is here still plays, and nothing looks deleted.
    server.connected.store(false, Ordering::Relaxed);
    assert_eq!(server.stat(&rom).unwrap_err().kind, Kind::Offline);
    assert!(fetch(&server, &laptop, &rom, &there.path.join("download")).is_ok());
    assert_ne!(pc.id(), laptop.id());
}

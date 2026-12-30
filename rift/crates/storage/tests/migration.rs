mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use common::{Home, tree};
use rift_storage::migrate::{self, Options, Phase};
use rift_storage::{Category, Kind, Lock, Storage, Task, saves};

fn ids(home: &Home) -> BTreeSet<String> {
    home.library().games.into_iter().filter(|g| g.file.is_file()).map(|g| g.game.id).collect()
}

fn apply(home: &Home, storage: &mut Storage, id: &str) -> rift_storage::Result<migrate::Progress> {
    migrate::apply(storage, &home.adapters(), id, &Task::quiet())
}

/// What the preview must never touch.
fn world(home: &Home) -> Vec<std::collections::BTreeMap<String, String>> {
    vec![tree(&home.path.join("ROMs")), tree(&home.path.join("Rift/ROMs")), tree(&home.path.join("Rift/Updates"))]
}

#[test]
fn moves_everything_and_keeps_the_library() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let (before, start, library) = (ids(&home), world(&home), home.read("library.json"));

    let (plan, preview) = home.plan(&storage);
    assert_eq!((world(&home), home.read("library.json")), (start, library), "a preview changes nothing");
    assert_eq!(preview.problem, None);
    assert_eq!((preview.games, preview.units.len()), (6, 5));
    assert!(preview.units.iter().all(|u| !u.copy && u.blocked.is_none()));
    let ds = preview.units.iter().find(|u| u.console == "nds").unwrap();
    assert_eq!((ds.saves, ds.files, ds.target.clone()), (1, 4, home.path.join("Rift/ROMs/nds")));
    assert_eq!(ds.entries.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Mario Kart.nds", "Mario Kart.sav", "Sub", "media"]);
    assert_eq!(preview.units.iter().map(|u| u.sorted.len()).sum::<usize>(), 1, "the update");
    assert_eq!(preview.mentions, [home.path.join("config/RMG/mupen64plus.cfg")]);

    let done = apply(&home, &mut storage, &plan.id).unwrap();
    assert_eq!((done.phase, done.warnings.len()), (Phase::Done, 0), "{:?}", done.warnings);
    assert_eq!(ids(&home), before, "the same games by the same IDs");
    assert!(home.library().games.iter().all(|g| g.file.starts_with(home.path.join("Rift/ROMs"))));
    assert!(home.read("library.json").contains("\"rating\": 0.5"));
    assert_eq!(home.read("Rift/ROMs/nds/Mario Kart.sav"), "my best times");
    assert_eq!(home.read("Rift/ROMs/wiiu/Kart [Game]/content/a/b.szs"), "track");
    let updates: Vec<_> = tree(&home.path.join("Rift/Updates/switch")).into_keys().filter(|p| p.ends_with(".nsp")).collect();
    assert_eq!(updates.len(), 1);
    // Programs that still know the old folders find everything.
    assert_eq!(home.read("ROMs/DS/Sub/Pokémon.nds"), "the game Sub/Pokémon.nds");
    assert!(fs::symlink_metadata(home.path.join("ROMs/DS")).unwrap().is_symlink());

    // The saves were backed up first, from beside the games and elsewhere.
    let backup = saves::backups(&storage).remove(0);
    assert_eq!(Some(&backup.id), done.backup.as_ref());
    let kept: String = tree(&backup.path).into_values().collect();
    for text in ["my best times", "hero", "playTime", "Dir = "] {
        assert!(kept.contains(text), "{text}");
    }
    let (_, again) = home.plan(&storage);
    assert!(again.units.is_empty() && again.problem.is_some(), "nothing left to do");
}

#[test]
fn undo_restores_the_exact_state_and_brings_new_saves_along() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let (start, library) = (world(&home), home.library().games.iter().map(|g| g.file.clone()).collect::<Vec<_>>());
    let (plan, _) = home.plan(&storage);
    apply(&home, &mut storage, &plan.id).unwrap();
    home.write("Rift/ROMs/gb/Tetris.sav", "made after the move");
    let undone = migrate::undo(&storage, &plan.id, &Task::quiet()).unwrap();
    assert_eq!((undone.phase, undone.warnings), (Phase::Undone, vec![]));
    assert_eq!(home.read("ROMs/GB/Tetris.sav"), "made after the move");
    fs::remove_file(home.path.join("ROMs/GB/Tetris.sav")).unwrap();
    assert_eq!(world(&home), start);
    assert_eq!(home.library().games.iter().map(|g| g.file.clone()).collect::<Vec<_>>(), library);
    assert_eq!(migrate::undo(&storage, &plan.id, &Task::quiet()).unwrap_err().kind, Kind::Conflict);
}

#[test]
fn a_failure_anywhere_puts_everything_back() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let start = world(&home);
    let library = home.library().games.iter().map(|g| g.file.clone()).collect::<Vec<_>>();
    let steps = AtomicU32::new(u32::MAX);
    let mut stopped = 0;
    // Stop at every point at which it can be stopped.
    for stop_at in 0.. {
        let (plan, _) = home.plan(&storage);
        steps.store(stop_at, Ordering::Relaxed);
        let cancel = AtomicBool::new(false);
        let report = |_: &str, _: u64, _: u64| {
            if steps.fetch_sub(1, Ordering::Relaxed) == 0 {
                cancel.store(true, Ordering::Relaxed);
            }
        };
        match migrate::apply(&mut storage, &home.adapters(), &plan.id, &Task::new(&cancel, &report)) {
            Err(e) => {
                assert_eq!(e.kind, Kind::Cancelled, "{e}");
                assert_eq!(world(&home), start, "after {stop_at} steps");
                assert_eq!(home.library().games.iter().map(|g| g.file.clone()).collect::<Vec<_>>(), library);
                assert_eq!(migrate::unfinished(&storage), None);
                stopped += 1;
            }
            Ok(_) => break,
        }
    }
    assert!(stopped > 15, "{stopped}");
    assert_eq!(ids(&home).len(), 6);
}

#[test]
fn a_file_that_cannot_move_rolls_the_rest_back() {
    if rustix::process::geteuid().is_root() {
        return; // Root may write anywhere.
    }
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let (start, (plan, _)) = (world(&home), home.plan(&storage));
    let locked = home.path.join("ROMs/WiiU/Kart [Game]/content/a");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    let e = apply(&home, &mut storage, &plan.id).unwrap_err();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(e.message.contains("put back"), "{e}");
    assert_eq!(world(&home), start);
}

#[test]
fn a_library_that_cannot_be_updated_rolls_back() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let (plan, _) = home.plan(&storage);
    let start = world(&home);
    let library = home.read("library.json");
    fs::write(home.path.join("library.json"), "{ broken").unwrap();
    assert!(apply(&home, &mut storage, &plan.id).is_err());
    assert_eq!(world(&home), start);
    assert_eq!(home.read("library.json"), "{ broken", "left for recovery");
    fs::write(home.path.join("library.json"), &library).unwrap();
    if rustix::process::geteuid().is_root() {
        return;
    }
    // This one fails after every file has moved.
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&home.path, fs::Permissions::from_mode(0o555)).unwrap();
    let e = apply(&home, &mut storage, &plan.id).unwrap_err();
    assert!(e.message.contains("library.json"), "{e}");
    // Putting back has nothing to change in the library either.
    fs::set_permissions(&home.path, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!((world(&home), home.read("library.json")), (start, library));
}

#[test]
fn never_overwrites_what_is_there() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let (plan, _) = home.plan(&storage);
    home.write("Rift/ROMs/nds/Mario Kart.sav", "other progress");
    let start = world(&home);
    assert_eq!(apply(&home, &mut storage, &plan.id).unwrap_err().kind, Kind::Conflict);
    assert_eq!(world(&home), start);

    // A new preview says why, and the other consoles can still move.
    let (plan, preview) = home.plan(&storage);
    let ds = preview.units.iter().find(|u| u.console == "nds").unwrap();
    assert!(ds.blocked.as_ref().unwrap().contains("Mario Kart.sav"));
    apply(&home, &mut storage, &plan.id).unwrap();
    assert_eq!(home.read("Rift/ROMs/nds/Mario Kart.sav"), "other progress");
    assert_eq!(home.read("ROMs/DS/Mario Kart.sav"), "my best times");
    assert_eq!(ids(&home).len(), 6);
}

#[test]
fn refuses_when_files_changed_or_are_in_use() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let (plan, _) = home.plan(&storage);
    home.write("ROMs/GB/New.gb", "added since");
    assert_eq!(apply(&home, &mut storage, &plan.id).unwrap_err().kind, Kind::Conflict);

    home.open_in("recomplauncher", "ROMs/Switch/Odyssey [0100000000010000].nsp");
    let (plan, preview) = home.plan(&storage);
    assert_eq!(preview.busy, ["recomplauncher"]);
    let e = apply(&home, &mut storage, &plan.id).unwrap_err();
    assert_eq!((e.kind, e.message.contains("recomplauncher")), (Kind::InUse, true));

    // Leaving that console out is enough.
    let (plan, preview) = home.plan_with(&storage, &Options { consoles: vec!["gb".into()], link: true, installed: vec![] });
    assert!(preview.busy.is_empty());
    apply(&home, &mut storage, &plan.id).unwrap();
    assert!(home.path.join("Rift/ROMs/gb/New.gb").exists() && home.path.join("ROMs/DS/Mario Kart.nds").exists());
}

#[test]
fn does_not_move_folders_that_hold_more_than_games() {
    let home = Home::new();
    let storage = home.storage();
    home.write("Downloads/a.nds", "x");
    home.write("b.gb", "x");
    home.write("shared/c.gba", "x");
    home.write("shared/d.gbc", "x");
    home.write("tax return.pdf", "x");
    home.write("library.json", r#"{"collections":[],"games":[
        {"id":"nds/a.nds","collection":"nds","title":"A","file":"Downloads/a.nds"},
        {"id":"gb/b.gb","collection":"gb","title":"B","file":"b.gb"},
        {"id":"gba/c.gba","collection":"gba","title":"C","file":"shared/c.gba"},
        {"id":"gbc/d.gbc","collection":"gbc","title":"D","file":"shared/d.gbc"}]}"#);
    let (_, preview) = home.plan(&storage);
    assert_eq!(preview.units.len(), 4);
    assert!(preview.units.iter().all(|u| u.blocked.is_some()), "{preview:#?}");
    assert!(preview.problem.is_some());
}

#[test]
fn follows_a_folder_configuration() {
    let home = Home::new();
    let mut storage = home.storage();
    home.write("games/DS/a.nds", "a");
    home.write("library.json", "{\n  \"systems\": [\n    { \"id\": \"nds\", \"name\": \"DS\", \"directory\": \"games/DS\", \"extensions\": [\".nds\"] }\n  ]\n}\n");
    let source = rift_storage::library::Source::Config(home.path.join("library.json"));
    let load = || rift_storage::library::Library::load(&source).unwrap();
    let before = load().games[0].game.id.clone();
    let options = Options { consoles: vec![], link: false, installed: vec![] };
    let plan = migrate::plan(&storage, Some(&source), &load(), &options, &Task::quiet()).unwrap();
    apply(&home, &mut storage, &plan.id).unwrap();
    assert_eq!(load().games[0].game.id, before);
    assert_eq!(load().games[0].file, home.path.join("Rift/ROMs/nds/a.nds"));
    assert!(!home.path.join("games/DS").exists(), "no link was asked for");
}

#[test]
fn brings_files_along_after_the_storage_moved() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let (plan, _) = home.plan(&storage);
    apply(&home, &mut storage, &plan.id).unwrap();
    home.write("Rift/Mods/nds/kart/a.txt", "mod");
    storage.set_root(&home.path.join("Second")).unwrap();
    storage.create(false).unwrap();
    assert_eq!(ids(&home).len(), 6, "still played from the old place");
    let (plan, preview) = home.plan(&storage);
    assert_eq!(preview.problem, None);
    apply(&home, &mut storage, &plan.id).unwrap();
    assert_eq!(home.read("Second/Mods/nds/kart/a.txt"), "mod");
    assert!(home.library().games.iter().all(|g| g.file.starts_with(home.path.join("Second")) && g.file.is_file()));
    assert_eq!(home.read("ROMs/GB/Tetris.gb"), "the game Tetris.gb", "through both links");
    assert!(storage.config.previous.is_empty() || !storage.config.previous.contains_key(&Category::Mods));
}

/// Choose a storage folder that the settings would refuse as a system folder.
fn settle(home: &Home, root: &Path) {
    home.write("config/rift/storage.json", &serde_json::json!({ "version": 1, "root": root }).to_string());
}

/// Two places on different disks, if this computer has them.
fn two_disks() -> Option<(Home, tempfile::TempDir)> {
    let home = Home::at(Path::new(env!("CARGO_TARGET_TMPDIR"))).with_library();
    let other = tempfile::tempdir_in("/dev/shm").ok()?;
    let device = |p: &Path| rift_storage::files::device(p);
    (device(&home.path) != device(other.path())).then_some((home, other))
}

#[test]
fn copies_to_another_disk_and_deletes_only_verified_originals() {
    let Some((home, disk)) = two_disks() else {
        eprintln!("skipped: needs /dev/shm on another device");
        return;
    };
    let rift = disk.path().join("Rift");
    settle(&home, &rift);
    let mut storage = home.storage();
    let start = tree(&home.path.join("ROMs"));

    // Cancelling in the middle leaves no copies.
    let (plan, preview) = home.plan(&storage);
    assert!(preview.units.iter().all(|u| u.copy) && preview.needed > preview.bytes);
    let cancel = AtomicBool::new(false);
    let report = |what: &str, done: u64, _: u64| {
        if what.starts_with("Copying") && done > 60 {
            cancel.store(true, Ordering::Relaxed);
        }
    };
    let e = migrate::apply(&mut storage, &home.adapters(), &plan.id, &Task::new(&cancel, &report)).unwrap_err();
    assert_eq!(e.kind, Kind::Cancelled);
    assert_eq!(tree(&home.path.join("ROMs")), start);
    assert_eq!(tree(&rift.join("ROMs")).len(), 1, "only the folder itself");

    let (plan, _) = home.plan(&storage);
    let done = apply(&home, &mut storage, &plan.id).unwrap();
    assert_eq!(done.warnings, Vec::<String>::new());
    assert!(home.library().games.iter().all(|g| g.file.starts_with(&rift) && g.file.is_file()));
    assert!(fs::symlink_metadata(home.path.join("ROMs/DS")).unwrap().is_symlink());
    fs::write(rift.join("ROMs/nds/Mario Kart.sav"), "even better times").unwrap();
    migrate::undo(&storage, &plan.id, &Task::quiet()).unwrap();
    assert_eq!(home.read("ROMs/DS/Mario Kart.sav"), "even better times");
    let same = |t: &std::collections::BTreeMap<String, String>| {
        t.iter().filter(|(k, _)| !k.ends_with("Kart.sav")).map(|(k, v)| (k.clone(), v.clone())).collect::<Vec<_>>()
    };
    assert_eq!(same(&tree(&home.path.join("ROMs"))), same(&start), "with the same dates");
}

/// Kill the real program at many moments, then recover.
#[test]
fn recovers_after_being_killed() {
    let other = tempfile::tempdir_in("/dev/shm").ok();
    let mut roots: Vec<PathBuf> = vec![PathBuf::from("Rift")];
    roots.extend(other.as_ref().map(|d| d.path().join("Rift")));
    let (mut put_back, mut finished) = (0, 0);
    for root in &roots {
        for delay in 0..24 {
            let home = Home::at(Path::new(env!("CARGO_TARGET_TMPDIR"))).with_library();
            for i in 0..60 {
                home.write(&format!("ROMs/WiiU/Kart [Game]/content/{i}.bin"), &"x".repeat(200_000));
            }
            let root = if root.is_absolute() { root.with_file_name(format!("Rift{delay}")) } else { home.path.join(root) };
            let run = |args: &[&str]| {
                let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_rift-storage"));
                c.args(["--library", home.path.join("library.json").to_str().unwrap()]).args(args);
                c.env("HOME", &home.path).env("XDG_CONFIG_HOME", home.path.join("config"));
                c.env("XDG_DATA_HOME", home.path.join("data")).env("XDG_CACHE_HOME", home.path.join("cache"));
                c.stdout(std::process::Stdio::piped());
                c
            };
            let result = |args: &[&str]| -> serde_json::Value {
                let out = run(args).output().unwrap();
                let text = String::from_utf8(out.stdout).unwrap();
                let last: serde_json::Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
                assert_eq!(last["type"], "result", "{last}");
                last["data"].clone()
            };
            settle(&home, &root);
            result(&["init"]);
            let start = tree(&home.path.join("ROMs"));
            let id = result(&["migrate", "plan"])["id"].as_str().unwrap().to_owned();

            let mut child = run(&["migrate", "apply", &id]).spawn().unwrap();
            // Wait for the first file to move, then a little longer.
            let journal = home.path.join("data/rift/storage/migrations").join(&id).join("progress.json");
            while !fs::read_to_string(&journal).unwrap_or_default().contains("moving") && child.try_wait().unwrap().is_none() {
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
            std::thread::sleep(std::time::Duration::from_micros(delay * 1500));
            let _ = child.kill();
            child.wait().unwrap();

            let storage = Storage::open(home.dirs()).unwrap();
            assert!(Lock::acquire(&home.dirs()).is_ok(), "the lock went with the program");
            if migrate::unfinished(&storage).is_some() {
                result(&["migrate", "recover"]);
            }
            assert_eq!(migrate::unfinished(&storage), None);
            let phase = migrate::load(&storage, &id).unwrap().1.phase;
            if phase == Phase::Done {
                finished += 1;
                assert!(home.library().games.iter().all(|g| g.file.starts_with(&root)));
            } else {
                put_back += 1;
                assert_eq!(tree(&home.path.join("ROMs")), start, "{phase:?} after {delay}");
                assert!(home.library().games.iter().all(|g| g.file.starts_with(home.path.join("ROMs"))));
            }
            assert_eq!(ids(&home).len(), 6);
            assert_eq!(home.read("ROMs/DS/Mario Kart.sav"), "my best times");
            let _ = fs::remove_dir_all(&root);
        }
    }
    eprintln!("{put_back} put back, {finished} finished");
    assert!(put_back > 0);
}

/// Make the record say that it stopped here.
fn stopped_at(home: &Home, id: &str, phase: &str) {
    let path = format!("data/rift/storage/migrations/{id}/progress.json");
    home.write(&path, &format!(r#"{{"phase":"{phase}","backup":null,"warnings":[]}}"#));
}

#[test]
fn finishing_after_a_crash_still_leaves_the_links() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let (plan, _) = home.plan(&storage);
    apply(&home, &mut storage, &plan.id).unwrap();
    // It stopped after removing the empty folder and before making the link.
    fs::remove_file(home.path.join("ROMs/DS")).unwrap();
    stopped_at(&home, &plan.id, "finishing");
    let record = migrate::recover(&mut storage, &Task::quiet()).unwrap().unwrap();
    assert_eq!((record.progress.phase, record.progress.warnings.len()), (Phase::Done, 0));
    assert_eq!(home.read("ROMs/DS/Mario Kart.sav"), "my best times");
}

#[test]
fn a_disk_older_than_the_record_is_put_back() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let start = world(&home);
    let (plan, _) = home.plan(&storage);
    apply(&home, &mut storage, &plan.id).unwrap();
    // A power cut lost one of the renames but not the record.
    fs::remove_file(home.path.join("ROMs/GB")).unwrap();
    fs::rename(home.path.join("Rift/ROMs/gb"), home.path.join("ROMs/GB")).unwrap();
    stopped_at(&home, &plan.id, "finishing");
    let record = migrate::recover(&mut storage, &Task::quiet()).unwrap().unwrap();
    assert_eq!(record.progress.phase, Phase::Undone);
    assert_eq!((world(&home), ids(&home).len()), (start, 6));
}

#[test]
fn a_damaged_record_stops_everything_else() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let (plan, _) = home.plan(&storage);
    apply(&home, &mut storage, &plan.id).unwrap();
    home.write(&format!("data/rift/storage/migrations/{}/progress.json", plan.id), "{");
    assert_eq!(migrate::unfinished(&storage), Some(plan.id));
    let options = Options { consoles: vec![], link: true, installed: vec![] };
    let e = migrate::plan(&storage, Some(&home.source()), &home.library(), &options, &Task::quiet()).unwrap_err();
    assert_eq!(e.kind, Kind::Conflict);
    assert!(migrate::recover(&mut storage, &Task::quiet()).unwrap_err().message.contains("damaged"));
}

#[test]
fn migrations_are_undone_newest_first() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let start = tree(&home.path.join("ROMs"));
    let (first, _) = home.plan(&storage);
    apply(&home, &mut storage, &first.id).unwrap();
    storage.set_root(&home.path.join("Second")).unwrap();
    storage.create(false).unwrap();
    let (second, _) = home.plan(&storage);
    apply(&home, &mut storage, &second.id).unwrap();

    let e = migrate::undo(&storage, &first.id, &Task::quiet()).unwrap_err();
    assert!(e.message.contains(&second.id), "{e}");
    migrate::undo(&storage, &second.id, &Task::quiet()).unwrap();
    assert_eq!(ids(&home).len(), 6);
    migrate::undo(&storage, &first.id, &Task::quiet()).unwrap();
    assert_eq!((tree(&home.path.join("ROMs")), ids(&home).len()), (start, 6));
}

#[test]
fn a_disk_that_is_away_is_not_a_deleted_library() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    storage.set_location(Category::Roms, Some(&home.path.join("Disk/Games"))).unwrap();
    storage.create(false).unwrap();
    let (plan, _) = home.plan(&storage);
    apply(&home, &mut storage, &plan.id).unwrap();
    let library = home.read("library.json");
    fs::rename(home.path.join("Disk"), home.path.join("unplugged")).unwrap();
    let old = tree(&home.path.join("ROMs"));
    for phase in ["done", "finishing", "undoing"] {
        stopped_at(&home, &plan.id, phase);
        let e = if phase == "done" {
            migrate::undo(&storage, &plan.id, &Task::quiet()).unwrap_err()
        } else {
            migrate::recover(&mut storage, &Task::quiet()).unwrap_err()
        };
        assert_eq!(e.kind, Kind::Offline, "{phase}: {e}");
        assert_eq!((tree(&home.path.join("ROMs")), home.read("library.json")), (old.clone(), library.clone()), "{phase}");
    }
    fs::rename(home.path.join("unplugged"), home.path.join("Disk")).unwrap();
    stopped_at(&home, &plan.id, "done");
    migrate::undo(&storage, &plan.id, &Task::quiet()).unwrap();
    assert_eq!(home.read("ROMs/DS/Mario Kart.sav"), "my best times");
}

#[test]
fn links_inside_a_folder_keep_working() {
    use std::os::unix::fs::symlink;
    let home = Home::new().with_library();
    let mut storage = home.storage();
    let update = "Odyssey Update [0100000000010800][v65536].nsp";
    symlink(update, home.path.join("ROMs/Switch/latest.nsp")).unwrap();
    home.write("shared/bios.bin", "bios");
    symlink(home.path.join("shared/bios.bin"), home.path.join("ROMs/GB/bios.bin")).unwrap();
    // This one names its own folder, which is about to change.
    symlink(home.path.join("ROMs/PS1/Crash/Crash.bin"), home.path.join("ROMs/PS1/absolute.bin")).unwrap();
    let start = world(&home);
    let (plan, preview) = home.plan(&storage);
    let blocked: Vec<_> = preview.units.iter().filter(|u| u.blocked.is_some()).map(|u| u.console.as_str()).collect();
    assert_eq!(blocked, ["ps1"]);
    apply(&home, &mut storage, &plan.id).unwrap();
    assert_eq!(home.read("Rift/ROMs/switch/latest.nsp"), "update", "so the update stays beside it");
    assert_eq!(home.read("Rift/ROMs/gb/bios.bin"), "bios");
    migrate::undo(&storage, &plan.id, &Task::quiet()).unwrap();
    assert_eq!(world(&home), start);
    assert_eq!(home.read("shared/bios.bin"), "bios", "what a link leads to is never touched");
}

#[test]
fn new_saves_come_back_from_a_folder_that_was_in_use() {
    let home = Home::new().with_library();
    let mut storage = home.storage();
    home.write("Rift/ROMs/nds/Other.nds", "imported before");
    home.write("Rift/ROMs/nds/Other.sav", "its save");
    let (plan, _) = home.plan(&storage);
    apply(&home, &mut storage, &plan.id).unwrap();
    home.write("Rift/ROMs/nds/Sub/Pokémon.nds.sav", "made after the move");
    migrate::undo(&storage, &plan.id, &Task::quiet()).unwrap();
    assert_eq!(home.read("ROMs/DS/Sub/Pokémon.nds.sav"), "made after the move");
    assert_eq!(home.read("Rift/ROMs/nds/Other.sav"), "its save");
    assert!(!home.path.join("ROMs/DS/Other.sav").exists());
}

#[test]
fn a_save_written_during_a_copy_wins() {
    let Some((home, disk)) = two_disks() else {
        eprintln!("skipped: needs /dev/shm on another device");
        return;
    };
    settle(&home, &disk.path().join("Rift"));
    let mut storage = home.storage();
    let (plan, _) = home.plan(&storage);
    let last = plan.id.clone();
    let report = |what: &str, _: u64, _: u64| {
        // The folder with this save was copied long before.
        if what == "Copying Switch" {
            home.write("ROMs/DS/Mario Kart.sav", "saved just now");
        }
    };
    let never = AtomicBool::new(false);
    let e = migrate::apply(&mut storage, &home.adapters(), &last, &Task::new(&never, &report)).unwrap_err();
    assert_eq!(e.kind, Kind::InUse, "{e}");
    assert_eq!(home.read("ROMs/DS/Mario Kart.sav"), "saved just now");
    assert!(home.library().games.iter().all(|g| g.file.starts_with(home.path.join("ROMs"))));
}

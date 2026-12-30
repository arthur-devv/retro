mod common;

use std::fs;

use common::Home;
use rift_storage::classify::FileKind;
use rift_storage::files::now;
use rift_storage::import::{self, Status};
use rift_storage::provider::{Local, Provider};
use rift_storage::{Category, Kind, StorageRef, Task, clean, integrity, saves, usage};

fn quiet() -> Task<'static> {
    Task::quiet()
}

#[test]
fn imports_new_games_to_where_the_library_looks() {
    let home = Home::new().with_library();
    let storage = home.storage();
    home.write("new/New Game.nds", "new");
    home.write("new/Copy of Tetris.gb", "the game Tetris.gb");
    home.write("new/Mario Kart.nds", "another version");
    home.write("new/PS2/Ratchet.iso", "disc");
    home.write("new/Unknown.iso", "disc of some kind");
    home.write("new/Failed.gba", "<!DOCTYPE html><p>404");
    home.write("new/Spyro.cue", "FILE \"Spyro (Track 1).bin\" BINARY\nFILE \"Spyro (Track 2).bin\" BINARY\n");
    home.write("new/Spyro (Track 1).bin", "one");
    home.write("new/Spyro (Track 2).bin", "two");
    home.write("new/Broken.cue", "FILE \"Gone.bin\" BINARY\n");
    home.write("new/Odyssey DLC [0100000000011001].nsp", "dlc");
    home.write("new/Other DLC [0100000000099001].nsp", "dlc");
    home.write("new/readme.txt", "hello");
    home.write("new/Splat [Game]/code/a.rpx", "code");
    home.write("new/Splat [Game]/content/b", "content");
    home.write("new/Splat [Game]/meta/meta.xml", "meta");
    let start = common::tree(&home.path.join("new"));

    let found = import::find(&storage, &home.library(), &home.path.join("new"), None, &quiet()).unwrap();
    let item = |title: &str| found.items.iter().find(|i| i.title.starts_with(title)).unwrap_or_else(|| panic!("{title}"));
    assert_eq!(item("New Game").status, Status::New);
    assert_eq!(item("New Game").files[0].1, home.path.join("ROMs/DS/New Game.nds"), "beside the others");
    assert_eq!(item("Copy of Tetris").status, Status::Duplicate);
    assert_eq!(item("Mario Kart").status, Status::Conflict);
    assert_eq!((item("Ratchet").console, item("Ratchet").status), (Some("ps2"), Status::New));
    assert_eq!(item("Ratchet").files[0].1, home.path.join("Rift/ROMs/ps2/Ratchet.iso"));
    assert_eq!(item("Unknown").status, Status::NeedsConsole);
    assert_eq!(item("Failed").status, Status::Problem);
    assert!(item("Broken").note.contains("Gone.bin"));
    // Its own folder is in the .bin files' console only with a hint.
    assert_eq!(found.items.iter().filter(|i| i.title.starts_with("Spyro")).count(), 1);
    assert_eq!(item("Splat").files.len(), 3);
    assert_eq!((item("Odyssey DLC").kind, item("Odyssey DLC").status), (FileKind::Dlc, Status::New));
    assert_eq!(item("Other DLC").status, Status::Problem);
    assert_eq!(found.ignored, 1);

    let done = import::import(&storage, &found.items, false, &quiet()).unwrap();
    assert!(done.failed.is_empty(), "{:?}", done.failed);
    assert_eq!(home.read("ROMs/DS/Mario Kart.nds"), "the game Mario Kart.nds", "not replaced");
    assert_eq!(home.read("ROMs/WiiU/Splat [Game]/content/b"), "content");
    let dlc = home.path.join("Rift/DLC/switch");
    assert_eq!(fs::read_dir(&dlc).unwrap().count(), 1, "a folder only for the game that needs one");
    assert_eq!(common::tree(&home.path.join("new")), start, "the originals stay");
}

#[test]
fn a_disc_stays_together_and_a_failed_import_leaves_nothing() {
    let home = Home::new().with_library();
    let storage = home.storage();
    home.write("new/Spyro.cue", "FILE \"1.bin\" BINARY\nFILE \"2.bin\" BINARY\n");
    home.write("new/1.bin", "one");
    home.write("new/2.bin", "two");
    let find = || import::find(&storage, &home.library(), &home.path.join("new"), Some("ps1"), &quiet()).unwrap();
    let found = find();
    assert_eq!((found.items.len(), found.items[0].files.len()), (1, 3));
    let before = common::tree(&home.path.join("ROMs"));
    fs::remove_file(home.path.join("new/2.bin")).unwrap();
    let done = import::import(&storage, &found.items, true, &quiet()).unwrap();
    assert_eq!((done.imported, done.failed.len()), (0, 1));
    assert_eq!(common::tree(&home.path.join("ROMs")), before);
    assert!(home.path.join("new/1.bin").exists(), "an original is deleted only when all are safe");

    home.write("new/2.bin", "two");
    assert_eq!(import::import(&storage, &find().items, true, &quiet()).unwrap().imported, 1);
    assert_eq!(home.read("ROMs/PS1/Spyro/2.bin"), "two");
    assert_eq!(fs::read_dir(home.path.join("new")).unwrap().count(), 0);
}

#[test]
fn does_not_offer_what_the_library_has() {
    let home = Home::new().with_library();
    let storage = home.storage();
    let found = import::find(&storage, &home.library(), &home.path, None, &quiet()).unwrap();
    assert_eq!((found.items.len(), found.known), (0, 6), "{:#?}", found.items);
}

#[test]
fn finds_duplicates_by_content() {
    let home = Home::new();
    let big = "x".repeat(200_000);
    home.write("a.nds", &big);
    home.write("b.nds", &big);
    home.write("c.nds", &format!("{}y{}", "x".repeat(99_999), "x".repeat(100_000)));
    home.write("d.nds", "small");
    fs::hard_link(home.path.join("d.nds"), home.path.join("e.nds")).unwrap();
    std::os::unix::fs::symlink(home.path.join("a.nds"), home.path.join("f.nds")).unwrap();
    let files = "abcdef".chars().map(|c| home.path.join(format!("{c}.nds")));
    let found = integrity::duplicates(files, &quiet()).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].bytes, found[0].files.clone()), (200_000, vec![home.path.join("a.nds"), home.path.join("b.nds")]));
}

#[test]
fn notices_changed_and_missing_files() {
    let home = Home::new();
    let storage = home.storage();
    let provider = Local::new(storage.clone());
    let check = |accept| integrity::verify(&storage, &provider, accept, &quiet()).unwrap();
    home.write("Rift/ROMs/nds/a.nds", "a");
    home.write("Rift/ROMs/nds/b.nds", "b");
    home.write("Rift/ROMs/nds/a.sav", "saves may change");
    assert_eq!(check(false).recorded, 2);
    home.write("Rift/ROMs/nds/a.sav", "often");
    assert_eq!(check(false).intact, 2);
    home.write("Rift/ROMs/nds/a.nds", "bit rot");
    fs::remove_file(home.path.join("Rift/ROMs/nds/b.nds")).unwrap();
    for _ in 0..2 {
        let result = check(false);
        assert_eq!(result.changed, ["roms/nds/a.nds".parse::<StorageRef>().unwrap()]);
        assert_eq!(result.missing, ["roms/nds/b.nds".parse::<StorageRef>().unwrap()]);
    }
    check(true);
    assert_eq!(check(false).intact, 1);
}

#[test]
fn restores_saves_only_with_permission() {
    let home = Home::new().with_library();
    let storage = home.storage();
    let origins = saves::emulator_origins(&home.adapters(), &home.dirs());
    assert_eq!(origins.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(), ["Rosalie's Mupen GUI saves", "Rosalie's Mupen GUI settings"]);
    let backup = saves::back_up(&storage, "test", &origins, &quiet()).unwrap();

    let save = "data/RMG/Save/Game/zelda.sra";
    home.write(save, "newer progress");
    let asked = saves::restore(&storage, &backup.id, false, &quiet()).unwrap();
    assert_eq!((asked.restored, asked.differ), (0, vec![home.path.join(save)]));
    assert_eq!(home.read(save), "newer progress");

    let done = saves::restore(&storage, &backup.id, true, &quiet()).unwrap();
    assert_eq!((done.restored, home.read(save).as_str()), (1, "hero"));
    // The replaced progress was kept.
    saves::restore(&storage, &done.safety.unwrap(), true, &quiet()).unwrap();
    assert_eq!(home.read(save), "newer progress");

    fs::remove_file(home.path.join(save)).unwrap();
    assert_eq!(saves::restore(&storage, &backup.id, false, &quiet()).unwrap().restored, 1, "nothing to replace");
}

#[test]
fn a_damaged_backup_restores_nothing_and_a_used_save_waits() {
    let home = Home::new().with_library();
    let storage = home.storage();
    let origins = saves::emulator_origins(&home.adapters(), &home.dirs());
    let backup = saves::back_up(&storage, "test", &origins, &quiet()).unwrap();
    home.write("data/RMG/Save/Game/zelda.sra", "now");
    home.open_in("RMG", "data/RMG/Save/Game/zelda.sra");
    assert_eq!(saves::restore(&storage, &backup.id, true, &quiet()).unwrap_err().kind, Kind::InUse);
    fs::remove_dir_all(home.path.join("proc/77")).unwrap();
    fs::write(backup.path.join("000/zelda.sra"), "rotten").unwrap();
    assert_eq!(saves::restore(&storage, &backup.id, true, &quiet()).unwrap_err().kind, Kind::Corrupt);
    assert_eq!(home.read("data/RMG/Save/Game/zelda.sra"), "now");
    assert!(saves::restore(&storage, "../../data", true, &quiet()).is_err());
}

#[test]
fn an_unfinished_backup_is_removed() {
    let home = Home::new().with_library();
    let storage = home.storage();
    let mut origins = saves::emulator_origins(&home.adapters(), &home.dirs());
    origins[0].files.push("vanished".into());
    assert!(saves::back_up(&storage, "test", &origins, &quiet()).is_err());
    assert_eq!(fs::read_dir(storage.dir(Category::Backups)).unwrap().count(), 0);
}

#[test]
fn cleans_only_leftovers() {
    let home = Home::new();
    let storage = home.storage();
    home.write("Rift/Downloads/game.zip", "finished");
    home.write("Rift/Downloads/other.zip.part", "half");
    home.write("Rift/ROMs/nds/.rift-partial-1", "cut off");
    home.write("Rift/ROMs/nds/a.nds", "game");
    home.write("cache/retro/retro/covers/1", "cover");
    home.write("precious", "x");
    std::os::unix::fs::symlink(&home.path, home.path.join("Rift/Downloads/link")).unwrap();
    let tomorrow = now() + 25 * 60 * 60;
    let names = |at| {
        let mut n: Vec<_> = clean::find(&storage, at).iter().map(|j| j.path.file_name().unwrap().to_str().unwrap().to_owned()).collect();
        n.sort();
        n
    };
    assert_eq!(names(now()), ["1"], "a recent download may still be running");
    assert_eq!(names(tomorrow), [".rift-partial-1", "1", "other.zip.part"]);
    assert_eq!(clean::clean(&storage, tomorrow, &quiet()).unwrap().files, 3);
    for kept in ["Rift/Downloads/game.zip", "Rift/ROMs/nds/a.nds", "precious"] {
        assert!(home.path.join(kept).exists());
    }
}

#[test]
fn counts_each_file_once() {
    let home = Home::new().with_library();
    let storage = home.storage();
    home.write("Rift/Mods/nds/x/a", "1234");
    home.write("data/retro/retro/emulators/rmg/app/rmg", "program");
    let native = usage::NativeInstall { name: "Port".into(), path: home.path.join("Port"), owner: "Someone".into() };
    home.write("Port/bin", "12345");
    let places = usage::places(&storage, &home.library(), &home.adapters(), &[native], &quiet()).unwrap();
    let usage = usage::usage(&storage, places, &quiet()).unwrap();
    let row = |c| usage.categories.iter().find(|r| r.key == c).unwrap();
    assert_eq!((row(Category::Mods).bytes, row(Category::Mods).elsewhere_bytes), (4, 0));
    assert_eq!(row(Category::Native).elsewhere_bytes, 5);
    assert_eq!(row(Category::Emulators).elsewhere[0].label, "Rosalie's Mupen GUI");
    let saves = &row(Category::GameSaves).elsewhere;
    assert_eq!(saves.iter().map(|p| p.bytes).sum::<u64>(), 13 + 4);
    let roms: u64 = row(Category::Roms).elsewhere_bytes;
    assert_eq!(roms + 13, rift_storage::files::measure(&home.path.join("ROMs")).0);
}

#[test]
fn the_local_provider_never_overwrites_and_knows_when_it_is_gone() {
    let home = Home::new();
    let provider = Local::new(home.storage());
    let file: StorageRef = "roms/nds/a.nds".parse().unwrap();
    home.write("a", "game");
    assert_eq!(provider.stat(&file).unwrap(), None);
    provider.put(&file, &home.path.join("a"), &quiet()).unwrap();
    assert_eq!(provider.stat(&file).unwrap().unwrap().bytes, 4);
    assert_eq!(provider.put(&file, &home.path.join("a"), &quiet()).unwrap_err().kind, Kind::Conflict);
    assert_eq!(provider.list(Category::Roms).unwrap().len(), 1);
    fs::rename(home.path.join("Rift"), home.path.join("unplugged")).unwrap();
    assert_eq!(provider.stat(&file).unwrap_err().kind, Kind::Offline, "not the same as a missing file");
    assert!(!provider.capabilities().writable && provider.capabilities().local_paths);
}

#[test]
fn a_save_that_changes_during_a_restore_is_kept() {
    let home = Home::new().with_library();
    let storage = home.storage();
    let origins = saves::emulator_origins(&home.adapters(), &home.dirs());
    let backup = saves::back_up(&storage, "test", &origins, &quiet()).unwrap();
    let save = "data/RMG/Save/Game/zelda.sra";
    home.write(save, "newer");
    let report = |what: &str, _: u64, _: u64| {
        if what == "Restoring" {
            home.write(save, "newest of all");
        }
    };
    let never = std::sync::atomic::AtomicBool::new(false);
    let e = saves::restore(&storage, &backup.id, true, &Task::new(&never, &report)).unwrap_err();
    assert_eq!((e.kind, home.read(save).as_str()), (Kind::InUse, "newest of all"));
    let safety = saves::backups(&storage).into_iter().find(|b| b.reason.contains("restoring")).unwrap();
    assert!(e.message.contains(&safety.id), "says where the saves from before are: {e}");
}

#[test]
fn backs_up_linked_saves_and_restores_through_the_link() {
    let home = Home::new().with_library();
    let storage = home.storage();
    home.write("synced/mario.eep", "from my other computer");
    let link = home.path.join("data/RMG/Save/Game/mario.eep");
    std::os::unix::fs::symlink(home.path.join("synced/mario.eep"), &link).unwrap();
    // A Windows prefix has a link to the whole disk.
    std::os::unix::fs::symlink(&home.path, home.path.join("data/RMG/Save/Game/z:")).unwrap();
    let origins = saves::emulator_origins(&home.adapters(), &home.dirs());
    let backup = saves::back_up(&storage, "test", &origins, &quiet()).unwrap();
    assert_eq!(backup.files, 3, "two saves and one settings file");
    home.write("synced/mario.eep", "changed");
    saves::restore(&storage, &backup.id, true, &quiet()).unwrap();
    assert_eq!(home.read("synced/mario.eep"), "from my other computer");
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
}

#[test]
fn a_backup_cannot_name_a_place_outside_its_origin() {
    let home = Home::new();
    let storage = home.storage();
    for origin in ["relative", "/a/../etc/x"] {
        home.write("Rift/Backups/bad/backup.json", &format!(
            r#"{{"version":1,"created":1,"reason":"","labels":[],"files":[{{"stored":"a","origin":"{origin}","sha256":"","bytes":0}}]}}"#));
        assert_eq!(saves::restore(&storage, "bad", true, &quiet()).unwrap_err().kind, Kind::Invalid);
    }
}

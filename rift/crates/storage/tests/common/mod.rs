#![allow(dead_code)]
//! A pretend home folder with a small library, emulator saves and settings.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use rift_storage::adapters::{self, Adapter};
use rift_storage::library::{Library, Source};
use rift_storage::migrate::{Options, Plan, Preview};
use rift_storage::{Dirs, Storage, Task, migrate};
use serde_json::{Value, json};

pub struct Home {
    _dir: tempfile::TempDir,
    pub path: PathBuf,
}

pub fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Every file below a folder with its content and date, and links with where
/// they lead.
pub fn tree(path: &Path) -> BTreeMap<String, String> {
    walkdir::WalkDir::new(path)
        .into_iter()
        .map(Result::unwrap)
        .map(|e| {
            let name = e.path().strip_prefix(path).unwrap().to_string_lossy().into_owned();
            let what = if e.file_type().is_dir() {
                "folder".into()
            } else if e.file_type().is_symlink() {
                format!("-> {}", fs::read_link(e.path()).unwrap().display())
            } else {
                let m = e.metadata().unwrap();
                format!("{}.{} {}", m.mtime(), m.mtime_nsec(), String::from_utf8_lossy(&fs::read(e.path()).unwrap()))
            };
            (name, what)
        })
        .collect()
}

impl Home {
    pub fn new() -> Self {
        Self::at(&std::env::temp_dir())
    }
    pub fn at(place: &Path) -> Self {
        let dir = tempfile::tempdir_in(place).unwrap();
        let path = dir.path().canonicalize().unwrap();
        fs::create_dir(path.join("proc")).unwrap();
        Self { _dir: dir, path }
    }

    /// An export with DS and Game Boy games, a disc in two files, a Wii U
    /// folder, saves beside games and an update lying among the games.
    pub fn with_library(self) -> Self {
        let games = [
            ("nds", "DS", "Mario Kart.nds"),
            ("nds", "DS", "Sub/Pokémon.nds"),
            ("gb", "GB", "Tetris.gb"),
            ("ps1", "PS1", "Crash/Crash.cue"),
            ("wiiu", "WiiU", "Kart [Game]/code/Turbo.rpx"),
            ("switch", "Switch", "Odyssey [0100000000010000].nsp"),
        ];
        for (_, folder, file) in games {
            self.write(&format!("ROMs/{folder}/{file}"), &format!("the game {file}"));
        }
        self.write("ROMs/PS1/Crash/Crash.cue", "FILE \"Crash.bin\" BINARY\n");
        self.write("ROMs/PS1/Crash/Crash.bin", "disc");
        self.write("ROMs/WiiU/Kart [Game]/content/a/b.szs", "track");
        self.write("ROMs/DS/Mario Kart.sav", "my best times");
        self.write("ROMs/DS/media/cover.png", "art");
        self.write("ROMs/Switch/Odyssey Update [0100000000010800][v65536].nsp", "update");
        fs::create_dir_all(self.path.join("ROMs/DS/empty")).unwrap();
        let list: Vec<Value> = games
            .iter()
            .map(|(console, folder, file)| {
                json!({ "id": format!("{console}/{file}"), "collection": console, "title": file,
                        "file": self.path.join("ROMs").join(folder).join(file), "rating": 0.5,
                        "assets": { "boxFront": self.path.join("ROMs/DS/media/cover.png") } })
            })
            .collect();
        let consoles: Vec<Value> =
            games.iter().map(|g| json!({ "shortname": g.0, "name": g.1 })).collect::<Vec<_>>();
        self.write("library.json", &format!("{:#}\n", json!({ "games": list, "collections": consoles })));

        self.write("data/RMG/Save/Game/zelda.sra", "hero");
        self.write("config/RMG/mupen64plus.cfg", &format!("Dir = {}/ROMs/N64", self.path.display()));
        self.write("config/retro/retro/state.json", "{\"nds/Mario Kart.nds\": {\"playTime\": 60}}");
        self
    }

    pub fn write(&self, path: &str, text: &str) {
        write(&self.path.join(path), text);
    }
    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.path.join(path)).unwrap()
    }
    pub fn dirs(&self) -> Dirs {
        Dirs {
            home: self.path.clone(),
            config_home: self.path.join("config"),
            data_home: self.path.join("data"),
            cache_home: self.path.join("cache"),
            config_home_set: true,
            proc: self.path.join("proc"),
        }
    }
    pub fn storage(&self) -> Storage {
        let mut storage = Storage::open(self.dirs()).unwrap();
        storage.create(false).unwrap();
        storage
    }
    pub fn source(&self) -> Source {
        Source::Export(self.path.join("library.json"))
    }
    pub fn library(&self) -> Library {
        Library::load(&self.source()).unwrap()
    }
    pub fn adapters(&self) -> Vec<Adapter> {
        adapters::load(&self.dirs()).unwrap()
    }
    pub fn plan(&self, storage: &Storage) -> (Plan, Preview) {
        self.plan_with(storage, &Options { consoles: vec![], link: true, installed: vec![] })
    }
    pub fn plan_with(&self, storage: &Storage, options: &Options) -> (Plan, Preview) {
        let plan = migrate::plan(storage, Some(&self.source()), &self.library(), options, &Task::quiet()).unwrap();
        let preview = plan.preview(storage, &self.adapters()).unwrap();
        (plan, preview)
    }
    /// Pretend a program has a file open.
    pub fn open_in(&self, program: &str, file: &str) {
        let process = self.path.join("proc/77");
        fs::create_dir_all(process.join("fd")).unwrap();
        fs::write(process.join("comm"), program).unwrap();
        std::os::unix::fs::symlink(self.path.join(file), process.join("fd/4")).unwrap();
    }
}

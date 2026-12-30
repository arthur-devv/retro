//! What takes up space, inside the storage and in the places your emulators
//! and other launchers use.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use walkdir::WalkDir;

use crate::adapters::Adapter;
use crate::classify::save_kind;
use crate::error::Result;
use crate::files::{Task, measure, read_limited, real, space};
use crate::layout::Category;
use crate::library::Library;
use crate::storage::{State, Storage};

/// Files Rift knows about that are kept outside the storage.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub category: Category,
    pub label: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub files: u64,
    /// A migration can bring it into the storage.
    pub movable: bool,
    /// Why it stays where it is.
    pub note: String,
}

/// A game another program installed. The discovery engine reports what it
/// finds in this form, and the storage counts it without touching it.
#[derive(Debug, Clone)]
pub struct NativeInstall {
    pub name: String,
    pub path: PathBuf,
    /// Who installed it, and would lose track of it if it moved.
    pub owner: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub key: Category,
    pub label: &'static str,
    pub path: PathBuf,
    pub state: State,
    pub custom: bool,
    pub bytes: u64,
    pub files: u64,
    pub elsewhere: Vec<Place>,
    pub elsewhere_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub root: PathBuf,
    pub ready: bool,
    pub offline: bool,
    pub bytes: u64,
    pub elsewhere_bytes: u64,
    pub free: u64,
    pub disk: u64,
    pub categories: Vec<Row>,
}

/// Games RecompLauncher installed, from its own list.
pub fn recomp_launcher(dirs: &crate::xdg::Dirs) -> Vec<NativeInstall> {
    let file = dirs.data_home.join("com.recomplauncher.app/library.json");
    let list: Value =
        read_limited(&file, 64 * 1024 * 1024).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let installed = list["installed"].as_object().into_iter().flatten();
    installed
        .filter_map(|(id, game)| {
            let path = PathBuf::from(game["path"].as_str()?);
            path.is_absolute().then(|| NativeInstall {
                name: game["name"].as_str().unwrap_or(id).into(),
                path,
                owner: "RecompLauncher".into(),
            })
        })
        .collect()
}

/// Everything outside the storage.
pub fn places(storage: &Storage, library: &Library, adapters: &[Adapter], native: &[NativeInstall], task: &Task) -> Result<Vec<Place>> {
    let dirs = &storage.dirs;
    let inside: Vec<PathBuf> = Category::ALL.iter().map(|&c| real(&storage.dir(c))).collect();
    let mut found: Vec<Place> = Vec::new();
    let mut add = |category, label: String, path: &Path, movable: bool, note: &str| -> Result<()> {
        task.check()?;
        let path = real(path);
        // Not the same files twice, and not what the storage counts itself.
        if !path.exists()
            || inside.iter().any(|i| path.starts_with(i))
            || found.iter().any(|f| f.category == category && path.starts_with(&f.path))
        {
            return Ok(());
        }
        task.say(&format!("Measuring {label}"), 0, 0);
        let (bytes, files) = measure(&path);
        if files > 0 {
            found.push(Place { category, label, path, bytes, files, movable, note: note.into() });
        }
        Ok(())
    };

    for shelf in &library.shelves {
        add(Category::Roms, shelf.name.clone(), &shelf.folder, true, "")?;
    }
    for (category, places) in &storage.config.previous {
        for place in places {
            add(*category, format!("{} from before", category.label()), place, true, "")?;
        }
    }
    for a in adapters {
        let kinds = [
            (Category::GameSaves, &a.saves, "The emulator looks for its saves here. Rift backs them up."),
            (Category::SaveStates, &a.states, "The emulator looks for its save states here. Rift backs them up."),
            (Category::Firmware, &a.firmware_folders, "The emulator looks for its firmware here."),
            (Category::Updates, &a.updates, "Installed inside the emulator."),
            (Category::Dlc, &a.dlc, "Installed inside the emulator."),
            (Category::Mods, &a.mods, "The emulator looks for its mods here."),
            (Category::Screenshots, &a.screenshots, "The emulator saves them here."),
        ];
        for (category, locations, note) in kinds {
            for path in a.existing(locations, dirs) {
                add(category, a.name.clone(), &path, false, note)?;
            }
        }
    }
    let managed = dirs.data_home.join("retro/retro/emulators");
    for entry in fs::read_dir(&managed).into_iter().flatten().flatten() {
        let id = entry.file_name().to_string_lossy().into_owned();
        let name = adapters.iter().find(|a| a.id == id).map_or(id, |a| a.name.clone());
        add(Category::Emulators, name, &entry.path(), false, "Rift installs and updates it here.")?;
    }
    for game in native {
        let note = format!("{} installed it and expects it here.", game.owner);
        add(Category::Native, game.name.clone(), &game.path, false, &note)?;
    }
    for (label, path) in [
        ("Proton for Steam", dirs.data_home.join("Steam/compatibilitytools.d")),
        ("Proton for RecompLauncher", dirs.data_home.join("com.recomplauncher.app/proton")),
        ("Windows prefixes", dirs.data_home.join("rift/prefixes")),
    ] {
        add(Category::Runtimes, label.into(), &path, false, "Native games are started with it from here.")?;
    }
    for (label, path) in [
        ("Library and artwork", dirs.data_home.join("pegasus-launcher")),
        ("Covers and progress", dirs.config_home.join("retro/retro")),
    ] {
        add(Category::Metadata, label.into(), &path, false, "Rift reads your library from here.")?;
    }

    // Saves next to a ROM belong to the ROM's folder, so show them, but do
    // not count them twice.
    let mut beside = Vec::new();
    for shelf in found.iter_mut().filter(|p| p.category == Category::Roms) {
        for (category, kind) in
            [(Category::GameSaves, crate::classify::FileKind::Save), (Category::SaveStates, crate::classify::FileKind::SaveState)]
        {
            let (bytes, files) = WalkDir::new(&shelf.path)
                .into_iter()
                .flatten()
                .filter(|e| e.file_type().is_file() && save_kind(e.path()) == Some(kind))
                .filter_map(|e| e.metadata().ok())
                .fold((0, 0), |(b, n), m| (b + m.len(), n + 1));
            if files > 0 {
                shelf.bytes -= bytes;
                shelf.files -= files;
                beside.push(Place {
                    category,
                    label: format!("Beside {} games", shelf.label),
                    path: shelf.path.clone(),
                    bytes,
                    files,
                    movable: true,
                    note: "They move together with their games.".into(),
                });
            }
        }
    }
    found.extend(beside);
    Ok(found)
}

pub fn usage(storage: &Storage, places: Vec<Place>, task: &Task) -> Result<Usage> {
    let (free, disk) = space(storage.root())?;
    let mut categories = Vec::new();
    for folder in storage.folders() {
        task.check()?;
        let (bytes, files) = if folder.state == State::Ready { measure(&folder.path) } else { (0, 0) };
        let mut elsewhere: Vec<Place> = places.iter().filter(|p| p.category == folder.key).cloned().collect();
        elsewhere.sort_by_key(|p| std::cmp::Reverse(p.bytes));
        categories.push(Row {
            key: folder.key,
            label: folder.label,
            path: folder.path,
            state: folder.state,
            custom: folder.custom,
            bytes,
            files,
            elsewhere_bytes: elsewhere.iter().map(|p| p.bytes).sum(),
            elsewhere,
        });
    }
    Ok(Usage {
        root: storage.root().into(),
        ready: storage.ready(),
        offline: storage.offline(),
        bytes: categories.iter().map(|c| c.bytes).sum(),
        elsewhere_bytes: categories.iter().map(|c| c.elsewhere_bytes).sum(),
        free,
        disk,
        categories,
    })
}

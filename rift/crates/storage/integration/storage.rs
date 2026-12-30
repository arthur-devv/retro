//! What the Storage page can ask for. `ui/src/storage.ts` mirrors this list.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rift_core::Engine;
use rift_storage::library::Source;
use rift_storage::{Category, Dirs, Error, Kind, Manager, Result, Task};
use rift_storage::{clean, import, integrity, manager, migrate, saves, usage};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

/// Managed by Tauri, next to the engine.
pub struct Storage {
    manager: Manager,
    /// One long task at a time, and whether you asked it to stop.
    task: Mutex<()>,
    cancel: AtomicBool,
}
type Rift<'a> = State<'a, Arc<Engine>>;
type Files<'a> = State<'a, Storage>;

#[derive(Clone, Serialize)]
struct Doing<'a> {
    what: &'a str,
    done: u64,
    total: u64,
}

impl Storage {
    pub fn new(library: &rift_core::library::Source) -> Self {
        use rift_core::library::Source as Core;
        let library = match library {
            Core::Config(path) => Source::Config(path.clone()),
            Core::Export { path, .. } => Source::Export(path.clone()),
        };
        // A first run has no library file yet.
        let library = Some(library).filter(|l| l.path().is_file());
        let mut manager = Manager::new(Dirs::current(), library);
        // Replace with what the discovery engine found.
        manager.installed = usage::recomp_launcher(&manager.dirs);
        Self { manager, task: Mutex::default(), cancel: AtomicBool::new(false) }
    }

    /// Run something that takes a while, and tell the page how far it is.
    fn run<T>(&self, app: &AppHandle, work: impl FnOnce(&Manager, &Task) -> Result<T>) -> Result<T> {
        let Ok(_turn) = self.task.try_lock() else {
            return Err(Error::new(Kind::InUse, "Rift is still busy with the last request."));
        };
        self.cancel.store(false, Ordering::Relaxed);
        let last = std::cell::Cell::new(None::<Instant>);
        let report = |what: &str, done: u64, total: u64| {
            if last.get().is_none_or(|t| t.elapsed() > Duration::from_millis(100)) {
                last.set(Some(Instant::now()));
                let _ = app.emit("storage", Doing { what, done, total });
            }
        };
        work(&self.manager, &Task::new(&self.cancel, &report))
    }

    /// The same for what moves files or replaces saves.
    fn change<T>(&self, app: &AppHandle, rift: &Engine, work: impl FnOnce(&Manager, &Task) -> Result<T>) -> Result<T> {
        if rift.is_playing() {
            return Err(Error::new(Kind::InUse, "Close your game first."));
        }
        let result = self.run(app, work);
        // Also after a failure, which may have been interrupted before.
        rift.refresh();
        result
    }
}

#[tauri::command(async)]
pub fn storage_overview(files: Files) -> Result<manager::Overview> {
    files.manager.overview()
}
#[tauri::command(async)]
pub fn storage_create(files: Files, replace: bool) -> Result<manager::Overview> {
    files.manager.create(replace)
}
#[tauri::command(async)]
pub fn storage_set_root(files: Files, folder: &Path) -> Result<manager::Overview> {
    files.manager.set_root(folder)
}
#[tauri::command(async)]
pub fn storage_set_location(files: Files, category: Category, folder: Option<&Path>) -> Result<manager::Overview> {
    files.manager.set_location(category, folder)
}
#[tauri::command(async)]
pub fn storage_cancel(files: Files) {
    files.cancel.store(true, Ordering::Relaxed);
}
#[tauri::command(async)]
pub fn storage_usage(app: AppHandle, files: Files) -> Result<usage::Usage> {
    files.run(&app, |m, task| m.usage(task))
}
#[tauri::command(async)]
pub fn storage_scan(app: AppHandle, files: Files, folder: &Path, console: Option<&str>) -> Result<import::Found> {
    files.run(&app, |m, task| m.scan(folder, console, task))
}
#[tauri::command(async)]
pub fn storage_import(app: AppHandle, rift: Rift, files: Files, folder: &Path, console: Option<&str>) -> Result<import::Imported> {
    files.change(&app, &rift, |m, task| m.import(folder, console, false, task))
}
#[tauri::command(async)]
pub fn storage_duplicates(app: AppHandle, files: Files) -> Result<Vec<integrity::Duplicates>> {
    files.run(&app, |m, task| m.duplicates(task))
}
#[tauri::command(async)]
pub fn storage_verify(app: AppHandle, files: Files) -> Result<integrity::Verified> {
    files.run(&app, |m, task| m.verify(false, task))
}
#[tauri::command(async)]
pub fn storage_junk(files: Files) -> Result<Vec<clean::Junk>> {
    files.manager.junk()
}
#[tauri::command(async)]
pub fn storage_clean(app: AppHandle, files: Files) -> Result<clean::Cleaned> {
    files.run(&app, |m, task| m.clean(task))
}
#[tauri::command(async)]
pub fn storage_back_up(app: AppHandle, files: Files) -> Result<saves::Backup> {
    files.run(&app, |m, task| m.back_up("Made by you", task))
}
#[tauri::command(async)]
pub fn storage_backups(files: Files) -> Result<Vec<saves::Backup>> {
    files.manager.backups()
}
#[tauri::command(async)]
pub fn storage_restore(app: AppHandle, rift: Rift, files: Files, id: &str, replace: bool) -> Result<saves::Restored> {
    files.change(&app, &rift, |m, task| m.restore(id, replace, task))
}
#[tauri::command(async)]
pub fn storage_plan(app: AppHandle, files: Files, only: Vec<String>) -> Result<migrate::Preview> {
    files.run(&app, |m, task| m.plan(only, true, task))
}
#[tauri::command(async)]
pub fn storage_move(app: AppHandle, rift: Rift, files: Files, id: &str) -> Result<migrate::Progress> {
    files.change(&app, &rift, |m, task| m.apply(id, task))
}
#[tauri::command(async)]
pub fn storage_undo(app: AppHandle, rift: Rift, files: Files, id: &str) -> Result<migrate::Progress> {
    files.change(&app, &rift, |m, task| m.undo(id, task))
}
#[tauri::command(async)]
pub fn storage_recover(app: AppHandle, rift: Rift, files: Files) -> Result<Option<migrate::Record>> {
    files.change(&app, &rift, |m, task| m.recover(task))
}

//! The whole storage behind one value: what an application should use.
//!
//! Every method reads the settings again, so that several windows and the
//! `rift-storage` program can be used side by side, and takes the [`Lock`]
//! when it changes something. All of them block. Call them from a thread that
//! may wait.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::adapters::{self, Adapter};
use crate::classify::save_kind;
use crate::clean::{self, Cleaned, Junk};
use crate::error::{Error, Kind, Result};
use crate::files::{Task, now};
use crate::import::{self, Found, Imported};
use crate::integrity::{self, Duplicates, Verified};
use crate::layout::{Category, GameRef};
use crate::library::{Library, Source};
use crate::lock::Lock;
use crate::migrate::{self, Options, Plan, Preview, Progress, Record};
use crate::provider::Local;
use crate::saves::{self, Backup, Origin, Player, Restored};
use crate::storage::{Folder, Storage};
use crate::usage::{self, NativeInstall, Usage};
use crate::xdg::Dirs;

/// Everything about the storage that is known without reading the files in it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub root: PathBuf,
    /// Set up, and there.
    pub ready: bool,
    /// Set up before, but its disk or share is not connected.
    pub offline: bool,
    pub folders: Vec<Folder>,
    /// Something is changing files right now, here or in another program.
    pub working: bool,
    /// The migration that was interrupted, unless `working`.
    pub unfinished: Option<String>,
    /// Newest first.
    pub history: Vec<Record>,
    /// Places a category was kept before, while files are still there.
    pub previous: BTreeMap<Category, Vec<PathBuf>>,
}

#[derive(Debug, Clone)]
pub struct Manager {
    pub dirs: Dirs,
    /// The library file, if there is one yet.
    pub library: Option<Source>,
    /// Native games that other programs installed. They are counted, and a
    /// folder that holds one is never moved. The discovery engine fills this.
    pub installed: Vec<NativeInstall>,
}

impl Manager {
    pub fn new(dirs: Dirs, library: Option<Source>) -> Self {
        Self { dirs, library, installed: vec![] }
    }
    /// The storage as it is set up now, to ask where something goes.
    pub fn storage(&self) -> Result<Storage> {
        Storage::open(self.dirs.clone())
    }
    fn library(&self) -> Result<Library> {
        self.library.as_ref().map_or_else(|| Ok(Library::default()), Library::load)
    }
    fn adapters(&self) -> Result<Vec<Adapter>> {
        adapters::load(&self.dirs)
    }
    /// Alone, with the settings as they are once nobody else changes them.
    fn alone(&self) -> Result<(Lock, Storage)> {
        let lock = Lock::acquire(&self.dirs)?;
        Ok((lock, self.storage()?))
    }

    pub fn overview(&self) -> Result<Overview> {
        let storage = self.storage()?;
        Ok(Overview {
            root: storage.root().into(),
            ready: storage.ready(),
            offline: storage.offline(),
            folders: storage.folders(),
            working: Lock::held(&self.dirs),
            unfinished: migrate::unfinished(&storage),
            history: migrate::history(&storage),
            previous: storage.config.previous,
        })
    }
    /// Files are changing places, or stopped halfway. Do not start a game.
    pub fn moving(&self) -> Result<bool> {
        Ok(migrate::unfinished(&self.storage()?).is_some())
    }

    // ── settings ─────────────────────────────────────────────────────

    pub fn create(&self, replace: bool) -> Result<Overview> {
        let (lock, mut storage) = self.alone()?;
        storage.create(replace)?;
        drop(lock);
        self.overview()
    }
    fn change(&self, change: impl FnOnce(&mut Storage) -> Result<()>) -> Result<Overview> {
        let (lock, mut storage) = self.alone()?;
        if let Some(id) = migrate::unfinished(&storage) {
            return Err(Error::new(Kind::Conflict, format!("The migration {id} was interrupted. Finish that first.")));
        }
        change(&mut storage)?;
        drop(lock);
        self.overview()
    }
    pub fn set_root(&self, root: &Path) -> Result<Overview> {
        self.change(|s| s.set_root(root))
    }
    /// `None` is the usual folder below the root.
    pub fn set_location(&self, category: Category, place: Option<&Path>) -> Result<Overview> {
        self.change(|s| s.set_location(category, place))
    }

    // ── files ────────────────────────────────────────────────────────

    pub fn usage(&self, task: &Task) -> Result<Usage> {
        let storage = self.storage()?;
        let places = usage::places(&storage, &self.library()?, &self.adapters()?, &self.installed, task)?;
        usage::usage(&storage, places, task)
    }
    /// Changes nothing. `console` is for file types that several share.
    pub fn scan(&self, place: &Path, console: Option<&str>, task: &Task) -> Result<Found> {
        import::find(&self.storage()?, &self.library()?, place, console, task)
    }
    /// Copies what is new. `remove` deletes originals once the copy is safe.
    pub fn import(&self, place: &Path, console: Option<&str>, remove: bool, task: &Task) -> Result<Imported> {
        let (_lock, storage) = self.alone()?;
        storage.require()?;
        let found = import::find(&storage, &self.library()?, place, console, task)?;
        import::import(&storage, &found.items, remove, task)
    }
    pub fn duplicates(&self, task: &Task) -> Result<Vec<Duplicates>> {
        integrity::duplicates(self.library()?.games.into_iter().map(|g| g.file), task)
    }
    pub fn verify(&self, accept: bool, task: &Task) -> Result<Verified> {
        let (_lock, storage) = self.alone()?;
        integrity::verify(&storage, &Local::new(storage.clone()), accept, task)
    }
    pub fn junk(&self) -> Result<Vec<Junk>> {
        Ok(clean::find(&self.storage()?, now()))
    }
    pub fn clean(&self, task: &Task) -> Result<Cleaned> {
        let (_lock, storage) = self.alone()?;
        clean::clean(&storage, now(), task)
    }

    // ── saves ────────────────────────────────────────────────────────

    pub fn back_up(&self, reason: &str, task: &Task) -> Result<Backup> {
        let (_lock, storage) = self.alone()?;
        let mut origins = saves::emulator_origins(&self.adapters()?, &self.dirs);
        for shelf in self.library()?.shelves {
            let label = format!("Saves beside {} games", shelf.name);
            origins.extend(Origin::collect(label, &shelf.folder, |e| save_kind(e.path()).is_some()));
        }
        // Those of native games, which Rift placed there itself.
        for category in [Category::GameSaves, Category::SaveStates] {
            origins.extend(Origin::collect(category.label(), &storage.dir(category), |_| true));
        }
        saves::back_up(&storage, reason, &origins, task)
    }
    pub fn backups(&self) -> Result<Vec<Backup>> {
        Ok(saves::backups(&self.storage()?))
    }
    /// Without `replace` it stops before the first change when a save differs,
    /// and lists it in `differ`. Ask the person before passing `true`.
    pub fn restore(&self, id: &str, replace: bool, task: &Task) -> Result<Restored> {
        let (_lock, storage) = self.alone()?;
        if let Some(open) = migrate::unfinished(&storage) {
            return Err(Error::new(Kind::Conflict, format!("The migration {open} was interrupted. Finish that first.")));
        }
        saves::restore(&storage, id, replace, task)
    }
    /// Where a native version or emulator that lets Rift choose keeps this
    /// game's saves. `title` is the exact release, such as its title ID.
    pub fn save_dir(&self, game: &GameRef, title: &str, player: &Player) -> Result<PathBuf> {
        saves::save_dir(&self.storage()?, game, title, player)
    }

    // ── migration ────────────────────────────────────────────────────

    /// A preview, which changes nothing. `only` takes the `key` of units.
    pub fn plan(&self, only: Vec<String>, link: bool, task: &Task) -> Result<Preview> {
        let (_lock, storage) = self.alone()?;
        let options = Options { consoles: only, link, installed: self.installed.clone() };
        let plan = migrate::plan(&storage, self.library.as_ref(), &self.library()?, &options, task)?;
        plan.preview(&storage, &self.adapters()?)
    }
    /// Only after the person agreed to the preview with this ID.
    pub fn apply(&self, id: &str, task: &Task) -> Result<Progress> {
        let (_lock, mut storage) = self.alone()?;
        migrate::apply(&mut storage, &self.adapters()?, id, task)
    }
    pub fn undo(&self, id: &str, task: &Task) -> Result<Progress> {
        let (_lock, storage) = self.alone()?;
        migrate::undo(&storage, id, task)
    }
    pub fn recover(&self, task: &Task) -> Result<Option<Record>> {
        let (_lock, mut storage) = self.alone()?;
        migrate::recover(&mut storage, task)
    }
    /// The plan of a migration, to follow paths kept outside the library file
    /// with [`Plan::moved`] or [`Plan::came_from`].
    pub fn migration(&self, id: &str) -> Result<Plan> {
        Ok(migrate::load(&self.storage()?, id)?.0)
    }
}

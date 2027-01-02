//! Native versions Rift looks after: what your copy of a game can be played
//! with, and keeping the saves of that safe.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::SystemTime;

use md5::{Digest, Md5};
use serde::Serialize;
use ts_rs::TS;

use super::own::is_own;
use super::{Engine, Event, modified, option_key, parse_option, played_with};
use crate::emulators::installation::{locate, resolve};
use crate::emulators::manager::Action;
use crate::emulators::{payload, registry};
use crate::hardware::{self, Need};
use crate::native::{NativeVersion, Runner};
use crate::ports::copy::{CopyCheck, cartridge, hex};
use crate::ports::manager::{Around, Manager};
use crate::ports::{self, Guide, Import, Port};
use crate::saves::{Backup, Place, Reason, Root};

/// A project and one game it plays.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PortDetails {
    pub port: String,
    pub game: String,
    pub copy: CopyCheck,
    pub needs: Vec<Need>,
    pub first_start: String,
    /// Where it keeps saves and settings.
    pub folder: String,
    pub saves: u32,
    /// Newest first.
    pub backups: Vec<Backup>,
    pub importable: Option<Importable>,
    /// How this game starts with it, or empty when it is not linked.
    pub option: String,
}

/// A save an emulator has of this game, which the project can use.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Importable {
    pub emulator: String,
    /// Seconds since 1970.
    #[ts(type = "number")]
    pub modified: i64,
}

/// Reading a game takes a moment, so what was found is kept for as long as
/// the file stays the same.
#[derive(Default)]
pub(super) struct Copies(HashMap<(PathBuf, &'static str), (Option<SystemTime>, Copy)>);

#[derive(Clone)]
struct Copy {
    check: CopyCheck,
    /// What RMG puts at the end of the name of a save.
    mark: String,
}

/// What the manager asks of the engine that owns it.
pub(super) struct Hooks(pub Weak<Engine>);

impl Around for Hooks {
    fn before(&self, port: &'static Port, action: Action) -> Result<(), String> {
        let engine = self.0.upgrade().ok_or("Rift is closing.")?;
        if engine.is_open(&port.id) {
            return Err(format!("Close {} first.", port.name));
        }
        let reason = match action {
            Action::Uninstall => Reason::Removing,
            Action::Install | Action::Update => Reason::Updating,
        };
        engine.back_up(&port.id, reason).map(drop)
    }

    fn after(&self, port: &'static Port, action: Action, game: &str) -> Result<(), String> {
        let engine = self.0.upgrade().ok_or("Rift is closing.")?;
        match action {
            Action::Install => engine.link_port(&port.id, game),
            Action::Update => Ok(()),
            Action::Uninstall => engine.unlink_port(&port.id),
        }
    }
}

fn guide(id: &str) -> Option<(&'static Port, &'static Guide)> {
    let port = ports::port(id)?;
    Some((port, port.guide.as_ref()?))
}

impl Engine {
    pub fn ports(&self) -> &Arc<Manager> {
        &self.ports
    }

    /// Tell the manager which projects play a game in this library.
    pub(super) fn tell_ports(&self) {
        let mut games = HashMap::<&str, Vec<String>>::new();
        for game in &self.state().library.games {
            for port in ports::known(&game.console, &game.title) {
                games.entry(&port.id).or_default().push(game.id.clone());
            }
        }
        self.ports.set_games(games);
    }

    fn file(&self, game: &str) -> Option<PathBuf> {
        Some(self.state().library.game(game)?.file.clone())
    }

    fn copy(&self, port: &'static Port, guide: &Guide, file: &Path) -> Copy {
        let key = (file.to_owned(), port.id.as_str());
        let now = modified(file);
        let copies = || self.copies.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((then, copy)) = copies().0.get(&key)
            && *then == now
        {
            return copy.clone();
        }
        let mark = guide.import.as_ref().and_then(|_| cartridge(file).ok());
        let copy = Copy {
            check: guide.check(file),
            mark: mark.map_or(String::new(), |b| hex(&Md5::digest(&b))[..8].to_uppercase()),
        };
        copies().0.insert(key, (now, copy.clone()));
        copy
    }

    fn place(&self, port: &'static Port, guide: &Guide) -> Place {
        Place {
            id: port.id.clone(),
            name: port.name.clone(),
            roots: vec![Root::new(guide.folder(&self.host), guide.save_patterns())],
            largest: None,
            shared: false,
        }
    }

    /// Blocks while it reads your copy of the game for the first time.
    pub fn port_details(&self, id: &str, game: &str) -> Option<PortDetails> {
        let (port, guide) = guide(id)?;
        let file = self.file(game)?;
        let copy = self.copy(port, guide, &file);
        let place = self.place(port, guide);
        let folder = guide.folder(&self.host);
        let folder = match folder.strip_prefix(&self.host.home) {
            Ok(rest) if !cfg!(windows) => format!("~/{}", rest.display()),
            _ => folder.display().to_string(),
        };
        let versions = self.state().store.native_versions(game);
        let linked = versions.unwrap_or_default().into_iter();
        let linked = linked.filter(|v| v.port == id).map(|v| v.id).next();
        let save = guide.import.as_ref();
        let save = save.and_then(|i| Some((i, self.emulator_save(i, &copy.mark)?)));
        Some(PortDetails {
            port: id.into(),
            game: game.into(),
            needs: match guide.vulkan.as_str() {
                "" => vec![],
                needed => vec![hardware::detect(&self.host).vulkan(needed)],
            },
            copy: copy.check,
            first_start: guide.first_start.clone(),
            folder,
            saves: place.files().len() as u32,
            backups: self.saves.backups(id),
            importable: save.map(|(import, file)| Importable {
                emulator: registry::emulator(&import.emulator)
                    .map(|e| e.name.clone())
                    .unwrap_or_default(),
                modified: modified(&file)
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as i64),
            }),
            option: linked.map(|id| option_key(Some(id))).unwrap_or_default(),
        })
    }

    /// The save an emulator has of the game with this mark.
    fn emulator_save(&self, import: &Import, mark: &str) -> Option<PathBuf> {
        if mark.is_empty() {
            return None;
        }
        let emulator = registry::emulator(&import.emulator)?;
        let installation = locate(emulator, &self.host)?;
        let end = format!("-{mark}.{}", import.suffix);
        let folders = emulator.saves.iter();
        let files = folders
            .filter_map(|l| resolve(l, &installation, &self.host))
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flatten()
            .flatten();
        files
            .map(|e| e.path())
            .find(|p| p.to_string_lossy().ends_with(&end))
    }

    // ── playing a game with one ──────────────────────────────────────

    /// Make a game start with an installed project, and give the project
    /// your copy if it needs one.
    pub fn link_port(&self, id: &str, game: &str) -> Result<(), String> {
        let (port, guide) = guide(id).ok_or("Rift does not know this project.")?;
        let file = self
            .file(game)
            .ok_or("This game is no longer in the library.")?;
        let program = payload::read(&payload::app(&ports::store(&self.host), id));
        let program = program.ok_or("It is not installed.")?.program;

        let mut state = self.state();
        let linked = state.store.native_versions(game);
        let linked = linked.map_err(|e| e.to_string())?.into_iter();
        let version = match linked.filter(|v| v.port == id).map(|v| v.id).next() {
            Some(version) => version,
            None => {
                let version = NativeVersion {
                    id: 0,
                    game: game.into(),
                    name: port.name.clone(),
                    program: program.to_string_lossy().into_owned(),
                    arguments: vec![],
                    runner: match cfg!(windows) {
                        true => Runner::Windows,
                        false => Runner::Linux,
                    },
                    proton: String::new(),
                    port: id.into(),
                };
                let added = state.store.add_native(&version);
                added.map_err(|e| e.to_string())?
            }
        };
        let preferred = state.store.set_preferred(game, Some(version));
        preferred.map_err(|e| e.to_string())?;
        let changed = self.current(&state, game);
        drop(state);
        self.emit(Event::GamesChanged {
            games: changed.into_iter().collect(),
        });
        guide
            .hand_over(&file, &self.host)
            .map_err(|why| format!("{why} {} will ask you for the game itself.", port.name))
    }

    pub(super) fn unlink_port(&self, id: &str) -> Result<(), String> {
        let mut state = self.state();
        let versions = state
            .store
            .versions_of_port(id)
            .map_err(|e| e.to_string())?;
        let (mut games, mut own) = (Vec::new(), false);
        for version in versions {
            let removed = state.store.remove_native(version.id);
            removed.map_err(|e| e.to_string())?;
            let left = state.store.native_versions(&version.game);
            if is_own(&version.game) && left.is_ok_and(|v| v.is_empty()) {
                // It was nothing but this project.
                let removed = state.store.remove_own(&version.game);
                removed.map_err(|e| e.to_string())?;
                own = true;
            }
            games.extend(self.current(&state, &version.game));
        }
        if own {
            state.show_own();
        }
        drop(state);
        self.emit(Event::GamesChanged { games });
        if own {
            self.describe();
            self.emit(Event::LibraryChanged);
        }
        Ok(())
    }

    // ── saves ────────────────────────────────────────────────────────

    /// The saves of a guided project, or of one that was discovered.
    fn place_of(&self, id: &str) -> Option<Place> {
        match super::projects::number(id) {
            Some(project) => self.projects.saves(project),
            None => guide(id).map(|(port, guide)| self.place(port, guide)),
        }
    }

    pub(super) fn back_up(&self, id: &str, reason: Reason) -> Result<Option<Backup>, String> {
        match self.place_of(id) {
            Some(place) => self.saves.back_up(&place, reason),
            None => Ok(None),
        }
    }

    pub fn back_up_saves(&self, id: &str) -> Result<(), String> {
        let made = self.back_up(id, Reason::Asked)?;
        self.notice(match made {
            Some(_) => "Saves backed up",
            None => "The newest backup already has these saves",
        });
        Ok(())
    }

    /// It runs, as the game being played or started by someone else.
    pub(super) fn is_open(&self, id: &str) -> bool {
        let playing = {
            let state = self.state();
            state.active.as_ref().and_then(|a| {
                let native = parse_option(&a.running.option).ok().flatten();
                played_with(&state, &a.running.game, native)
            })
        };
        playing.as_deref() == Some(id)
            || match super::projects::number(id) {
                Some(project) => self.projects.running(project),
                None => self.ports.running(id),
            }
    }

    /// Saves must not change under a project that has them open.
    fn closed(&self, id: &str) -> Result<Place, String> {
        let place = self
            .place_of(id)
            .ok_or("Rift does not know this project.")?;
        if self.is_open(id) {
            return Err(format!("Close {} first.", place.name));
        }
        let busy = match super::projects::number(id) {
            Some(project) => self.projects.busy(project),
            None => self.ports.busy(id),
        };
        if busy {
            return Err(format!("Wait until Rift is done with {}.", place.name));
        }
        Ok(place)
    }

    pub fn restore_saves(&self, id: &str, backup: &str) -> Result<(), String> {
        let place = self.closed(id)?;
        self.saves.restore(&place, backup)?;
        self.notice("Saves restored");
        Ok(())
    }

    /// Bring over the save an emulator has of this game.
    pub fn import_save(&self, id: &str, game: &str) -> Result<(), String> {
        let place = self.closed(id)?;
        let gone = "The save is no longer there.";
        let (port, guide) = guide(id).ok_or(gone)?;
        let import = guide.import.as_ref().ok_or(gone)?;
        let file = self.file(game).ok_or(gone)?;
        let mark = self.copy(port, guide, &file).mark;
        let save = self.emulator_save(import, &mark).ok_or(gone)?;
        self.saves
            .import(&place, &save, import.format, &import.target)?;
        self.notice(format!("{} now has your save", port.name));
        Ok(())
    }

    pub fn port_folder(&self, id: &str) -> Result<PathBuf, String> {
        let folder = guide(id).map(|(_, guide)| guide.folder(&self.host));
        folder
            .filter(|f| f.is_dir())
            .ok_or_else(|| "This folder appears after the first start".into())
    }
}

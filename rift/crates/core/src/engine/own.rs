//! Games you add yourself: PC games with a program, and no ROM behind them.
//! Everything but the title is that of a native version of any other game.

use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use super::{Engine, Event, State, option_key, projects};
use crate::library::{OWN, OwnGame, hex};
use crate::native::{self, NativeVersion};
use crate::projects::setup::Installed;

const LONGEST: usize = 200;

pub(super) fn is_own(id: &str) -> bool {
    id.starts_with(OWN)
}

fn checked(title: &str) -> Result<String, String> {
    let title = crate::titles::simplified(title);
    if title.is_empty() {
        return Err("Give the game a name.".into());
    }
    Ok(title.chars().take(LONGEST).collect())
}

/// Never one that was used before: progress is kept under it, also outside
/// of Rift's database.
fn new_game(title: String) -> OwnGame {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.unwrap_or_default();
    let mut hash = Sha256::new();
    hash.update(&title);
    hash.update(now.as_nanos().to_le_bytes());
    OwnGame {
        id: format!("{OWN}{}", &hex(&hash.finalize())[..24]),
        title,
        added: now.as_secs() as i64,
    }
}

impl State {
    /// How a game starts. Without an emulator, its first version does.
    pub(super) fn preferred(&self, id: &str) -> Option<i64> {
        let chosen = self.store.preferred(id).unwrap_or_default();
        chosen.or_else(|| {
            let versions = is_own(id).then(|| self.store.native_versions(id).ok())??;
            Some(versions.first()?.id)
        })
    }

    pub(super) fn show_own(&mut self) {
        match self.store.own_games() {
            Ok(own) => self.library.set_own(own),
            Err(e) => log::error!("{e}"),
        }
    }
}

impl Engine {
    /// Returns its ID.
    pub fn add_own(&self, title: &str, mut version: NativeVersion) -> Result<String, String> {
        let game = new_game(checked(title)?);
        version.name = game.title.clone();
        native::validate(&version, &self.host)?;
        self.keep(game, version)
    }

    fn keep(&self, game: OwnGame, mut version: NativeVersion) -> Result<String, String> {
        version.game = game.id.clone();
        let mut state = self.state();
        let kept = state.store.add_own(&game, &version);
        kept.map_err(|e| e.to_string())?;
        state.show_own();
        drop(state);
        self.describe();
        self.emit(Event::LibraryChanged);
        self.complete_library();
        Ok(game.id)
    }

    /// Put a project that plays none of your games on the shelf.
    pub fn add_project(&self, installed: &Installed, title: &str) -> Result<String, String> {
        let version = self.version_of_project(installed);
        let linked = self.state().store.versions_of_port(&version.port);
        if let Some(game) = linked
            .unwrap_or_default()
            .into_iter()
            .find(|v| is_own(&v.game))
        {
            return Ok(game.game);
        }
        self.keep(new_game(checked(title)?), version)
    }

    pub fn rename_own(&self, id: &str, title: &str) -> Result<(), String> {
        let title = checked(title)?;
        let mut state = self.state();
        let renamed = state.store.rename_own(id, &title);
        renamed.map_err(|e| e.to_string())?;
        state.show_own();
        drop(state);
        self.describe();
        self.emit(Event::LibraryChanged);
        self.complete_library();
        Ok(())
    }

    /// Takes it off the shelf. Its files and saves are not touched.
    pub fn remove_own(&self, id: &str) -> Result<(), String> {
        if !is_own(id) {
            return Err("This game comes from your games folders.".into());
        }
        let mut state = self.state();
        let playing = state.active.as_ref();
        if playing.is_some_and(|a| a.running.game == id) {
            return Err("Close the game first.".into());
        }
        state.store.remove_own(id).map_err(|e| e.to_string())?;
        state.show_own();
        drop(state);
        self.describe();
        self.emit(Event::LibraryChanged);
        Ok(())
    }

    /// Whether this is all that a game you added consists of.
    pub(super) fn is_last(&self, state: &State, version: &NativeVersion) -> bool {
        let versions = state.store.native_versions(&version.game);
        is_own(&version.game) && versions.unwrap_or_default().len() < 2
    }

    /// Start with this disc from now on.
    pub fn set_disc(&self, id: &str, disc: usize) -> Result<(), String> {
        let mut state = self.state();
        let game = state.library.game(id);
        let disc = game.and_then(|g| g.discs.get(disc));
        let label = disc.ok_or("This disc is no longer there.")?.label.clone();
        let saved = state.store.set_disc(id, &label);
        saved.map_err(|e| e.to_string())
    }

    /// The disc you chose last, or the first.
    pub(super) fn disc(&self, state: &State, game: &crate::library::Game) -> usize {
        let chosen = state.store.disc(&game.id).unwrap_or_default();
        let at = game
            .discs
            .iter()
            .position(|d| Some(&d.label) == chosen.as_ref());
        at.unwrap_or(0)
    }
}

/// For a game you added there is nothing to emulate.
pub(super) fn first_option(state: &State, id: &str) -> String {
    debug_assert!(projects::number(id).is_none());
    option_key(state.preferred(id))
}

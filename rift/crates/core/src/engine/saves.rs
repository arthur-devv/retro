//! The saves an emulator has of a game.

use std::sync::Arc;

use serde::Serialize;
use ts_rs::TS;

use super::{Engine, State, parse_option};
use crate::emulators::installation::{is_running, locate, resolve};
use crate::emulators::registry::{self, Emulator};
use crate::library::Game;
use crate::saves::{Backup, Place, Reason, Root};

/// What emulators write beside a game: the cartridge's memory and its clock.
const BESIDE: &str = "sav|srm|rtc";

/// What can be done about the saves of one game.
#[derive(Debug, Clone, Serialize, TS)]
pub struct GameSaves {
    pub emulator: String,
    /// The emulator keeps the saves of all its games together.
    pub shared: bool,
    /// Why they cannot be backed up, or empty.
    pub unavailable: String,
    pub files: u32,
    /// Newest first.
    pub backups: Vec<Backup>,
}

/// The emulator Rift starts this game with, if that is one it knows.
fn emulator_of(game: &Game) -> Option<&'static Emulator> {
    let own_command = !game.command.is_empty();
    registry::emulator(&game.emulator).filter(|_| !own_command)
}

impl Engine {
    /// Where the saves of this game are. Nothing when that is not known.
    pub(super) fn emulator_place(&self, game: &Game) -> Option<Place> {
        let emulator = emulator_of(game).filter(|e| e.saves_unavailable.is_empty())?;
        if emulator.saves_beside_game {
            return Some(Place {
                id: format!("game:{}", game.id),
                name: game.title.clone(),
                roots: vec![Root::beside(&game.file, BESIDE)],
                largest: None,
                shared: false,
            });
        }
        let installation = locate(emulator, &self.host)?;
        let folders = emulator.saves.iter();
        let folders = folders.filter_map(|l| resolve(l, &installation, &self.host));
        Some(Place {
            id: format!("emulator:{}", emulator.id),
            name: emulator.name.clone(),
            roots: folders
                .map(|f| Root::within(f, &emulator.saves_exclude))
                .collect(),
            largest: None,
            shared: true,
        })
    }

    /// Around playing, when you asked for it.
    pub(super) fn place_to_back_up(
        &self,
        state: &State,
        id: &str,
        native: Option<i64>,
    ) -> Option<Place> {
        if native.is_some() || !self.emulators.backs_up_saves() {
            return None;
        }
        self.emulator_place(state.library.game(id)?)
    }

    fn game(&self, id: &str) -> Option<Game> {
        self.state().library.game(id).cloned()
    }

    /// Nothing when Rift does not know the emulator.
    pub fn game_saves(&self, id: &str) -> Option<GameSaves> {
        let game = self.game(id)?;
        let emulator = emulator_of(&game)?;
        let place = self.emulator_place(&game);
        Some(GameSaves {
            emulator: emulator.name.clone(),
            shared: !emulator.saves_beside_game,
            unavailable: match &place {
                Some(_) => String::new(),
                None if !emulator.saves_unavailable.is_empty() => {
                    emulator.saves_unavailable.clone()
                }
                None => format!("{} is not installed.", emulator.name),
            },
            files: place.as_ref().map_or(0, |p| p.files().len() as u32),
            backups: place.map_or(vec![], |p| self.saves.backups(&p.id)),
        })
    }

    pub fn back_up_game(&self, id: &str) -> Result<(), String> {
        let place = self.game(id).and_then(|g| self.emulator_place(&g));
        let place = place.ok_or("Rift does not know where the saves of this game are.")?;
        let made = self.saves.back_up(&place, Reason::Asked)?;
        self.notice(match made {
            Some(_) => "Saves backed up",
            None if place.files().is_empty() => "There are no saves yet",
            None => "The newest backup already has these saves",
        });
        Ok(())
    }

    /// Put the saves back as they were. Must be called inside a Tokio runtime.
    pub async fn restore_game(self: &Arc<Self>, id: &str, backup: &str) -> Result<(), String> {
        let gone = "Rift does not know where the saves of this game are.";
        let game = self.game(id).ok_or(gone)?;
        let emulator = emulator_of(&game).ok_or(gone)?;
        let place = self.emulator_place(&game).ok_or(gone)?;
        let open = || format!("Close {} first.", emulator.name);
        // An emulator that is open writes over what was restored.
        if let Some(installation) = locate(emulator, &self.host)
            && is_running(&installation, &self.host).await
        {
            return Err(open());
        }
        if self.emulators.busy(&emulator.id).is_some() {
            return Err(format!("Wait until Rift is done with {}.", emulator.name));
        }
        // No game starts while the files are replaced.
        let state = self.state();
        let playing = state.active.as_ref().is_some_and(|a| {
            let native = parse_option(&a.running.option).ok().flatten();
            let running = state.library.game(&a.running.game);
            native.is_none() && running.is_some_and(|g| g.emulator == emulator.id)
        });
        if playing {
            return Err(open());
        }
        self.saves.restore(&place, backup)?;
        drop(state);
        self.notice("Saves restored");
        Ok(())
    }
}

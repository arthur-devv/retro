//! Discovered projects, as ways to play the games in this library.

use std::sync::{Arc, Weak};

use super::own::is_own;
use super::{Engine, Event, option_key};
use crate::covers::{Kind, Picture};
use crate::emulators::manager::EmulatorStatus;
use crate::native::{NativeVersion, Runner};
use crate::projects::manager::{
    Around, Guided, Guides, Manager, ProjectDetails, ProjectList, ProjectQuery,
};
use crate::projects::matching::Owned;
use crate::projects::setup::Installed;
use crate::saves::Reason;

const PREFIX: &str = "project:";

/// The number of a discovered project, from what a native version is of.
pub(super) fn number(port: &str) -> Option<&str> {
    port.strip_prefix(PREFIX)
}

pub(super) struct Hooks(pub Weak<Engine>);

impl Around for Hooks {
    fn before(&self, installed: &Installed, removing: bool) -> Result<(), String> {
        let engine = self.0.upgrade().ok_or("Rift is closing.")?;
        let id = format!("{PREFIX}{}", installed.setup.repository);
        if engine.is_open(&id) {
            return Err(format!("Close {} first.", installed.setup.title));
        }
        let reason = if removing {
            Reason::Removing
        } else {
            Reason::Updating
        };
        engine.back_up(&id, reason).map(drop)
    }

    fn link(&self, installed: &Installed, game: &str) -> Result<(), String> {
        let engine = self.0.upgrade().ok_or("Rift is closing.")?;
        engine.link_project(installed, game)
    }

    fn unlink(&self, installed: &Installed) -> Result<(), String> {
        let engine = self.0.upgrade().ok_or("Rift is closing.")?;
        engine.unlink_port(&format!("{PREFIX}{}", installed.setup.repository))
    }
}

impl Engine {
    pub fn projects(&self) -> &Arc<Manager> {
        &self.projects
    }

    pub(super) fn owned_games(&self) -> Vec<Owned> {
        let state = self.state();
        // A game you added is one already, not a copy to play one with.
        let games = state.library.games.iter().filter(|g| !is_own(&g.id));
        games
            .map(|g| Owned {
                id: g.id.clone(),
                title: g.title.clone(),
                console: g.console.clone(),
                file: g.file.clone(),
                ids: vec![],
            })
            .collect()
    }

    pub fn query_projects(&self, query: &ProjectQuery) -> ProjectList {
        self.projects.query(query, &self.guides())
    }

    fn guides(&self) -> Guides {
        let guided = self.ports.view().items.into_iter().filter(|p| p.guided);
        guided
            .map(|p| {
                let guide = Guided {
                    installed: p.installed,
                    update: p.status == EmulatorStatus::UpdateAvailable,
                    version: p.latest_version,
                    games: p.games,
                };
                (p.id, guide)
            })
            .collect()
    }

    /// The cover of the game a project is of. It can come from the internet.
    pub async fn project_picture(self: &Arc<Self>, id: &str, width: u32) -> Option<Picture> {
        let file = self.projects.picture(id).await?;
        let covers = self.covers.clone();
        let drawn = tokio::task::spawn_blocking(move || covers.draw(&file, Kind::Poster { width }));
        drawn.await.ok()?
    }

    /// Blocks while it reads your copy.
    pub fn project_details(&self, id: &str, game: &str) -> Option<ProjectDetails> {
        let mut details = self.projects.details(id, game, &self.guides())?;
        let port = format!("{PREFIX}{id}");
        let versions = self.state().store.native_versions(&details.game);
        let linked = versions.unwrap_or_default().into_iter();
        let linked = linked.filter(|v| v.port == port).map(|v| v.id).next();
        details.option = linked.map(|v| option_key(Some(v))).unwrap_or_default();
        let state = self.state();
        let shelf = state.store.versions_of_port(&port).unwrap_or_default();
        let shelf = shelf.into_iter().find(|v| is_own(&v.game));
        drop(state);
        details.shelf = shelf.map(|v| v.game).unwrap_or_default();
        details.backups = self.saves.backups(&port);
        Some(details)
    }

    /// Look on GitHub for native versions of one of your games.
    pub fn search_projects_of(&self, game: &str) {
        let title = self.state().library.game(game).map(|g| g.title.clone());
        if let Some(title) = title {
            self.projects.search_title(&title);
        }
    }

    /// Without the game it is a version of.
    pub(super) fn version_of_project(&self, installed: &Installed) -> NativeVersion {
        let (runner, proton) = if installed.windows() {
            installed
                .runner(&self.host)
                .unwrap_or((Runner::Proton, String::new()))
        } else {
            (Runner::Linux, String::new())
        };
        NativeVersion {
            id: 0,
            game: String::new(),
            name: installed.setup.title.clone(),
            program: installed.program.to_string_lossy().into_owned(),
            arguments: vec![],
            runner,
            proton,
            port: format!("{PREFIX}{}", installed.setup.repository),
        }
    }

    /// Make a game start with an installed project.
    pub fn link_project(&self, installed: &Installed, game: &str) -> Result<(), String> {
        let mut version = self.version_of_project(installed);
        let mut state = self.state();
        state
            .library
            .game(game)
            .ok_or("This game is no longer in the library.")?;
        let linked = state.store.native_versions(game);
        let mut linked = linked.map_err(|e| e.to_string())?.into_iter();
        let version = match linked.find(|v| v.port == version.port) {
            Some(linked) => linked.id,
            None => {
                version.game = game.into();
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
        Ok(())
    }
}

//! What the interface talks to: one open library and at most one game.

mod consoles;
mod lost;
mod own;
mod ports;
mod projects;
mod saves;

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::SystemTime;

use chrono::Local;
use serde::Serialize;
use serde_json::{Map, Value};
use ts_rs::TS;

use crate::account::{Accounts, Places, Project, RiftAccount, SystemKeyring};
use crate::artwork::MAX_INPUT_BYTES;
use crate::catalogue::{Catalogue, Collections, Decision, ReleaseQuery, Releases};
use crate::covers::{self, Covers, Kind, Picture};
use crate::emulators::host::Host;
use crate::emulators::installation::locate;
use crate::emulators::manager::{Emulators, Manager, Plan};
use crate::emulators::{payload, registry};
use crate::files::{FileList, Files};
use crate::hardware::{self, Hardware};
use crate::iidb::{Iidb, Search};
use crate::launch::{self, Command, Options, Problem, ProblemKind};
use crate::library::{self, Compatibility, Console, Library, Source};
use crate::lookup::Lookup;
use crate::native::{self, NativeVersion, Runner, WindowsRunner};
use crate::network::{Https, Network};
use crate::performance::{self, Performance, Summary};
use crate::pictures::Pictures;
use crate::portraits::{Finder, Portraits};
use crate::ports::manager::{Manager as PortManager, Ports};
use crate::projects::art::Art;
use crate::projects::manager::{Manager as ProjectManager, Projects};
use crate::query::{Facets, GameQuery, facets};
use crate::release::{NewRelease, Releases as RiftReleases};
use crate::saves::{Reason, Saves};
use crate::session::{self, Exit, Handle};
use crate::setup::{self, FoundGames, GamesPlace, Search as GameSearch};
use crate::state_file;
use crate::store::{LastSession, Outcome, Progress, Session, Status, Store, StoreError};
use crate::version::{VERSION, is_beta};

pub use consoles::ConsoleSetup;
pub use lost::{FileMatch, LostGame};
pub use ports::{Importable, PortDetails};
pub use saves::GameSaves;

const COVER_CACHE: u64 = 512 * 1024 * 1024;

/// A game as every list shows it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub title: String,
    pub version: String,
    pub ambiguous: bool,
    pub console: String,
    /// Changes with the cover; empty when there is none.
    pub cover: String,
    pub playable: bool,
    pub native: bool,
    /// You added it, so it has no emulator.
    pub own: bool,
    pub favorite: bool,
    pub status: Status,
    pub play_count: u32,
    pub play_time: u32,
    #[ts(type = "number")]
    pub last_played: i64,
    pub time_to_beat: u32,
    pub time_to_beat_is_yours: bool,
}

/// One way to play a game.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PlayOption {
    /// "emulation" or "native:" and a number.
    pub key: String,
    pub name: String,
    pub detail: String,
    /// Why it cannot start now, or empty.
    pub problem: String,
    /// In seconds, with this version alone.
    pub play_time: u32,
    pub version: Option<NativeVersion>,
}

/// The rest of what a game's own page shows.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GameDetails {
    pub id: String,
    pub description: String,
    /// The page on Wikipedia that is from, or 0.
    #[ts(type = "number")]
    pub page: u64,
    pub developer: String,
    pub publisher: String,
    pub genre: String,
    pub players: u32,
    pub release: String,
    pub release_year: i32,
    pub emulator: String,
    pub compatibility: Option<Compatibility>,
    pub has_logo: bool,
    pub has_box: bool,
    /// You chose the cover it has.
    pub own_cover: bool,
    pub screenshots: u32,
    pub options: Vec<PlayOption>,
    /// What its discs are called, when there are several.
    pub discs: Vec<String>,
    /// Which of them it starts with.
    pub disc: u32,
    pub preferred: String,
    /// The last one that was measured.
    pub last_session: Option<LastSession>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub game: String,
    pub option: String,
    pub name: String,
    pub stopping: bool,
}

/// Where the games come from.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum LibraryKind {
    /// Nothing was set up yet.
    New,
    Folders,
    /// Another program wrote it, so Rift adds nothing to it.
    Export,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub version: String,
    /// This release is not a final one.
    pub beta: bool,
    /// The name of the connected controller, or empty.
    pub controller: String,
    pub controller_family: ControllerFamily,
    pub library: LibraryKind,
    pub games: Vec<Game>,
    pub consoles: Vec<Console>,
    pub facets: Facets,
    pub running: Option<Running>,
    pub refreshing: bool,
    pub error: String,
    /// How many games you did something with are no longer where they were.
    pub lost: u32,
    pub release: NewRelease,
    pub emulators: Emulators,
    pub portraits: Portraits,
    pub iidb: Iidb,
    pub ports: Ports,
    pub projects: Projects,
    pub account: RiftAccount,
}

/// Whose names the buttons of a controller have.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ControllerFamily {
    /// Also for the many that copy these names.
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
}

/// What helps to find out why a program failed.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Report {
    /// How it was started.
    pub command: String,
    /// The end of what it wrote, or empty.
    pub output: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Event {
    LibraryChanged,
    GamesChanged {
        games: Vec<Game>,
    },
    RunningChanged {
        running: Option<Running>,
    },
    RefreshingChanged {
        refreshing: bool,
    },
    /// Something was installed, removed or got further.
    EmulatorsChanged {
        emulators: Emulators,
    },
    /// There is a newer Rift, or it is being looked for.
    ReleaseChanged {
        release: NewRelease,
    },
    /// The same for native versions.
    PortsChanged {
        ports: Ports,
    },
    /// Something was found, installed or got further.
    ProjectsChanged {
        projects: Projects,
    },
    /// You signed in or out, or your profile is another one now.
    AccountChanged {
        account: RiftAccount,
    },
    /// How the running game does, every few seconds.
    PerformanceChanged {
        performance: Performance,
    },
    /// The search for portrait covers got further.
    PortraitsChanged {
        portraits: Portraits,
    },
    IidbChanged {
        iidb: Iidb,
    },
    /// A controller was connected or, with an empty name, removed.
    ControllerChanged {
        name: String,
        family: ControllerFamily,
    },
    /// A file is needed, and you hold a controller.
    FileAsked {
        list: FileList,
    },
    /// What is in the collections, or what you decided about it.
    CollectionsChanged,
    LaunchProblem {
        game: String,
        option: String,
        /// The emulator it is about, or empty.
        emulator: String,
        problem: Problem,
        /// What the program said, when it started at all.
        report: Option<Report>,
    },
    Notice {
        text: String,
    },
    /// A controller button, as the name of the key it stands for.
    Key {
        key: String,
    },
}

pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

struct Active {
    running: Running,
    handle: Handle,
    monitor: tokio::task::JoinHandle<()>,
    summary: Arc<Mutex<Summary>>,
}

struct State {
    library: Library,
    catalogue: Catalogue,
    store: Store,
    active: Option<Active>,
    refreshing: bool,
    error: String,
    /// The name of the connected one, and SDL's mapping of it.
    controller: (String, String),
    controller_family: ControllerFamily,
    seen: Option<SystemTime>,
}

/// While games are being added.
#[derive(Default)]
struct Setup {
    places: Vec<PathBuf>,
    search: Option<GameSearch>,
}

pub struct Engine {
    this: Weak<Self>,
    host: Host,
    source: Source,
    config: PathBuf,
    covers: Arc<Covers>,
    portraits: Arc<Finder>,
    lookup: Arc<Lookup>,
    iidb: Arc<Search>,
    pictures: Pictures,
    files: Files,
    /// Whether to look for portraits after a refresh.
    begun: AtomicBool,
    emulators: Arc<Manager>,
    releases: Arc<RiftReleases>,
    ports: Arc<PortManager>,
    projects: Arc<ProjectManager>,
    accounts: Arc<Accounts>,
    saves: Saves,
    copies: Mutex<ports::Copies>,
    setup: Mutex<Setup>,
    sink: Sink,
    state: Mutex<State>,
}

fn parse_option(key: &str) -> Result<Option<i64>, String> {
    match key.strip_prefix("native:") {
        Some(id) => id.parse().map(Some).map_err(|_| "Unknown version.".into()),
        None if key == "emulation" => Ok(None),
        None => Err("Unknown version.".into()),
    }
}
fn option_key(native: Option<i64>) -> String {
    native.map_or("emulation".into(), |id| format!("native:{id}"))
}

impl Engine {
    /// `config` is the folder shared with the Qt application.
    pub fn open(
        host: Host,
        config: PathBuf,
        source: Source,
        sink: Sink,
    ) -> Result<Arc<Self>, String> {
        Self::open_with(host, config, source, sink, Arc::new(Https::default()))
    }

    /// As `open`, but reaching the internet through `network`.
    pub fn open_with(
        host: Host,
        config: PathBuf,
        source: Source,
        sink: Sink,
        network: Arc<dyn Network>,
    ) -> Result<Arc<Self>, String> {
        let state_path = config.join("state.json");
        let (store, problem) = Store::open(&host.data_home.join("rift/rift.db"), &state_path)
            .map_err(|e| e.to_string())?;
        let (library, error) = match Library::load(&source) {
            Ok(library) => (library, String::new()),
            Err(error) => (Library::default(), error),
        };
        let folder = source.path().parent().unwrap_or(Path::new("/"));
        let catalogue = Catalogue::open(
            folder.join("catalogue.json"),
            config.join("collections.json"),
            &library,
        );
        let covers = Arc::new(Covers::new(
            config.join("covers"),
            host.cache_home.join("rift/covers"),
        ));
        let lookup = Lookup::new(
            host.data_home.join("rift/details.json"),
            host.cache_home.join("rift/names"),
            network.clone(),
        );
        let engine = Arc::new_cyclic(|this: &Weak<Self>| {
            let portraits = {
                let (sink, this) = (sink.clone(), this.clone());
                let known = this.clone();
                Finder::new(
                    &config,
                    covers.clone(),
                    lookup.clone(),
                    network.clone(),
                    Box::new(move |portraits| sink(Event::PortraitsChanged { portraits })),
                    Box::new(move |game| {
                        if let Some(engine) = this.upgrade() {
                            engine.cover_changed(game);
                        }
                    }),
                    Box::new(move || {
                        if let Some(engine) = known.upgrade() {
                            engine.describe();
                            engine.emit(Event::LibraryChanged);
                        }
                    }),
                )
            };
            Self {
                this: this.clone(),
                portraits: portraits.clone(),
                lookup,
                iidb: {
                    let (sink, this) = (sink.clone(), this.clone());
                    Search::new(
                        covers.clone(),
                        network.clone(),
                        Box::new(move |iidb| sink(Event::IidbChanged { iidb })),
                        Box::new(move |game, outcome| {
                            let Some(engine) = this.upgrade() else { return };
                            match outcome {
                                Ok(()) => {
                                    engine.cover_changed(game);
                                    engine.notice("Cover set from iiDB.");
                                }
                                Err(why) => engine.notice(why),
                            }
                        }),
                    )
                },
                pictures: Pictures::new(host.home.clone()),
                files: Files::new(host.home.clone()),
                begun: AtomicBool::new(false),
                emulators: Manager::new(
                    host.clone(),
                    config.join("emulators.json"),
                    network.clone(),
                    sink.clone(),
                ),
                releases: {
                    let (sink, told) = (sink.clone(), sink.clone());
                    RiftReleases::new(
                        network.clone(),
                        config.join("emulators.json"),
                        Box::new(move |release| sink(Event::ReleaseChanged { release })),
                        Box::new(move |text| told(Event::Notice { text })),
                    )
                },
                ports: PortManager::new(
                    &host,
                    network.clone(),
                    sink.clone(),
                    Box::new(ports::Hooks(this.clone())),
                ),
                projects: ProjectManager::new(
                    &host,
                    network.clone(),
                    Art::new(&host.cache_home, portraits),
                    sink.clone(),
                    Box::new(projects::Hooks(this.clone())),
                ),
                accounts: {
                    let (sink, told) = (sink.clone(), sink.clone());
                    let project = Project::current();
                    let name = project.as_ref().map(|p| p.url.clone());
                    Accounts::new(
                        project,
                        network.clone(),
                        Box::new(SystemKeyring {
                            name: name.unwrap_or_default(),
                        }),
                        Places {
                            data: host.data_home.join("rift"),
                            cache: host.cache_home.join("rift"),
                        },
                        Box::new(move |account| sink(Event::AccountChanged { account })),
                        Box::new(move |text| told(Event::Notice { text })),
                    )
                },
                saves: Saves::new(host.data_home.join("rift/backups")),
                copies: Mutex::default(),
                setup: Mutex::default(),
                covers,
                state: Mutex::new(State {
                    library,
                    catalogue,
                    store,
                    active: None,
                    refreshing: false,
                    error,
                    controller: Default::default(),
                    controller_family: Default::default(),
                    seen: modified(&state_path),
                }),
                host,
                source,
                config,
                sink,
            }
        });
        engine.state().show_own();
        engine.describe();
        engine.portraits.set_free(engine.finds_art());
        engine.covers.trim(COVER_CACHE);
        engine.tell_required();
        engine.tell_ports();
        if let Some(problem) = problem {
            engine.report(&problem);
        }
        Ok(engine)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // Every change is complete before it can panic, so go on.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn emit(&self, event: Event) {
        (self.sink)(event);
    }

    fn notice(&self, text: impl Into<String>) {
        self.emit(Event::Notice { text: text.into() });
    }

    fn report(&self, error: &StoreError) {
        log::error!("{error}");
        self.notice(match error {
            StoreError::Shared(_) => {
                "Could not update state.json. Your progress is kept and will be saved later.".into()
            }
            StoreError::Database(e) => format!("Could not save your progress: {e}"),
        });
    }

    // ── reading ──────────────────────────────────────────────────────

    fn view(&self, game: &library::Game, progress: &Progress, native: bool) -> Game {
        Game {
            id: game.id.clone(),
            title: game.title.clone(),
            version: game.version(),
            ambiguous: game.ambiguous,
            console: game.console.clone(),
            cover: self.covers.version(game),
            playable: native || emulation_blocked(game).is_empty(),
            native,
            own: own::is_own(&game.id),
            favorite: progress.favorite,
            status: progress.status(),
            play_count: progress.play_count,
            play_time: progress.play_time,
            last_played: progress.last_played,
            time_to_beat: if progress.time_to_beat > 0 {
                progress.time_to_beat
            } else {
                game.time_to_beat
            },
            time_to_beat_is_yours: progress.time_to_beat > 0,
        }
    }

    fn views(&self, state: &State) -> Vec<Game> {
        let native = state.store.games_with_native().unwrap_or_default();
        let games = state.library.games.iter();
        games
            .map(|g| self.view(g, &state.store.progress(&g.id), native.contains(&g.id)))
            .collect()
    }

    pub fn snapshot(&self) -> Snapshot {
        let state = self.state();
        Snapshot {
            version: VERSION.into(),
            beta: is_beta(),
            controller: state.controller.0.clone(),
            controller_family: state.controller_family,
            library: match &self.source {
                Source::Export { .. } => LibraryKind::Export,
                Source::Config(path) if path.exists() => LibraryKind::Folders,
                Source::Config(_) => LibraryKind::New,
            },
            games: self.views(&state),
            consoles: state.library.consoles.clone(),
            facets: facets(&state.library),
            running: state.active.as_ref().map(|a| a.running.clone()),
            refreshing: state.refreshing,
            error: state.error.clone(),
            lost: self.count_lost(&state),
            release: self.releases.view(),
            emulators: self.emulators.view(),
            portraits: self.portraits.view(),
            iidb: self.iidb.view(),
            ports: self.ports.view(),
            projects: self.projects.view(),
            account: self.accounts.view(),
        }
    }

    pub fn releases_of_rift(&self) -> &Arc<RiftReleases> {
        &self.releases
    }

    pub fn accounts(&self) -> &Arc<Accounts> {
        &self.accounts
    }

    pub fn emulators(&self) -> &Arc<Manager> {
        &self.emulators
    }

    /// Tell the manager which emulators this library needs.
    fn tell_required(&self) {
        let mut required: HashSet<_> = {
            let state = self.state();
            let games = state.library.games.iter();
            games.map(|g| g.emulator.clone()).collect()
        };
        required.remove("");
        self.emulators.set_required(&required);
    }

    /// Install a game that comes as a package, in its emulator.
    pub fn install_package(&self, game: &str) {
        let state = self.state();
        let Some(game) = state.library.game(game) else {
            return;
        };
        let (emulator, file) = (game.emulator.clone(), game.file.clone());
        drop(state);
        self.emulators.install_package(&emulator, &file);
    }

    pub fn query(&self, query: &GameQuery) -> Vec<String> {
        let state = self.state();
        query.run(&state.library, |id| state.store.progress(id))
    }

    pub fn details(&self, id: &str) -> Option<GameDetails> {
        let state = self.state();
        let game = state.library.game(id)?;
        let emulator = registry::emulator(&game.emulator);
        let mut options = vec![PlayOption {
            key: option_key(None),
            name: emulator.map_or_else(
                || {
                    game.command
                        .first()
                        .map(|p| launch::program_name(p))
                        .unwrap_or_default()
                },
                |e| e.name.clone(),
            ),
            play_time: 0,
            detail: "The original game".into(),
            problem: match emulator {
                _ if !emulation_blocked(game).is_empty() => emulation_blocked(game),
                Some(e) if game.command.is_empty() && locate(e, &self.host).is_none() => {
                    format!("{} is not installed.", e.name)
                }
                _ => String::new(),
            },
            version: None,
        }];
        if own::is_own(id) {
            options.clear();
        }
        for version in state.store.native_versions(id).unwrap_or_default() {
            options.push(PlayOption {
                key: option_key(Some(version.id)),
                name: version.name.clone(),
                play_time: 0,
                detail: match version.runner {
                    Runner::Linux | Runner::Windows if !version.port.is_empty() => {
                        "Installed by Rift".into()
                    }
                    Runner::Windows => "Native Windows version".into(),
                    Runner::Linux => "Native Linux version".into(),
                    Runner::Wine => "Windows version through Wine".into(),
                    Runner::Proton => {
                        let name = Path::new(&version.proton)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy();
                        format!("Windows version through {name}")
                    }
                },
                problem: match projects::number(&version.port) {
                    Some(project) => self.projects.problem(project, id),
                    None => native::validate(&version, &self.host)
                        .err()
                        .unwrap_or_default(),
                },
                version: Some(version),
            });
        }
        let played = state.store.played(id).unwrap_or_default();
        for option in &mut options {
            option.play_time = played.get(&option.name).copied().unwrap_or(0);
        }
        Some(GameDetails {
            id: id.into(),
            description: if game.summary.is_empty() {
                &game.description
            } else {
                &game.summary
            }
            .clone(),
            developer: game.developer.clone(),
            publisher: game.publisher.clone(),
            genre: game.genre.clone(),
            players: game.players,
            release: game.release.clone(),
            release_year: game.release_year,
            emulator: emulator.map(|e| e.name.clone()).unwrap_or_default(),
            compatibility: game.compatibility.clone(),
            page: game.page,
            has_logo: self.covers.logo(game).is_some(),
            has_box: self.covers.box_file(game).is_some(),
            own_cover: self.covers.has_own(id),
            screenshots: game.assets.screenshots.len() as u32,
            options,
            discs: game.discs.iter().map(|d| d.label.clone()).collect(),
            disc: self.disc(&state, game) as u32,
            preferred: own::first_option(&state, id),
            last_session: state.store.last_session(id).unwrap_or_default(),
        })
    }

    pub fn hardware(&self) -> Hardware {
        hardware::detect(&self.host)
    }

    pub fn windows_runners(&self) -> Vec<WindowsRunner> {
        native::windows_runners(&self.host)
    }

    /// A picture by name: `poster`, `backdrop`, `logo`, `box`, `shot/N` of a
    /// game, `icon` of a console, `release` of the catalogue, `iidb` for a
    /// search result, or `file` for a row of a folder that was listed. No path
    /// ever comes from the interface.
    pub fn picture(&self, name: &str, id: &str, width: u32) -> Option<Picture> {
        match name {
            "iidb" => return self.iidb.preview(id),
            "file" => {
                let (token, index) = id.split_once('/')?;
                let file = self
                    .pictures
                    .path(token.parse().ok()?, index.parse().ok()?)?;
                return covers::preview(&state_file::read_limited(&file, MAX_INPUT_BYTES).ok()?);
            }
            _ => {}
        }
        let state = self.state();
        if name == "release" {
            let (game, came_with) = state.catalogue.picture(id)?;
            let file = match state.library.game(game) {
                Some(game) => self.covers.poster_file(game),
                None => None,
            };
            let file = file.or_else(|| came_with.cloned())?;
            drop(state);
            return self.covers.draw(&file, Kind::Poster { width });
        }
        if name == "icon" {
            let icon = state.library.console(id)?.icon.clone()?;
            drop(state);
            return covers::original(&icon);
        }
        let game = state.library.game(id)?;
        if name == "backdrop"
            && let Some(hero) = self.covers.hero(id)
        {
            drop(state);
            return covers::original(&hero);
        }
        if name == "backdrop"
            && let Some(scene) = self.covers.scene(id)
        {
            drop(state);
            return self.covers.draw(&scene, Kind::Scene);
        }
        let file = match name {
            "poster" | "backdrop" => self.covers.poster_file(game)?,
            "logo" => self.covers.logo(game)?,
            "box" => self.covers.box_file(game)?,
            _ => game
                .assets
                .screenshots
                .get(name.strip_prefix("shot/")?.parse::<usize>().ok()?)?
                .clone(),
        };
        // Drawing takes a while, and must not hold up anything else.
        drop(state);
        match name {
            "poster" => self.covers.draw(&file, Kind::Poster { width }),
            "backdrop" => self.covers.draw(&file, Kind::Backdrop),
            _ => covers::original(&file),
        }
    }

    // ── covers ───────────────────────────────────────────────────────

    /// Say that a game has another cover.
    fn cover_changed(&self, id: &str) {
        let state = self.state();
        let game = self.current(&state, id);
        drop(state);
        self.emit(Event::GamesChanged {
            games: game.into_iter().collect(),
        });
        self.remember_one(id);
    }

    pub fn portraits(&self) -> &Arc<Finder> {
        &self.portraits
    }
    pub fn iidb(&self) -> &Arc<Search> {
        &self.iidb
    }
    pub fn files(&self) -> &Files {
        &self.files
    }

    pub fn pictures(&self) -> &Pictures {
        &self.pictures
    }

    /// Add what was found about the games to the library.
    fn describe(&self) {
        let originals = state_file::read(&self.originals_path()).unwrap_or_default();
        let mut state = self.state();
        for game in &mut state.library.games {
            let original: Option<[String; 2]> = originals
                .get(&game.id)
                .and_then(|o| serde_json::from_value(o.clone()).ok());
            if let Some([console, title]) = original {
                game.original = Some((console, title));
            }
        }
        self.lookup.describe(&mut state.library.games);
    }

    /// Of which games the native versions are that you put on the shelf.
    fn originals_path(&self) -> PathBuf {
        self.host.data_home.join("rift/originals.json")
    }

    /// Projects on the shelf without their game get the art of that game.
    async fn find_originals(&self) {
        let open: Vec<_> = {
            let state = self.state();
            let own = state.library.games.iter();
            let own = own.filter(|g| own::is_own(&g.id) && g.original.is_none());
            let of = |game: &library::Game| {
                let versions = state.store.native_versions(&game.id).ok()?;
                let project = versions.iter().find_map(|v| projects::number(&v.port))?;
                Some((game.id.clone(), project.to_owned()))
            };
            own.filter_map(of).collect()
        };
        let mut found = Map::new();
        for (game, project) in open {
            if let Some((console, title)) = self.projects.original(&project).await {
                found.insert(game, serde_json::json!([console, title]));
            }
        }
        if !found.is_empty() {
            let saved = state_file::update(&self.originals_path(), |all| all.extend(found));
            if let Err(e) = saved {
                log::warn!("originals.json: {e}");
            }
            self.describe();
        }
    }

    /// Whether to look for art and details without being asked.
    fn finds_art(&self) -> bool {
        self.preferences().get("findArtwork") != Some(&false.into())
    }

    /// The same as [`Self::find_portraits`], unless you turned that off.
    fn complete_library(&self) {
        if !self.finds_art() {
            return;
        }
        let Some(engine) = self.this.upgrade() else {
            return;
        };
        let shelf = self
            .state()
            .library
            .games
            .iter()
            .any(|g| own::is_own(&g.id));
        if !shelf {
            return self.find_portraits();
        }
        tokio::spawn(async move {
            engine.find_originals().await;
            engine.find_portraits();
        });
    }

    /// Look for the art and the details this library lacks.
    pub fn find_portraits(&self) {
        let games = self.state().library.games.clone();
        self.portraits.start(games);
    }

    /// Use a picture from a folder that was listed.
    pub fn set_cover(&self, game: &str, token: u32, index: usize) -> Result<(), String> {
        let unreadable = "Could not read the chosen image";
        let file = self.pictures.path(token, index).ok_or(unreadable)?;
        let bytes = state_file::read_limited(&file, MAX_INPUT_BYTES + 1).map_err(|_| unreadable)?;
        self.covers.write_own(game, &bytes)?;
        self.cover_changed(game);
        Ok(())
    }

    pub fn reset_cover(&self, game: &str) -> Result<(), String> {
        self.covers.remove_own(game)?;
        self.cover_changed(game);
        Ok(())
    }

    // ── collections ──────────────────────────────────────────────────

    pub fn collections(&self) -> Collections {
        let state = self.state();
        state.catalogue.view(|game, came_with| {
            let owned = state.library.game(game).map(|g| self.covers.version(g));
            let owned = owned.filter(|v| !v.is_empty());
            owned.unwrap_or_else(|| came_with.map(|f| covers::version(f)).unwrap_or_default())
        })
    }

    pub fn releases(&self, query: &ReleaseQuery) -> Releases {
        self.state().catalogue.query(query)
    }

    pub fn decide(&self, release: &str, decision: Decision) {
        let saved = self.state().catalogue.change(release, decision);
        if let Err(e) = saved {
            log::error!("collections.json: {e}");
            return self.notice("Could not save collection preferences (collections.json)");
        }
        self.emit(Event::CollectionsChanged);
    }

    /// Begin what goes on in the background. Must be called inside a Tokio
    /// runtime.
    pub fn begin(&self) {
        self.emulators.begin();
        if self.emulators.auto_check() || self.releases.view().automatic {
            self.releases.begin();
        }
        self.ports.begin(self.emulators.auto_check());
        self.projects
            .begin_with(self.owned_games(), self.emulators.auto_check());
        self.accounts.begin();
        self.begun.store(true, Relaxed);
        self.remember_all();
        self.complete_library();
    }

    /// Rift is quitting. Blocks until nothing is left half done.
    pub fn shut_down(&self) {
        self.releases.shut_down();
        self.projects.shut_down();
        self.ports.shut_down();
        self.emulators.shut_down();
    }

    // ── preferences shared with the Qt application ───────────────────

    pub fn preferences(&self) -> Map<String, Value> {
        state_file::read(&self.config.join("memory.json")).unwrap_or_default()
    }

    pub fn set_preference(&self, key: &str, value: Value) {
        if key == "findArtwork" {
            self.portraits.set_free(value != Value::Bool(false));
        }
        let saved = state_file::update(&self.config.join("memory.json"), |values| {
            values.insert(key.into(), value);
        });
        if let Err(e) = saved {
            log::error!("memory.json: {e}");
            self.notice("Could not save interface preferences (memory.json)");
        }
    }

    /// Your own keyboard shortcuts, as which key means which.
    pub fn key_map(&self) -> BTreeMap<String, String> {
        crate::keys::key_map(&self.config.join("keys.json"))
    }

    // ── progress ─────────────────────────────────────────────────────

    fn change(&self, id: &str, edit: impl FnOnce(&mut Store) -> Result<(), StoreError>) {
        let mut state = self.state();
        if state.library.game(id).is_none() {
            return;
        }
        let result = edit(&mut state.store);
        let game = self.current(&state, id);
        drop(state);
        self.emit(Event::GamesChanged {
            games: game.into_iter().collect(),
        });
        if let Err(e) = result {
            self.report(&e);
        }
        self.remember_one(id);
    }

    fn current(&self, state: &State, id: &str) -> Option<Game> {
        let native = !state
            .store
            .native_versions(id)
            .unwrap_or_default()
            .is_empty();
        Some(self.view(state.library.game(id)?, &state.store.progress(id), native))
    }

    pub fn set_favorite(&self, id: &str, on: bool) {
        self.change(id, |s| s.set_favorite(id, on));
    }
    pub fn set_status(&self, id: &str, status: Status) {
        self.change(id, |s| s.set_status(id, status));
    }
    pub fn set_time_to_beat(&self, id: &str, seconds: u32) {
        self.change(id, |s| s.set_time_to_beat(id, seconds));
    }

    /// Pick up what the Qt application saved since the last look.
    pub fn sync_progress(&self) {
        let path = self.config.join("state.json");
        let mut state = self.state();
        let now = modified(&path);
        if state.seen == now {
            return;
        }
        state.seen = now;
        let before = self.views(&state);
        if let Err(e) = state.store.sync() {
            log::warn!("{e}");
        }
        let games: Vec<_> = self
            .views(&state)
            .into_iter()
            .filter(|g| !before.contains(g))
            .collect();
        drop(state);
        if !games.is_empty() {
            self.emit(Event::GamesChanged { games });
        }
    }

    // ── native versions ──────────────────────────────────────────────

    pub fn add_native(&self, mut version: NativeVersion) -> Result<(), String> {
        version.name = version.name.trim().into();
        native::validate(&version, &self.host)?;
        let mut state = self.state();
        state
            .library
            .game(&version.game)
            .ok_or("This game is no longer in the library.")?;
        state
            .store
            .add_native(&version)
            .map_err(|e| e.to_string())?;
        let game = self.current(&state, &version.game);
        drop(state);
        self.emit(Event::GamesChanged {
            games: game.into_iter().collect(),
        });
        self.remember_one(&version.game);
        Ok(())
    }

    pub fn remove_native(&self, id: i64) -> Result<(), String> {
        let mut state = self.state();
        if state
            .active
            .as_ref()
            .is_some_and(|a| a.running.option == option_key(Some(id)))
        {
            return Err("Close the game first.".into());
        }
        let Some(version) = state.store.native_version(id).map_err(|e| e.to_string())? else {
            return Ok(());
        };
        if self.is_last(&state, &version) {
            return Err("The game starts with it. Remove the game instead.".into());
        }
        state.store.remove_native(id).map_err(|e| e.to_string())?;
        let game = self.current(&state, &version.game);
        drop(state);
        self.emit(Event::GamesChanged {
            games: game.into_iter().collect(),
        });
        Ok(())
    }

    pub fn set_preferred(&self, game: &str, option: &str) -> Result<(), String> {
        let native = parse_option(option)?;
        self.state()
            .store
            .set_preferred(game, native)
            .map_err(|e| e.to_string())
    }

    // ── playing ──────────────────────────────────────────────────────

    /// The name of the connected controller, or nothing, and SDL's mapping of
    /// it, for emulators without defaults of their own.
    pub fn set_controller(&self, name: String, mapping: String, family: ControllerFamily) {
        {
            let mut state = self.state();
            state.controller = (name.clone(), mapping);
            state.controller_family = family;
        }
        self.emit(Event::ControllerChanged { name, family });
    }

    pub fn is_playing(&self) -> bool {
        self.state().active.is_some()
    }

    fn prepare(
        &self,
        state: &State,
        id: &str,
        native: Option<i64>,
        anyway: bool,
    ) -> Result<(Command, bool), Problem> {
        if let Some(project) = projects::number(id) {
            let windows = self
                .projects
                .installed(project)
                .is_some_and(|p| p.windows());
            return Ok((
                self.projects.command(project, "")?,
                cfg!(windows) || !windows,
            ));
        }
        let game = state
            .library
            .game(id)
            .ok_or_else(|| Problem::failed("This game is no longer in the library."))?;
        if let Some(native) = native {
            let version = state
                .store
                .native_version(native)
                .ok()
                .flatten()
                .filter(|v| v.game == id);
            let version =
                version.ok_or_else(|| Problem::failed("This version is no longer linked."))?;
            // Proton itself waits until everything has closed.
            let follow = version.runner != Runner::Proton;
            if let Some(project) = projects::number(&version.port) {
                return Ok((self.projects.command(project, id)?, follow));
            }
            if !version.port.is_empty() && self.ports.busy(&version.port) {
                return Err(Problem::failed(format!(
                    "Wait until Rift is done with {}.",
                    version.name
                )));
            }
            return Ok((native::command(&version, &game.file, &self.host)?, follow));
        }
        if let Some(name) = self.emulators.busy(&game.emulator) {
            return Err(Problem::failed(format!(
                "Wait until {name} has been installed or updated."
            )));
        }
        // Another Rift may be at it.
        if !game.emulator.is_empty() && state_file::is_locked(&payload::lock_path(&self.host.store))
        {
            return Err(Problem::failed(
                "Wait until the emulators have been installed or updated.",
            ));
        }
        let settings = state_file::read(&self.config.join("emulators.json")).unwrap_or_default();
        let options = Options {
            fullscreen: settings
                .get("fullscreen")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            ignore_firmware: anyway,
            controller: state.controller.1.clone(),
        };
        let mut game = Cow::Borrowed(game);
        let disc = self.disc(state, &game);
        if let Some(disc) = game.discs.get(disc).map(|d| d.file.clone()) {
            game.to_mut().file = disc;
        }
        Ok((launch::emulation(&game, &options, &self.host)?, false))
    }

    /// Start a game the way `option` says, or as it is preferred. A project
    /// that plays none of your games starts as `project:<id>`, and has no
    /// play time. Must be called inside a Tokio runtime.
    pub fn launch(self: &Arc<Self>, id: &str, option: Option<&str>, anyway: bool) {
        let mut state = self.state();
        if state.active.is_some() {
            drop(state);
            return self.notice("Close the game you are playing before starting another");
        }
        if state.refreshing {
            drop(state);
            return self.notice("Wait for the library refresh before launching a game");
        }
        let native = match option {
            Some(key) => parse_option(key),
            None => Ok(state.preferred(id)),
        };
        let started = native.map_err(Problem::failed).and_then(|native| {
            let (mut command, follow) = self.prepare(&state, id, native, anyway)?;
            if let Some(port) = played_with(&state, id, native) {
                // Playing goes on without one, but never silently.
                if let Err(why) = self.back_up(&port, Reason::Playing) {
                    self.notice(why);
                }
            }
            if let Some(place) = self.place_to_back_up(&state, id, native)
                && let Err(why) = self.saves.back_up(&place, Reason::Playing)
            {
                if !anyway {
                    return Err(Problem::new(ProblemKind::SavesNotBackedUp, why));
                }
                self.notice(why);
            }
            self.add_overlay(&mut command);
            let begun = session::start(&command, follow)
                .map_err(|e| Problem::failed(format!("Could not start {}: {e}", command.name)))?;
            Ok((native, command, begun))
        });
        let (native, command, (handle, done)) = match started {
            Ok(started) => started,
            Err(problem) => {
                let game = state.library.game(id);
                let emulator = game.map(|g| g.emulator.clone()).unwrap_or_default();
                drop(state);
                return self.emit(Event::LaunchProblem {
                    game: id.into(),
                    option: option.unwrap_or("emulation").into(),
                    emulator,
                    problem,
                    report: None,
                });
            }
        };
        let running = Running {
            game: id.into(),
            option: option_key(native),
            name: command.name.clone(),
            stopping: false,
        };
        let title = state
            .library
            .game(id)
            .map_or_else(|| command.name.clone(), |g| g.title.clone());
        let summary = Arc::new(Mutex::new(Summary::default()));
        let sink = self.sink.clone();
        let monitor = tokio::spawn(performance::watch(
            handle.clone(),
            self.host.clone(),
            summary.clone(),
            move |performance| sink(Event::PerformanceChanged { performance }),
        ));
        state.active = Some(Active {
            running: running.clone(),
            handle,
            monitor,
            summary,
        });
        drop(state);
        self.emit(Event::RunningChanged {
            running: Some(running),
        });
        // The game can open where it is not seen, on another workspace.
        self.notice(format!("Started {title}"));

        let engine = self.clone();
        let (id, began) = (id.to_owned(), Local::now());
        tokio::spawn(async move {
            let exit = done.await;
            engine.finish(&id, native, &command, began, exit);
        });
    }

    /// MangoHud, when you asked for it. It cannot reach into a Flatpak.
    fn add_overlay(&self, command: &mut Command) {
        let wanted = self.preferences().get("overlay").and_then(Value::as_bool);
        let flatpak = command.program.file_name().is_some_and(|n| n == "flatpak");
        if wanted != Some(true) || flatpak {
            return;
        }
        if let Some(overlay) = self.host.find("mangohud") {
            let program = std::mem::replace(&mut command.program, overlay);
            let program = program.to_string_lossy().into_owned();
            command.arguments.insert(0, program);
        }
    }

    fn finish(
        &self,
        id: &str,
        native: Option<i64>,
        command: &Command,
        started: chrono::DateTime<Local>,
        exit: Exit,
    ) {
        let mut state = self.state();
        let port = played_with(&state, id, native);
        let place = self.place_to_back_up(&state, id, native);
        let active = state.active.take();
        let stopped = active.as_ref().is_some_and(|a| a.running.stopping);
        let performance = active.and_then(|a| {
            a.monitor.abort();
            a.summary.lock().unwrap_or_else(|e| e.into_inner()).finish()
        });
        let outcome = match exit.code {
            _ if stopped => Outcome::Stopped,
            Some(0) => Outcome::Finished,
            // Some programs end well with another number.
            Some(code) if command.exits.contains(&(code, String::new())) => Outcome::Finished,
            _ => Outcome::Failed,
        };
        let saved = if projects::number(id).is_some() {
            Ok(())
        } else {
            state.store.record(&Session {
                game: id,
                native,
                name: &command.name,
                started,
                seconds: exit.seconds,
                outcome,
                performance,
            })
        };
        state.seen = modified(&self.config.join("state.json"));
        let game = self.current(&state, id);
        drop(state);
        if let Some(Err(why)) = port.map(|port| self.back_up(&port, Reason::Played)) {
            self.notice(why);
        }
        if let Some(Err(why)) = place.map(|p| self.saves.back_up(&p, Reason::Played)) {
            self.notice(why);
        }

        self.emit(Event::RunningChanged { running: None });
        self.emit(Event::GamesChanged {
            games: game.into_iter().collect(),
        });
        if let Err(e) = saved {
            self.report(&e);
        }
        if outcome == Outcome::Failed {
            let message = match exit.code {
                None => format!("{} stopped unexpectedly.", command.name),
                Some(code) => match command.exits.iter().find(|(c, _)| *c == code) {
                    Some((_, why)) => why.clone(),
                    None => format!("{} exited with status {code}.", command.name),
                },
            };
            let problem = Problem {
                kind: ProblemKind::Failed,
                message,
            };
            self.emit(Event::LaunchProblem {
                game: id.into(),
                option: option_key(native),
                emulator: String::new(),
                problem,
                report: Some(Report {
                    command: command.line(),
                    output: exit.output,
                }),
            });
        }
        self.remember_one(id);
    }

    /// Close the running game. Asking again while it is closing ends it.
    pub fn stop(&self) {
        let mut state = self.state();
        let Some(active) = &mut state.active else {
            return;
        };
        let force = std::mem::replace(&mut active.running.stopping, true);
        let (handle, running) = (active.handle.clone(), active.running.clone());
        drop(state);
        handle.stop(force);
        if !force {
            self.emit(Event::RunningChanged {
                running: Some(running),
            });
        }
    }

    // ── refreshing ───────────────────────────────────────────────────

    /// Read the library again. The open one stays if that fails. Blocks, so
    /// call it away from the interface.
    pub fn refresh(&self) {
        let mut state = self.state();
        if state.active.is_some() {
            drop(state);
            return self.notice("Close the emulator before refreshing your library");
        }
        if std::mem::replace(&mut state.refreshing, true) {
            return;
        }
        let names = state.library.names.clone();
        drop(state);
        self.emit(Event::RefreshingChanged { refreshing: true });
        let loaded = Library::rescan(&self.source, &names);

        let mut state = self.state();
        state.refreshing = false;
        let text = match loaded {
            Ok(mut library) => {
                library.set_own(state.store.own_games().unwrap_or_default());
                // Games of a drive that came back are not new.
                let away: HashSet<_> = library
                    .consoles
                    .iter()
                    .chain(&state.library.consoles)
                    .filter(|c| !c.problem.is_empty())
                    .map(|c| c.short_name.clone())
                    .collect();
                let count = |l: &Library| {
                    let games = l.games.iter();
                    games.filter(|g| !away.contains(&g.console)).count()
                };
                let added = count(&library).saturating_sub(count(&state.library));
                let missing: Vec<_> = library
                    .consoles
                    .iter()
                    .filter(|c| !c.problem.is_empty())
                    .map(|c| c.name.clone())
                    .collect();
                state.library = library;
                state.error.clear();
                let State {
                    library, catalogue, ..
                } = &mut *state;
                catalogue.reload(library);
                let problem = state.catalogue.error.clone();
                if let Err(e) = state.store.sync() {
                    log::warn!("{e}");
                }
                match added {
                    _ if !problem.is_empty() => problem,
                    _ if !missing.is_empty() => {
                        format!("Could not open the games of {}", missing.join(", "))
                    }
                    0 => "Library refreshed".into(),
                    1 => "1 new game".into(),
                    n => format!("{n} new games"),
                }
            }
            Err(error) => {
                state.error = error.clone();
                error
            }
        };
        drop(state);
        self.tell_required();
        self.tell_ports();
        self.projects.set_games(self.owned_games());
        self.describe();
        self.emit(Event::RefreshingChanged { refreshing: false });
        self.emit(Event::LibraryChanged);
        self.notice(text);
        if self.begun.load(Relaxed) {
            self.remember_all();
            self.complete_library();
        }
    }

    // ── adding games ─────────────────────────────────────────────────

    fn setup(&self) -> MutexGuard<'_, Setup> {
        self.setup.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The file to add to, unless another program keeps the library.
    fn folders(&self) -> Result<&Path, String> {
        match &self.source {
            Source::Config(path) => Ok(path),
            Source::Export { .. } => {
                Err("This library comes from another program. Add games there.".into())
            }
        }
    }

    /// Usual places that have games. Choose one by its row.
    pub fn games_places(&self) -> Vec<GamesPlace> {
        let (folders, places) = setup::places(&self.host).into_iter().unzip();
        self.setup().places = folders;
        places
    }

    pub fn games_place(&self, row: usize) -> Option<PathBuf> {
        self.setup().places.get(row).cloned()
    }

    /// Look for games in a folder. Nothing is changed.
    pub fn find_games(&self, folder: &Path) -> Result<FoundGames, String> {
        let config = self.folders()?;
        std::fs::read_dir(folder).map_err(|e| format!("Cannot read this folder: {e}."))?;
        let search = GameSearch::new(folder);
        let found = search.view(config, &self.host);
        self.setup().search = Some(search);
        Ok(found)
    }

    /// Say which console a row of unsorted games is for.
    pub fn sort_games(&self, row: usize, console: &str) -> Result<FoundGames, String> {
        let config = self.folders()?;
        let mut setup = self.setup();
        let search = setup.search.as_mut().ok_or("Choose a folder first.")?;
        search.choose(row, console)?;
        Ok(search.view(config, &self.host))
    }

    /// Which emulators the games that were found still need.
    pub fn plan_games(&self, skip: &[String]) -> Result<Plan, String> {
        let config = self.folders()?;
        let setup = self.setup();
        let search = setup.search.as_ref().ok_or("Choose a folder first.")?;
        let ids = search.emulators(config, skip);
        drop(setup);
        Ok(self.emulators.plan_for(&ids))
    }

    /// Put the games that were found in the library.
    pub fn add_games(&self, skip: &[String]) -> Result<(), String> {
        let config = self.folders()?;
        {
            let state = self.state();
            if state.active.is_some() {
                return Err("Close your game before adding others.".into());
            }
            if state.refreshing {
                return Err("The library is being refreshed. Try again in a moment.".into());
            }
        }
        let setup = self.setup();
        let search = setup.search.as_ref().ok_or("Choose a folder first.")?;
        search.save(config, skip)?;
        drop(setup);
        self.refresh();
        let error = self.state().error.clone();
        if error.is_empty() { Ok(()) } else { Err(error) }
    }

    /// The games a command-line query names, as ID and file name.
    pub fn matching(&self, query: &str) -> Result<Vec<(String, String)>, String> {
        let state = self.state();
        // Those you added yourself are there without a library.
        if !state.error.is_empty() && state.library.matching(query).is_empty() {
            return Err(state.error.clone());
        }
        let name = |g: &library::Game| {
            g.file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        Ok(state
            .library
            .matching(query)
            .into_iter()
            .map(|g| (g.id.clone(), name(g)))
            .collect())
    }
}

/// The project of a native version, if Rift installed it.
fn port_of(state: &State, native: Option<i64>) -> Option<String> {
    let version = state.store.native_version(native?).ok()??;
    Some(version.port).filter(|p| !p.is_empty())
}

/// What `port_of` says, also for a project that plays none of your games.
fn played_with(state: &State, game: &str, native: Option<i64>) -> Option<String> {
    if projects::number(game).is_some() {
        return Some(game.to_owned());
    }
    port_of(state, native)
}

fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|m| m.modified()).ok()
}

/// Why the original can never start here, whatever is installed.
fn emulation_blocked(game: &library::Game) -> String {
    if !game.blocked.is_empty() || !game.command.is_empty() {
        return game.blocked.clone();
    }
    launch::unsuitable(game).unwrap_or_default()
}

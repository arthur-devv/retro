//! What was found, what of it is installed, and one change at a time to that.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, watch};
use ts_rs::TS;

use super::art::Art;
use super::builds::System;
use super::describe::{self, Making, Maturity};
use super::discover::{self, Run, Tally};
use super::github::{GitHub, Repository, Trouble};
use super::index::Index;
use super::install::{self, Stop};
use super::manifest::{Paths, Role};
use super::matching::{Evidence, Owned, matches, without_doubles};
use super::naming;
use super::opinion::{Count, Kept, Outcome, Review, key, reason, suits};
use super::setup::{self, Installed, Need};
use super::{Project, identify, shared, store, values};
use crate::Quiet;
use crate::appimage::Outside;
use crate::emulators::host::Host;
use crate::emulators::installation::program_runs;
use crate::emulators::jobs::{Progress, cancelled, describe};
use crate::emulators::payload;
use crate::emulators::registry;
use crate::engine::{Event, Sink};
use crate::launch::{Command, Problem};
use crate::network::Network;
use crate::ports::copy::{CopyCheck, Verdict};
use crate::ports::{GITHUB, ports};
use crate::saves::{Backup, Place};
use crate::state_file::{read_limited, write_atomic};
use crate::titles::folded;

/// Above every number GitHub gives.
const GUIDES: u64 = 1 << 52;
/// Rift looks again after a day.
const DAY: i64 = 24 * 60 * 60;
/// GitHub allows 60 plain questions an hour.
const PLAIN: usize = 25;
/// And without an account, these are all that may be asked about at once.
const FEW: usize = 10;
/// How many to count in one question with an account.
const COUNTED: usize = 10;
/// How long to leave counting alone after GitHub did not answer.
const REST: Duration = Duration::from_secs(20 * 60);
/// Between covers nobody is waiting for, to be a polite guest.
const COVER_PAUSE: Duration = Duration::from_millis(600);
/// How often to see if SteamGridDB may be asked again.
const COVER_REST: Duration = Duration::from_secs(20);
/// How often an open list is told of covers found in the background.
const COVER_NEWS: Duration = Duration::from_secs(20);

// ── what the interface sees ──────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Idle,
    Queued,
    Downloading,
    Installing,
    SettingUp,
}

/// What goes on with one project.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectJob {
    pub id: String,
    pub stage: Stage,
    pub text: String,
    /// From 0 to 1.
    pub progress: Option<f64>,
    pub can_cancel: bool,
    /// Why the last change failed, or empty.
    pub error: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Account {
    /// Only a small part can be looked at.
    #[default]
    None,
    /// What the GitHub command-line tool is signed in with.
    Tool,
    Token,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Projects {
    pub total: u32,
    /// How many of your games one of them plays.
    pub games: u32,
    pub installed: u32,
    pub updates: u32,
    pub searching: bool,
    pub search_text: String,
    pub search_progress: f64,
    pub error: String,
    /// Seconds since 1970, or 0.
    #[ts(type = "number")]
    pub searched: i64,
    pub account: Account,
    /// The command-line tool is there to sign in with.
    pub tool: bool,
    pub jobs: Vec<ProjectJob>,
    /// Goes up when a list or a page has to be read again.
    pub revision: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// The ones that play a game of yours.
    #[default]
    Library,
    Installed,
    /// Installed, with nothing left to set up.
    Playable,
    All,
}

/// What Rift can do about installing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Offer {
    /// Rift can install it.
    Installable,
    /// And it says how it is set up, so Rift does that too.
    Guided,
    /// Only its own page helps.
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProjectSort {
    #[default]
    Popular,
    Updated,
    Title,
    /// What you can play or have the game for comes first.
    Mine,
}

/// How far a project is from being played by you.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Standing {
    /// It is there, but you have no game it plays.
    Discovered,
    /// You have its game, but it asks for another version.
    OtherCopy,
    /// You have its game.
    Compatible,
    /// It is installed, and has to be set up.
    Installed,
    Playable,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectQuery {
    pub scope: Scope,
    pub text: String,
    /// Only the ones with a build for it.
    pub system: Option<System>,
    pub making: Option<Making>,
    pub maturity: Option<Maturity>,
    pub offer: Option<Offer>,
    /// Empty for every console.
    pub console: String,
    /// The projects of one game, likeliest first. Nothing else counts then.
    pub game: String,
    pub sort: ProjectSort,
    /// How many to show, or 0 for all.
    pub limit: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGame {
    pub id: String,
    pub title: String,
    pub evidence: Evidence,
    /// Why this is the one to try among the projects of this game, or empty.
    pub recommended: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRow {
    pub id: String,
    pub title: String,
    pub owner: String,
    /// Its name on GitHub, in small letters. Reviews are kept by it.
    pub repository: String,
    pub about: String,
    /// What the game itself is called, or empty.
    pub plays: String,
    /// Their names.
    pub consoles: Vec<String>,
    pub making: Making,
    pub maturity: Maturity,
    pub standing: Standing,
    /// 0 when it is not known.
    pub stars: u32,
    /// Of all its releases, or null when they were not counted yet.
    #[ts(type = "number | null")]
    pub downloads: Option<u64>,
    /// There were more than that.
    pub more_downloads: bool,
    /// Yours.
    pub review: Option<Review>,
    pub version: String,
    /// When that came out, as a date and time.
    pub published: String,
    /// Which cover there is when you do not have the game: empty for none, and
    /// "wanted" when it may be found.
    pub art: String,
    pub linux: bool,
    pub windows: bool,
    /// It has a setup file that Rift reads.
    pub described: bool,
    /// Why it cannot be installed, or empty.
    pub refusal: String,
    pub installed: bool,
    pub update: bool,
    pub test: bool,
    /// Rift's own guide for it, to install it with instead, or empty.
    pub port: String,
    pub games: Vec<ProjectGame>,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct ProjectConsole {
    pub id: String,
    pub name: String,
    pub count: u32,
}

/// How many there would be in each scope, with everything else as it is.
#[derive(Debug, Clone, Default, Serialize, TS)]
pub struct ScopeCounts {
    pub all: u32,
    pub library: u32,
    pub installed: u32,
    pub playable: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct ProjectList {
    pub total: u32,
    pub items: Vec<ProjectRow>,
    pub counts: ScopeCounts,
    pub consoles: Vec<ProjectConsole>,
}

/// What Rift's own guides say about a project, by the ID of the guide.
#[derive(Debug, Clone, Default)]
pub struct Guided {
    pub installed: bool,
    pub update: bool,
    pub version: String,
    /// The games of yours it plays.
    pub games: Vec<String>,
}
pub type Guides = HashMap<String, Guided>;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BuildView {
    pub system: System,
    pub file: String,
    #[ts(type = "number")]
    pub size: u64,
    /// Why Rift will not install it, or empty.
    pub refusal: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InputView {
    pub id: String,
    pub label: String,
    pub help: String,
    pub role: Role,
    pub required: bool,
    pub folder: bool,
    pub file: bool,
    pub extensions: Vec<String>,
    /// Your file, or empty.
    pub path: String,
    pub check: Option<CopyCheck>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OptionView {
    pub id: String,
    pub label: String,
    pub note: String,
    pub on: bool,
    pub required: bool,
    pub licence: String,
    pub licence_url: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SliderView {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BindingView {
    pub key: String,
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SettingView {
    pub id: String,
    pub label: String,
    pub help: String,
    pub group: String,
    pub advanced: bool,
    pub enabled: bool,
    pub choices: Vec<String>,
    pub slider: Option<SliderView>,
    pub bindings: Vec<BindingView>,
    /// The choice or the number it has now, or what else is in the file.
    pub value: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ActionView {
    pub id: String,
    pub label: String,
    pub help: String,
    pub clears: bool,
}

/// One of the games in a release.
#[derive(Debug, Clone, Serialize, TS)]
pub struct EditionView {
    pub id: String,
    pub name: String,
    pub console: String,
}

/// Everything about one project, for a game of yours if there is one.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDetails {
    pub row: ProjectRow,
    pub game: String,
    /// The game it is in the library as, when it plays none of yours.
    pub shelf: String,
    pub website: String,
    pub licence: String,
    pub stars: u32,
    pub archived: bool,
    pub version: String,
    pub published: String,
    pub builds: Vec<BuildView>,
    /// What it will ask for, or asks for once it is installed.
    pub inputs: Vec<InputView>,
    pub notes: String,
    pub installed_version: String,
    pub system: Option<System>,
    pub editions: Vec<EditionView>,
    pub edition: String,
    /// It has to be set up before it can be played.
    pub needs_setup: bool,
    /// What is missing before that can start, or empty.
    pub missing: String,
    pub prepares: bool,
    pub options: Vec<OptionView>,
    pub settings: Vec<SettingView>,
    pub actions: Vec<ActionView>,
    pub folder: String,
    /// How the game starts with it, or empty when it is not linked.
    pub option: String,
    pub saves: u32,
    /// Newest first.
    pub backups: Vec<Backup>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum ProjectChange {
    Input { id: String, path: Option<String> },
    Option { id: String, on: bool },
    Setting { id: String, value: String },
    Binding { key: String, value: String },
}

// ── state ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub enum Work {
    Install { system: System, game: String },
    Update,
    Uninstall,
    SetUp { game: String, edition: String },
}

struct Change {
    id: u64,
    work: Work,
}

struct Active {
    id: u64,
    cancellable: bool,
    cancel: watch::Sender<bool>,
}

#[derive(Default)]
struct Job {
    stage: Option<Stage>,
    text: String,
    progress: Option<f64>,
    error: String,
    /// What the project said about your files.
    refused: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    searched: i64,
    /// When Rift's own catalogue was fetched, in seconds since 1970.
    fetched: i64,
    /// Up to which change in the database it is known, or 0 without one.
    revision: u64,
    account: Account,
    token: String,
}

/// Only single-file copies can be reused by metadata. A sheet, playlist or
/// folder can change without its own timestamp changing.
type Stamp = (u64, std::time::SystemTime);

fn stamp(game: &Owned) -> Option<Stamp> {
    if matches!(
        crate::artwork::suffix(&game.file).as_str(),
        "cue" | "gdi" | "m3u"
    ) {
        return None;
    }
    let file = game.file.metadata().ok()?;
    if !file.is_file() {
        return None;
    }
    Some((file.len(), file.modified().ok()?))
}

struct State {
    projects: Arc<Vec<Project>>,
    places: HashMap<u64, usize>,
    games: Arc<Vec<Owned>>,
    stamps: Arc<Vec<Option<Stamp>>>,
    scan: u64,
    matched: Arc<HashMap<String, Vec<(usize, Evidence)>>>,
    installed: BTreeMap<u64, Installed>,
    jobs: HashMap<u64, Job>,
    queue: VecDeque<Change>,
    active: Option<Active>,
    known: Known,
    counts: Kept<Count>,
    counting: HashSet<u64>,
    resting: Option<std::time::Instant>,
    reviews: Kept<Review>,
    searching: Option<Tally>,
    stop_search: Option<watch::Sender<bool>>,
    error: String,
    revision: u32,
    closing: bool,
}

/// What has to happen around a change. None is called with a lock held.
pub trait Around: Send + Sync {
    /// Before an update or a removal touches anything. An error stops it.
    fn before(&self, installed: &Installed, removing: bool) -> Result<(), String>;
    /// A game of yours can now be played with it.
    fn link(&self, installed: &Installed, game: &str) -> Result<(), String>;
    fn unlink(&self, installed: &Installed) -> Result<(), String>;
}

pub struct Manager {
    host: Host,
    network: Arc<dyn Network>,
    art: Art,
    sink: Sink,
    around: Box<dyn Around>,
    state: Mutex<State>,
    settled: Condvar,
    /// The list changed, so covers may be missing.
    covers: Arc<Notify>,
    /// Held while Rift's own catalogue is fetched.
    fetching: tokio::sync::Mutex<()>,
    /// Held while the index is read.
    reading: Mutex<()>,
}

fn number(id: &str) -> u64 {
    id.parse().unwrap_or(0)
}

impl Stage {
    fn text(self) -> &'static str {
        match self {
            Self::Idle => "",
            Self::Queued => "Waiting",
            Self::Downloading => "Downloading",
            Self::Installing => "Installing",
            Self::SettingUp => "Setting up",
        }
    }
}

impl State {
    fn project(&self, id: u64) -> Option<&Project> {
        self.projects.get(*self.places.get(&id)?)
    }

    fn update_of(&self, id: u64) -> Option<&Project> {
        let installed = self.installed.get(&id)?;
        let project = self.project(id)?;
        let newer = project.published > installed.setup.published;
        (newer && project.refusal(installed.setup.system).is_none()).then_some(project)
    }

    fn busy(&self, id: u64) -> bool {
        self.jobs.get(&id).is_some_and(|j| j.stage.is_some())
    }

    /// The projects for each game, with the ones a guide knows better.
    fn plays(&self, guides: &Guides, selected: &str) -> HashMap<String, Vec<(usize, Evidence)>> {
        let mut all = if selected.is_empty() {
            (*self.matched).clone()
        } else {
            self.matched
                .get_key_value(selected)
                .map(|(k, v)| (k.clone(), v.clone()))
                .into_iter()
                .collect()
        };
        for (index, project) in self.projects.iter().enumerate() {
            let guided = guides.get(project.port).into_iter();
            for game in guided.flat_map(|g| &g.games) {
                if !selected.is_empty() && game != selected {
                    continue;
                }
                let own = all.entry(game.clone()).or_default();
                if !own.iter().any(|(i, _)| *i == index) {
                    own.insert(0, (index, Evidence::Title));
                }
            }
        }
        for own in all.values_mut() {
            own.sort_by_cached_key(|(index, evidence)| {
                let project = &self.projects[*index];
                let review = self.reviews.of(project);
                std::cmp::Reverse((
                    super::opinion::eligible(project, *evidence, review),
                    *evidence != Evidence::OtherCopy,
                    project.maturity == Maturity::Released,
                    suits(project, *evidence, review),
                ))
            });
        }
        all
    }

    /// The same, turned round.
    fn games_of(
        &self,
        plays: &HashMap<String, Vec<(usize, Evidence)>>,
    ) -> HashMap<usize, Vec<ProjectGame>> {
        let mut all = HashMap::<usize, Vec<ProjectGame>>::new();
        for game in self.games.iter() {
            let Some(own) = plays.get(&game.id) else {
                continue;
            };
            for (place, (index, evidence)) in own.iter().enumerate() {
                // Emulation is also a choice when only one native project exists.
                let first = place == 0;
                let recommended = first.then(|| {
                    let project = &self.projects[*index];
                    let review = self.reviews.of(project);
                    reason(project, *evidence, review)
                });
                all.entry(*index).or_default().push(ProjectGame {
                    id: game.id.clone(),
                    title: game.title.clone(),
                    evidence: *evidence,
                    recommended: recommended.flatten().unwrap_or_default(),
                });
            }
        }
        // The surest one speaks for it.
        for games in all.values_mut() {
            games.sort_by_key(|g| std::cmp::Reverse(g.evidence));
        }
        all
    }

    fn standing(
        &self,
        project: &Project,
        games: &[ProjectGame],
        guides: &Guides,
        host: &Host,
    ) -> Standing {
        if guides.get(project.port).is_some_and(|g| g.installed) {
            return Standing::Playable;
        }
        if let Some(one) = self.installed.get(&project.repository.id) {
            let game = games.first();
            let owned = game.and_then(|g| self.games.iter().find(|o| o.id == g.id));
            return if (!one.windows() || one.runner(host).is_some())
                && one.needs(&edition_of(one, owned), host).is_empty()
            {
                Standing::Playable
            } else {
                Standing::Installed
            };
        }
        match games.first().map(|g| g.evidence) {
            None => Standing::Discovered,
            Some(Evidence::OtherCopy) => Standing::OtherCopy,
            Some(_) => Standing::Compatible,
        }
    }

    fn row(
        &self,
        project: &Project,
        games: Vec<ProjectGame>,
        standing: Standing,
        guides: &Guides,
        art: String,
    ) -> ProjectRow {
        let id = project.repository.id;
        let guided = guides.get(project.port);
        let refusal = [System::Linux, System::Windows].map(|s| project.refusal(s));
        // A guide knows titles only as they are compared.
        // What is only the project's own name again says nothing new.
        let own = describe::bare(&project.title);
        let named = |n: &&String| !n.starts_with(char::is_lowercase) && own.as_ref() != Some(*n);
        ProjectRow {
            id: project.id(),
            title: project.title.clone(),
            owner: project
                .repository
                .name
                .split('/')
                .next()
                .unwrap_or_default()
                .into(),
            repository: key(&project.repository.name),
            about: project.repository.about.clone(),
            plays: project
                .names
                .iter()
                .find(named)
                .cloned()
                .unwrap_or_default(),
            consoles: project
                .reader
                .consoles()
                .iter()
                .map(|c| console_name(c).to_owned())
                .collect(),
            making: project.making,
            maturity: project.maturity,
            standing,
            stars: project.repository.stars,
            downloads: self.counts.of(project).map(|c| c.downloads),
            more_downloads: self.counts.of(project).is_some_and(|c| c.more),
            review: self.reviews.of(project).cloned(),
            version: if project.version.is_empty() {
                guided.map(|g| g.version.clone()).unwrap_or_default()
            } else {
                project.version.clone()
            },
            published: project.published.clone(),
            art,
            linux: project.on(System::Linux),
            windows: project.on(System::Windows),
            described: project.manifest.is_some(),
            refusal: match refusal {
                _ if !project.port.is_empty() => String::new(),
                [Some(linux), Some(windows)] => {
                    let better = if !cfg!(windows) && project.linux.is_some() {
                        linux
                    } else {
                        windows
                    };
                    better.into()
                }
                _ => String::new(),
            },
            installed: self.installed.contains_key(&id) || guided.is_some_and(|g| g.installed),
            update: self.update_of(id).is_some() || guided.is_some_and(|g| g.update),
            test: project.test,
            port: project.port.into(),
            games,
        }
    }
}

impl Manager {
    pub fn new(
        host: &Host,
        network: Arc<dyn Network>,
        art: Art,
        sink: Sink,
        around: Box<dyn Around>,
    ) -> Arc<Self> {
        let known = read_limited(&store(host).join("account.json"), 64 * 1024);
        let known = known.ok().and_then(|b| serde_json::from_slice(&b).ok());
        Arc::new(Self {
            state: Mutex::new(State {
                projects: Arc::default(),
                places: HashMap::new(),
                games: Arc::default(),
                stamps: Arc::default(),
                scan: 0,
                matched: Arc::default(),
                installed: setup::installed(host),
                jobs: HashMap::new(),
                queue: VecDeque::new(),
                active: None,
                known: known.unwrap_or_default(),
                counts: Kept::open(store(host).join("downloads.json")),
                counting: HashSet::new(),
                resting: None,
                reviews: Kept::open(store(host).join("reviews.json")),
                searching: None,
                stop_search: None,
                error: String::new(),
                revision: 0,
                closing: false,
            }),
            host: host.clone(),
            network,
            art,
            sink,
            around,
            settled: Condvar::new(),
            covers: Arc::default(),
            fetching: tokio::sync::Mutex::default(),
            reading: Mutex::default(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn notice(&self, text: impl Into<String>) {
        (self.sink)(Event::Notice { text: text.into() });
    }

    fn changed(&self) {
        let projects = self.view();
        (self.sink)(Event::ProjectsChanged { projects });
    }

    fn changed_much(&self) {
        self.state().revision += 1;
        self.changed();
    }

    fn index(&self) -> Result<Index, String> {
        Index::open(&store(&self.host).join("index.db"))
            .map_err(|e| format!("Could not open what was found before: {e}"))
    }

    pub fn view(&self) -> Projects {
        let state = self.state();
        let installed = state.installed.keys();
        let tally = state.searching.clone().unwrap_or_default();
        Projects {
            total: state.projects.len() as u32,
            games: state.matched.len() as u32,
            installed: state.installed.len() as u32,
            updates: installed
                .filter(|id| state.update_of(**id).is_some())
                .count() as u32,
            searching: state.searching.is_some(),
            search_text: format!(
                "{} projects found  ·  {} looked at",
                tally.found, tally.looked_at
            ),
            search_progress: tally.done as f64 / tally.searches.max(1) as f64,
            error: state.error.clone(),
            searched: state.known.searched.max(state.known.fetched),
            account: state.known.account,
            tool: self.host.find("gh").is_some(),
            jobs: state
                .jobs
                .iter()
                .filter(|(_, j)| j.stage.is_some() || !j.error.is_empty())
                .map(|(id, job)| {
                    let stage = job.stage.unwrap_or(Stage::Idle);
                    let active = state.active.as_ref().filter(|a| a.id == *id);
                    ProjectJob {
                        id: id.to_string(),
                        stage,
                        text: if job.text.is_empty() {
                            stage.text().into()
                        } else {
                            job.text.clone()
                        },
                        progress: job.progress,
                        can_cancel: stage == Stage::Queued || active.is_some_and(|a| a.cancellable),
                        error: job.error.clone(),
                    }
                })
                .collect(),
            revision: state.revision,
        }
    }

    // ── what was found ───────────────────────────────────────────────

    /// Clean up after an interrupted change, read what was found before, and
    /// look again when that is due. Call it once, inside a runtime.
    pub fn begin(self: &Arc<Self>) {
        self.start_discovery(None, false);
    }

    /// With `daily`, Rift's own catalogue is fetched once a day, and what
    /// changed in it every hour.
    pub(crate) fn begin_with(self: &Arc<Self>, games: Vec<Owned>, daily: bool) {
        self.start_discovery(Some(games), daily);
    }

    fn start_discovery(self: &Arc<Self>, games: Option<Vec<Owned>>, daily: bool) {
        let folder = store(&self.host);
        if folder.is_dir()
            && let Ok(_lock) = payload::lock(&folder)
        {
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                if let Some(slug) = entry.file_name().to_str() {
                    payload::recover(&folder, slug);
                }
            }
        }
        let filling = Self::fill_covers(Arc::downgrade(self), self.covers.clone());
        tokio::spawn(filling);
        let this = self.clone();
        let read = tokio::task::spawn_blocking(move || this.read_index());
        let scan = games.map(|games| {
            let this = self.clone();
            // Reserve the generation before dispatch so a slow startup task
            // cannot overwrite a manual refresh that started later.
            let scan = self.next_scan();
            tokio::task::spawn_blocking(move || this.scan_games(scan, games))
        });
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            // A signed-out search consults the library before requesting
            // releases. Do not race the initial header scan.
            let _ = read.await;
            if let Some(scan) = scan {
                let _ = scan.await;
            }
            loop {
                {
                    let Some(this) = weak.upgrade() else {
                        return;
                    };
                    let (closing, last) = {
                        let state = this.state();
                        (state.closing, state.known.searched)
                    };
                    if closing {
                        return;
                    }
                    if daily {
                        this.update_catalogue().await;
                    }
                    if last > 0 && (Utc::now().timestamp() - last).abs() >= DAY {
                        this.search();
                    }
                }
                tokio::time::sleep(Duration::from_secs(3600)).await;
            }
        });
    }

    /// Fetch Rift's own catalogue when a day has passed. Without it there is
    /// what was known before, so a failure is only written down.
    async fn update_catalogue(self: &Arc<Self>) {
        match self.take_catalogue(DAY).await {
            Ok(true) => {
                let this = self.clone();
                let _ = tokio::task::spawn_blocking(move || this.read_index()).await;
            }
            Ok(false) => {}
            Err(why) => log::warn!("{why}"),
        }
    }

    /// Says whether a new one was taken in. `age` is how many seconds old the
    /// present one may be.
    async fn take_catalogue(&self, age: i64) -> Result<bool, String> {
        let _turn = self.fetching.lock().await;
        let old = (Utc::now().timestamp() - self.state().known.fetched).abs();
        // Once a day the whole file, which also has what was found while the
        // service was away.
        if self.state().known.revision > 0 && old < DAY {
            match self.take_changes().await {
                Ok(some) => return Ok(some),
                Err(why) => log::warn!("{why}"),
            }
        }
        if old < age {
            return Ok(false);
        }
        let catalogue = shared::fetch(&*self.network).await?;
        let revision = catalogue.revision;
        let mut index = self.index()?;
        let merged =
            tokio::task::spawn_blocking(move || shared::merge(&mut index, &catalogue.projects));
        merged.await.map_err(|e| e.to_string())??;
        {
            let known = &mut self.state().known;
            known.fetched = Utc::now().timestamp();
            known.revision = revision;
        }
        self.save_known()?;
        // The file is some hours old.
        if revision > 0
            && let Err(why) = self.take_changes().await
        {
            log::warn!("{why}");
        }
        Ok(true)
    }

    /// Ask for what changed since the last time, a page at a time. Each page
    /// that was taken in is not asked for again.
    async fn take_changes(&self) -> Result<bool, String> {
        let Some(project) = crate::account::Project::current() else {
            return Ok(false);
        };
        let mut some = false;
        loop {
            let (revision, keep) = {
                let state = self.state();
                let keep: HashSet<u64> = state.installed.keys().copied().collect();
                (state.known.revision, keep)
            };
            let changes = shared::changes(&*self.network, &project, revision).await?;
            if changes.revision <= revision {
                return Ok(some);
            }
            let (next, more) = (changes.revision, changes.more);
            let mut index = self.index()?;
            let taken = tokio::task::spawn_blocking(move || {
                shared::merge(&mut index, &changes.projects)?;
                shared::drop_gone(&mut index, &changes.gone, &keep)
            });
            taken.await.map_err(|e| e.to_string())??;
            self.state().known.revision = next;
            self.save_known()?;
            some = true;
            if !more {
                return Ok(true);
            }
        }
    }

    /// Blocks while it reads and compares everything.
    fn read_index(&self) {
        // One after another, so that the last one has everything.
        let _turn = self.reading.lock().unwrap_or_else(|e| e.into_inner());
        if !store(&self.host).join("index.db").exists() {
            self.adopt(vec![]);
            return self.changed_much();
        }
        match self
            .index()
            .and_then(|i| i.accepted().map_err(|e| e.to_string()))
        {
            Ok(found) => self.adopt(found),
            Err(why) => self.state().error = why,
        }
        self.changed_much();
    }

    fn adopt(&self, found: Vec<Repository>) {
        let projects = found.into_iter().map(Project::new).collect();
        let mut projects = without_doubles(projects);
        // Rift's own guides are there whatever a search came across.
        for (number, port) in (GUIDES..).zip(ports()) {
            let there = projects.iter().any(|p| p.port == port.id);
            if port.guide.is_some() && !there {
                projects.push(Project::of_guide(port, number));
            }
        }
        naming::settle(&mut projects);
        let projects = Arc::new(projects);
        let places = projects
            .iter()
            .enumerate()
            .map(|(i, p)| (p.repository.id, i))
            .collect();
        loop {
            let games = self.state().games.clone();
            let matched = matches(&projects, &games);
            let mut state = self.state();
            if !Arc::ptr_eq(&state.games, &games) {
                continue;
            }
            state.places = places;
            state.projects = projects;
            state.matched = Arc::new(matched);
            break;
        }
        self.covers.notify_one();
        self.locate();
    }

    fn locate(&self) {
        let installed = setup::installed(&self.host);
        self.state().installed = installed;
    }

    /// Say what is in the library. Blocks while it reads the IDs in there.
    pub fn set_games(&self, games: Vec<Owned>) {
        self.scan_games(self.next_scan(), games);
    }

    fn next_scan(&self) -> u64 {
        let mut state = self.state();
        state.scan += 1;
        state.scan
    }

    fn scan_games(&self, scan: u64, mut games: Vec<Owned>) {
        let (old, stamps, mut projects, previous) = {
            let state = self.state();
            if state.scan != scan {
                return;
            }
            (
                state.games.clone(),
                state.stamps.clone(),
                state.projects.clone(),
                state.matched.clone(),
            )
        };
        let before: HashMap<_, _> = old
            .iter()
            .zip(stamps.iter())
            .map(|(g, s)| (&g.id, (g, s)))
            .collect();
        let mut next = Vec::with_capacity(games.len());
        let mut changed = Vec::new();
        let mut matched = HashMap::new();
        for game in &mut games {
            let current = stamp(game);
            next.push(current);
            if let Some(&(prior, saved)) = before.get(&game.id)
                && current.is_some()
                && current == *saved
                && game.file == prior.file
            {
                game.ids.clone_from(&prior.ids);
                if game.title == prior.title && game.console == prior.console {
                    if let Some(hits) = previous.get(&game.id) {
                        matched.insert(game.id.clone(), hits.clone());
                    }
                    continue;
                }
            } else {
                game.ids = if current.is_some() {
                    identify::of_file(&game.file).unwrap_or_default()
                } else {
                    identify::ids(&game.file)
                };
            }
            changed.push(&*game);
        }
        matched.extend(super::matching::compare_games(
            &projects,
            changed.into_iter(),
        ));
        loop {
            let mut state = self.state();
            if state.scan != scan {
                return;
            }
            if Arc::ptr_eq(&state.projects, &projects) {
                state.matched = Arc::new(matched);
                state.stamps = Arc::new(next);
                state.games = Arc::new(games);
                break;
            }
            // A new catalogue invalidates every project index. Never compare
            // under the mutex used by the interface.
            projects = state.projects.clone();
            drop(state);
            matched = matches(&projects, &games);
        }
        self.changed_much();
    }

    // ── looking for more ─────────────────────────────────────────────

    async fn token(&self) -> Result<String, String> {
        let known = self.state().known.clone();
        match known.account {
            Account::None => Ok(String::new()),
            Account::Token => Ok(known.token),
            Account::Tool => {
                let gh = self.host.find("gh").ok_or("The GitHub tool is gone.")?;
                let mut command = tokio::process::Command::new(gh);
                let output = command
                    .outside()
                    .args(["auth", "token", "--hostname", "github.com"]);
                let output = output.stdin(std::process::Stdio::null()).quiet().output();
                let output = output.await;
                let output = output.map_err(|e| e.to_string())?;
                let token = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                if !output.status.success() || token.is_empty() {
                    return Err("Sign in to the GitHub tool first, with: gh auth login".into());
                }
                Ok(token)
            }
        }
    }

    fn save_known(&self) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(&self.state().known).map_err(|e| e.to_string())?;
        let folder = store(&self.host);
        std::fs::create_dir_all(&folder)
            .and_then(|()| write_atomic(&folder.join("account.json"), &text, 0o600))
            .map_err(|e| format!("Could not write to {}: {e}", folder.display()))
    }

    /// Choose what to ask GitHub with. The token stays in a file only you can
    /// read, and is sent nowhere but api.github.com.
    pub fn sign_in(self: &Arc<Self>, account: Account, token: &str) -> Result<(), String> {
        let token = token.trim();
        let sound = token.len() >= 20
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if account == Account::Token && !sound {
            return Err("This does not look like a GitHub token.".into());
        }
        {
            let known = &mut self.state().known;
            known.account = account;
            known.token = if account == Account::Token {
                token.into()
            } else {
                String::new()
            };
        }
        self.save_known()?;
        self.changed();
        if account != Account::None {
            self.search();
        }
        Ok(())
    }

    /// Look for projects everywhere, in the background.
    pub fn search(self: &Arc<Self>) {
        self.spawn_search(None);
    }

    /// Look for projects of one game.
    pub fn search_title(self: &Arc<Self>, title: &str) {
        self.spawn_search(Some(title.to_owned()));
    }

    fn spawn_search(self: &Arc<Self>, title: Option<String>) {
        let (stop, mut stopped) = watch::channel(false);
        {
            let mut state = self.state();
            if state.searching.is_some() || state.closing {
                return;
            }
            state.searching = Some(Tally::default());
            state.stop_search = Some(stop);
            state.error.clear();
        }
        self.changed();
        let this = self.clone();
        tokio::spawn(async move {
            let outcome = tokio::select! {
                _ = stopped.changed() => Ok(false),
                outcome = this.look(title.as_deref()) => outcome,
            };
            let again = this.clone();
            // Also what was found before it stopped.
            let read = tokio::task::spawn_blocking(move || again.read_index());
            let _ = read.await;
            {
                let mut state = this.state();
                state.searching = None;
                state.stop_search = None;
                state.error = outcome.as_ref().err().cloned().unwrap_or_default();
                if outcome == Ok(true) && title.is_none() {
                    state.known.searched = Utc::now().timestamp();
                }
            }
            if let Err(why) = this.save_known() {
                log::warn!("{why}");
            }
            if title.is_some() {
                this.notice(match outcome {
                    Ok(true) => "Finished looking on GitHub".into(),
                    Ok(false) => "Search cancelled".into(),
                    Err(why) => why,
                });
            }
            this.settled.notify_all();
            this.changed_much();
        });
    }

    async fn look(self: &Arc<Self>, title: Option<&str>) -> Result<bool, String> {
        let github = GitHub::new(self.network.clone(), self.token().await?);
        // Asked for again it is at most an hour old. GitHub is asked for the
        // rest, or for everything when the catalogue cannot be had.
        let fetched = match title {
            Some(_) => Ok(false),
            None => self.take_catalogue(3600).await,
        };
        if let Err(why) = &fetched {
            log::warn!("{why}");
        }
        let mut index = self.index()?;
        let said = |t: Trouble| t.text();
        if title.is_none() {
            let path = self.host.config_home.join("rift/projects.json");
            if path.is_file() {
                let listed = read_limited(&path, 1024 * 1024)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| discover::catalogue(&bytes));
                match listed {
                    Ok(names) => discover::listed(&github, &mut index, &names)
                        .await
                        .map_err(said)?,
                    Err(why) => self.notice(format!("Skipping projects.json. {why}")),
                }
            }
        }
        let cache =
            title.map(|t| format!("title:{}:{}", github.signed_in(), t.trim().to_lowercase()));
        let now = Utc::now().timestamp();
        if let Some(key) = &cache
            && index
                .searched(key)
                .map_err(|e| e.to_string())?
                .is_some_and(|t| (0..900).contains(&(now - t)))
        {
            return Ok(true);
        }
        if !github.signed_in() {
            let (games, installed) = {
                let state = self.state();
                let installed = state.installed.keys();
                let known = installed.filter_map(|id| state.project(*id));
                let known: Vec<_> = known.map(|p| p.repository.clone()).collect();
                (state.games.clone(), known)
            };
            let plays = |repository: &Repository| {
                let project = Project::new(repository.clone());
                games.iter().any(|g| project.reader.plays(g).is_some())
            };
            if title.is_none() {
                discover::refresh(&github, &mut index, installed)
                    .await
                    .map_err(said)?;
                if fetched.is_ok() {
                    return Ok(true);
                }
            }
            let found = discover::plainly(&github, &mut index, title, PLAIN, &plays);
            found.await.map_err(said)?;
            if let Some(key) = cache {
                index.set_searched(&key, now).map_err(|e| e.to_string())?;
            }
            return Ok(true);
        }
        let this = self.clone();
        let mut last = std::time::Instant::now();
        let mut report = move |tally: &Tally| {
            let mut state = this.state();
            state.searching = Some(tally.clone());
            let go_on = !state.closing;
            drop(state);
            if last.elapsed() > Duration::from_millis(500) {
                last = std::time::Instant::now();
                this.changed();
            }
            go_on
        };
        let mut run = Run::new(&github, &mut index, &mut report).map_err(said)?;
        match title {
            Some(title) => {
                run.title(title).await.map_err(said)?;
                if let Some(key) = cache {
                    index.set_searched(&key, now).map_err(|e| e.to_string())?;
                }
                Ok(true)
            }
            None => run.everywhere().await,
        }
        .map_err(said)
    }

    // ── opinions ─────────────────────────────────────────────────────

    /// Keep what you think of a project. No verdict forgets it.
    pub fn review(&self, id: &str, verdict: Option<Outcome>, note: &str) -> Result<(), String> {
        let review = verdict.map(|verdict| Review {
            verdict,
            note: note.trim().chars().take(2000).collect(),
        });
        let mut state = self.state();
        let installed = |id| Some(state.installed.get(&id)?.setup.name.clone());
        let id = number(id);
        let name = state.project(id).map(|p| p.repository.name.clone());
        let name = name.or_else(|| installed(id)).ok_or("It is gone.")?;
        state.reviews.set(vec![(key(&name), review)])?;
        drop(state);
        self.changed_much();
        Ok(())
    }

    /// Ask how often these were downloaded, unless that is known since
    /// today. Without an account only a few are asked about.
    pub async fn count_downloads(&self, ids: &[String]) {
        let wanted: Vec<(u64, String)> = {
            let mut state = self.state();
            let rests = state.resting.is_some_and(|since| since.elapsed() < REST);
            if rests || state.closing {
                return;
            }
            let wanted = ids.iter().map(|id| number(id)).filter_map(|id| {
                let fresh = state.counts.of(state.project(id)?);
                let fresh = fresh.is_some_and(|c| !c.is_old());
                let name = state.project(id)?.repository.name.clone();
                (!fresh && !state.counting.contains(&id)).then_some((id, name))
            });
            let mut wanted: Vec<_> = wanted.collect();
            if state.known.account == Account::None && ids.len() > FEW {
                wanted.clear();
            }
            state.counting.extend(wanted.iter().map(|(id, _)| *id));
            wanted
        };
        if wanted.is_empty() {
            return;
        }
        let failed = match self.token().await {
            Ok(token) => {
                let github = GitHub::new(self.network.clone(), token);
                self.count(&github, &wanted).await
            }
            Err(_) => true,
        };
        let mut state = self.state();
        if failed {
            state.resting = Some(std::time::Instant::now());
        }
        for (id, _) in &wanted {
            state.counting.remove(id);
        }
    }

    /// True when GitHub had enough.
    async fn count(&self, github: &GitHub, wanted: &[(u64, String)]) -> bool {
        let at_once = if github.signed_in() { COUNTED } else { 1 };
        for some in wanted.chunks(at_once) {
            let names: Vec<String> = some.iter().map(|(_, name)| name.clone()).collect();
            // It would wait for its turn, but nobody waits for a number.
            let asked = tokio::time::timeout(Duration::from_secs(40), github.downloads(&names));
            let found = match asked.await {
                Ok(Ok(found)) => found,
                // One that moved elsewhere says nothing about the others.
                Ok(Err(Trouble::Other(why))) if why.contains("(301)") => continue,
                _ => return true,
            };
            let at = Utc::now().timestamp();
            let changes = found.into_iter().map(|(name, downloads, more)| {
                let count = Count {
                    downloads,
                    more,
                    at,
                };
                (key(&name), Some(count))
            });
            if let Err(why) = self.state().counts.set(changes.collect()) {
                log::warn!("{why}");
            }
            self.changed_much();
        }
        false
    }

    pub fn stop_search(&self) {
        if let Some(stop) = &self.state().stop_search {
            let _ = stop.send(true);
        }
    }

    // ── lists ────────────────────────────────────────────────────────

    pub fn query(&self, query: &ProjectQuery, guides: &Guides) -> ProjectList {
        let state = self.state();
        let plays = state.plays(guides, &query.game);
        let mut games = state.games_of(&plays);
        let visible = |project: &Project| {
            project.maturity != Maturity::Archived
                || query.maturity == Some(Maturity::Archived)
                || state.installed.contains_key(&project.repository.id)
                || guides.get(project.port).is_some_and(|g| g.installed)
        };
        let mut list = ProjectList {
            total: 0,
            items: vec![],
            counts: ScopeCounts::default(),
            consoles: vec![],
        };
        let standing = |i: usize| {
            let own = games.get(&i).map_or(&[][..], |g| g);
            state.standing(&state.projects[i], own, guides, &self.host)
        };
        let mut found: Vec<(usize, Standing)>;
        // Installed ones stay, whatever became of their repository.
        let mut gone: Vec<Project> = vec![];
        if query.game.is_empty() {
            let words: Vec<String> = folded(&query.text).split(' ').map(Into::into).collect();
            let gone_ones = state.installed.iter();
            gone = gone_ones
                .filter(|(id, _)| state.project(**id).is_none())
                .map(|(_, installed)| lost(installed))
                .filter(|p| query.fits(p, &words) && query.console.is_empty())
                .collect();
            let mut consoles = BTreeMap::<&str, u32>::new();
            found = vec![];
            for (i, project) in state.projects.iter().enumerate() {
                if !visible(project) || !query.fits(project, &words) {
                    continue;
                }
                let standing = standing(i);
                let on = project.reader.consoles();
                let owned = games.contains_key(&i);
                let within = query.scope.has(standing, owned);
                if within {
                    for console in on {
                        *consoles.entry(console).or_default() += 1;
                    }
                }
                if query.console.is_empty() || on.contains(&*query.console) {
                    let counts = &mut list.counts;
                    counts.all += 1;
                    counts.library += u32::from(owned);
                    counts.installed += u32::from(Scope::Installed.has(standing, owned));
                    counts.playable += u32::from(Scope::Playable.has(standing, owned));
                    if within {
                        found.push((i, standing));
                    }
                }
            }
            list.counts.installed += gone.len() as u32;
            list.consoles = consoles
                .into_iter()
                .map(|(id, count)| ProjectConsole {
                    id: id.into(),
                    name: console_name(id).into(),
                    count,
                })
                .collect();
            list.consoles.sort_by(|a, b| a.name.cmp(&b.name));
            let of = |i: &usize| &state.projects[*i];
            // What more people like comes first. The guides are for well-known
            // projects, and a search may not have said how well.
            let liked = |i: &usize| {
                let project = of(i);
                let least = if project.port.is_empty() { 0 } else { 1000 };
                std::cmp::Reverse(project.repository.stars.max(least))
            };
            match query.sort {
                ProjectSort::Popular => found.sort_by_key(|(i, _)| liked(i)),
                ProjectSort::Updated => {
                    found.sort_by_key(|(i, _)| std::cmp::Reverse(&of(i).published))
                }
                ProjectSort::Title => found.sort_by_cached_key(|(i, _)| folded(&of(i).title)),
                ProjectSort::Mine => {
                    found.sort_by_key(|(i, standing)| (std::cmp::Reverse(*standing), liked(i)))
                }
            }
        } else {
            let own = plays.get(&query.game).into_iter().flatten();
            found = own
                .filter(|(i, _)| visible(&state.projects[*i]))
                .map(|(i, _)| (*i, standing(*i)))
                .collect();
        }
        list.total = found.len() as u32;
        let limit = match query.limit {
            0 => usize::MAX,
            limit => limit as usize,
        };
        for (i, standing) in found.into_iter().take(limit) {
            let project = &state.projects[i];
            let games = games.remove(&i).unwrap_or_default();
            // Shown when your own copy has none, too.
            let art = self.art.version(&project.cover_names);
            let row = state.row(project, games, standing, guides, art);
            list.items.push(row);
        }
        if query.scope == Scope::Installed {
            list.total += gone.len() as u32;
            for project in &gone {
                let standing = state.standing(project, &[], guides, &self.host);
                let row = state.row(project, vec![], standing, guides, String::new());
                list.items.push(row);
            }
        }
        list
    }

    /// There is a key now, so look again.
    pub fn find_covers(&self) {
        self.art.wake();
        self.covers.notify_one();
    }

    /// Find covers for every project, the best known first, whenever the list
    /// changes. What is on the screen goes first, and nothing is asked twice.
    async fn fill_covers(this: Weak<Self>, wake: Arc<Notify>) {
        loop {
            wake.notified().await;
            let Some(manager) = this.upgrade() else {
                return;
            };
            let projects = manager.state().projects.clone();
            let mut order: Vec<_> = projects
                .iter()
                .filter(|p| manager.art.open(&p.cover_names))
                .collect();
            order.sort_by_key(|p| std::cmp::Reverse(p.repository.stars));
            if order.is_empty() || !manager.art.has_key() {
                continue;
            }
            let next = AtomicUsize::new(0);
            tokio::join!(
                manager.fill_from(&order, &next),
                manager.fill_from(&order, &next)
            );
            manager.changed_much();
        }
    }

    async fn fill_from(&self, order: &[&Project], next: &AtomicUsize) {
        let done = || self.state().closing || !self.art.has_key();
        let mut told = std::time::Instant::now();
        while let Some(project) = order.get(next.fetch_add(1, Ordering::Relaxed)) {
            while self.art.is_urgent() {
                tokio::time::sleep(COVER_PAUSE).await;
            }
            while !done() && !self.art.look(&project.cover_names).await {
                tokio::time::sleep(COVER_REST).await;
            }
            if done() {
                return;
            }
            // Lists that are open learn of them now and then.
            if told.elapsed() > COVER_NEWS {
                told = std::time::Instant::now();
                self.changed_much();
            }
            tokio::time::sleep(COVER_PAUSE).await;
        }
    }

    /// The game a project is of, for when nothing of it is in the library.
    pub async fn original(&self, id: &str) -> Option<(String, String)> {
        let names = self.state().project(number(id))?.cover_names.clone();
        self.art.original(&names).await
    }

    /// The cover of the game a project is of, looked for if need be.
    pub async fn picture(&self, id: &str) -> Option<PathBuf> {
        let names = self.state().project(number(id))?.cover_names.clone();
        self.art.find(&names).await
    }

    /// Reads your copy, so call it away from the interface.
    pub fn details(&self, id: &str, game: &str, guides: &Guides) -> Option<ProjectDetails> {
        let id = number(id);
        let state = self.state();
        let gone = state.installed.get(&id).map(lost);
        let project = match state.project(id) {
            Some(project) => project,
            None => gone.as_ref()?,
        };
        let mut games = state
            .places
            .get(&id)
            .and_then(|i| state.games_of(&state.plays(guides, "")).remove(i))
            .unwrap_or_default();
        if let Some(i) = games.iter().position(|g| g.id == game) {
            games.swap(0, i);
        }
        let standing = state.standing(project, &games, guides, &self.host);
        let art = self.art.version(&project.cover_names);
        let row = state.row(project, games, standing, guides, art);
        let installed = state.installed.get(&id).cloned();
        let refused = state
            .jobs
            .get(&id)
            .map(|j| j.refused.clone())
            .unwrap_or_default();
        let game = if game.is_empty() {
            row.games.first().map(|g| g.id.clone()).unwrap_or_default()
        } else {
            game.to_owned()
        };
        let title = state.games.iter().find(|g| g.id == game).cloned();
        let repository = project.repository.clone();
        let builds = [System::Linux, System::Windows]
            .into_iter()
            .filter(|system| !cfg!(windows) || *system == System::Windows)
            .filter_map(|system| {
                let file = project.file(system)?;
                Some(BuildView {
                    system,
                    file: file.name.clone(),
                    size: file.size,
                    refusal: project.refusal(system).unwrap_or_default().into(),
                })
            });
        let mut details = ProjectDetails {
            row,
            game,
            shelf: String::new(),
            website: format!("{GITHUB}{}", repository.name),
            licence: repository.licence,
            stars: repository.stars,
            archived: repository.archived,
            version: project.version.clone(),
            published: project.published.clone(),
            builds: builds.collect(),
            inputs: vec![],
            notes: String::new(),
            installed_version: String::new(),
            system: None,
            editions: vec![],
            edition: String::new(),
            needs_setup: false,
            missing: String::new(),
            prepares: false,
            options: vec![],
            settings: vec![],
            actions: vec![],
            folder: String::new(),
            option: String::new(),
            saves: 0,
            backups: vec![],
        };
        // Before it is installed, the setup file in the repository says what
        // it will most likely ask for.
        let preview = project.manifest.clone().map(|manifest| Installed {
            slug: String::new(),
            setup: setup::Setup::default(),
            manifest: Some(manifest),
            program: PathBuf::new(),
            version: String::new(),
        });
        drop(state);
        let Some(one) = installed.as_ref().or(preview.as_ref()) else {
            return Some(details);
        };
        let edition = edition_of(one, title.as_ref());
        if let Some(manifest) = &one.manifest {
            details.notes = manifest.system.notes.clone();
            details.editions = manifest
                .games
                .iter()
                .map(|t| EditionView {
                    id: t.id.clone(),
                    name: t.name.clone(),
                    console: t.console.clone(),
                })
                .collect();
        }
        details.inputs = inputs(one, &edition, &refused);
        details.edition = edition.clone();
        if installed.is_none() {
            // Preview the exact input we will offer. The downloaded manifest
            // is authoritative and is checked again during installation.
            if let Some(copy) = one.manifest.as_ref().and_then(|m| m.copy(&edition))
                && let Some(owned) = &title
                && let Some(view) = details.inputs.iter_mut().find(|i| i.id == copy.id)
            {
                view.check = Some(Installed::check(copy, &owned.file));
            }
            return Some(details);
        }
        details.system = Some(one.setup.system);
        details.installed_version = one.version.clone();
        details.folder = one.folder(&self.host).to_string_lossy().into_owned();
        details.prepares = one.manifest.as_ref().is_some_and(|m| m.prepare.is_some());
        let needs = one.needs(&edition, &self.host);
        let no_runner = one.windows() && one.runner(&self.host).is_none();
        details.needs_setup = !needs.is_empty() || no_runner;
        details.missing = if no_runner {
            setup::NO_RUNNER.into()
        } else {
            missing(one, &needs)
        };
        details.options = one
            .options(&self.host)
            .into_iter()
            .map(|(o, on)| OptionView {
                id: o.id.clone(),
                label: o.label.clone(),
                note: o.note.clone(),
                on,
                required: o.required,
                licence: o
                    .license
                    .as_ref()
                    .map(|l| l.name.clone())
                    .unwrap_or_default(),
                licence_url: o
                    .license
                    .as_ref()
                    .map(|l| l.url.clone())
                    .filter(|u| u.starts_with("https://"))
                    .unwrap_or_default(),
            })
            .collect();
        if details.prepares {
            details.options.push(OptionView {
                id: setup::ONLINE.into(),
                label: "Internet while it is set up".into(),
                note:
                    "Many get the tools they build the game with. They cannot see your other files."
                        .into(),
                on: one.goes_online(),
                required: false,
                licence: String::new(),
                licence_url: String::new(),
            });
        }
        details.saves = one.saves(&self.host).files().len() as u32;
        let paths = one.paths(&self.host);
        details.settings = settings(one, &paths);
        details.actions = one
            .manifest
            .iter()
            .flat_map(|m| &m.actions)
            .map(|a| ActionView {
                id: a.id.clone(),
                label: a.label.clone(),
                help: a.help.clone(),
                clears: !a.clear.is_empty(),
            })
            .collect();
        Some(details)
    }

    // ── installed ones ───────────────────────────────────────────────

    pub fn installed(&self, id: &str) -> Option<Installed> {
        self.state().installed.get(&number(id)).cloned()
    }

    /// Something is being done to it, here or in another window.
    pub fn busy(&self, id: &str) -> bool {
        self.state().busy(number(id))
            || crate::state_file::is_locked(&payload::lock_path(&store(&self.host)))
    }

    pub fn running(&self, id: &str) -> bool {
        let one = self.installed(id);
        one.is_some_and(|one| {
            program_runs(&one.program, &self.host)
                || program_runs(&one.starter(&self.host), &self.host)
        })
    }

    pub fn saves(&self, id: &str) -> Option<Place> {
        Some(self.installed(id)?.saves(&self.host))
    }

    fn owned(&self, game: &str) -> Option<Owned> {
        self.state().games.iter().find(|g| g.id == game).cloned()
    }

    /// Why this game cannot be played with it now, or empty.
    pub fn problem(&self, id: &str, game: &str) -> String {
        let Some(one) = self.installed(id) else {
            return "It is no longer installed.".into();
        };
        if self.state().busy(one.setup.repository) {
            return "Wait until Rift is done with it.".into();
        }
        if one.windows() && one.runner(&self.host).is_none() {
            return setup::NO_RUNNER.into();
        }
        let edition = edition_of(&one, self.owned(game).as_ref());
        if one.needs(&edition, &self.host).is_empty() {
            String::new()
        } else {
            "It has to be set up first.".into()
        }
    }

    /// The command that plays a game of yours with it.
    pub fn command(&self, id: &str, game: &str) -> Result<Command, Problem> {
        let problem = self.problem(id, game);
        if !problem.is_empty() {
            return Err(Problem::failed(problem));
        }
        let one = self
            .installed(id)
            .ok_or_else(|| Problem::failed("It is gone."))?;
        let edition = edition_of(&one, self.owned(game).as_ref());
        one.write_config(&self.host).map_err(Problem::failed)?;
        one.command(&edition, &self.host).map_err(Problem::failed)
    }

    /// Give it one of your files, or change how it is set up.
    pub fn change(&self, id: &str, change: ProjectChange) -> Result<(), String> {
        let one = self.installed(id).ok_or("It is not installed.")?;
        if self.busy(id) || self.running(id) {
            return Err(format!("Close {} first.", one.setup.title));
        }
        let new = match change {
            ProjectChange::Input { id, path } => {
                let path = path.map(PathBuf::from);
                let new = install::give(&one, &self.host, [(id.clone(), path)].into())?;
                if let Some(job) = self.state().jobs.get_mut(&one.setup.repository) {
                    job.refused.remove(&id);
                    job.error.clear();
                }
                new
            }
            ProjectChange::Option { id, on } => {
                let mut new = one.clone();
                new.setup.options.insert(id, on);
                install::save(&new, &self.host)?;
                new
            }
            ProjectChange::Setting { id, value } => change_setting(&one, &id, &value, &self.host)?,
            ProjectChange::Binding { key, value } => {
                change_binding(&one, &key, &value, &self.host)?;
                one
            }
        };
        let id = new.setup.repository;
        self.state().installed.insert(id, new);
        self.changed_much();
        Ok(())
    }

    /// The page of a project, or the one with the licence of one of its options.
    pub fn page(&self, id: &str, option: &str) -> Option<String> {
        if option.is_empty() {
            let state = self.state();
            let id = number(id);
            let name = state.project(id).map(|p| p.repository.name.clone());
            let name = name.or_else(|| Some(state.installed.get(&id)?.setup.name.clone()))?;
            return Some(format!("https://github.com/{name}"));
        }
        let one = self.installed(id)?;
        let options = one.options(&self.host);
        let (option, _) = options.into_iter().find(|(o, _)| o.id == option)?;
        let url = option.license.as_ref()?.url.clone();
        url.starts_with("https://").then_some(url)
    }

    /// The folder an action opens, or an empty path after it cleared one.
    pub fn act(&self, id: &str, action: &str) -> Result<PathBuf, String> {
        let one = self.installed(id).ok_or("It is not installed.")?;
        let manifest = one.manifest.as_ref().ok_or("It has no such action.")?;
        let action = manifest.actions.iter().find(|a| a.id == action);
        let action = action.ok_or("It has no such action.")?;
        let paths = one.paths(&self.host);
        let named = if action.open.is_empty() {
            &action.clear
        } else {
            &action.open
        };
        let (name, below) = named.split_once('/').unwrap_or((named, ""));
        let spots = manifest.folders.get(name).ok_or("It has no such folder.")?;
        let folder = paths.first(spots).ok_or("It has no such folder.")?;
        let folder = match below {
            "" => folder,
            below if super::manifest::inside(below) => folder.join(below),
            _ => return Err("It has no such folder.".into()),
        };
        if !folder.is_dir() {
            return Err("This folder appears after the first start".into());
        }
        if !action.open.is_empty() {
            return Ok(folder);
        }
        if self.running(id) || self.busy(id) {
            return Err(format!("Close {} first.", one.setup.title));
        }
        // Emptying is only for what the project itself made.
        let real = folder.canonicalize().map_err(|e| e.to_string())?;
        let mine = [&paths.data, &paths.install].into_iter().any(|r| {
            r.canonicalize()
                .is_ok_and(|r| real.starts_with(&r) && real != r)
        });
        let saves = self.saves(id).map(|p| {
            p.files()
                .into_iter()
                .map(move |(i, f)| p.roots[i].folder.join(f))
                .collect::<Vec<_>>()
        });
        if !mine || saves.into_iter().flatten().any(|s| s.starts_with(&folder)) {
            return Err("Rift does not empty a folder with saves in it.".into());
        }
        for entry in std::fs::read_dir(&real).into_iter().flatten().flatten() {
            let gone = if entry.file_type().is_ok_and(|t| t.is_dir()) {
                std::fs::remove_dir_all(entry.path())
            } else {
                std::fs::remove_file(entry.path())
            };
            gone.map_err(|e| format!("Could not empty {}: {e}", folder.display()))?;
        }
        Ok(PathBuf::new())
    }

    // ── changing ─────────────────────────────────────────────────────

    pub fn start(self: &Arc<Self>, id: &str, work: Work) {
        let id = number(id);
        {
            let mut state = self.state();
            let known = match &work {
                // Two installs of one project would each have their own saves.
                Work::Install { .. } => state.project(id).is_some_and(|p| p.port.is_empty()),
                Work::Update => state.update_of(id).is_some(),
                _ => state.installed.contains_key(&id),
            };
            if !known || state.busy(id) || state.closing {
                return;
            }
            let job = state.jobs.entry(id).or_default();
            *job = Job {
                stage: Some(Stage::Queued),
                ..Default::default()
            };
            state.queue.push_back(Change { id, work });
        }
        self.changed();
        self.start_next();
    }

    fn start_next(self: &Arc<Self>) {
        let (change, cancel) = {
            let mut state = self.state();
            if state.active.is_some() || state.closing {
                return;
            }
            let Some(change) = state.queue.pop_front() else {
                return;
            };
            let (sender, cancel) = watch::channel(false);
            state.active = Some(Active {
                id: change.id,
                cancellable: change.work != Work::Uninstall,
                cancel: sender,
            });
            let stage = match change.work {
                Work::SetUp { .. } => Stage::SettingUp,
                _ => Stage::Installing,
            };
            state.jobs.entry(change.id).or_default().stage = Some(stage);
            (change, cancel)
        };
        self.changed();
        let this = self.clone();
        tokio::spawn(async move {
            let outcome = this.run(&change, cancel).await;
            this.settle(&change, outcome);
        });
    }

    fn progress(&self, id: u64, progress: Progress) {
        {
            let mut state = self.state();
            let job = state.jobs.entry(id).or_default();
            match progress {
                Progress::Downloading {
                    received,
                    total,
                    speed,
                } => {
                    job.stage = Some(Stage::Downloading);
                    job.text = describe(received, total, speed);
                    job.progress = (total > 0).then(|| received.min(total) as f64 / total as f64);
                }
                Progress::Installing => {
                    job.stage = Some(Stage::Installing);
                    job.text.clear();
                    job.progress = None;
                }
            }
        }
        self.changed();
    }

    async fn run(
        self: &Arc<Self>,
        change: &Change,
        cancel: watch::Receiver<bool>,
    ) -> Result<String, Stop> {
        let id = change.id;
        let old = self.state().installed.get(&id).cloned();
        match &change.work {
            Work::Uninstall => {
                let old = old.ok_or("It is not installed.")?;
                self.around.before(&old, true)?;
                self.around.unlink(&old)?;
                let host = self.host.clone();
                let removed = old.clone();
                let kept = tokio::task::spawn_blocking(move || install::remove(&removed, &host))
                    .await
                    .map_err(|e| e.to_string())??;
                self.locate();
                let folder = setup::root(&self.host, &old.slug);
                Ok(if kept {
                    format!(
                        "{} was removed\nSaves and other files it made were kept in {}.",
                        old.setup.title,
                        folder.display()
                    )
                } else {
                    format!("{} was removed", old.setup.title)
                })
            }
            Work::Install { system, game } => {
                self.fetch(id, *system, old.as_ref(), cancel.clone())
                    .await?;
                let new = self.state().installed.get(&id).cloned();
                let new = new.ok_or("This finished, but not as expected. Try again.")?;
                let title = new.setup.title.clone();
                if game.is_empty() {
                    return Ok(format!("{title} was installed"));
                }
                self.offer(&new, game);
                let ready = self.ready_after(id, game, cancel).await?;
                Ok(format!("{title} was installed. {ready}"))
            }
            Work::Update => {
                let old = old.ok_or("It is not installed.")?;
                self.fetch(id, old.setup.system, Some(&old), cancel).await?;
                Ok(format!("{} was updated", old.setup.title))
            }
            Work::SetUp { game, edition } => {
                let one = old.ok_or("It is not installed.")?;
                let edition = if edition.is_empty() {
                    edition_of(&one, self.owned(game).as_ref())
                } else {
                    edition.clone()
                };
                self.set_up(&one, &edition, cancel).await?;
                if !game.is_empty() {
                    let one = self.state().installed.get(&id).cloned();
                    self.around.link(&one.ok_or("It is gone.")?, game)?;
                }
                Ok(format!("{} is ready to play", one.setup.title))
            }
        }
    }

    async fn fetch(
        &self,
        id: u64,
        system: System,
        old: Option<&Installed>,
        cancel: watch::Receiver<bool>,
    ) -> Result<(), Stop> {
        if let Some(old) = old {
            self.around.before(old, false)?;
        }
        let (projects, place) = {
            let state = self.state();
            (state.projects.clone(), state.places.get(&id).copied())
        };
        let project = place
            .and_then(|i| projects.get(i))
            .ok_or("It is no longer known.")?;
        let report = |progress| self.progress(id, progress);
        let mut stopped = cancel.clone();
        let project = tokio::select! {
            project = self.confirmed(&project.repository) => project?,
            () = cancelled(&mut stopped) => return Err(Stop::Cancelled),
        };
        let done = install::install(
            &project,
            system,
            &self.host,
            &*self.network,
            cancel,
            &report,
        );
        done.await?;
        self.locate();
        Ok(())
    }

    /// What GitHub itself says of a project now. Its files and checksums are
    /// never taken from a list, and a name may have gone to someone else.
    async fn confirmed(&self, known: &Repository) -> Result<Project, String> {
        let github = GitHub::new(self.network.clone(), self.token().await?);
        let said = |t: Trouble| t.text();
        let now = github.public(&known.name).await.map_err(said)?;
        if now.is_none_or(|r| r.id != known.id) {
            return Err(format!(
                "{} is no longer on GitHub under this name. Refresh the catalogue.",
                known.name
            ));
        }
        let mut repository = known.clone();
        github.complete(&mut repository).await.map_err(said)?;
        Ok(Project::new(repository))
    }

    /// Give a new project the copy it was installed for, if it takes it.
    fn offer(&self, one: &Installed, game: &str) {
        let owned = self.owned(game);
        let edition = edition_of(one, owned.as_ref());
        let copy = one.manifest.as_ref().and_then(|m| m.copy(&edition));
        let Some(copy) = copy.filter(|c| !one.setup.inputs.contains_key(&c.id)) else {
            return;
        };
        let file = owned.map(|o| o.file);
        if let Some(file) = file.filter(|f| f.exists()) {
            let change = [(copy.id.clone(), Some(file))].into();
            // Refused, it is simply asked for.
            match install::give(one, &self.host, change) {
                Ok(new) => {
                    self.state().installed.insert(new.setup.repository, new);
                }
                Err(why) => {
                    self.state()
                        .jobs
                        .entry(one.setup.repository)
                        .or_default()
                        .refused
                        .insert(copy.id.clone(), why);
                }
            }
        }
    }

    /// Set it up at once when nothing has to be asked.
    async fn ready_after(
        self: &Arc<Self>,
        id: u64,
        game: &str,
        cancel: watch::Receiver<bool>,
    ) -> Result<&'static str, Stop> {
        let one = self
            .state()
            .installed
            .get(&id)
            .cloned()
            .ok_or("It is gone.")?;
        let edition = edition_of(&one, self.owned(game).as_ref());
        let needs = one.needs(&edition, &self.host);
        if one.windows() && one.runner(&self.host).is_none() {
            return Ok(setup::NO_RUNNER);
        }
        if needs == [Need::Preparation] {
            self.state().jobs.entry(id).or_default().stage = Some(Stage::SettingUp);
            self.set_up(&one, &edition, cancel).await?;
        } else if !needs.is_empty() {
            return Ok("Choose the files or options it needs to finish.");
        }
        // Leave the existing launch preference alone on failure or cancellation.
        self.around.link(&one, game)?;
        Ok("It is ready to play")
    }

    async fn set_up(
        &self,
        one: &Installed,
        edition: &str,
        cancel: watch::Receiver<bool>,
    ) -> Result<(), Stop> {
        let id = one.setup.repository;
        let needs = one.needs(edition, &self.host);
        let missing = missing(one, &needs);
        if !missing.is_empty() {
            return Err(missing.into());
        }
        let _lock = payload::lock(&store(&self.host)).map_err(|_| crate::emulators::jobs::BUSY)?;
        let say = |part: Option<f64>, text: &str| {
            {
                let mut state = self.state();
                let job = state.jobs.entry(id).or_default();
                job.stage = Some(Stage::SettingUp);
                job.progress = part;
                job.text = text.to_owned();
            }
            self.changed();
        };
        let notes = install::prepare(one, edition, &self.host, cancel, &say).await?;
        let mut done = one.clone();
        done.setup.prepared = done.recipe(edition, &self.host);
        install::save(&done, &self.host)?;
        self.state().installed.insert(id, done);
        for note in notes {
            self.notice(note);
        }
        Ok(())
    }

    fn settle(self: &Arc<Self>, change: &Change, outcome: Result<String, Stop>) {
        let title = {
            let mut state = self.state();
            let title = state
                .installed
                .get(&change.id)
                .map(|i| i.setup.title.clone());
            let title = title.or_else(|| Some(state.project(change.id)?.title.clone()));
            let job = state.jobs.entry(change.id).or_default();
            job.stage = None;
            job.text.clear();
            job.progress = None;
            match &outcome {
                Err(Stop::Failed(why)) => job.error = why.clone(),
                Err(Stop::Input(id, why)) => {
                    job.error = why.clone();
                    job.refused.insert(id.clone(), why.clone());
                }
                _ => {}
            }
            state.active = None;
            title.unwrap_or_default()
        };
        self.settled.notify_all();
        match outcome {
            Ok(text) => self.notice(text),
            Err(Stop::Failed(why) | Stop::Input(_, why)) => {
                let first = why.lines().next().unwrap_or_default();
                self.notice(format!("{title}: {first}"));
            }
            Err(Stop::Cancelled) => {}
        }
        self.changed_much();
        self.start_next();
    }

    pub fn cancel(&self, id: &str) {
        let id = number(id);
        {
            let mut state = self.state();
            let queued = state.queue.iter().any(|c| c.id == id);
            if queued {
                state.queue.retain(|c| c.id != id);
                state.jobs.remove(&id);
            } else if let Some(active) = &state.active
                && active.cancellable
                && active.id == id
            {
                let _ = active.cancel.send(true);
            }
        }
        self.changed();
    }

    /// Rift is quitting. Blocks until nothing is left half done.
    pub fn shut_down(&self) {
        let mut state = self.state();
        state.closing = true;
        if let Some(stop) = &state.stop_search {
            let _ = stop.send(true);
        }
        state.queue.clear();
        let Some(active) = &state.active else { return };
        let _ = active.cancel.send(true);
        let _ = self
            .settled
            .wait_timeout_while(state, Duration::from_secs(10), |s| s.active.is_some());
    }
}

fn console_name(id: &str) -> &str {
    match (registry::console(id), id) {
        (Some(console), _) => &console.name,
        (None, "dreamcast") => "Dreamcast",
        (None, "saturn") => "Saturn",
        (None, _) => id,
    }
}

impl Scope {
    fn has(self, standing: Standing, owned: bool) -> bool {
        match self {
            Self::All => true,
            Self::Library => owned,
            Self::Installed => standing >= Standing::Installed,
            Self::Playable => standing == Standing::Playable,
        }
    }
}

impl ProjectQuery {
    /// Everything but the scope and the console.
    fn fits(&self, project: &Project, words: &[String]) -> bool {
        let guide = !project.port.is_empty();
        let installable = project.installable();
        let offered = match self.offer {
            None => true,
            Some(Offer::Installable) => installable,
            Some(Offer::Guided) => installable && (guide || project.manifest.is_some()),
            Some(Offer::Manual) => !installable,
        };
        if !offered
            || self.system.is_some_and(|s| !project.on(s))
            || self.making.is_some_and(|m| m != project.making)
            || self.maturity.is_some_and(|m| m != project.maturity)
        {
            return false;
        }
        if words.iter().all(String::is_empty) {
            return true;
        }
        let repository = &project.repository;
        let text = format!(
            "{} {} {} {}",
            project.title,
            repository.name,
            repository.about,
            project.names.join(" ")
        );
        let text = folded(&text);
        words.iter().all(|w| text.contains(w.as_str()))
    }
}

/// What is left to say about one whose repository is gone.
fn lost(installed: &Installed) -> Project {
    let mut project = Project::new(Repository {
        id: installed.setup.repository,
        name: installed.setup.name.clone(),
        about: "It is no longer on GitHub.".into(),
        ..Default::default()
    });
    project.title = installed.setup.title.clone();
    project
}

/// Which game of the release this game of yours is.
fn edition_of(one: &Installed, owned: Option<&Owned>) -> String {
    let Some(manifest) = one.manifest.as_ref().filter(|m| !m.games.is_empty()) else {
        return String::new();
    };
    let first = || manifest.games[0].id.clone();
    let Some(owned) = owned else { return first() };
    let by_id = manifest.games.iter().find(|t| {
        if !t.title_id.is_empty() && owned.ids.iter().any(|id| identify::same(&t.title_id, id)) {
            return true;
        }
        let inputs = manifest
            .inputs
            .iter()
            .filter(|i| matches!(i.role, Role::Game | Role::Disc) && t.inputs.contains(&i.id));
        let mut wanted = inputs.flat_map(|i| &i.check.ids);
        wanted.any(|w| owned.ids.iter().any(|id| identify::same(w, id)))
    });
    let title = crate::titles::comparable(&owned.title);
    let console = |c: &str| registry::console(c).map(|c| c.id.as_str());
    let same_console = |t: &&super::manifest::Title| {
        t.console.is_empty() || console(&t.console) == console(&owned.console)
    };
    let by_title = manifest
        .games
        .iter()
        .filter(same_console)
        .find(|t| crate::titles::comparable(&t.name) == title);
    let by_console = || {
        let editions = manifest.games.iter().any(|t| !t.edition_of.is_empty());
        let mut games = manifest.games.iter().filter(same_console);
        games.next().filter(|_| editions)
    };
    by_id
        .or(by_title)
        .or_else(by_console)
        .map_or_else(first, |t| t.id.clone())
}

fn missing(one: &Installed, needs: &[Need]) -> String {
    let manifest = one.manifest.as_ref();
    let text = needs.iter().filter_map(|need| match need {
        Need::Input(id) => {
            let label = manifest?.input(id).map(|i| i.label.as_str())?;
            Some(format!("Choose: {label}"))
        }
        Need::Consent(id) => {
            let options = one.manifest.as_ref()?.prepare.as_ref()?;
            let option = options.options.iter().find(|o| o.id == *id)?;
            Some(format!("It cannot be set up without: {}", option.label))
        }
        Need::Preparation => None,
    });
    text.collect::<Vec<_>>().join(" · ")
}

fn inputs(one: &Installed, edition: &str, refused: &BTreeMap<String, String>) -> Vec<InputView> {
    let asked = one.asked(edition).into_iter();
    asked
        .map(|(input, required)| {
            let path = one.setup.inputs.get(&input.id);
            let kind = |k| input.formats.is_empty() || input.formats.iter().any(|f| f.kind == k);
            let check = match refused.get(&input.id) {
                Some(why) => Some(CopyCheck {
                    verdict: Verdict::Refused,
                    text: why.clone(),
                }),
                None => path.map(|p| Installed::check(input, p)),
            };
            InputView {
                id: input.id.clone(),
                label: input.label.clone(),
                help: input.help.clone(),
                role: input.role,
                required,
                folder: kind("folder"),
                file: kind("file"),
                extensions: input
                    .formats
                    .iter()
                    .flat_map(|f| f.extensions.iter().cloned())
                    .collect(),
                path: path
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                check,
            }
        })
        .collect()
}

/// The values a setting looks at: what is in the file, or else its defaults.
fn now(
    one: &Installed,
    setting: &super::manifest::Setting,
    paths: &Paths,
) -> Option<BTreeMap<String, String>> {
    let (config, file) = one.config(&setting.place, paths)?;
    let mut all = setting.defaults.clone();
    all.extend(config.new.clone());
    all.extend(setup::read_values(&config.format, &file));
    Some(all)
}

fn settings(one: &Installed, paths: &Paths) -> Vec<SettingView> {
    let Some(manifest) = &one.manifest else {
        return vec![];
    };
    let hidden: HashSet<&str> = manifest
        .groups
        .iter()
        .filter(|g| g.advanced)
        .map(|g| g.id.as_str())
        .collect();
    let view = |setting: &super::manifest::Setting| {
        let in_arguments = setting.place == "args";
        let current = if in_arguments {
            BTreeMap::new()
        } else {
            now(one, setting, paths)?
        };
        let has =
            |key: &String, value: &String| current.get(key).is_some_and(|v| values::same(v, value));
        let value = if in_arguments {
            let chosen = one.setup.choices.get(&setting.id).cloned();
            chosen.or_else(|| setting.choices.first().map(|c| c.label.clone()))
        } else if let Some(slider) = &setting.slider {
            current
                .get(&slider.key)
                .map(|v| v.trim_matches(['"', '\'']).to_owned())
        } else {
            let fits = |c: &&super::manifest::Pick| {
                !c.set.is_empty() && c.set.iter().all(|(k, v)| has(k, v))
            };
            let known = setting.choices.iter().find(fits).map(|c| c.label.clone());
            let key = setting.choices.iter().flat_map(|c| c.set.keys()).next();
            known.or_else(|| key.and_then(|k| current.get(k).cloned()))
        };
        Some(SettingView {
            id: setting.id.clone(),
            label: setting.label.clone(),
            help: setting.help.clone(),
            group: setting.group.clone(),
            advanced: setting.advanced || hidden.contains(setting.group.as_str()),
            enabled: setting.when.iter().all(|(k, v)| has(k, v)),
            choices: setting.choices.iter().map(|c| c.label.clone()).collect(),
            slider: setting.slider.as_ref().map(|s| SliderView {
                min: s.min,
                max: s.max,
                step: if s.step > 0.0 {
                    s.step
                } else {
                    (s.max - s.min) / 100.0
                },
            }),
            bindings: setting
                .bindings
                .iter()
                .flat_map(|b| &b.actions)
                .map(|a| BindingView {
                    key: a.key.clone(),
                    label: a.label.clone(),
                    value: current.get(&a.key).cloned().unwrap_or_default(),
                })
                .collect(),
            value: value.unwrap_or_default(),
        })
    };
    manifest.settings.iter().filter_map(view).collect()
}

fn change_setting(
    one: &Installed,
    id: &str,
    value: &str,
    host: &Host,
) -> Result<Installed, String> {
    let gone = "It has no such setting.";
    let manifest = one.manifest.as_ref().ok_or(gone)?;
    let setting = manifest.settings.iter().find(|s| s.id == id).ok_or(gone)?;
    let text = match &setting.slider {
        Some(slider) => {
            let number = value
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .ok_or(gone)?;
            let (low, high) = (slider.min.min(slider.max), slider.max.max(slider.min));
            values::number(&slider.format, number.clamp(low, high))
        }
        None => value.to_owned(),
    };
    let pick = setting.choices.iter().find(|c| c.label == value);
    if setting.slider.is_none() && pick.is_none() {
        return Err(gone.into());
    }
    if setting.place == "args" {
        let mut new = one.clone();
        new.setup.choices.insert(id.into(), text);
        install::save(&new, host)?;
        return Ok(new);
    }
    let paths = one.paths(host);
    let (config, file) = one.config(&setting.place, &paths).ok_or(gone)?;
    let changes = match (&setting.slider, pick) {
        (Some(slider), _) => [(slider.key.clone(), text)].into(),
        (None, Some(pick)) => pick.set.clone(),
        _ => return Err(gone.into()),
    };
    setup::change_values(&config.format, &file, &changes)?;
    Ok(one.clone())
}

fn change_binding(one: &Installed, key: &str, value: &str, host: &Host) -> Result<(), String> {
    let gone = "It has no such setting.";
    let manifest = one.manifest.as_ref().ok_or(gone)?;
    let has = |s: &&super::manifest::Setting| {
        s.bindings
            .iter()
            .flat_map(|b| &b.actions)
            .any(|a| a.key == key)
    };
    let setting = manifest.settings.iter().find(has).ok_or(gone)?;
    let paths = one.paths(host);
    let (config, file) = one.config(&setting.place, &paths).ok_or(gone)?;
    let changes = [(key.to_owned(), value.trim().to_owned())].into();
    setup::change_values(&config.format, &file, &changes)
}

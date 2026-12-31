//! Which projects are installed here, which are old, and one change at a
//! time to that. Downloads, checks and replacement are those of emulators.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use ts_rs::TS;

use super::{Guide, Port, ports, store};
use crate::emulators::host::Host;
use crate::emulators::installation::program_runs;
use crate::emulators::jobs::{Job, Outcome, Progress, describe};
use crate::emulators::manager::{Action, EmulatorStatus, Phase, status_text};
use crate::emulators::payload::{self, Installed};
use crate::emulators::registry::Source;
use crate::emulators::releases::latest_release;
use crate::engine::{Event, Sink};
use crate::network::Network;
use crate::state_file::{read_limited, write_atomic};

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PortView {
    pub id: String,
    pub name: String,
    pub console: String,
    /// Which copy it needs.
    pub needs: String,
    pub limitations: String,
    pub website: String,
    /// Rift can install it. The others are only linked to.
    pub guided: bool,
    pub status: EmulatorStatus,
    pub status_text: String,
    /// More about the status, or why it failed.
    pub detail: String,
    pub installed: bool,
    pub busy: bool,
    pub installed_version: String,
    pub latest_version: String,
    /// Of a download, from 0 to 1.
    pub progress: Option<f64>,
    pub can_cancel: bool,
    /// The games in the library it plays.
    pub games: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct Ports {
    pub items: Vec<PortView>,
    pub updates: u32,
    pub checking: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Latest {
    version: String,
    published: String,
}

/// What is known about updates, kept beside the programs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    /// Seconds since 1970.
    checked: i64,
    latest: BTreeMap<String, Latest>,
}

struct Item {
    port: &'static Port,
    installed: Option<Installed>,
    phase: Phase,
    action: Option<Action>,
    error: String,
    games: Vec<String>,
}

struct Change {
    id: &'static str,
    action: Action,
    game: String,
}

struct Active {
    id: &'static str,
    cancellable: bool,
    cancel: watch::Sender<bool>,
}

struct State {
    items: Vec<Item>,
    known: Known,
    queue: VecDeque<Change>,
    active: Option<Active>,
    checking: bool,
    /// Someone waits for the result of the check.
    asked: bool,
    closing: bool,
}

/// What has to happen around a change. Neither is called with a lock held.
pub trait Around: Send + Sync {
    /// Before an update or a removal touches anything. An error stops it.
    fn before(&self, port: &'static Port, action: Action) -> Result<(), String>;
    /// After it succeeded. May say what is left to do.
    fn after(&self, port: &'static Port, action: Action, game: &str) -> Result<(), String>;
}

pub struct Manager {
    /// With the store of native versions in place of the emulators'.
    host: Host,
    network: Arc<dyn Network>,
    sink: Sink,
    around: Box<dyn Around>,
    state: Mutex<State>,
    settled: Condvar,
}

impl Item {
    fn update_available(&self, known: &Known) -> bool {
        let latest = known.latest.get(&self.port.id);
        match (&self.installed, latest) {
            (Some(have), Some(latest)) => latest.published > have.published,
            _ => false,
        }
    }

    fn view(&self, known: &Known, blocked: &str, cancellable: bool) -> PortView {
        let port = self.port;
        let guided = port.guide.is_some();
        let status = match self.phase {
            Phase::Queued => EmulatorStatus::Queued,
            Phase::Downloading { .. } => EmulatorStatus::Downloading,
            Phase::Installing => EmulatorStatus::Installing,
            Phase::Idle if !self.error.is_empty() => EmulatorStatus::Failed,
            Phase::Idle if self.update_available(known) => EmulatorStatus::UpdateAvailable,
            Phase::Idle if self.installed.is_some() => EmulatorStatus::Installed,
            Phase::Idle if guided && blocked.is_empty() => EmulatorStatus::Missing,
            Phase::Idle => EmulatorStatus::Unsupported,
        };
        PortView {
            id: port.id.clone(),
            name: port.name.clone(),
            console: port.console.clone(),
            needs: port.needs.clone(),
            limitations: port.limitations.clone(),
            website: port.website.clone(),
            guided,
            status,
            status_text: match guided {
                true => status_text(status, self.action).into(),
                false => "By hand".into(),
            },
            detail: match self.phase {
                Phase::Downloading {
                    received,
                    total,
                    speed,
                } => describe(received, total, speed),
                Phase::Installing | Phase::Queued => String::new(),
                Phase::Idle if !self.error.is_empty() => self.error.clone(),
                Phase::Idle if status == EmulatorStatus::Unsupported && guided => blocked.into(),
                Phase::Idle => String::new(),
            },
            installed: self.installed.is_some(),
            busy: self.phase != Phase::Idle,
            installed_version: match &self.installed {
                Some(i) if i.version.is_empty() => "Unknown".into(),
                Some(i) => i.version.clone(),
                None => String::new(),
            },
            latest_version: known
                .latest
                .get(&port.id)
                .map(|l| l.version.clone())
                .unwrap_or_default(),
            progress: match self.phase {
                Phase::Downloading {
                    received, total, ..
                } if total > 0 => Some(received as f64 / total as f64),
                _ => None,
            },
            can_cancel: self.phase == Phase::Queued || cancellable,
            games: self.games.clone(),
        }
    }
}

impl State {
    fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.port.id == id)
    }
    fn item_mut(&mut self, id: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.port.id == id)
    }
}

impl Manager {
    pub fn new(
        host: &Host,
        network: Arc<dyn Network>,
        sink: Sink,
        around: Box<dyn Around>,
    ) -> Arc<Self> {
        let mut host = host.clone();
        host.store = store(&host);
        let items = ports().iter().map(|port| Item {
            port,
            installed: payload::read(&payload::app(&host.store, &port.id)),
            phase: Phase::Idle,
            action: None,
            error: String::new(),
            games: vec![],
        });
        let known = read_limited(&host.store.join("latest.json"), 1024 * 1024);
        let known = known.ok().and_then(|b| serde_json::from_slice(&b).ok());
        let state = State {
            items: items.collect(),
            known: known.unwrap_or_default(),
            queue: VecDeque::new(),
            active: None,
            checking: false,
            asked: false,
            closing: false,
        };
        Arc::new(Self {
            host,
            network,
            sink,
            around,
            state: Mutex::new(state),
            settled: Condvar::new(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn notice(&self, text: impl Into<String>) {
        (self.sink)(Event::Notice { text: text.into() });
    }

    fn changed(&self) {
        let ports = self.view();
        (self.sink)(Event::PortsChanged { ports });
    }

    pub fn view(&self) -> Ports {
        let state = self.state();
        let blocked = self.host.supports(Source::Upstream).err();
        let blocked = blocked.unwrap_or_default();
        let updates = state
            .items
            .iter()
            .filter(|i| i.update_available(&state.known));
        Ports {
            updates: updates.count() as u32,
            checking: state.checking,
            items: state
                .items
                .iter()
                .map(|item| {
                    let active = state.active.as_ref().filter(|a| a.id == item.port.id);
                    let cancellable = active.is_some_and(|a| a.cancellable);
                    item.view(&state.known, blocked, cancellable)
                })
                .collect(),
        }
    }

    /// Say which games in the library each project plays.
    pub fn set_games(&self, mut games: HashMap<&str, Vec<String>>) {
        for item in &mut self.state().items {
            item.games = games.remove(item.port.id.as_str()).unwrap_or_default();
        }
        self.changed();
    }

    /// Its program, when it is installed and nothing is being done to it.
    pub fn program(&self, id: &str) -> Option<PathBuf> {
        let state = self.state();
        let item = state.item(id).filter(|i| i.phase == Phase::Idle)?;
        Some(item.installed.as_ref()?.program.clone())
    }

    /// Something is being done to it, here or in another window.
    pub fn busy(&self, id: &str) -> bool {
        let own = |s: &State| s.item(id).is_some_and(|i| i.phase != Phase::Idle);
        own(&self.state()) || crate::state_file::is_locked(&payload::lock_path(&self.host.store))
    }

    /// It runs, whoever started it.
    pub fn running(&self, id: &str) -> bool {
        let program = self.state().item(id).and_then(|i| i.installed.clone());
        program.is_some_and(|i| program_runs(&i.program, &self.host))
    }

    // ── looking ──────────────────────────────────────────────────────

    /// Clean up after an interrupted change, and look for updates when that
    /// is due. Call it once, inside a runtime.
    pub fn begin(self: &Arc<Self>, auto_check: bool) {
        if self.host.store.is_dir()
            && let Ok(_lock) = payload::lock(&self.host.store)
        {
            for port in ports() {
                payload::recover(&self.host.store, &port.id);
            }
        }
        self.locate();
        let last = self.state().known.checked;
        let due = (Utc::now().timestamp() - last).abs() >= 24 * 60 * 60;
        if auto_check && due {
            self.check(true);
        }
        self.changed();
    }

    fn locate(&self) {
        for item in &mut self.state().items {
            item.installed = payload::read(&payload::app(&self.host.store, &item.port.id));
        }
    }

    pub fn check_for_updates(self: &Arc<Self>) {
        self.state().asked = true;
        self.check(false);
    }

    fn check(self: &Arc<Self>, installed_only: bool) {
        let wanted: Vec<(&'static Port, &'static Guide)> = {
            let mut state = self.state();
            if state.checking {
                return;
            }
            let wanted: Vec<_> = state
                .items
                .iter()
                .filter(|i| i.installed.is_some() || (!installed_only && !i.games.is_empty()))
                .filter_map(|i| Some((i.port, i.port.guide.as_ref()?)))
                .collect();
            if wanted.is_empty() && installed_only {
                return;
            }
            state.checking = true;
            wanted
        };
        self.changed();
        let this = self.clone();
        tokio::spawn(async move {
            let mut lookups = tokio::task::JoinSet::new();
            for (port, guide) in wanted {
                let network = this.network.clone();
                lookups.spawn(async move {
                    let found = latest_release(&*network, &guide.release).await;
                    found
                        .map(|asset| (port.id.clone(), asset))
                        .map_err(|why| format!("{}: {why}", port.name))
                });
            }
            let mut outcome = Ok(());
            while let Some(lookup) = lookups.join_next().await {
                match lookup.map_err(|e| e.to_string()).flatten() {
                    Ok((id, asset)) => {
                        let latest = Latest {
                            version: asset.version,
                            published: asset.published,
                        };
                        this.state().known.latest.insert(id, latest);
                    }
                    Err(why) => outcome = outcome.and(Err(why)),
                }
            }
            this.checked(outcome);
        });
    }

    fn checked(&self, outcome: Result<(), String>) {
        let (asked, known) = {
            let mut state = self.state();
            state.checking = false;
            if outcome.is_ok() {
                state.known.checked = Utc::now().timestamp();
            }
            (std::mem::take(&mut state.asked), state.known.clone())
        };
        let text = serde_json::to_vec_pretty(&known).unwrap_or_default();
        let saved = std::fs::create_dir_all(&self.host.store)
            .and_then(|()| write_atomic(&self.host.store.join("latest.json"), &text, 0o600));
        if let Err(e) = saved {
            log::warn!("latest.json: {e}");
        }
        self.changed();
        if asked {
            let updates = self.view().updates;
            self.notice(match (outcome, updates) {
                (Err(why), _) => why,
                (_, 0) => "Every native version is up to date".into(),
                (_, 1) => "1 update available".into(),
                (_, n) => format!("{n} updates available"),
            });
        }
    }

    // ── changing ─────────────────────────────────────────────────────

    /// `game` is who a new installation is for.
    pub fn change(self: &Arc<Self>, id: &str, action: Action, game: &str) {
        {
            let mut state = self.state();
            let supported = self.host.supports(Source::Upstream).is_ok();
            let Some(item) = state.item_mut(id) else {
                return;
            };
            let fits = (action == Action::Install) != item.installed.is_some();
            if item.phase != Phase::Idle || !fits || !supported || item.port.guide.is_none() {
                return;
            }
            item.phase = Phase::Queued;
            item.action = Some(action);
            item.error.clear();
            let id = item.port.id.as_str();
            let game = game.to_owned();
            state.queue.push_back(Change { id, action, game });
        }
        self.changed();
        self.start_next();
    }

    fn start_next(self: &Arc<Self>) {
        let (change, port, job, cancel) = {
            let mut state = self.state();
            if state.active.is_some() || state.closing {
                return;
            }
            let Some(change) = state.queue.pop_front() else {
                return;
            };
            let Some(item) = state.item_mut(change.id) else {
                return;
            };
            let port = item.port;
            let Some(guide) = &port.guide else { return };
            item.phase = Phase::Installing;
            let id = port.id.clone();
            let job = match change.action {
                Action::Uninstall => Job::Remove { id },
                Action::Install | Action::Update => Job::Download {
                    id,
                    release: guide.release.clone(),
                },
            };
            let (sender, cancel) = watch::channel(false);
            state.active = Some(Active {
                id: change.id,
                cancellable: job.can_cancel(),
                cancel: sender,
            });
            (change, port, job, cancel)
        };
        self.changed();
        let this = self.clone();
        tokio::spawn(async move {
            let ready = match change.action {
                Action::Install => Ok(()),
                action => this.around.before(port, action),
            };
            let outcome = match ready {
                Err(why) => Outcome::Failed(why),
                Ok(()) => {
                    let report = |progress| this.progress(change.id, progress);
                    job.run(&this.host, &*this.network, cancel, &report).await
                }
            };
            this.settle(port, &change, outcome);
        });
    }

    fn progress(&self, id: &str, progress: Progress) {
        if let Some(item) = self.state().item_mut(id) {
            item.phase = progress.into();
        }
        self.changed();
    }

    fn settle(self: &Arc<Self>, port: &'static Port, change: &Change, outcome: Outcome) {
        self.locate();
        let removing = change.action == Action::Uninstall;
        let there = |s: &State| s.item(change.id).is_some_and(|i| i.installed.is_some());
        let error = match &outcome {
            Outcome::Failed(why) => why.clone(),
            Outcome::Done(_) if there(&self.state()) == removing => {
                "This finished, but not as expected. Try again.".into()
            }
            _ => String::new(),
        };
        let mut notices = Vec::new();
        if !error.is_empty() {
            notices.push(format!("{}: {error}", port.name));
        } else if let Outcome::Done(text) = &outcome {
            let what = match change.action {
                Action::Install => "installed",
                Action::Update => "updated",
                Action::Uninstall => "removed",
            };
            notices.push(format!("{} was {what}", port.name));
            notices.extend(Some(text.clone()).filter(|t| !t.is_empty()));
            notices.extend(self.around.after(port, change.action, &change.game).err());
        }
        {
            let mut guard = self.state();
            let state = &mut *guard;
            if let Some(item) = state.items.iter_mut().find(|i| i.port.id == change.id) {
                if let (Outcome::Done(_), Some(new)) = (&outcome, &item.installed) {
                    // What was just installed is the latest there is.
                    let latest = Latest {
                        version: new.version.clone(),
                        published: new.published.clone(),
                    };
                    state.known.latest.insert(change.id.into(), latest);
                }
                item.phase = Phase::Idle;
                item.action = None;
                item.error = error;
            }
            state.active = None;
        }
        self.settled.notify_all();
        if !notices.is_empty() {
            self.notice(notices.join("\n"));
        }
        self.changed();
        self.start_next();
    }

    pub fn cancel(&self, id: &str) {
        {
            let mut state = self.state();
            let Some(item) = state.item_mut(id) else {
                return;
            };
            if item.phase == Phase::Queued {
                item.phase = Phase::Idle;
                state.queue.retain(|c| c.id != id);
            } else if let Some(active) = &state.active
                && active.cancellable
                && active.id == id
            {
                let _ = active.cancel.send(true);
            }
        }
        self.changed();
    }

    /// Rift is quitting: a download is cancelled and cleaned up. Blocks until
    /// then.
    pub fn shut_down(&self) {
        let mut state = self.state();
        state.closing = true;
        state.queue.clear();
        let Some(active) = &state.active else { return };
        let _ = active.cancel.send(true);
        let _ = self
            .settled
            .wait_timeout_while(state, Duration::from_secs(10), |s| s.active.is_some());
    }
}

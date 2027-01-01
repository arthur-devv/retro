//! Every emulator Rift knows: what is installed, what is missing or old, and
//! one change at a time to that.

use std::collections::{HashSet, VecDeque};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::watch;
use ts_rs::TS;

use super::host::Host;
use super::installation::{
    Installation, accepts_firmware, firmware_path, has_firmware, identify, is_running, locate,
    resolve,
};
use super::jobs::{Job, Outcome, Progress, describe};
use super::registry::{self, Emulator, Location, Source};
use super::releases::{self, Latest, Query};
use super::{package, payload, version};
use crate::appimage::Outside;
use crate::engine::{Event, Sink};
use crate::launch::{self, Command};
use crate::network::Network;
use crate::session;
use crate::state_file::{self, Object};

// ── what the interface sees ──────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum EmulatorStatus {
    /// Nothing here can install it.
    Unsupported,
    Missing,
    Queued,
    Downloading,
    Installing,
    Failed,
    UpdateAvailable,
    Installed,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct SourceChoice {
    pub source: Source,
    pub label: String,
    /// What it is called there.
    pub package: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareView {
    pub name: String,
    pub help: String,
    pub required: bool,
    pub present: bool,
    pub can_import: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct FolderView {
    pub label: String,
    pub note: String,
    /// False when it is not one folder, but beside each game.
    pub fixed: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EmulatorView {
    pub id: String,
    pub name: String,
    pub consoles: String,
    pub status: EmulatorStatus,
    pub status_text: String,
    /// More about the status, or why it failed.
    pub detail: String,
    pub installed: bool,
    pub busy: bool,
    /// Something in the library needs it.
    pub required: bool,
    /// Empty when it is not installed.
    pub installed_version: String,
    pub latest_version: String,
    /// Where the installed copy came from.
    pub source: String,
    /// Of a download, from 0 to 1.
    pub progress: Option<f64>,
    pub can_cancel: bool,
    pub can_uninstall: bool,
    /// Where it can be installed from here, the best first.
    pub sources: Vec<SourceChoice>,
    pub firmware: Vec<FirmwareView>,
    pub firmware_status: String,
    /// It takes a package to install, instead of only offering a menu for it.
    pub installs_packages: bool,
    pub folders: Vec<FolderView>,
    pub limitations: String,
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Emulators {
    pub items: Vec<EmulatorView>,
    pub installed: u32,
    pub updates: u32,
    pub required_missing: u32,
    pub checking: bool,
    pub auto_check: bool,
    pub fullscreen: bool,
    /// Copy the saves before and after playing.
    pub back_up_saves: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Install,
    Update,
    Uninstall,
}

/// Something to ask a plan for. The first three are about one emulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Wish {
    Install,
    Update,
    Uninstall,
    AllMissing,
    AllRequired,
    AllUpdates,
}

/// What would happen, to be agreed to and handed back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Plan {
    pub action: Action,
    pub ids: Vec<String>,
    pub source: Option<Source>,
    pub title: String,
    pub body: String,
    /// Empty when there is nothing to do but read.
    pub button: String,
    /// Ask before doing it.
    pub confirm: bool,
}

// ── state ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Phase {
    Idle,
    Queued,
    Downloading {
        received: u64,
        total: u64,
        speed: u64,
    },
    Installing,
}

impl From<Progress> for Phase {
    fn from(progress: Progress) -> Self {
        match progress {
            Progress::Installing => Self::Installing,
            Progress::Downloading {
                received,
                total,
                speed,
            } => Self::Downloading {
                received,
                total,
                speed,
            },
        }
    }
}

pub(crate) fn status_text(status: EmulatorStatus, action: Option<Action>) -> &'static str {
    match status {
        EmulatorStatus::Unsupported => "Unsupported",
        EmulatorStatus::Missing => "Not installed",
        EmulatorStatus::Queued => "Queued",
        EmulatorStatus::Downloading => "Downloading",
        EmulatorStatus::Installing => match action {
            Some(Action::Uninstall) => "Removing",
            Some(Action::Update) => "Updating",
            _ => "Installing",
        },
        EmulatorStatus::Failed => "Failed",
        EmulatorStatus::UpdateAvailable => "Update available",
        EmulatorStatus::Installed => "Installed",
    }
}

struct Item {
    player: &'static Emulator,
    installation: Option<Installation>,
    /// Which of its firmware is there.
    firmware: Vec<bool>,
    latest: Option<Latest>,
    phase: Phase,
    /// The last change that was asked for, for trying it again.
    action: Option<Action>,
    from: Option<Source>,
    cancellable: bool,
    error: String,
    required: bool,
}

#[derive(Debug, Clone)]
struct Change {
    action: Action,
    source: Source,
    ids: Vec<String>,
}

struct Active {
    ids: Vec<String>,
    cancellable: bool,
    cancel: watch::Sender<bool>,
}

struct State {
    items: Vec<Item>,
    queue: VecDeque<Change>,
    active: Option<Active>,
    auto_check: bool,
    fullscreen: bool,
    back_up_saves: bool,
    checked: Option<DateTime<Utc>>,
    checking: bool,
    /// Someone waits for the result of the check.
    asked: bool,
    check_after_refresh: bool,
    /// Only the last of several refreshes counts.
    generation: u64,
    closing: bool,
}

pub struct Manager {
    host: Host,
    settings: PathBuf,
    network: Arc<dyn Network>,
    sink: Sink,
    state: Mutex<State>,
    settled: Condvar,
}

impl Item {
    fn installed(&self) -> bool {
        self.installation.is_some()
    }
    fn busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    fn set_installation(&mut self, installation: Option<Installation>, host: &Host) {
        let firmware = &self.player.firmware;
        self.firmware = firmware
            .iter()
            .map(|f| {
                installation
                    .as_ref()
                    .is_some_and(|i| has_firmware(f, i, host))
            })
            .collect();
        self.installation = installation;
    }

    fn manual_folder(&self, host: &Host) -> Option<PathBuf> {
        (host.os == "windows" && self.player.methods.is_empty() && !self.installed())
            .then(|| host.store.join(&self.player.id))
    }

    /// The first place it can be installed from here, or why there is none.
    fn preferred_source(&self, host: &Host) -> Result<Source, String> {
        if host.os == "windows" && self.player.methods.is_empty() {
            return Err(format!(
                "Extract all files, including {}, into {} or add the emulator folder to PATH. Then select Check for updates.",
                self.player.executables[0],
                host.store.join(&self.player.id).display()
            ));
        }
        let mut reasons = Vec::new();
        for method in &self.player.methods {
            match host.supports(method.source) {
                Ok(()) => return Ok(method.source),
                Err(why) if !reasons.contains(&why) => reasons.push(why),
                Err(_) => {}
            }
        }
        Err(reasons.join(" "))
    }

    fn update_available(&self) -> bool {
        let (Some(have), Some(latest)) = (&self.installation, &self.latest) else {
            return false;
        };
        if have.source != latest.source {
            return false;
        }
        if have.source == Source::Upstream && !latest.published.is_empty() {
            return latest.published > have.published;
        }
        !have.version.is_empty() && version::compare(&have.version, &latest.version).is_lt()
    }

    fn status(&self, host: &Host) -> EmulatorStatus {
        match self.phase {
            Phase::Queued => EmulatorStatus::Queued,
            Phase::Downloading { .. } => EmulatorStatus::Downloading,
            Phase::Installing => EmulatorStatus::Installing,
            Phase::Idle if !self.error.is_empty() => EmulatorStatus::Failed,
            Phase::Idle if self.update_available() => EmulatorStatus::UpdateAvailable,
            Phase::Idle if self.installed() => EmulatorStatus::Installed,
            Phase::Idle if self.preferred_source(host).is_ok() => EmulatorStatus::Missing,
            Phase::Idle => EmulatorStatus::Unsupported,
        }
    }

    fn detail(&self, host: &Host) -> String {
        match self.phase {
            Phase::Downloading {
                received,
                total,
                speed,
            } => describe(received, total, speed),
            Phase::Installing if !self.cancellable && self.from != Some(Source::Upstream) => {
                "Waiting for the package manager. It cannot be interrupted safely.".into()
            }
            Phase::Installing | Phase::Queued => String::new(),
            Phase::Idle if !self.error.is_empty() || self.installed() => self.error.clone(),
            Phase::Idle => self.preferred_source(host).err().unwrap_or_default(),
        }
    }

    /// With the path of each that is one folder.
    fn folders(&self, host: &Host) -> Vec<(FolderView, Option<PathBuf>)> {
        if let Some(path) = self.manual_folder(host) {
            let view = FolderView {
                label: "Installation folder".into(),
                note: path.display().to_string(),
                fixed: true,
            };
            return vec![(view, Some(path))];
        }
        let Some(installation) = &self.installation else {
            return vec![];
        };
        let mut list = Vec::new();
        let mut add = |label: &str, places: &[Location]| {
            for path in places.iter().filter_map(|l| resolve(l, installation, host)) {
                let note = match path.strip_prefix(&host.home) {
                    Ok(rest) if host.os != "windows" => format!("~/{}", rest.display()),
                    _ => path.display().to_string(),
                };
                let view = FolderView {
                    label: label.into(),
                    note,
                    fixed: true,
                };
                list.push((view, Some(path)));
            }
        };
        add("Saves", &self.player.saves);
        add("Save states", &self.player.states);
        add("Settings", &self.player.config);
        add("Controllers", &self.player.controllers);
        if self.player.saves_beside_game {
            let view = FolderView {
                label: "Saves".into(),
                note: "Beside each game".into(),
                fixed: false,
            };
            list.insert(self.player.saves.len(), (view, None));
        }
        list
    }

    fn view(&self, host: &Host) -> EmulatorView {
        let player = self.player;
        let status = self.status(host);
        let consoles: Vec<_> = registry::consoles_of(&player.id)
            .map(|c| c.name.as_str())
            .collect();
        let firmware: Vec<_> = player
            .firmware
            .iter()
            .zip(&self.firmware)
            .map(|(f, present)| FirmwareView {
                name: f.name.clone(),
                help: f.help.clone(),
                required: !f.optional,
                present: *present,
                can_import: self.installed() && !f.import.is_empty(),
            })
            .collect();
        let sources = player.methods.iter();
        EmulatorView {
            id: player.id.clone(),
            name: player.name.clone(),
            consoles: consoles.join(", "),
            status,
            status_text: status_text(status, self.action).into(),
            detail: self.detail(host),
            installed: self.installed(),
            busy: self.busy(),
            required: self.required,
            installed_version: match &self.installation {
                Some(i) if i.version.is_empty() => "Unknown".into(),
                Some(i) => i.version.clone(),
                None => String::new(),
            },
            latest_version: self
                .latest
                .as_ref()
                .map(|l| l.version.clone())
                .unwrap_or_default(),
            source: self
                .installation
                .as_ref()
                .map(|i| i.source.label().into())
                .unwrap_or_default(),
            progress: match self.phase {
                Phase::Downloading {
                    received, total, ..
                } if total > 0 => Some(received as f64 / total as f64),
                _ => None,
            },
            can_cancel: self.phase == Phase::Queued || (self.busy() && self.cancellable),
            can_uninstall: self
                .installation
                .as_ref()
                .is_some_and(|i| i.source != Source::External),
            sources: sources
                .filter(|m| host.supports(m.source).is_ok())
                .map(|m| SourceChoice {
                    source: m.source,
                    label: m.source.label().into(),
                    package: match &m.release {
                        Some(release) => release.repository.clone(),
                        None => m.package.clone(),
                    },
                })
                .collect(),
            firmware_status: if !firmware.iter().any(|f| f.required) {
                if firmware.is_empty() {
                    "Not needed"
                } else {
                    "Optional"
                }
            } else if !self.installed() {
                "Needed"
            } else if firmware.iter().any(|f| f.required && !f.present) {
                "Missing"
            } else {
                "Ready"
            }
            .into(),
            firmware,
            installs_packages: !player.install_package.is_empty(),
            folders: self.folders(host).into_iter().map(|(v, _)| v).collect(),
            limitations: player.limitations.clone(),
            evidence: match player.evidence.as_str() {
                "plays" => "Tested: Rift has started a game or test program in it and returned.",
                "starts" => {
                    "Partly tested: it installs and starts, but running a game is not confirmed."
                }
                _ => "Not tested yet: set up from the project's documentation.",
            }
            .into(),
        }
    }
}

impl State {
    fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.player.id == id)
    }
    fn item_mut(&mut self, id: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.player.id == id)
    }

    fn read_settings(&mut self, settings: &Object) {
        let on = |key: &str| settings.get(key).and_then(Value::as_bool).unwrap_or(true);
        self.auto_check = on("autoCheck");
        self.fullscreen = on("fullscreen");
        // Only when you asked for it.
        self.back_up_saves = settings.get("backUpSaves") == Some(&Value::Bool(true));
        self.checked = settings
            .get("checked")
            .and_then(Value::as_str)
            .and_then(|t| t.parse().ok());
        for item in &mut self.items {
            let entry = settings.get("latest").and_then(|l| l.get(&item.player.id));
            item.latest = entry.and_then(|entry| {
                let text = |key: &str| entry[key].as_str().unwrap_or_default().to_owned();
                Some(Latest {
                    source: serde_json::from_value(entry["source"].clone()).ok()?,
                    version: Some(text("version")).filter(|v| !v.is_empty())?,
                    published: text("published"),
                })
            });
        }
    }

    fn enqueue(&mut self, id: &str, action: Action, source: Source) {
        let Some(item) = self.item_mut(id) else {
            return;
        };
        item.phase = Phase::Queued;
        item.action = Some(action);
        item.from = Some(source);
        item.cancellable = false;
        item.error.clear();
        // Pacman installs share a transaction, and with it one request for
        // permission.
        let shared = self.queue.iter_mut().find(|c| {
            action == Action::Install
                && source == Source::System
                && c.action == action
                && c.source == source
        });
        match shared {
            Some(change) => change.ids.push(id.into()),
            None => self.queue.push_back(Change {
                action,
                source,
                ids: vec![id.into()],
            }),
        }
    }
}

// ── planning ─────────────────────────────────────────────────────────

impl State {
    fn plan(&self, wish: Wish, id: &str, source: Option<Source>, host: &Host) -> Plan {
        match wish {
            Wish::Uninstall => self.plan_uninstall(id),
            Wish::Update => self.plan_update(|i| i.player.id == id),
            Wish::AllUpdates => self.plan_update(|_| true),
            Wish::Install => self.plan_install(|i| i.player.id == id, source, host),
            Wish::AllMissing => self.plan_install(|_| true, None, host),
            Wish::AllRequired => self.plan_install(|i| i.required, None, host),
        }
    }

    fn plan_uninstall(&self, id: &str) -> Plan {
        let mut plan = Plan::empty(Action::Uninstall);
        let Some(item) = self.item(id).filter(|i| !i.busy()) else {
            return plan;
        };
        let Some(installation) = &item.installation else {
            return plan;
        };
        if installation.source == Source::External {
            return plan;
        }
        plan.ids = vec![id.into()];
        plan.confirm = true;
        plan.title = format!("Remove {}?", item.player.name);
        plan.button = "Remove".into();
        plan.say(
            "Your saves, save states, settings, controller profiles and firmware stay where they are.",
        );
        if matches!(installation.source, Source::System | Source::Aur) {
            plan.say(&format!(
                "This removes the package {} for every user of this computer, along with packages only it needs. \
                 Your system will ask for permission.",
                installation.package
            ));
        }
        plan
    }

    fn plan_update(&self, wanted: impl Fn(&Item) -> bool) -> Plan {
        let mut plan = Plan::empty(Action::Update);
        let (mut names, mut with_system) = (Vec::new(), Vec::new());
        let mut aur = false;
        for item in self.items.iter().filter(|i| wanted(i)) {
            if item.busy() || !item.update_available() {
                continue;
            }
            let source = item.installation.as_ref().map(|i| i.source);
            if source == Some(Source::System) {
                with_system.push(item.player.name.as_str());
                continue;
            }
            aur |= source == Some(Source::Aur);
            plan.ids.push(item.player.id.clone());
            names.push(item.player.name.as_str());
        }
        if !names.is_empty() {
            plan.title = match names[..] {
                [name] => format!("Update {name}?"),
                _ => format!("Update {} emulators?", names.len()),
            };
            plan.button = "Update".into();
            if names.len() > 1 {
                plan.say(&format!("{}.", names.join(", ")));
            }
            plan.say("Saves and settings are not touched.");
            if aur {
                plan.say(
                    "AUR packages are build scripts written by other users. They are built without being shown to \
                     you first.",
                );
            }
            plan.confirm = aur || !with_system.is_empty() || names.len() > 1;
        } else if !with_system.is_empty() {
            plan.title = "Update with your system".into();
            plan.confirm = true;
        }
        if !with_system.is_empty() {
            plan.say(&format!(
                "{} came from Arch’s repositories, which only support updating everything together. Run sudo pacman \
                 -Syu to get the new version.",
                with_system.join(", ")
            ));
        }
        plan
    }

    fn plan_install(
        &self,
        wanted: impl Fn(&Item) -> bool,
        chosen: Option<Source>,
        host: &Host,
    ) -> Plan {
        let mut plan = Plan::empty(Action::Install);
        plan.source = chosen;
        let mut names: Vec<(Source, &str)> = Vec::new();
        let mut unavailable = Vec::new();
        for item in self.items.iter().filter(|i| wanted(i)) {
            if item.busy() || item.installed() {
                continue;
            }
            let name = item.player.name.as_str();
            let from = match chosen {
                None => item.preferred_source(host),
                Some(source) if item.player.method(source).is_none() => {
                    Err("It is not offered there.".into())
                }
                Some(source) => host.supports(source).map(|()| source).map_err(String::from),
            };
            match from {
                Ok(source) => {
                    plan.ids.push(item.player.id.clone());
                    names.push((source, name));
                }
                Err(why) => unavailable.push(format!("{name}: {why}")),
            }
        }
        if names.is_empty() {
            plan.confirm = !unavailable.is_empty();
            plan.title = "Nothing to install".into();
            plan.body = unavailable.join("\n\n");
            return plan;
        }
        plan.title = match names[..] {
            [(_, name)] => format!("Install {name}?"),
            _ => format!("Install {} emulators?", names.len()),
        };
        plan.button = "Install".into();
        let from = |source: Source| {
            let names: Vec<_> = names
                .iter()
                .filter(|(s, _)| *s == source)
                .map(|(_, name)| *name)
                .collect();
            (!names.is_empty()).then(|| names.join(", "))
        };
        if let Some(names) = from(Source::System) {
            plan.say(&format!(
                "From Arch’s repositories: {names}. These are installed for the whole computer, so your system will \
                 ask for permission."
            ));
        }
        if let Some(names) = from(Source::Upstream) {
            plan.say(&format!(
                "Official release: {names}. Rift checks each download against its published checksum and keeps it in \
                 your home folder."
            ));
        }
        if let Some(names) = from(Source::Flatpak) {
            plan.say(&format!(
                "From Flathub: {names}. Installed for your user account. The first one also downloads a shared \
                 runtime."
            ));
        }
        if let Some(names) = from(Source::Aur) {
            plan.say(&format!(
                "From the AUR: {names}. AUR packages are build scripts written by other users, and they are built \
                 without being shown to you first. Read them at aur.archlinux.org before you agree. Your system will \
                 ask for permission."
            ));
        }
        for reason in &unavailable {
            plan.say(&format!("Skipped – {reason}"));
        }
        // One download into the home folder needs no second question.
        let system = |(s, _): &(Source, _)| matches!(s, Source::System | Source::Aur);
        plan.confirm = names.len() > 1 || names.iter().any(system);
        plan
    }
}

impl Plan {
    fn empty(action: Action) -> Self {
        Self {
            action,
            ids: vec![],
            source: None,
            title: String::new(),
            body: String::new(),
            button: String::new(),
            confirm: false,
        }
    }
    fn say(&mut self, paragraph: &str) {
        if !self.body.is_empty() {
            self.body += "\n\n";
        }
        self.body += paragraph;
    }
}

// ── the manager ──────────────────────────────────────────────────────

impl Manager {
    pub fn new(host: Host, settings: PathBuf, network: Arc<dyn Network>, sink: Sink) -> Arc<Self> {
        let items = registry::emulators().iter().map(|player| Item {
            player,
            installation: None,
            firmware: vec![false; player.firmware.len()],
            latest: None,
            phase: Phase::Idle,
            action: None,
            from: None,
            cancellable: false,
            error: String::new(),
            required: false,
        });
        let mut state = State {
            items: items.collect(),
            queue: VecDeque::new(),
            active: None,
            auto_check: true,
            fullscreen: true,
            back_up_saves: false,
            checked: None,
            checking: false,
            asked: false,
            check_after_refresh: false,
            generation: 0,
            closing: false,
        };
        state.read_settings(&state_file::read(&settings).unwrap_or_default());
        for item in &mut state.items {
            item.set_installation(locate(item.player, &host), &host);
        }
        Arc::new(Self {
            host,
            settings,
            network,
            sink,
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
        let emulators = self.view();
        (self.sink)(Event::EmulatorsChanged { emulators });
    }

    pub fn view(&self) -> Emulators {
        let state = self.state();
        let count =
            |test: &dyn Fn(&Item) -> bool| state.items.iter().filter(|i| test(i)).count() as u32;
        Emulators {
            items: state.items.iter().map(|i| i.view(&self.host)).collect(),
            installed: count(&Item::installed),
            updates: count(&Item::update_available),
            required_missing: count(&|i| i.required && !i.installed()),
            checking: state.checking,
            auto_check: state.auto_check,
            fullscreen: state.fullscreen,
            back_up_saves: state.back_up_saves,
        }
    }

    /// The name of an emulator that must not be started now.
    pub fn busy(&self, id: &str) -> Option<&'static str> {
        let state = self.state();
        let item = state.item(id).filter(|i| i.busy())?;
        Some(&item.player.name)
    }

    pub fn set_required(&self, ids: &HashSet<String>) {
        for item in &mut self.state().items {
            item.required = ids.contains(&item.player.id);
        }
        self.changed();
    }

    // ── settings ─────────────────────────────────────────────────────

    fn save(&self, edit: impl FnOnce(&mut Object)) {
        match state_file::update(&self.settings, edit) {
            // The other application may have changed something else.
            Ok(settings) => self.state().read_settings(&settings),
            Err(e) => {
                log::error!("emulators.json: {e}");
                self.notice("Could not save emulator preferences (emulators.json)");
            }
        }
    }

    pub fn auto_check(&self) -> bool {
        self.state().auto_check
    }

    pub fn set_auto_check(&self, on: bool) {
        self.save(|s| drop(s.insert("autoCheck".into(), on.into())));
        self.changed();
    }

    pub fn backs_up_saves(&self) -> bool {
        self.state().back_up_saves
    }

    pub fn set_back_up_saves(&self, on: bool) {
        self.save(|s| drop(s.insert("backUpSaves".into(), on.into())));
    }

    pub fn set_fullscreen(&self, on: bool) {
        self.save(|s| drop(s.insert("fullscreen".into(), on.into())));
        self.changed();
    }

    // ── looking ──────────────────────────────────────────────────────

    /// Clean up after an interrupted update, see what is installed, and
    /// check for updates when that is due. Call it once, inside a runtime.
    pub fn begin(self: &Arc<Self>) {
        if self.host.store.is_dir()
            && let Ok(_lock) = payload::lock(&self.host.store)
        {
            for player in registry::emulators() {
                payload::recover(&self.host.store, &player.id);
            }
        }
        {
            // Once a day, and only when there is something to update.
            let mut state = self.state();
            let due = state
                .checked
                .is_none_or(|t| (Utc::now() - t).num_hours() >= 24);
            state.check_after_refresh =
                state.auto_check && due && state.items.iter().any(Item::installed);
        }
        self.refresh();
    }

    fn locate_all(&self) {
        for item in &mut self.state().items {
            let mut found = locate(item.player, &self.host);
            // Keep what the package manager said last time while it is asked
            // again, so versions do not blink.
            if let (Some(new), Some(old)) = (&found, &item.installation)
                && new.program == old.program
                && (new.source == Source::External
                    || (new.source == Source::Flatpak && old.source == Source::Flatpak))
            {
                found = item.installation.clone();
            }
            item.set_installation(found, &self.host);
        }
    }

    /// Look again at what is installed.
    pub fn refresh(self: &Arc<Self>) {
        self.locate_all();
        self.changed();
        let generation = {
            let mut state = self.state();
            state.generation += 1;
            state.generation
        };
        let this = self.clone();
        tokio::spawn(async move {
            let (ids, mut found): (Vec<_>, Vec<_>) = registry::emulators()
                .iter()
                .filter_map(|e| Some((e.id.as_str(), locate(e, &this.host)?)))
                .unzip();
            identify(&mut found, &this.host).await;
            let check = {
                let mut state = this.state();
                if state.generation != generation {
                    return;
                }
                let mut found: std::collections::HashMap<_, _> =
                    ids.into_iter().zip(found).collect();
                for item in &mut state.items {
                    item.set_installation(found.remove(item.player.id.as_str()), &this.host);
                }
                std::mem::take(&mut state.check_after_refresh)
            };
            this.changed();
            if check {
                this.check(true);
            }
        });
    }

    pub fn check_for_updates(self: &Arc<Self>) {
        // The user may have installed an emulator while the page was open.
        self.refresh();
        self.state().asked = true;
        self.check(false);
    }

    fn check(self: &Arc<Self>, installed_only: bool) {
        let queries: Vec<_> = {
            let mut state = self.state();
            if std::mem::replace(&mut state.checking, true) {
                return;
            }
            let items = state.items.iter();
            items
                .filter_map(|item| {
                    let installed = item.installation.as_ref();
                    if installed_only && installed.is_none() {
                        return None;
                    }
                    let source = match installed {
                        Some(i) => i.source,
                        None => item.preferred_source(&self.host).ok()?,
                    };
                    // An installed package can differ from the one Rift
                    // would pick.
                    let package = installed
                        .map(|i| i.package.as_str())
                        .filter(|p| !p.is_empty())
                        .or_else(|| item.player.package(source))?;
                    // The AUR cannot say what a -git package would build today.
                    let unknown = source == Source::Aur && package.ends_with("-git");
                    (!unknown).then(|| Query {
                        id: item.player.id.clone(),
                        source,
                        package: package.into(),
                    })
                })
                .collect()
        };
        self.changed();
        let this = self.clone();
        tokio::spawn(async move {
            let (found, outcome) = releases::check(this.network.clone(), queries).await;
            this.checked(&found, outcome);
        });
    }

    fn checked(&self, found: &[(String, Latest)], outcome: Result<(), String>) {
        self.save(|settings| {
            if outcome.is_ok() {
                let now = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
                settings.insert("checked".into(), now.into());
            }
            let known = settings.entry("latest").or_insert_with(|| json!({}));
            if !known.is_object() {
                *known = json!({});
            }
            for (id, latest) in found {
                known[id] = json!({
                    "source": latest.source,
                    "version": latest.version,
                    "published": latest.published,
                });
            }
        });
        let asked = {
            let mut state = self.state();
            // Also when it could not be saved.
            for (id, latest) in found {
                if let Some(item) = state.item_mut(id) {
                    item.latest = Some(latest.clone());
                }
            }
            state.checking = false;
            std::mem::take(&mut state.asked)
        };
        self.changed();
        if asked {
            let updates = self.view().updates;
            self.notice(match (outcome, updates) {
                (Err(why), _) => why,
                (_, 0) => "Every emulator is up to date".into(),
                (_, 1) => "1 update available".into(),
                (_, n) => format!("{n} updates available"),
            });
        }
    }

    // ── changing ─────────────────────────────────────────────────────

    pub fn plan(&self, wish: Wish, id: &str, source: Option<Source>) -> Plan {
        self.state().plan(wish, id, source, &self.host)
    }

    /// To install these, as far as they are missing.
    pub fn plan_for(&self, ids: &HashSet<String>) -> Plan {
        let wanted = |i: &Item| ids.contains(&i.player.id);
        self.state().plan_install(wanted, None, &self.host)
    }

    /// Do what a plan says, as far as it still applies.
    pub fn run(self: &Arc<Self>, plan: &Plan) {
        if plan.button.is_empty() {
            return;
        }
        {
            let mut state = self.state();
            for id in &plan.ids {
                let Some(item) = state.item(id).filter(|i| !i.busy()) else {
                    continue;
                };
                let source = match (plan.action, &item.installation) {
                    (Action::Install, None) => plan
                        .source
                        .or_else(|| item.preferred_source(&self.host).ok()),
                    (Action::Install, Some(_)) | (_, None) => None,
                    (_, Some(installation)) => Some(installation.source),
                };
                if let Some(source) = source {
                    state.enqueue(id, plan.action, source);
                }
            }
        }
        self.changed();
        self.start_next();
    }

    fn start_next(self: &Arc<Self>) {
        let (change, cancel, job, installed) = {
            let mut state = self.state();
            if state.active.is_some() || state.closing {
                return;
            }
            let Some(change) = state.queue.pop_front() else {
                return;
            };
            let players: Vec<_> = change
                .ids
                .iter()
                .filter_map(|id| registry::emulator(id))
                .collect();
            let installed = state
                .item(&change.ids[0])
                .and_then(|i| i.installation.clone());
            let host = &self.host;
            let job = match (change.action, &installed) {
                (Action::Install, _) => Job::install(&players, change.source, host),
                (Action::Update, Some(i)) => Job::update(players[0], i, host),
                (Action::Uninstall, Some(i)) => Job::remove(players[0], i, host),
                (_, None) => None,
            };
            let cancellable = job.as_ref().is_some_and(Job::can_cancel);
            for id in &change.ids {
                if let Some(item) = state.item_mut(id) {
                    item.cancellable = cancellable;
                    item.phase = Phase::Installing;
                }
            }
            let (sender, cancel) = watch::channel(false);
            state.active = Some(Active {
                ids: change.ids.clone(),
                cancellable,
                cancel: sender,
            });
            (change, cancel, job, installed)
        };
        self.changed();
        let this = self.clone();
        tokio::spawn(async move {
            let running = match &installed {
                Some(i) if change.action != Action::Install => is_running(i, &this.host).await,
                _ => false,
            };
            let outcome = match job {
                _ if running => {
                    let name = registry::emulator(&change.ids[0]).map(|e| e.name.as_str());
                    Outcome::Failed(format!(
                        "{} is running. Close it, then retry.",
                        name.unwrap_or_default()
                    ))
                }
                None => Outcome::Failed("This source is not available here.".into()),
                Some(job) => {
                    let report = |progress| this.progress(&change.ids, progress);
                    job.run(&this.host, &*this.network, cancel, &report).await
                }
            };
            this.settle(&change, &outcome);
        });
    }

    fn progress(&self, ids: &[String], progress: Progress) {
        {
            let mut state = self.state();
            for id in ids {
                if let Some(item) = state.item_mut(id) {
                    item.phase = progress.into();
                }
            }
        }
        self.changed();
    }

    fn settle(self: &Arc<Self>, change: &Change, outcome: &Outcome) {
        let mut done = Vec::new();
        let mut notices = Vec::new();
        {
            let mut state = self.state();
            for id in &change.ids {
                let Some(item) = state.item_mut(id) else {
                    continue;
                };
                let name = item.player.name.as_str();
                item.phase = Phase::Idle;
                item.cancellable = false;
                item.set_installation(locate(item.player, &self.host), &self.host);
                // A command can succeed without leaving anything to start.
                let lost = change.action != Action::Uninstall && !item.installed();
                item.error = match outcome {
                    Outcome::Failed(why) => why.clone(),
                    Outcome::Done(_) if lost => {
                        format!("The installation finished, but {name} was not found afterwards.")
                    }
                    _ => String::new(),
                };
                if !item.error.is_empty() {
                    notices.push(format!("{name}: {}", item.error));
                } else if *outcome != Outcome::Cancelled {
                    item.action = None;
                    done.push(name);
                }
            }
            state.active = None;
        }
        self.settled.notify_all();

        let what = match change.action {
            Action::Install => "installed",
            Action::Update => "updated",
            Action::Uninstall => "removed",
        };
        match (outcome, &done[..]) {
            (Outcome::Done(text), _) if !text.is_empty() => notices.push(text.clone()),
            (_, []) => {}
            (_, [name]) => notices.insert(0, format!("{name} was {what}")),
            (_, names) => notices.insert(0, format!("{} emulators were {what}", names.len())),
        }
        if !notices.is_empty() {
            self.notice(notices.join("\n"));
        }
        self.refresh();
        self.start_next();
    }

    pub fn retry(self: &Arc<Self>, id: &str) {
        {
            let mut state = self.state();
            let Some(item) = state.item_mut(id) else {
                return;
            };
            if item.busy() || item.error.is_empty() {
                return;
            }
            let source = item.installation.as_ref().map(|i| i.source).or(item.from);
            match (item.action, source) {
                // What was found since may have changed what there is to do.
                (Some(action), Some(source)) if (action == Action::Install) != item.installed() => {
                    state.enqueue(id, action, source);
                }
                _ => item.error.clear(),
            }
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
                item.action = None;
                for change in &mut state.queue {
                    change.ids.retain(|i| i != id);
                }
                state.queue.retain(|c| !c.ids.is_empty());
            } else if let Some(active) = &state.active
                && active.cancellable
                && active.ids.iter().any(|i| i == id)
            {
                let _ = active.cancel.send(true);
            }
        }
        self.changed();
    }

    /// Rift is quitting. A download is cancelled and cleaned up, but a change
    /// to the system gets the time it needs rather than being cut off halfway.
    /// Blocks until then.
    pub fn shut_down(&self) {
        let mut state = self.state();
        state.closing = true;
        state.queue.clear();
        let patience = match &state.active {
            None => return,
            Some(active) if active.cancellable => {
                let _ = active.cancel.send(true);
                Duration::from_secs(5)
            }
            Some(_) => Duration::from_secs(10 * 60),
        };
        let _ = self
            .settled
            .wait_timeout_while(state, patience, |s| s.active.is_some());
    }

    // ── using ────────────────────────────────────────────────────────

    /// An emulator that is there and can be started.
    fn ready(&self, id: &str) -> Option<(&'static Emulator, Installation)> {
        let state = self.state();
        let item = state.item(id).filter(|i| !i.busy())?;
        Some((item.player, item.installation.clone()?))
    }

    pub fn open(self: &Arc<Self>, id: &str) {
        let Some((player, installation)) = self.ready(id) else {
            return;
        };
        let command = launch::open_command(player, &installation, &self.host);
        let mut process = tokio::process::Command::new(&command.program);
        process
            .outside()
            .args(&command.arguments)
            .current_dir(&command.directory)
            .envs(command.environment)
            .stdin(Stdio::null());
        #[cfg(unix)]
        process
            // It goes on when Rift is closed from a terminal.
            .process_group(0);
        let child = process.spawn();
        match child {
            Err(e) => self.notice(format!("Could not start {}: {e}", player.name)),
            Ok(mut child) => {
                let this = self.clone();
                tokio::spawn(async move {
                    let _ = child.wait().await;
                    // Firmware may have been chosen in it.
                    this.refresh();
                });
            }
        }
    }

    pub fn website(&self, id: &str) -> Option<&'static str> {
        registry::emulator(id).map(|e| e.website.as_str())
    }

    /// One of the folders the interface lists.
    pub fn folder(&self, id: &str, index: usize) -> Result<PathBuf, String> {
        let state = self.state();
        let item = state.item(id).ok_or("Unknown emulator")?;
        if index == 0
            && let Some(path) = item.manual_folder(&self.host)
        {
            drop(state);
            std::fs::create_dir_all(&path)
                .map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
            return Ok(path);
        }
        let folders = item.folders(&self.host);
        drop(state);
        folders
            .into_iter()
            .nth(index)
            .and_then(|(_, path)| path)
            .and_then(|path| match path.is_file() {
                true => path.parent().map(Path::to_owned),
                false => Some(path),
            })
            .filter(|path| path.is_dir())
            .ok_or_else(|| "This folder appears after the emulator has been used".into())
    }

    /// Hand something over to the emulator. `then` runs when it has closed.
    fn continue_in(self: &Arc<Self>, command: &Command, then: impl FnOnce(&Self) + Send + 'static) {
        match session::start(command, false) {
            Err(e) => self.notice(format!("Could not start {}: {e}", command.name)),
            Ok((_, done)) => {
                self.notice(format!("Continue in {}", command.name));
                let this = self.clone();
                tokio::spawn(async move {
                    done.await;
                    this.refresh();
                    then(&this);
                });
            }
        }
    }

    /// Install a game that comes as a package, in its emulator.
    pub fn install_package(self: &Arc<Self>, id: &str, file: &Path) {
        let Some((player, installation)) = self.ready(id) else {
            return;
        };
        if player.titles.paths.is_empty() || !file.is_file() {
            return;
        }
        let form = &player.install_package;
        let command = launch::handover_command(player, &installation, form, file, &self.host);
        let file = file.to_owned();
        self.continue_in(&command, move |this| {
            // An emulator may refuse a file without showing anything.
            let there = package::read(&file)
                .and_then(|p| p.installed(player, &installation, &this.host))
                .is_some();
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            this.notice(if there {
                format!("Installed in {}. The game can be played now", player.name)
            } else {
                format!("{} did not install {name}", player.name)
            });
        });
    }

    pub fn import_firmware(self: &Arc<Self>, id: &str, index: usize, file: &Path) {
        let Some((player, installation)) = self.ready(id) else {
            return;
        };
        let Some(firmware) = player.firmware.get(index) else {
            return;
        };
        if !accepts_firmware(firmware, file) {
            return self.notice(format!("This does not look like a {} file", firmware.name));
        }
        match firmware.import.as_str() {
            "emulator" => {
                let form = &firmware.import_arguments;
                let host = &self.host;
                let command = launch::handover_command(player, &installation, form, file, host);
                self.continue_in(&command, |_| ());
            }
            "copy" => {
                let Some(place) = firmware_path(firmware, &installation, &self.host) else {
                    return;
                };
                let target = if firmware.import_name.is_empty() {
                    place.join(file.file_name().unwrap_or_default())
                } else {
                    place
                };
                self.notice(match copy_in(file, &target) {
                    Ok(()) => format!("{} imported", firmware.name),
                    Err(why) => why,
                });
                self.locate_all();
                self.changed();
            }
            _ => {}
        }
    }
}

/// Copy a file to where nothing is yet.
fn copy_in(file: &Path, target: &Path) -> Result<(), String> {
    if target.symlink_metadata().is_ok() {
        return Err(format!(
            "There is already a file at {}. Move it first to replace it",
            target.display()
        ));
    }
    // Under another name first, so a full disk cannot leave half a file where
    // the emulator will read it.
    let mut partial = target.as_os_str().to_owned();
    partial.push(".retro-part");
    let partial = PathBuf::from(partial);
    let copy = || {
        fs::create_dir_all(target.parent().unwrap_or(target))?;
        fs::copy(file, &partial)?;
        #[cfg(unix)]
        fs::set_permissions(&partial, fs::Permissions::from_mode(0o600))?;
        fs::rename(&partial, target)
    };
    copy().map_err(|_| {
        let _ = fs::remove_file(&partial);
        format!("Could not copy the file to {}", target.display())
    })
}

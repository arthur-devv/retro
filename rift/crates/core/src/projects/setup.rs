//! What an installed project was given, and what it still needs before it can
//! be played.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::builds::System;
use super::identify;
use super::manifest::{Choice, Input, Manifest, Paths, may_set, windows_path};
use super::program::{Form, form};
use super::{store, values};
use crate::emulators::host::Host;
use crate::emulators::payload;
use crate::launch::Command;
use crate::native::{Runner, steam_roots, windows_command, windows_runners};
use crate::ports::copy::{CopyCheck, Verdict, hex};
use crate::saves::{Place, Root};
use crate::state_file::{read_limited, write_atomic};

const FILE: &str = "setup.json";
/// The setup file as it is in the release.
pub const MANIFEST: &str = "recomplauncher.json";
/// Where the project's own things are when it asks. Never inside its program
/// folder, so nothing that is replaced there takes a save with it.
const DATA: &str = "data";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// GitHub's number of the repository, which stays when it is renamed.
    pub repository: u64,
    pub name: String,
    pub title: String,
    pub published: String,
    pub system: System,
    /// It came as an AppImage and starts from what was in there.
    pub image: bool,
    /// Your files, by input.
    pub inputs: BTreeMap<String, PathBuf>,
    /// Options of the preparation that you turned on or off.
    pub options: BTreeMap<String, bool>,
    /// Settings that are given on the command line.
    pub choices: BTreeMap<String, String>,
    /// What the last preparation was made from.
    pub prepared: String,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            repository: 0,
            name: String::new(),
            title: String::new(),
            published: String::new(),
            system: System::Linux,
            image: false,
            inputs: BTreeMap::new(),
            options: BTreeMap::new(),
            choices: BTreeMap::new(),
            prepared: String::new(),
        }
    }
}

/// The folder of a project. The number keeps two of the same name apart.
pub fn slug(name: &str, repository: u64) -> String {
    let short = name.rsplit('/').next().unwrap_or_default().to_lowercase();
    let short: String = short
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    format!("{}-{repository}", short.trim_matches('-'))
}

/// One that is installed here.
#[derive(Debug, Clone)]
pub struct Installed {
    pub slug: String,
    pub setup: Setup,
    pub manifest: Option<Manifest>,
    pub program: PathBuf,
    pub version: String,
}

/// What is missing before it can be played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Need {
    /// A file, by input.
    Input(String),
    /// Something has to be agreed to, by option.
    Consent(String),
    Preparation,
}

pub fn root(host: &Host, slug: &str) -> PathBuf {
    store(host).join(slug)
}

impl Setup {
    pub fn read(folder: &Path) -> Option<Self> {
        let bytes = read_limited(&folder.join(FILE), 1024 * 1024).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn write(&self, folder: &Path) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(&folder.join(FILE), &text, 0o600)
            .map_err(|e| format!("Could not write to {}: {e}", folder.display()))
    }
}

pub fn read_manifest(app: &Path) -> Option<Result<Manifest, String>> {
    let bytes = read_limited(&app.join(MANIFEST), super::manifest::LIMIT).ok()?;
    Some(Manifest::parse(&bytes))
}

/// Everything installed, by the number of its repository.
pub fn installed(host: &Host) -> BTreeMap<u64, Installed> {
    let folders = std::fs::read_dir(store(host))
        .into_iter()
        .flatten()
        .flatten();
    folders
        .filter_map(|e| {
            let slug = e.file_name().to_str()?.to_owned();
            let one = Installed::read(host, &slug)?;
            Some((one.setup.repository, one))
        })
        .collect()
}

/// Does this choice exist on this computer?
pub fn applies(choice: &Choice, windows: bool, host: &Host) -> bool {
    // The program decides: one for Windows gets what Windows would.
    let os = if windows { "windows" } else { "linux" };
    if !choice.os.is_empty()
        && !choice
            .os
            .iter()
            .any(|o| o == os || (host.os != "windows" && o == "linux"))
    {
        return false;
    }
    let vendor = match choice.gpu.as_str() {
        "nvidia" => "0x10de",
        "amd" => "0x1002",
        _ => return choice.gpu.is_empty(),
    };
    let cards = std::fs::read_dir(host.sys.join("class/drm"));
    cards.into_iter().flatten().flatten().any(|card| {
        let id = std::fs::read_to_string(card.path().join("device/vendor"));
        id.is_ok_and(|id| id.trim() == vendor)
    })
}

impl Installed {
    pub fn read(host: &Host, slug: &str) -> Option<Self> {
        let folder = root(host, slug);
        let setup = Setup::read(&folder)?;
        let there = payload::read(&folder.join("app"))?;
        Some(Self {
            slug: slug.into(),
            setup,
            manifest: read_manifest(&folder.join("app")).and_then(Result::ok),
            program: there.program,
            version: there.version,
        })
    }

    pub fn windows(&self) -> bool {
        self.setup.system == System::Windows
    }

    pub fn app(&self, host: &Host) -> PathBuf {
        root(host, &self.slug).join("app")
    }
    pub fn data(&self, host: &Host) -> PathBuf {
        root(host, &self.slug).join(DATA)
    }
    pub fn prefix(&self, host: &Host) -> PathBuf {
        root(host, &self.slug).join("prefix")
    }

    pub fn paths(&self, host: &Host) -> Paths {
        let (app, data) = (self.app(host), self.data(host));
        let mut paths = Paths {
            install: app,
            data,
            home: host.home.clone(),
            documents: host.documents(),
            local: host.data_home.clone(),
            config: host.config_home.clone(),
            appdata: host.data_home.clone(),
            inputs: BTreeMap::new(),
            windows: self.windows(),
        };
        if host.os == "windows" {
            paths.appdata = host.config_home.clone();
        } else if self.windows() {
            // What Windows calls its folders is inside the prefix.
            let mut user = self.prefix(host).join("pfx/drive_c/users/steamuser");
            if self.runner(host).is_some_and(|(r, _)| r == Runner::Wine) {
                let name = std::env::var("USER").unwrap_or_default();
                user = self.prefix(host).join("drive_c/users").join(name);
            }
            paths.documents = user.join("Documents");
            paths.local = user.join("AppData/Local");
            paths.config = user.join("AppData/Roaming");
            paths.appdata = paths.config.clone();
            paths.home = user;
        }
        if let Some(manifest) = &self.manifest {
            for input in &manifest.inputs {
                if let Some(file) = self.given(input, &paths) {
                    paths.inputs.insert(input.id.clone(), file);
                }
            }
        }
        paths
    }

    /// Where an input is for the project: where it was put, or your own file.
    fn given(&self, input: &Input, paths: &Paths) -> Option<PathBuf> {
        let own = self.setup.inputs.get(&input.id)?;
        if let Some(place) = place_of(input, own) {
            return Some(paths.install.join(place));
        }
        // A disc in several files is its data, unless the sheet is asked for.
        let sheet = crate::artwork::suffix(own);
        let named = input.label.to_lowercase().contains(&format!(".{sheet}"));
        let listed = input.formats.iter().flat_map(|f| &f.extensions);
        let listed = listed.into_iter().any(|e| e.eq_ignore_ascii_case(&sheet));
        if matches!(&*sheet, "cue" | "gdi") && !named && !listed {
            return identify::tracks(own).into_iter().next();
        }
        Some(own.clone())
    }

    /// The inputs of a game that count now, and whether it cannot go without.
    pub fn asked(&self, game: &str) -> Vec<(&Input, bool)> {
        let Some(manifest) = &self.manifest else {
            return vec![];
        };
        let inputs = manifest.inputs_of(game);
        // Some are only for one kind of file.
        let mut conditional = BTreeSet::new();
        let mut wanted = BTreeSet::new();
        for input in &inputs {
            for format in &input.formats {
                conditional.extend(format.requires.iter().map(String::as_str));
                if let Some(file) = self.setup.inputs.get(&input.id) {
                    let alone = Input {
                        formats: vec![format.clone()],
                        ..Default::default()
                    };
                    if identify::accepts(&alone, file) {
                        wanted.extend(format.requires.iter().map(String::as_str));
                    }
                }
            }
        }
        inputs
            .into_iter()
            .filter(|i| !conditional.contains(i.id.as_str()) || wanted.contains(i.id.as_str()))
            .map(|i| (i, !i.optional))
            .collect()
    }

    pub fn options(&self, host: &Host) -> Vec<(&Choice, bool)> {
        let prepare = self.manifest.as_ref().and_then(|m| m.prepare.as_ref());
        let options = prepare.into_iter().flat_map(|p| &p.options);
        options
            .filter(|o| applies(o, self.windows(), host))
            .map(|o| {
                // Nobody agrees to a licence for you.
                let default = o.license.is_none() && o.on.unwrap_or(true);
                (o, self.setup.options.get(&o.id).copied().unwrap_or(default))
            })
            .collect()
    }

    /// Many get the tools they build with, and a setup file has no word for
    /// that. You can forbid it.
    pub fn goes_online(&self) -> bool {
        self.setup.options.get(ONLINE).copied().unwrap_or(true)
    }

    /// Names what a preparation is made from. Another one is due when it changes.
    pub fn recipe(&self, game: &str, host: &Host) -> String {
        let mut text = format!("{}\n{}\n", self.version, self.setup.published);
        for (input, _) in self.asked(game) {
            if let Some(file) = self.setup.inputs.get(&input.id) {
                text += &format!("{}={}\n", input.id, file.display());
            }
        }
        for (option, on) in self.options(host) {
            text += &format!("{}={on}\n", option.id);
        }
        hex(&Sha256::digest(text))
    }

    fn done(&self, paths: &Paths) -> bool {
        let prepare = self.manifest.as_ref().and_then(|m| m.prepare.as_ref());
        prepare.is_none_or(|p| {
            let mut done = p.done.iter();
            done.all(|d| paths.resolve(d).is_some_and(|d| d.exists()))
        })
    }

    fn mentions(&self, id: &str, game: &str) -> bool {
        let Some(manifest) = &self.manifest else {
            return false;
        };
        let token = format!("{{input:{id}}}");
        let own = manifest.title(game).into_iter().flat_map(|t| &t.args);
        let mut words = manifest
            .start
            .args
            .iter()
            .chain(manifest.start.env.values())
            .chain(own);
        words.any(|w| w.contains(&token) || (id == "game" && w.contains("{game}")))
            || (id == "game" && manifest.config.iter().any(|c| !c.game_path.is_empty()))
    }

    /// Everything that is missing, in the order it has to be dealt with.
    pub fn needs(&self, game: &str, host: &Host) -> Vec<Need> {
        let Some(manifest) = &self.manifest else {
            return vec![];
        };
        let paths = self.paths(host);
        let prepares = manifest.prepare.is_some();
        let current = self.setup.prepared == self.recipe(game, host) && self.done(&paths);
        // What was made from your copy may not need it any more.
        let kept = prepares && !self.setup.prepared.is_empty() && self.done(&paths);
        let mut needs = Vec::new();
        for (input, required) in self.asked(game) {
            let own = self.setup.inputs.get(&input.id);
            let there = own.is_some_and(|f| f.exists());
            let spare = kept
                && !self.mentions(&input.id, game)
                && (current || manifest.prepare.as_ref().is_some_and(|p| p.keeps_copy));
            let placed = own.is_some_and(|f| place_of(input, f).is_some());
            if (required || own.is_some()) && !there && !spare && !(placed && current) {
                needs.push(Need::Input(input.id.clone()));
            }
        }
        for (option, on) in self.options(host) {
            if option.required && !on {
                needs.push(Need::Consent(option.id.clone()));
            }
        }
        let places = manifest.inputs.iter().any(|input| {
            let own = self.setup.inputs.get(&input.id);
            own.and_then(|f| place_of(input, f))
                .is_some_and(|p| !paths.install.join(p).exists())
        });
        if (prepares && !current) || places {
            needs.push(Need::Preparation);
        }
        needs
    }

    /// Whether your file is what an input asks for.
    pub fn check(input: &Input, file: &Path) -> CopyCheck {
        if matches!(
            input.role,
            super::manifest::Role::Key | super::manifest::Role::Other
        ) {
            let fits = file.exists() && identify::accepts(input, file);
            return CopyCheck {
                verdict: if fits {
                    Verdict::Unknown
                } else {
                    Verdict::Refused
                },
                text: if fits {
                    "The project checks this itself.".into()
                } else {
                    "This is not the kind of file it takes.".into()
                },
            };
        }
        identify::check(input, file)
    }

    // ── programs ─────────────────────────────────────────────────────

    /// The first of these that is in the release and runs on its system.
    fn pick(&self, programs: &[String], host: &Host) -> Option<PathBuf> {
        let app = self.app(host);
        let paths = self.paths(host);
        let there = programs.iter().filter_map(|p| {
            if self.setup.image && p.to_lowercase().ends_with(".appimage") {
                return Some(app.join("AppRun"));
            }
            Some(paths.resolve(p)?).filter(|p| p.is_file())
        });
        let there: Vec<_> = there.collect();
        let fits = |p: &&PathBuf| super::program::runs_on(form(p), self.setup.system);
        there.iter().find(fits).cloned()
    }

    /// What starts the game.
    pub fn starter(&self, host: &Host) -> PathBuf {
        let start = self.manifest.as_ref().map(|m| &m.start.program);
        start
            .and_then(|p| self.pick(p, host))
            .unwrap_or_else(|| self.program.clone())
    }

    /// Proton or Wine, and where it is.
    pub fn runner(&self, host: &Host) -> Option<(Runner, String)> {
        let first = windows_runners(host).into_iter().next()?;
        Some((first.runner, first.path))
    }

    /// What every program of the project gets to know.
    fn environment(&self, own: &BTreeMap<String, String>, paths: &Paths) -> Vec<(String, String)> {
        let data = if paths.windows {
            windows_path(&paths.data)
        } else {
            paths.data.to_string_lossy().into_owned()
        };
        // The names the format documents, whichever launcher it is.
        let mut all = vec![
            ("RECOMPLAUNCHER".to_owned(), "1".to_owned()),
            (
                "RECOMPLAUNCHER_VERSION".into(),
                env!("CARGO_PKG_VERSION").into(),
            ),
            ("RECOMPLAUNCHER_MODE".into(), "desktop".into()),
            ("RECOMPLAUNCHER_PAD".into(), "xbox".into()),
            ("RECOMPLAUNCHER_DATA".into(), data),
        ];
        for (name, value) in own.iter().filter(|(name, _)| may_set(name)) {
            if let Some(value) = paths.fill(value) {
                all.push((name.clone(), value));
            }
        }
        all
    }

    fn image_environment(&self, program: &Path, app: &Path) -> Vec<(String, String)> {
        if !self.setup.image {
            return vec![];
        }
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let mut all = vec![
            ("APPDIR".to_owned(), text(app)),
            ("OWD".into(), text(program.parent().unwrap_or(app))),
        ];
        if program == app.join("AppRun") {
            all.push(("ARGV0".into(), "AppRun".into()));
            return all;
        }
        let folders = [
            "lib",
            "lib64",
            "usr/lib",
            "usr/lib64",
            "usr/lib/x86_64-linux-gnu",
        ];
        let folders = folders
            .map(|f| app.join(f))
            .into_iter()
            .filter(|f| f.is_dir());
        let folders: Vec<_> = folders.map(|f| text(&f)).collect();
        if !folders.is_empty() {
            all.push(("LD_LIBRARY_PATH".into(), folders.join(":")));
        }
        all
    }

    /// The command that plays `game`, one of several in the release or "".
    pub fn command(&self, game: &str, host: &Host) -> Result<Command, String> {
        if host.os == "windows" && !self.windows() {
            return Err("This project needs a Windows build.".into());
        }
        let paths = self.paths(host);
        let folder = |p: &Path| {
            std::fs::create_dir_all(p).map_err(|e| format!("Could not create {}: {e}", p.display()))
        };
        folder(&paths.data)?;
        let program = self.starter(host);
        let mut command = Command {
            directory: program.parent().unwrap_or(&paths.install).to_owned(),
            name: self.setup.title.clone(),
            environment: self.image_environment(&program, &paths.install),
            program,
            ..Default::default()
        };
        if let Some(manifest) = &self.manifest {
            command.arguments = paths.fill_all(&manifest.start.args);
            if let Some(title) = manifest.title(game) {
                command.arguments.extend(paths.fill_all(&title.args));
                command.name = title.name.clone();
            }
            command.arguments.extend(self.chosen_arguments());
            command
                .environment
                .extend(self.environment(&manifest.start.env, &paths));
            command.exits = manifest
                .exit_codes
                .iter()
                .filter_map(|(code, why)| {
                    let why = if why == "ok" { "" } else { why };
                    Some((code.parse().ok()?, why.to_owned()))
                })
                .collect();
        } else {
            command
                .environment
                .extend(self.environment(&BTreeMap::new(), &paths));
        }
        if self.windows() {
            let (runner, proton) = self.runner(host).ok_or(NO_RUNNER)?;
            let prefix = self.prefix(host);
            command = windows_command(command, runner, &proton, &prefix, host)?;
        }
        Ok(command)
    }

    fn chosen_arguments(&self) -> Vec<String> {
        let mut all = Vec::new();
        let settings = self.manifest.iter().flat_map(|m| &m.settings);
        for setting in settings.filter(|s| s.place == "args") {
            let Some(chosen) = self.setup.choices.get(&setting.id) else {
                continue;
            };
            if let Some(slider) = &setting.slider {
                let given = if slider.args.is_empty() {
                    &setting.args
                } else {
                    &slider.args
                };
                all.extend(given.iter().map(|a| a.replace("{value}", chosen)));
            } else if let Some(pick) = setting.choices.iter().find(|c| c.label == *chosen) {
                all.extend(pick.args.iter().cloned());
            }
        }
        all
    }

    // ── its settings files ───────────────────────────────────────────

    /// The file a setting is in, if Rift may change it.
    pub fn config(&self, id: &str, paths: &Paths) -> Option<(&super::manifest::Config, PathBuf)> {
        let id = if id.is_empty() { "main" } else { id };
        let configs = &self.manifest.as_ref()?.config;
        let named = |c: &&super::manifest::Config| c.id == id || (c.id.is_empty() && id == "main");
        let config = configs.iter().find(named)?;
        let file = paths.first(&config.file)?;
        // Not even through a link.
        let mut existing = file.as_path();
        while !existing.exists() {
            existing = existing.parent()?;
        }
        let real = existing.canonicalize().ok()?;
        let roots = [&paths.install, &paths.data];
        let mine = roots.iter().any(|r| {
            let root = r.canonicalize().unwrap_or_else(|_| r.to_path_buf());
            real.starts_with(&root) || root.starts_with(&real) && file.starts_with(r)
        });
        mine.then_some((config, file))
    }

    /// What has to be in its settings before it starts.
    pub fn write_config(&self, host: &Host) -> Result<(), String> {
        let paths = self.paths(host);
        let Some(manifest) = &self.manifest else {
            return Ok(());
        };
        for entry in &manifest.config {
            let Some((config, file)) = self.config(&entry.id, &paths) else {
                continue;
            };
            let old = read_text(&file)?;
            let now = values::read(&config.format, old.as_deref().unwrap_or_default());
            let mut changes = BTreeMap::new();
            let filled = |map: &BTreeMap<String, String>| -> Vec<(String, String)> {
                let map = map.iter();
                map.filter_map(|(k, v)| Some((k.clone(), paths.fill(v)?)))
                    .collect()
            };
            if old.is_none() {
                changes.extend(filled(&config.new));
            }
            for (key, value) in filled(&config.ensure) {
                if now
                    .get(&key)
                    .is_none_or(|v| v.trim_matches(['"', '\'']).is_empty())
                {
                    changes.insert(key, value);
                }
            }
            changes.extend(filled(&config.always));
            let copy = manifest
                .inputs
                .iter()
                .find(|i| i.role == super::manifest::Role::Game);
            if !config.game_path.is_empty()
                && let Some(path) = copy.and_then(|i| paths.inputs.get(&i.id))
            {
                let path = if paths.windows {
                    windows_path(path)
                } else {
                    path.to_string_lossy().into_owned()
                };
                let quoted = serde_json::to_string(&path).unwrap_or_default();
                let value = if config.format == "ini" { path } else { quoted };
                changes.insert(config.game_path.clone(), value);
            }
            changes.retain(|k, v| now.get(k) != Some(v));
            if !changes.is_empty() {
                change_file(&config.format, &file, old, &changes)?;
            }
        }
        Ok(())
    }

    // ── saves ────────────────────────────────────────────────────────

    /// Everything the project calls a save, of all its games.
    pub fn saves(&self, host: &Host) -> Place {
        let paths = self.paths(host);
        let mut places: Vec<&str> = Vec::new();
        if let Some(manifest) = &self.manifest {
            places.extend(manifest.saves.iter().map(String::as_str));
            for title in &manifest.games {
                places.extend(title.saves.iter().map(String::as_str));
            }
        }
        // Without a word about saves, all it keeps in its own folder.
        if places.is_empty() {
            places.push("{data}");
        }
        let mut seen = BTreeSet::new();
        places.retain(|p| seen.insert(*p));
        let cache = paths.data.join("cache");
        let roots = places
            .iter()
            .filter_map(|template| paths.resolve(template))
            .map(|path| Root::of(path, cache.clone()));
        Place {
            id: format!("project:{}", self.setup.repository),
            name: self.setup.title.clone(),
            roots: roots.collect(),
            largest: Some(64 * 1024 * 1024),
            shared: false,
        }
    }

    /// Where it keeps what is yours.
    pub fn folder(&self, host: &Host) -> PathBuf {
        self.data(host)
    }
}

pub const NO_RUNNER: &str =
    "This is a Windows program. Install Proton in Steam, or Wine, to run it.";

fn read_text(file: &Path) -> Result<Option<String>, String> {
    if !file.exists() {
        return Ok(None);
    }
    let failed = |why: String| format!("Could not read {}: {why}", file.display());
    let bytes = read_limited(file, 8 * 1024 * 1024).map_err(|e| failed(e.to_string()))?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| failed("it is not text".into()))
}

pub fn read_values(format: &str, file: &Path) -> BTreeMap<String, String> {
    let text = read_text(file).ok().flatten().unwrap_or_default();
    values::read(format, &text)
}

pub fn change_values(
    format: &str,
    file: &Path,
    changes: &BTreeMap<String, String>,
) -> Result<(), String> {
    change_file(format, file, read_text(file)?, changes)
}

fn change_file(
    format: &str,
    file: &Path,
    old: Option<String>,
    changes: &BTreeMap<String, String>,
) -> Result<(), String> {
    let text = values::write(format, &old.unwrap_or_default(), changes)?;
    let folder = file.parent().unwrap_or(Path::new("/"));
    std::fs::create_dir_all(folder)
        .and_then(|()| write_atomic(file, text.as_bytes(), 0o600))
        .map_err(|e| format!("Could not write {}: {e}", file.display()))
}

/// Where in the release a file of yours has to be, if it has to be there.
pub fn place_of(input: &Input, own: &Path) -> Option<PathBuf> {
    let clean = |p: &str| PathBuf::from(p.trim_end_matches('/').trim_start_matches("./"));
    if !input.destination.is_empty() {
        return Some(clean(&input.destination));
    }
    if input.into.is_empty() && input.extract.is_empty() {
        return None;
    }
    let folder = if input.into == "." {
        PathBuf::new()
    } else {
        clean(&input.into)
    };
    if !input.extract.is_empty() && own.is_file() {
        return Some(if folder.as_os_str().is_empty() {
            "game".into()
        } else {
            folder
        });
    }
    if own.is_dir() {
        return Some(match input.name.as_str() {
            "" => folder,
            name => folder.join(clean(name)),
        });
    }
    Some(match input.name.as_str() {
        "" => folder.join(own.file_name()?),
        name => folder.join(clean(name)),
    })
}

/// Among the options of a project, but Rift's own: theirs have no colon.
pub const ONLINE: &str = "rift:online";

/// Give a preparation what it needs to know: its program, words and variables.
pub struct Step {
    pub program: PathBuf,
    pub arguments: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub network: bool,
    pub windows: bool,
}

impl Installed {
    pub fn step(&self, host: &Host) -> Result<Option<Step>, String> {
        let manifest = self.manifest.as_ref();
        let Some(prepare) = manifest.and_then(|m| m.prepare.as_ref()) else {
            return Ok(None);
        };
        let paths = self.paths(host);
        let program = self
            .pick(&prepare.program, host)
            .ok_or("The program that sets it up is not in this release.")?;
        let mut arguments = paths.fill_all(&prepare.args);
        for (option, on) in self.options(host) {
            if on {
                arguments.extend(paths.fill_all(&option.args));
            }
        }
        let mut environment = self.image_environment(&program, &paths.install);
        environment.extend(self.environment(&prepare.env, &paths));
        let windows = matches!(form(&program), Form::Windows | Form::Batch);
        Ok(Some(Step {
            program,
            arguments,
            environment,
            network: self.goes_online(),
            windows,
        }))
    }

    /// Where Steam is, for a Proton that has to find its runtime.
    pub fn steam(host: &Host) -> Vec<PathBuf> {
        steam_roots(host)
    }
}

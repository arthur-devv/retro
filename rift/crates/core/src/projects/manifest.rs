//! `recomplauncher.json`: how a project says it is set up, started and
//! configured. The format is open to every launcher; see
//! https://github.com/elripalda/RecompLauncher-SDK (MIT).
//!
//! A field Rift does not know is ignored. A path that could leave the folders
//! a project may use refuses the whole file.

use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Much more than any real one.
pub const LIMIT: u64 = 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub format: u32,
    pub name: String,
    pub inputs: Vec<Input>,
    pub start: Start,
    pub prepare: Option<Prepare>,
    pub config: Vec<Config>,
    pub settings: Vec<Setting>,
    pub groups: Vec<Group>,
    pub saves: Vec<String>,
    pub games: Vec<Title>,
    #[serde(deserialize_with = "place_lists")]
    pub folders: BTreeMap<String, Vec<Spot>>,
    pub actions: Vec<Action>,
    #[serde(deserialize_with = "texts")]
    pub exit_codes: BTreeMap<String, String>,
    pub system: System,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    #[default]
    Game,
    Disc,
    Dlc,
    Update,
    Key,
    Other,
}

/// A file or folder you choose.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Input {
    pub id: String,
    pub label: String,
    pub help: String,
    pub role: Role,
    pub optional: bool,
    pub formats: Vec<Format>,
    pub check: Check,
    pub dumps: Vec<Dump>,
    /// What the folder must hold.
    pub contains: Vec<String>,
    /// Placed in this folder of the release.
    pub into: String,
    pub name: String,
    /// Copied to exactly here.
    pub destination: String,
    pub extract: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Format {
    #[serde(rename = "type")]
    pub kind: String,
    pub extensions: Vec<String>,
    /// Inputs that are only asked for with this format.
    pub requires: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Check {
    pub file: String,
    pub xdvdfs: String,
    pub iso9660: String,
    pub nup_build_id: String,
    pub ids: Vec<String>,
    pub n64_id: String,
    pub n64_region: String,
    pub n64_rev: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dump {
    pub name: String,
    pub size: Option<u64>,
    pub crc32: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    #[serde(deserialize_with = "one_or_more")]
    pub program: Vec<String>,
    pub args: Vec<String>,
    #[serde(deserialize_with = "texts")]
    pub env: BTreeMap<String, String>,
    /// `launcher` when a window of its own comes first.
    pub opens: String,
}

/// A step of the project's own that runs before the first start.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prepare {
    #[serde(deserialize_with = "one_or_more")]
    pub program: Vec<String>,
    pub args: Vec<String>,
    pub label: String,
    #[serde(deserialize_with = "texts")]
    pub env: BTreeMap<String, String>,
    /// What is there once it has finished.
    pub done: Vec<String>,
    /// It can run again without your copy.
    pub keeps_copy: bool,
    pub options: Vec<Choice>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub id: String,
    pub label: String,
    pub note: String,
    pub args: Vec<String>,
    pub os: Vec<String>,
    pub gpu: String,
    pub license: Option<Licence>,
    #[serde(rename = "default")]
    pub on: Option<bool>,
    pub required: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Licence {
    pub name: String,
    pub url: String,
}

/// A settings file of the project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub id: String,
    pub format: String,
    #[serde(deserialize_with = "places")]
    pub file: Vec<Spot>,
    pub game_path: String,
    #[serde(deserialize_with = "texts")]
    pub ensure: BTreeMap<String, String>,
    #[serde(deserialize_with = "texts")]
    pub always: BTreeMap<String, String>,
    #[serde(deserialize_with = "texts")]
    pub new: BTreeMap<String, String>,
}

/// The first whose `when` exists counts; one without always does.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spot {
    pub path: String,
    #[serde(rename = "if")]
    pub when: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setting {
    pub id: String,
    pub label: String,
    pub help: String,
    /// The settings file it is in, or `args`.
    #[serde(rename = "in")]
    pub place: String,
    pub group: String,
    pub advanced: bool,
    pub choices: Vec<Pick>,
    pub slider: Option<Slider>,
    pub bindings: Option<Bindings>,
    /// Of a slider on the command line.
    pub args: Vec<String>,
    #[serde(deserialize_with = "texts")]
    pub defaults: BTreeMap<String, String>,
    #[serde(deserialize_with = "texts")]
    pub when: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pick {
    pub label: String,
    #[serde(deserialize_with = "texts")]
    pub set: BTreeMap<String, String>,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Slider {
    pub key: String,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub format: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bindings {
    pub separator: String,
    pub max: u32,
    pub actions: Vec<Binding>,
    #[serde(deserialize_with = "texts")]
    pub names: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Binding {
    pub label: String,
    pub key: String,
    pub pad: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub id: String,
    pub advanced: bool,
}

/// One of the games in a release, or one edition of a game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Title {
    pub id: String,
    pub name: String,
    pub args: Vec<String>,
    pub inputs: Vec<String>,
    pub saves: Vec<String>,
    pub console: String,
    pub edition_of: String,
    pub title_id: String,
    pub opens: String,
}

/// Opens or empties one of `folders`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Action {
    pub id: String,
    pub label: String,
    pub help: String,
    pub open: String,
    pub clear: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct System {
    pub windows: Needs,
    pub linux: Needs,
    pub minimum: BTreeMap<String, Value>,
    pub recommended: BTreeMap<String, Value>,
    pub notes: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Needs {
    pub version: String,
    pub glibc: String,
    #[serde(deserialize_with = "texts")]
    pub graphics: BTreeMap<String, String>,
    pub minimum: BTreeMap<String, Value>,
    pub recommended: BTreeMap<String, Value>,
}

// ── reading ──────────────────────────────────────────────────────────

fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(_) | Value::Bool(_) => Some(value.to_string()),
        _ => None,
    }
}

fn texts<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
    let map = BTreeMap::<String, Value>::deserialize(d)?;
    let map = map.into_iter();
    Ok(map.filter_map(|(k, v)| Some((k, text(&v)?))).collect())
}

fn one_or_more<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Array(list) => list.iter().filter_map(text).collect(),
        other => text(&other).into_iter().collect(),
    })
}

fn spots(value: Value) -> Vec<Spot> {
    match value {
        Value::Array(list) => list.into_iter().flat_map(spots).collect(),
        Value::String(path) => vec![Spot {
            path,
            when: String::new(),
        }],
        other => serde_json::from_value(other).into_iter().collect(),
    }
}

fn places<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Spot>, D::Error> {
    Ok(spots(Value::deserialize(d)?))
}

fn place_lists<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Vec<Spot>>, D::Error> {
    let map = BTreeMap::<String, Value>::deserialize(d)?;
    Ok(map.into_iter().map(|(k, v)| (k, spots(v))).collect())
}

/// The field `inputs` replaced.
fn old_game(game: &Value) -> Vec<Value> {
    let kind = game["kind"].as_str().unwrap_or("iso_or_folder");
    let formats: Vec<_> = [("iso", "file"), ("folder", "folder")]
        .into_iter()
        .filter(|(word, _)| kind.contains(word))
        .map(|(_, kind)| serde_json::json!({ "type": kind }))
        .collect();
    let mut copy = game.clone();
    copy["id"] = "game".into();
    copy["formats"] = formats.into();
    let mut inputs = vec![copy];
    if let Some(update) = game.get("update").filter(|u| u.is_object()) {
        let mut update = update.clone();
        let accepts = update["accepts"].as_str().unwrap_or("file").to_owned();
        update["id"] = "update".into();
        update["role"] = "update".into();
        update["formats"] = ["file", "folder"]
            .into_iter()
            .filter(|k| accepts.contains(k))
            .map(|k| serde_json::json!({ "type": k }))
            .collect::<Vec<_>>()
            .into();
        inputs.push(update);
    }
    inputs
}

/// Bring what older files say into the present form. An optional input of a
/// kind Rift does not know is left out, and with it every mention.
fn modernise(file: &mut Value) -> Result<(), String> {
    if file.get("inputs").is_none_or(|i| !i.is_array()) {
        let old = file.get("game").filter(|g| g.is_object()).map(old_game);
        file["inputs"] = old.unwrap_or_default().into();
    }
    let mut gone = Vec::new();
    let mut kept = Vec::new();
    for mut input in file["inputs"].as_array().cloned().unwrap_or_default() {
        let id = input["id"].as_str().unwrap_or_default().to_owned();
        let shared = input["shared"].as_str().unwrap_or_default().to_owned();
        let known = match shared.as_str() {
            "switch.prod-keys" | "switch.title-keys" => {
                input["formats"] = serde_json::json!([{ "type": "file", "extensions": ["keys"] }]);
                input["role"] = "key".into();
                true
            }
            "wiiu.common-key" => {
                input["formats"] = serde_json::json!([{ "type": "file" }]);
                input["role"] = "key".into();
                true
            }
            "" => matches!(
                input["role"].as_str(),
                None | Some("game" | "disc" | "dlc" | "update" | "key" | "other")
            ),
            _ => false,
        };
        if known {
            kept.push(input);
        } else if input["optional"].as_bool() == Some(true) {
            gone.push(id);
        } else {
            return Err(format!("It asks for something Rift cannot provide: {id}."));
        }
    }
    for input in &mut kept {
        let formats = input.get_mut("formats").and_then(Value::as_array_mut);
        for format in formats.into_iter().flatten() {
            if let Some(needs) = format.get_mut("requires").and_then(Value::as_array_mut) {
                needs.retain(|n| !gone.iter().any(|g| n == g));
            }
        }
    }
    file["inputs"] = kept.into();
    // Some write the paths of a Windows program the way Windows does.
    for step in ["start", "prepare"] {
        let Some(program) = file.get_mut(step).and_then(|s| s.get_mut("program")) else {
            continue;
        };
        let list = match program.take() {
            Value::Array(list) => list,
            one => vec![one],
        };
        let list = list.iter().filter_map(Value::as_str);
        *program = list
            .map(|p| p.replace('\\', "/"))
            .collect::<Vec<_>>()
            .into();
    }
    // Arguments that name one are never complete, so they are left out.
    file["gone"] = gone.into();
    Ok(())
}

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9_-]{1,64}\z").unwrap());
static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{([a-z_]+)(?::([^{}]*))?\}").unwrap());
static VARIABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z_][A-Za-z0-9_]*\z").unwrap());

const ROOTS: [&str; 7] = [
    "install",
    "data",
    "documents",
    "local",
    "config",
    "appdata",
    "home",
];

/// A path in the release, which cannot lead out of it.
pub fn inside(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':', '\0', '{', '}'])
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

/// A path that starts in one of the known folders, or in the release.
fn rooted(path: &str) -> bool {
    let rest = match TOKEN.find(path) {
        Some(token) if token.start() == 0 => {
            if !ROOTS.contains(&&path[1..token.end() - 1]) {
                return false;
            }
            path[token.end()..].trim_start_matches('/')
        }
        // The Windows way to say the same is for Windows only.
        None if path.starts_with('%') => return true,
        _ => path,
    };
    rest.is_empty() || rest == "." || inside(rest.trim_end_matches('/').trim_start_matches("./"))
}

/// A variable a project may set. The others decide which programs run.
pub fn may_set(name: &str) -> bool {
    let upper = name.to_uppercase();
    VARIABLE.is_match(name)
        && !(cfg!(windows)
            && matches!(
                upper.as_str(),
                "SYSTEMROOT"
                    | "WINDIR"
                    | "COMSPEC"
                    | "PATHEXT"
                    | "APPDATA"
                    | "LOCALAPPDATA"
                    | "USERPROFILE"
            ))
        && !["LD_", "XDG_", "DBUS_", "BASH_", "PYTHON"]
            .iter()
            .any(|p| upper.starts_with(p))
        && !matches!(
            upper.as_str(),
            "PATH" | "HOME" | "USER" | "SHELL" | "ENV" | "IFS" | "GIO_MODULE_DIR"
        )
}

impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        // Some editors put a byte order mark in front.
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        if bytes.len() as u64 > LIMIT {
            return Err("Its setup file is too large.".into());
        }
        let mut file: Value =
            serde_json::from_slice(bytes).map_err(|e| format!("Its setup file is damaged: {e}"))?;
        if !file.is_object() {
            return Err("Its setup file is damaged.".into());
        }
        if file["format"].as_u64() != Some(1) {
            return Err("Its setup file is for a newer launcher.".into());
        }
        modernise(&mut file)?;
        let gone: Vec<String> = serde_json::from_value(file["gone"].take()).unwrap_or_default();
        let manifest: Self =
            serde_json::from_value(file).map_err(|e| format!("Its setup file is damaged: {e}"))?;
        manifest.validate(&gone)?;
        Ok(manifest)
    }

    fn validate(&self, gone: &[String]) -> Result<(), String> {
        let bad = |what: &str| Err(format!("Its setup file is not valid: {what}."));
        let mut ids = HashSet::new();
        if self.inputs.len() > 512 {
            return bad("too many inputs");
        }
        for input in &self.inputs {
            if !ID.is_match(&input.id) || !ids.insert(input.id.as_str()) {
                return bad(&format!("the input {:?}", input.id));
            }
            for path in [&input.into, &input.name, &input.destination] {
                let path = path.trim_end_matches('/');
                if !path.is_empty() && !inside(path) && path != "." {
                    return bad(&format!("the path {path:?}"));
                }
            }
            if input
                .contains
                .iter()
                .any(|c| !inside(c.trim_end_matches('/')))
            {
                return bad("what a folder must hold");
            }
            if !matches!(input.extract.as_str(), "" | "xdvdfs" | "iso9660") {
                return bad(&format!("unpacking {:?}", input.extract));
            }
        }
        for input in &self.inputs {
            let mut needed = input.formats.iter().flat_map(|f| &f.requires);
            if needed.any(|r| *r == input.id || !ids.contains(r.as_str())) {
                return bad(&format!("what {} requires", input.id));
            }
        }
        let steps = self.prepare.iter().map(|p| (&p.program, &p.args, &p.env));
        for (programs, args, env) in
            steps.chain([(&self.start.program, &self.start.args, &self.start.env)])
        {
            for program in programs {
                if !rooted(program) || program.starts_with("{h") {
                    return bad(&format!("the program {program:?}"));
                }
            }
            let words = args.iter().chain(env.values());
            let words = words.chain(self.games.iter().flat_map(|g| &g.args));
            for word in words {
                for token in TOKEN.captures_iter(word) {
                    let id = token.get(2).map(|m| m.as_str());
                    let known = match (&token[1], id) {
                        ("input", Some(id)) => ids.contains(id) || gone.iter().any(|g| g == id),
                        // Anything else in braces is the project's own.
                        _ => true,
                    };
                    if !known {
                        return bad(&format!("{word:?} names an unknown input"));
                    }
                }
            }
        }
        // One may also be a file of yours, which Rift then does not open.
        let folders = self.folders.values().flatten();
        let folders = folders.filter(|s| !s.path.starts_with("{input:"));
        let files = self.config.iter().flat_map(|c| &c.file);
        let paths = folders.chain(files).flat_map(|s| [&s.path, &s.when]);
        let done = self.prepare.iter().flat_map(|p| &p.done);
        let saves = self
            .saves
            .iter()
            .chain(self.games.iter().flat_map(|g| &g.saves));
        for path in paths.chain(done).chain(saves) {
            if !path.is_empty() && !rooted(path) {
                return bad(&format!("the path {path:?}"));
            }
        }
        if let Some(c) = self
            .config
            .iter()
            .find(|c| !matches!(c.format.as_str(), "toml" | "ini" | "json"))
        {
            return bad(&format!("settings in the form {:?}", c.format));
        }
        let mut ids = HashSet::new();
        if self
            .games
            .iter()
            .any(|g| !ID.is_match(&g.id) || !ids.insert(&g.id))
        {
            return bad("the games in it");
        }
        Ok(())
    }

    pub fn input(&self, id: &str) -> Option<&Input> {
        self.inputs.iter().find(|i| i.id == id)
    }

    /// Your copy: the game, or its first disc.
    pub fn copy(&self, game: &str) -> Option<&Input> {
        let inputs = self.inputs_of(game);
        let of = |role| inputs.iter().find(|i| i.role == role).copied();
        of(Role::Game).or_else(|| of(Role::Disc))
    }

    pub fn title(&self, game: &str) -> Option<&Title> {
        self.games.iter().find(|g| g.id == game)
    }

    /// What one of the games needs. Inputs no game names are for all of them.
    pub fn inputs_of(&self, game: &str) -> Vec<&Input> {
        let own = self.title(game);
        let used = |input: &Input| {
            let mut games = self.games.iter();
            match own {
                Some(title) if title.inputs.contains(&input.id) => true,
                _ => !games.any(|g| g.inputs.contains(&input.id)),
            }
        };
        self.inputs.iter().filter(|i| used(i)).collect()
    }

    pub fn saves_of(&self, game: &str) -> Vec<&str> {
        let own = self.title(game).map(|g| &g.saves).filter(|s| !s.is_empty());
        own.unwrap_or(&self.saves)
            .iter()
            .map(String::as_str)
            .collect()
    }
}

// ── placeholders ─────────────────────────────────────────────────────

/// What the placeholders stand for on this computer.
#[derive(Debug, Clone, Default)]
pub struct Paths {
    pub install: PathBuf,
    pub data: PathBuf,
    pub home: PathBuf,
    pub documents: PathBuf,
    pub local: PathBuf,
    pub config: PathBuf,
    pub appdata: PathBuf,
    pub inputs: BTreeMap<String, PathBuf>,
    /// Paths in arguments are written the way a Windows program reads them.
    pub windows: bool,
}

/// How Wine names a path of this computer.
pub fn windows_path(path: &Path) -> String {
    #[cfg(windows)]
    return path.to_string_lossy().replace('/', "\\");
    #[cfg(unix)]
    format!("Z:{}", path.to_string_lossy().replace('/', "\\"))
}

impl Paths {
    fn root(&self, name: &str) -> Option<&PathBuf> {
        Some(match name {
            "install" => &self.install,
            "data" => &self.data,
            "home" => &self.home,
            "documents" => &self.documents,
            "local" => &self.local,
            "config" => &self.config,
            "appdata" => &self.appdata,
            _ => return None,
        })
    }

    /// Fill in an argument or a value. `None` when it names an input that is
    /// not chosen: the whole argument is left out then.
    pub fn fill(&self, text: &str) -> Option<String> {
        let mut complete = true;
        let filled = TOKEN.replace_all(text, |found: &regex::Captures| {
            let path = match (&found[1], found.get(2).map(|m| m.as_str())) {
                ("input", Some(id)) => {
                    let path = self.inputs.get(id);
                    complete &= path.is_some();
                    path
                }
                ("game", None) => {
                    let path = self.inputs.get("game");
                    complete &= path.is_some();
                    path
                }
                ("pad", None) => return "xbox".into(),
                (name, None) => self.root(name),
                _ => None,
            };
            match path {
                Some(path) if self.windows => windows_path(path),
                Some(path) => path.to_string_lossy().into_owned(),
                None => found[0].to_owned(),
            }
        });
        let filled = filled.into_owned();
        complete.then_some(filled)
    }

    pub fn fill_all(&self, words: &[String]) -> Vec<String> {
        words.iter().filter_map(|w| self.fill(w)).collect()
    }

    /// A path on this computer, whatever the program is for.
    pub fn resolve(&self, template: &str) -> Option<PathBuf> {
        let template = self.unix(template);
        let (base, rest) = match TOKEN.captures(&template) {
            Some(t) if t.get(0)?.start() == 0 => {
                (self.root(&t[1])?.clone(), &template[t.get(0)?.end()..])
            }
            Some(_) => return None,
            None => (self.install.clone(), template.as_str()),
        };
        let rest = rest.trim_matches('/').trim_start_matches("./");
        match rest {
            "" | "." => Some(base),
            rest => inside(rest).then(|| base.join(rest)),
        }
    }

    /// `%APPDATA%` and its like, as our placeholders.
    fn unix(&self, template: &str) -> String {
        let names = [
            ("%LOCALAPPDATA%", "{local}"),
            ("%APPDATA%", "{config}"),
            ("%USERPROFILE%", "{home}"),
        ];
        let mut out = template.replace('\\', "/");
        for (theirs, ours) in names {
            if let Some(rest) = out.strip_prefix(theirs) {
                out = format!("{ours}{rest}");
            }
        }
        out
    }

    /// The first of these places that applies.
    pub fn first(&self, spots: &[Spot]) -> Option<PathBuf> {
        spots
            .iter()
            .find(|s| s.when.is_empty() || self.resolve(&s.when).is_some_and(|p| p.exists()))
            .and_then(|s| self.resolve(&s.path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(file: Value) -> Result<Manifest, String> {
        Manifest::parse(file.to_string().as_bytes())
    }

    #[test]
    fn reads_old_and_new_ways_to_ask_for_the_game() {
        let old = read(json!({
            "format": 1, "extra": { "anything": 1 },
            "game": { "kind": "iso_or_folder", "label": "Disc", "check": { "iso9660": "SLUS_1" },
                      "update": { "label": "Patch", "into": "p" } },
            "start": { "program": "game", "args": ["--iso", "{game}"] },
        }))
        .unwrap();
        assert_eq!(old.start.program, ["game"]);
        let ids: Vec<_> = old
            .inputs
            .iter()
            .map(|i| (&*i.id, i.formats.len()))
            .collect();
        assert_eq!(ids, [("game", 2), ("update", 1)]);
        assert_eq!(old.copy("").unwrap().check.iso9660, "SLUS_1");

        let shared = read(json!({ "format": 1, "inputs": [
            { "id": "g", "label": "G", "formats": [{ "type": "file", "requires": ["k", "dlss"] }] },
            { "id": "k", "label": "K", "role": "key", "shared": "switch.prod-keys" },
            { "id": "dlss", "label": "D", "role": "runtime", "shared": "nvidia.dlss", "optional": true },
        ], "start": { "program": ["a"], "args": ["--dlss={input:dlss}", "--k={input:k}"] } }))
        .unwrap();
        assert_eq!(shared.inputs.len(), 2);
        assert_eq!(shared.inputs[0].formats[0].requires, ["k"]);
        assert_eq!(shared.inputs[1].formats[0].extensions, ["keys"]);
    }

    #[test]
    fn refuses_what_leads_out_of_its_folders() {
        for change in [
            json!({ "start": { "program": ["../../bin/sh"] } }),
            json!({ "start": { "program": ["/bin/sh"] } }),
            json!({ "start": { "program": ["{home}/x"] } }),
            json!({ "start": { "program": ["a"], "args": ["{input:nothing}"] } }),
            json!({ "saves": ["{data}/../../.ssh"] }),
            json!({ "saves": ["/etc"] }),
            json!({ "config": [{ "format": "toml", "file": [{ "path": "{install}/../x" }] }] }),
            json!({ "config": [{ "format": "xml", "file": [{ "path": "x" }] }] }),
            json!({ "folders": { "logs": [{ "path": "{root}/x" }] } }),
            json!({ "prepare": { "program": ["a"], "done": ["{data}/../x"] } }),
            json!({ "inputs": [{ "id": "a", "label": "", "into": "../x" }] }),
            json!({ "inputs": [{ "id": "a", "label": "", "destination": "a/../../x" }] }),
            json!({ "inputs": [{ "id": "a", "label": "" }, { "id": "a", "label": "" }] }),
            json!({ "inputs": [{ "id": "a", "label": "", "shared": "new.thing" }] }),
            json!({ "format": 2 }),
        ] {
            let mut file = json!({ "format": 1 });
            for (key, value) in change.as_object().unwrap() {
                file[key] = value.clone();
            }
            assert!(read(file).is_err(), "{change}");
        }
        assert!(Manifest::parse(b"{").is_err());
        assert!(!may_set("LD_PRELOAD") && !may_set("PATH") && !may_set("A=B"));
        assert!(may_set("WINEDLLOVERRIDES"));
    }

    #[test]
    fn fills_in_paths() {
        let mut paths = Paths {
            install: "/g".into(),
            data: "/d".into(),
            local: "/l".into(),
            ..Default::default()
        };
        paths.inputs.insert("game".into(), "/roms/A B.iso".into());
        let words = [
            "--iso={input:game}",
            "--dlc={input:dlc}",
            "{data}/x",
            "{game}",
            "{other}",
        ];
        assert_eq!(
            paths.fill_all(&words.map(String::from)),
            ["--iso=/roms/A B.iso", "/d/x", "/roms/A B.iso", "{other}"]
        );
        paths.windows = true;
        assert_eq!(
            paths.fill("{input:game}").unwrap(),
            if cfg!(windows) {
                r"\roms\A B.iso"
            } else {
                r"Z:\roms\A B.iso"
            }
        );
        assert_eq!(
            paths.resolve("{data}/saves/").unwrap(),
            Path::new("/d/saves")
        );
        assert_eq!(paths.resolve("saves").unwrap(), Path::new("/g/saves"));
        assert_eq!(
            paths.resolve(r"%LOCALAPPDATA%\Game").unwrap(),
            Path::new("/l/Game")
        );
        assert_eq!(paths.resolve("{data}/../x"), None);
    }

    #[test]
    fn keeps_the_games_of_a_release_apart() {
        let pack = read(json!({ "format": 1, "saves": ["{data}/all"],
            "inputs": [{ "id": "one", "label": "1" }, { "id": "two", "label": "2" },
                       { "id": "font", "label": "F", "role": "other" }],
            "games": [{ "id": "a", "name": "A", "inputs": ["one"] },
                      { "id": "b", "name": "B", "inputs": ["two"], "saves": ["{data}/b"] }] }))
        .unwrap();
        let ids = |g| {
            pack.inputs_of(g)
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("a"), ["one", "font"]);
        assert_eq!(pack.copy("b").unwrap().id, "two");
        assert_eq!(pack.saves_of("a"), ["{data}/all"]);
        assert_eq!(pack.saves_of("b"), ["{data}/b"]);
    }
}

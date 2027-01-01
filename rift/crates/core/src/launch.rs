//! Turns "play this game" into a command, or a reason it cannot be one.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use ts_rs::TS;

use crate::artwork::suffix;
use crate::emulators::host::Host;
use crate::emulators::installation::{Installation, has_firmware, locate};
use crate::emulators::registry::{self, Console, Emulator, Source};
use crate::emulators::{melon, package};
use crate::library::Game;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Command {
    pub program: PathBuf,
    pub arguments: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub directory: PathBuf,
    /// What to call it in a message.
    pub name: String,
    /// Exit statuses worth explaining.
    pub exits: Vec<(i32, String)>,
}

impl Command {
    /// To read, and to try in a terminal.
    pub fn line(&self) -> String {
        let program = self.program.to_string_lossy();
        let words = std::iter::once(&*program).chain(self.arguments.iter().map(String::as_str));
        words.map(quoted).collect::<Vec<_>>().join(" ")
    }
}

/// So that `tokenize` and a shell read it as one word.
pub(crate) fn quoted(word: &str) -> String {
    let safe = |c: char| c.is_alphanumeric() || "-_=+,./:@%{}".contains(c);
    if !word.is_empty() && word.chars().all(safe) {
        word.to_owned()
    } else if cfg!(windows) {
        format!("\"{word}\"")
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ProblemKind {
    /// Nothing here can be done about it now.
    Failed,
    NotInstalled,
    MissingFirmware,
    /// Playing could overwrite them.
    SavesNotBackedUp,
    /// The emulator has to unpack this file first.
    NeedsInstall,
    MissingLicence,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Problem {
    pub kind: ProblemKind,
    pub message: String,
}

impl Problem {
    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(ProblemKind::Failed, message)
    }
    pub(crate) fn new(kind: ProblemKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub fullscreen: bool,
    pub ignore_firmware: bool,
    /// SDL's mapping of the connected controller, if there is one.
    pub controller: String,
}

/// Split a command into arguments. Nothing a shell would expand or run is
/// evaluated. `None` when a quote or escape is unfinished.
pub fn tokenize(command: &str) -> Option<Vec<String>> {
    if command.contains('\0') {
        return None;
    }
    let (mut words, mut word, mut quote) = (Vec::new(), None::<String>, None);
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        if cfg!(unix) && c == '\\' && quote != Some('\'') {
            let next = *chars.peek()?;
            if quote.is_none() || "\\\"$`\n".contains(next) {
                chars.next();
                if next != '\n' {
                    word.get_or_insert_default().push(next);
                }
                continue;
            }
        }
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.get_or_insert_default().push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => words.extend(word.take()),
            None => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    quote.is_none().then_some(words)
}

fn name_of(file: &Path) -> String {
    file.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn stem_of(file: &Path) -> String {
    file.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn folder_of(file: &Path) -> PathBuf {
    file.parent().unwrap_or(Path::new("/")).to_owned()
}

fn substitute(argument: &str, file: &Path) -> String {
    static PLACEHOLDER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\{file\.(path|name|basename|dir)\}").unwrap());
    PLACEHOLDER
        .replace_all(argument, |found: &regex::Captures| match &found[1] {
            "path" => file.to_string_lossy().into_owned(),
            "name" => name_of(file),
            "basename" => stem_of(file),
            _ => folder_of(file).to_string_lossy().into_owned(),
        })
        .into_owned()
}

/// Without FUSE an AppImage can still unpack itself.
pub fn appimage_environment(program: &Path, host: &Host) -> Vec<(String, String)> {
    let mounts = host
        .find("fusermount3")
        .or_else(|| host.find("fusermount"))
        .is_some();
    if suffix(program) == "appimage" && !mounts {
        return vec![("APPIMAGE_EXTRACT_AND_RUN".into(), "1".into())];
    }
    vec![]
}

/// The consoles whose file types apply. A library may give a console any ID
/// and name the emulator, which leaves every console that one plays.
fn consoles_for(game: &Game, emulator: &Emulator) -> Vec<&'static Console> {
    match registry::console(&game.console) {
        Some(console) if console.emulator == emulator.id => vec![console],
        _ => registry::consoles_of(&emulator.id).collect(),
    }
}

/// Could this file ever be played by its emulator? Looks at the name alone,
/// so a whole library can be asked at once.
pub fn unsuitable(game: &Game) -> Option<String> {
    let Some(emulator) = registry::emulator(&game.emulator) else {
        return Some("Rift has no emulator for this console.".into());
    };
    let suffix = suffix(&game.file);
    let mut formats: Vec<&str> = Vec::new();
    for console in consoles_for(game, emulator) {
        if let Some(why) = console.blocked.get(&suffix) {
            return Some(why.clone());
        }
        if console.packages.contains(&suffix) {
            return None;
        }
        for format in &console.formats {
            if !formats.contains(&format.as_str()) {
                formats.push(format);
            }
        }
    }
    (!formats.contains(&suffix.as_str())).then(|| {
        format!(
            "{} cannot open .{suffix} files. It plays {}.",
            emulator.name,
            formats.join(", ")
        )
    })
}

/// Failed downloads are often an error page saved under the game's name.
fn is_web_page(file: &Path) -> bool {
    let mut start = Vec::new();
    let read = std::fs::File::open(file).and_then(|f| f.take(256).read_to_end(&mut start));
    let start = String::from_utf8_lossy(&start).trim_start().to_lowercase();
    read.is_ok() && (start.starts_with("<!doctype html") || start.starts_with("<html"))
}

/// What launching the original game would run right now.
pub fn emulation(game: &Game, options: &Options, host: &Host) -> Result<Command, Problem> {
    if !game.blocked.is_empty() {
        return Err(Problem::failed(&game.blocked));
    }
    let file = &game.file;
    if !file.is_file() || std::fs::File::open(file).is_err() {
        return Err(Problem::failed(format!(
            "The ROM file is missing or unreadable: {}",
            file.display()
        )));
    }
    if let Some((name, arguments)) = game.command.split_first() {
        let program = host.resolve_program(name).ok_or_else(|| {
            Problem::failed(format!(
                "Cannot find executable {name}. Check the emulator path or PATH."
            ))
        })?;
        return Ok(Command {
            program,
            arguments: arguments.iter().map(|a| substitute(a, file)).collect(),
            directory: folder_of(file),
            name: program_name(name),
            ..Default::default()
        });
    }
    managed(game, options, host)
}

/// What to call a program from a `launch` command: its file name, without the folder.
pub fn program_name(program: &str) -> String {
    Path::new(program).file_name().map_or_else(
        || program.into(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn managed(game: &Game, options: &Options, host: &Host) -> Result<Command, Problem> {
    if let Some(why) = unsuitable(game) {
        return Err(Problem::failed(why));
    }
    let file = &game.file;
    let emulator = registry::emulator(&game.emulator).expect("checked above");
    let installation = locate(emulator, host).ok_or_else(|| {
        Problem::new(
            ProblemKind::NotInstalled,
            format!("{} is not installed.", emulator.name),
        )
    })?;
    if is_web_page(file) {
        return Err(Problem::failed(format!(
            "{} is a web page, not a game. Its download probably failed. Replace it with your own copy.",
            name_of(file)
        )));
    }
    if !options.ignore_firmware {
        let missing: Vec<_> = emulator
            .firmware
            .iter()
            .filter(|f| !f.optional && !has_firmware(f, &installation, host))
            .map(|f| f.name.as_str())
            .collect();
        if !missing.is_empty() {
            return Err(Problem::new(
                ProblemKind::MissingFirmware,
                format!(
                    "{} needs files Rift cannot provide: {}.",
                    emulator.name,
                    missing.join(", ")
                ),
            ));
        }
    }

    let mut target = file.clone();
    let extension = suffix(file);
    if consoles_for(game, emulator)
        .iter()
        .any(|c| c.packages.contains(&extension))
    {
        target = installed_package(file, emulator, &installation, options, host)?;
    }
    if emulator.id == "melonds" {
        melon::prepare(emulator, &installation, &options.controller, host);
    }
    let mut command = emulator_command(emulator, &installation, &target, options.fullscreen, host);
    command.exits = emulator
        .exits
        .iter()
        .map(|(code, why)| (*code, why.replace("%1", &stem_of(&target))))
        .collect();
    Ok(command)
}

/// A package stands for the copy that was installed from it.
fn installed_package(
    file: &Path,
    emulator: &Emulator,
    installation: &Installation,
    options: &Options,
    host: &Host,
) -> Result<PathBuf, Problem> {
    let package = package::read(file).ok_or_else(|| {
        Problem::failed(format!(
            "{} is damaged, or not a package {} can install.",
            name_of(file),
            emulator.name
        ))
    })?;
    let licence = format!(
        "{}.rap. In RPCS3, choose File, then Install Packages/Raps/Edats.",
        package.content_id
    );
    let unlicensed = package.missing_licence(installation, host);
    match package.installed(emulator, installation, host) {
        Some(_) if unlicensed && !options.ignore_firmware => Err(Problem::new(
            ProblemKind::MissingLicence,
            format!(
                "The game is installed, but it is a bought game and RPCS3 has no licence for it. Copy {}.rap from your own console. In RPCS3, choose File, then Install Packages/Raps/Edats.",
                package.content_id
            ),
        )),
        Some(program) => Ok(program),
        None => {
            let mut message = emulator.package_help.clone();
            if package.encrypted {
                message += "\n\nThis file is encrypted. Azahar cannot install it unless you decrypt your copy on \
                            your own console first.";
            }
            if unlicensed {
                message += &format!(
                    "\n\nIt is a bought game, so RPCS3 also needs the licence from your own console: {licence}"
                );
            }
            Err(Problem::new(ProblemKind::NeedsInstall, message))
        }
    }
}

/// An emulator on its own, or with the folder of `file` within its reach.
fn base_command(
    emulator: &Emulator,
    installation: &Installation,
    file: Option<&Path>,
    writable: bool,
    host: &Host,
) -> Command {
    let mut arguments = Vec::new();
    if installation.source == Source::Flatpak {
        arguments.push("run".into());
        if let Some(file) = file {
            // Several emulators are packaged without access to the home
            // folder. Share just this one.
            let access = if writable { "" } else { ":ro" };
            let folder = folder_of(file);
            arguments.push(format!("--filesystem={}{access}", folder.display()));
        }
        arguments.push(installation.package.clone());
    }
    Command {
        environment: appimage_environment(&installation.program, host),
        program: installation.program.clone(),
        arguments,
        directory: if host.os == "windows" {
            installation
                .program
                .parent()
                .unwrap_or(&host.home)
                .to_owned()
        } else {
            file.map_or_else(|| host.home.clone(), folder_of)
        },
        name: emulator.name.clone(),
        exits: vec![],
    }
}

/// Just the emulator, without a game.
pub fn open_command(emulator: &Emulator, installation: &Installation, host: &Host) -> Command {
    let mut command = base_command(emulator, installation, None, false, host);
    command.arguments.extend(emulator.open.iter().cloned());
    command
}

/// The emulator with a file to install, as `form` says.
pub fn handover_command(
    emulator: &Emulator,
    installation: &Installation,
    form: &[String],
    file: &Path,
    host: &Host,
) -> Command {
    let mut command = base_command(emulator, installation, Some(file), false, host);
    let path = file.to_string_lossy();
    let form = form.iter().map(|a| match a.as_str() {
        "{file}" => path.clone().into_owned(),
        _ => a.clone(),
    });
    command.arguments.extend(form);
    command
}

pub fn emulator_command(
    emulator: &Emulator,
    installation: &Installation,
    file: &Path,
    fullscreen: bool,
    host: &Host,
) -> Command {
    static TITLE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[/\\]([A-Z]{4}[0-9]{5})[/\\]").unwrap());
    let path = file.to_string_lossy().into_owned();
    // Writable only when saves go beside the game.
    let writable = emulator.saves_beside_game;
    let mut command = base_command(emulator, installation, Some(file), writable, host);
    let arguments = &mut command.arguments;
    let title = TITLE.captures(&path).map(|c| c[1].to_owned());
    let form = if title.is_none() && !emulator.launch_file.is_empty() {
        &emulator.launch_file
    } else {
        &emulator.launch
    };
    for argument in form {
        // Whole arguments only: a ROM called "{title}" stays itself.
        match argument.as_str() {
            "{fullscreen}" => {
                arguments.extend(
                    if fullscreen {
                        &emulator.fullscreen
                    } else {
                        &emulator.windowed
                    }
                    .iter()
                    .cloned(),
                );
            }
            "{file}" => arguments.push(path.clone()),
            "{folder}" => arguments.push(folder_of(file).to_string_lossy().into_owned()),
            "{name}" => arguments.push(stem_of(file)),
            "{title}" => arguments.push(title.clone().unwrap_or_default()),
            other => arguments.push(other.into()),
        }
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_commands_without_a_shell() {
        let ok = |s| tokenize(s).unwrap();
        assert_eq!(
            ok(r#"retroarch -L "a b.so" '{file.path}'"#),
            ["retroarch", "-L", "a b.so", "{file.path}"]
        );
        #[cfg(unix)]
        assert_eq!(
            ok(r#"a\ b "c\"d" "\n" '' $(x);y"#),
            ["a b", "c\"d", "\\n", "", "$(x);y"]
        );
        assert_eq!(tokenize("a 'b"), None);
        #[cfg(unix)]
        assert_eq!(tokenize("a\\"), None);
        assert_eq!(
            substitute(
                "--x={file.basename}|{file.dir}|{file.no}",
                Path::new("/r/{file.name}.nes")
            ),
            "--x={file.name}|/r|{file.no}"
        );
    }
}

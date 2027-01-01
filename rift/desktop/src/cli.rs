//! The command line, the same one the Qt application has.

use std::path::{Path, PathBuf};

use rift_core::Host;
use rift_core::library::Source;

pub const HELP: &str = "\
Rift — a shelf for your games.

Usage: rift [options]

  -l, --library <path>     Read a Pegasus library export
      --config <path>      Scan ROM directories defined in this configuration
      --trust-legacy-launch
                           Allow launch commands from a trusted Pegasus export
      --fullscreen         Start fullscreen
      --window-size <WIDTHxHEIGHT>
                           Set initial window dimensions
      --shot <path>        Save a screenshot and quit (Linux only)
      --launch <game>      Launch a game by title or ID and quit when it exits
      --pad-test           Print controller input and quit on Ctrl-C
      --check              Check the folder configuration, emulators and artwork
  -h, --help               Show this help
  -v, --version            Show the version
";

#[derive(Debug, Default, PartialEq)]
pub enum Action {
    #[default]
    Open,
    Launch(String),
    Check,
    PadTest,
    Help,
    Version,
}

#[derive(Debug, Default, PartialEq)]
pub struct Options {
    pub action: Action,
    pub library: Option<PathBuf>,
    pub config: Option<PathBuf>,
    pub trust_commands: bool,
    pub fullscreen: bool,
    pub size: Option<(u32, u32)>,
    pub shot: Option<PathBuf>,
}

impl Options {
    /// Keeps the paths you gave right when Rift changes its own folder.
    pub fn from_here(&mut self) {
        for path in [&mut self.library, &mut self.config, &mut self.shot] {
            if let Some(path) = path
                && let Ok(whole) = std::path::absolute(&*path)
            {
                *path = whole;
            }
        }
    }

    /// What to start Rift with again for the same library.
    pub fn library_arguments(&self) -> Vec<String> {
        let mut arguments = Vec::new();
        for (name, path) in [("--library", &self.library), ("--config", &self.config)] {
            if let Some(path) = path {
                let path = std::path::absolute(path).unwrap_or_else(|_| path.clone());
                arguments.extend([name.to_owned(), path.to_string_lossy().into_owned()]);
            }
        }
        if self.trust_commands {
            arguments.push("--trust-legacy-launch".into());
        }
        arguments
    }
}

fn size(text: &str) -> Option<(u32, u32)> {
    let side = |s: &str| {
        s.parse()
            .ok()
            .filter(|n| (1..100_000).contains(n) && !s.starts_with('+'))
    };
    let (width, height) = text.split_once('x')?;
    Some((side(width)?, side(height)?))
}

pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut options = Options::default();
    let mut rest = arguments.into_iter();
    while let Some(argument) = rest.next() {
        let (name, inline) = match argument.split_once('=') {
            Some((name, value)) if name.starts_with("--") => {
                (name.to_owned(), Some(value.to_owned()))
            }
            _ => (argument, None),
        };
        let given = inline.is_some();
        let mut value = || {
            inline
                .clone()
                .or_else(|| rest.next())
                .ok_or(format!("{name} needs a value."))
        };
        let mut takes_value = true;
        match name.as_str() {
            "-l" | "--library" => options.library = Some(value()?.into()),
            "--config" => options.config = Some(value()?.into()),
            "--shot" => options.shot = Some(value()?.into()),
            "--launch" => options.action = Action::Launch(value()?),
            "--window-size" => {
                let size = size(&value()?);
                options.size =
                    Some(size.ok_or("Use WIDTHxHEIGHT with positive integers for --window-size.")?);
            }
            _ => {
                takes_value = false;
                match name.as_str() {
                    "--trust-legacy-launch" => options.trust_commands = true,
                    "--fullscreen" => options.fullscreen = true,
                    "--pad-test" => options.action = Action::PadTest,
                    "--check" => options.action = Action::Check,
                    "-h" | "--help" => options.action = Action::Help,
                    "-v" | "--version" => options.action = Action::Version,
                    _ => return Err(format!("Unknown option {name}. See --help.")),
                }
            }
        }
        if given && !takes_value {
            return Err(format!("{name} takes no value."));
        }
    }
    if options.library.is_some() && options.config.is_some() {
        return Err("Choose either --config or --library.".into());
    }
    if options.trust_commands && options.library.is_none() {
        return Err(
            "--trust-legacy-launch applies to a Pegasus export selected with --library.".into(),
        );
    }
    Ok(options)
}

impl Options {
    /// What was asked for, else your folder configuration, else an export
    /// found where Pegasus keeps it.
    pub fn source(&self, config: &Path, host: &Host) -> Source {
        if let Some(path) = &self.library {
            return Source::Export {
                path: path.clone(),
                trust_commands: self.trust_commands,
            };
        }
        let default = config.join("library.json");
        let export = host.data_home.join("pegasus-launcher/library.json");
        match &self.config {
            Some(path) => Source::Config(path.clone()),
            None if !default.exists() && export.is_file() => Source::Export {
                path: export,
                trust_commands: false,
            },
            None => Source::Config(default),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(arguments: &[&str]) -> Options {
        parse(arguments.iter().map(|a| a.to_string())).unwrap()
    }
    fn fails(arguments: &[&str]) -> bool {
        parse(arguments.iter().map(|a| a.to_string())).is_err()
    }

    #[test]
    fn reads_what_the_qt_application_reads() {
        assert_eq!(ok(&[]).action, Action::Open);
        assert_eq!(
            ok(&["-l", "a.json", "--trust-legacy-launch"]).library,
            Some("a.json".into())
        );
        assert_eq!(
            ok(&["--launch=Tetris (USA)"]).action,
            Action::Launch("Tetris (USA)".into())
        );
        assert_eq!(
            ok(&["--window-size", "1280x720", "--fullscreen"]).size,
            Some((1280, 720))
        );
        assert!(fails(&["--library", "a", "--config", "b"]));
        assert!(fails(&["--trust-legacy-launch"]));
        assert!(fails(&["--config"]));
        assert!(fails(&["--check=yes"]));
        for size in ["1280", "0x5", "-1x5", "+1x5", "1x2x3", "100000x5"] {
            assert!(fails(&["--window-size", size]), "{size}");
        }
    }

    #[test]
    fn finds_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host {
            data_home: dir.path().into(),
            ..Default::default()
        };
        let config = dir.path().join("config");
        assert_eq!(
            ok(&[]).source(&config, &host),
            Source::Config(config.join("library.json"))
        );
        let export = dir.path().join("pegasus-launcher/library.json");
        std::fs::create_dir_all(export.parent().unwrap()).unwrap();
        std::fs::write(&export, "{}").unwrap();
        assert_eq!(
            ok(&[]).source(&config, &host),
            Source::Export {
                path: export,
                trust_commands: false
            }
        );
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("library.json"), "{}").unwrap();
        assert_eq!(
            ok(&[]).source(&config, &host),
            Source::Config(config.join("library.json"))
        );
    }
}

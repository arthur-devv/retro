//! Finding, installing and playing native versions of games that Rift was
//! never told about.
//!
//! Developers publish on GitHub and need to do nothing for Rift. `discover`
//! looks for their projects, `matching` says which of your games one plays,
//! `describe` how each was made and how far it is, `art` finds it a cover,
//! and `manager` installs it the way its own setup file asks for.

pub mod art;
pub mod builds;
pub mod classify;
pub mod describe;
pub mod discover;
pub mod github;
pub mod identify;
pub mod index;
pub mod install;
pub mod manager;
pub mod manifest;
pub mod matching;
pub mod naming;
pub mod opinion;
pub mod program;
pub mod sandbox;
pub mod service;
pub mod setup;
pub mod shared;
pub mod values;

use std::path::PathBuf;

use builds::System;
use describe::{Making, Maturity};
use github::{File, Repository};
use manifest::Manifest;
use matching::Reader;

use crate::emulators::host::Host;
use crate::emulators::registry;
use crate::ports;

/// Where programs, their data and what was found are kept.
pub fn store(host: &Host) -> PathBuf {
    host.data_home.join("rift/projects")
}

/// Take a name apart where a reader would: `Zelda64Recomp` is three words.
pub fn words(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 8);
    let chars: Vec<char> = name.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| chars[i]);
        let after = chars.get(i + 1);
        let starts = before.is_some_and(|b| {
            (c.is_uppercase() && b.is_lowercase())
                || (c.is_uppercase() && b.is_uppercase() && after.is_some_and(|a| a.is_lowercase()))
                || (c.is_ascii_digit() != b.is_ascii_digit()
                    && c.is_alphanumeric()
                    && b.is_alphanumeric())
        });
        if starts {
            out.push(' ');
        }
        out.push(if matches!(c, '-' | '_' | '.') { ' ' } else { c });
    }
    crate::titles::simplified(&out)
}

/// A repository, understood.
pub struct Project {
    pub repository: Repository,
    /// What to call it.
    pub title: String,
    /// The setup file in the repository. The one in the release replaces it.
    pub manifest: Option<Manifest>,
    /// Why that file cannot be used, or empty.
    pub problem: String,
    pub version: String,
    pub published: String,
    /// The release is marked as a test version.
    pub test: bool,
    pub linux: Option<File>,
    pub windows: Option<File>,
    pub reader: Reader,
    pub making: Making,
    pub maturity: Maturity,
    /// What the game itself may be called, likeliest first.
    pub names: Vec<String>,
    /// What to look for a cover by, likeliest first.
    pub cover_names: Vec<naming::Name>,
    /// Rift's own guide for it, or empty.
    pub port: &'static str,
}

impl Project {
    pub fn new(repository: Repository) -> Self {
        let parsed = repository.manifest.as_ref();
        let (manifest, problem) = match parsed.map(|m| Manifest::parse(m.as_bytes())) {
            Some(Ok(manifest)) => (Some(manifest), String::new()),
            Some(Err(why)) => (None, why),
            None => (None, String::new()),
        };
        let name = manifest.as_ref().map(|m| m.name.trim().to_owned());
        let release = builds::current(&repository.releases);
        let mut project = Self {
            title: name
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| words(repository.short_name())),
            version: release.map(|r| r.tag.clone()).unwrap_or_default(),
            published: release.map(|r| r.published.clone()).unwrap_or_default(),
            test: release.is_some_and(|r| r.test),
            linux: release
                .and_then(|r| builds::best(r, System::Linux))
                .cloned(),
            windows: release
                .and_then(|r| builds::best(r, System::Windows))
                .cloned(),
            reader: Reader::empty(),
            making: describe::making(&repository),
            maturity: Maturity::Beta,
            names: vec![],
            cover_names: vec![],
            port: "",
            repository,
            manifest,
            problem,
        };
        project.reader = Reader::new(&project);
        let (repository, version) = (&project.repository, &project.version);
        project.maturity = describe::maturity(repository, version, project.test);
        project.names = project.named();
        project
    }

    fn named(&mut self) -> Vec<String> {
        let port = ports::ports()
            .iter()
            .find(|p| p.is_at(&self.repository.name));
        let port = port.filter(|p| p.guide.is_some());
        self.port = port.map_or("", |p| &p.id);
        let games = self.manifest.iter().flat_map(|m| &m.games);
        let mut names: Vec<_> = port
            .iter()
            .flat_map(|p| p.titles.first().cloned())
            .collect();
        names.extend(
            games
                .map(|g| g.name.clone())
                .filter(|n| !n.is_empty())
                .take(1),
        );
        names.extend(describe::game_of(&self.repository.about));
        // One word of a name is too little when the whole name is known.
        let known = !names.is_empty();
        names.extend(describe::bare(&self.title).filter(|b| !known || b.contains(' ')));
        let mut seen = std::collections::HashSet::new();
        names.retain(|n| seen.insert(crate::titles::comparable(n)));
        names
    }

    /// One Rift has a guide for, that a search has not come across.
    fn of_guide(port: &'static ports::Port, id: u64) -> Self {
        let console = registry::console(&port.console).map_or("", |c| &c.name);
        let name = port.website.trim_start_matches(ports::GITHUB);
        let mut project = Self::new(Repository {
            id,
            name: name.trim_end_matches('/').into(),
            about: format!("Native version of a {console} game. {}", port.needs),
            ..Default::default()
        });
        project.title = port.name.clone();
        project.maturity = Maturity::Released;
        project
    }

    pub fn id(&self) -> String {
        self.repository.id.to_string()
    }

    pub fn file(&self, system: System) -> Option<&File> {
        match system {
            System::Linux => self.linux.as_ref(),
            System::Windows => self.windows.as_ref(),
        }
    }

    /// Is there a build for it? A guide is for the system Rift runs on.
    pub fn on(&self, system: System) -> bool {
        self.file(system).is_some() || (system == System::HERE && !self.port.is_empty())
    }

    pub fn installable(&self) -> bool {
        let sound = |s| self.refusal(s).is_none();
        !self.port.is_empty() || sound(System::Linux) || sound(System::Windows)
    }

    /// Why Rift will not install the build for this system, or `None`.
    pub fn refusal(&self, system: System) -> Option<&str> {
        if cfg!(windows) && system == System::Linux {
            return Some("This build requires Linux.");
        }
        match self.file(system) {
            None if builds::only_installers(&self.repository.releases) => {
                Some("Its release is a Windows installer, which Rift does not run.")
            }
            None => Some("It has no build for this."),
            Some(file) if file.sha256.is_empty() => {
                Some("Its release has no checksum, so Rift cannot tell if the download is sound.")
            }
            Some(_) if !self.problem.is_empty() => Some(&self.problem),
            Some(_) => None,
        }
    }
}

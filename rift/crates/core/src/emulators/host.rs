//! The machine Rift runs on, as a plain value so tests can describe any.

use std::env;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::registry::Source;

#[derive(Debug, Clone, Default)]
pub struct Host {
    pub home: PathBuf,
    pub config_home: PathBuf,
    pub data_home: PathBuf,
    pub cache_home: PathBuf,
    /// `XDG_CONFIG_HOME` was exported.
    pub config_home_set: bool,
    /// Absolute PATH entries only: a ROM folder must never supply a program.
    pub path: Vec<PathBuf>,
    /// The user's Flatpak installation, then the system's.
    pub flatpak_roots: Vec<PathBuf>,
    /// Emulators Rift downloaded, shared with the Qt application.
    pub store: PathBuf,
    pub proc: PathBuf,
    pub sys: PathBuf,
    /// Where drivers and the names of devices are described.
    pub share: PathBuf,
    pub os: String,
    pub arch: String,
    /// `ID` and `ID_LIKE` of os-release.
    pub distro: String,
    pub like: Vec<String>,
}

impl Host {
    pub fn current() -> Self {
        let home = env::home_dir().unwrap_or_else(|| "/".into());
        let xdg = |name: &str| {
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let config = xdg("XDG_CONFIG_HOME");
        let data_home = xdg("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
        let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let field = |name: &str| {
            let value = release.lines().find_map(|l| l.strip_prefix(name));
            value.unwrap_or_default().trim().trim_matches(['"', '\''])
        };
        Self {
            proc: "/proc".into(),
            sys: "/sys".into(),
            share: "/usr/share".into(),
            os: env::consts::OS.into(),
            arch: env::consts::ARCH.into(),
            distro: field("ID=").into(),
            like: field("ID_LIKE=")
                .split_whitespace()
                .map(Into::into)
                .collect(),
            config_home_set: config.is_some(),
            config_home: config.unwrap_or_else(|| home.join(".config")),
            cache_home: xdg("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache")),
            path: env::split_paths(&env::var_os("PATH").unwrap_or_default())
                .filter(|p| p.is_absolute())
                .collect(),
            flatpak_roots: vec![data_home.join("flatpak"), "/var/lib/flatpak".into()],
            store: data_home.join("retro/retro/emulators"),
            data_home,
            home,
        }
    }

    pub fn find(&self, program: &str) -> Option<PathBuf> {
        if program.is_empty() || program.contains('/') {
            return None;
        }
        self.path
            .iter()
            .map(|folder| folder.join(program))
            .find(|p| is_executable(p))
    }

    /// An absolute path to an executable, or a bare name on PATH.
    pub fn resolve_program(&self, name: &str) -> Option<PathBuf> {
        let path = Path::new(name);
        if path.is_absolute() {
            return is_executable(path).then(|| path.to_owned());
        }
        self.find(name)
    }

    pub fn uses_pacman(&self) -> bool {
        // SteamOS calls itself Arch-like, but its system partition is
        // read-only and replaced on every update.
        self.os == "linux"
            && self.distro != "steamos"
            && (self.distro == "arch" || self.like.iter().any(|l| l == "arch"))
            && self.find("pacman").is_some()
    }

    pub fn aur_helper(&self) -> Option<PathBuf> {
        self.uses_pacman()
            .then(|| self.find("paru").or_else(|| self.find("yay")))?
    }

    /// Can emulators be installed from here? If not, why.
    pub fn supports(&self, source: Source) -> Result<(), &'static str> {
        if self.os != "linux" {
            return Err("Rift can only install emulators on Linux for now.");
        }
        if self.arch != "x86_64" {
            return Err("Rift can only install emulators on x86-64 for now.");
        }
        match source {
            Source::System | Source::Aur if !self.uses_pacman() => {
                Err("This source needs Arch Linux.")
            }
            Source::System | Source::Aur if self.find("pkexec").is_none() => {
                Err("Install polkit so Rift can ask for permission to install packages.")
            }
            Source::Aur if self.aur_helper().is_none() => {
                Err("Install paru or yay to use the AUR.")
            }
            Source::Flatpak if self.find("flatpak").is_none() => {
                Err("Install flatpak to use Flathub.")
            }
            Source::External => Err("Rift cannot install from here."),
            _ => Ok(()),
        }
    }
}

pub fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

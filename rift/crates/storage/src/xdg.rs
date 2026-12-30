//! Where Linux programs keep their files, as a plain value so that tests can
//! describe any home folder.

use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone, Default)]
pub struct Dirs {
    pub home: PathBuf,
    pub config_home: PathBuf,
    pub data_home: PathBuf,
    pub cache_home: PathBuf,
    /// `XDG_CONFIG_HOME` was exported, which some emulators treat apart.
    pub config_home_set: bool,
    /// `/proc`, to see which files are open.
    pub proc: PathBuf,
}

impl Dirs {
    pub fn current() -> Self {
        // The specification says to ignore relative values.
        let xdg = |name: &str| env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let home = env::home_dir().filter(|p| p.is_absolute()).unwrap_or_else(|| "/".into());
        let config = xdg("XDG_CONFIG_HOME");
        Self {
            config_home_set: config.is_some(),
            config_home: config.unwrap_or_else(|| home.join(".config")),
            data_home: xdg("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share")),
            cache_home: xdg("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache")),
            proc: "/proc".into(),
            home,
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_home.join("rift/storage.json")
    }
    /// Lets you add an emulator, or say where one keeps its files.
    pub fn adapters_file(&self) -> PathBuf {
        self.config_home.join("rift/adapters.json")
    }
    /// Plans, journals and the lock. Not part of the storage, because a
    /// migration must be recoverable while the storage is not connected.
    pub fn state(&self) -> PathBuf {
        self.data_home.join("rift/storage")
    }
    pub fn cache(&self) -> PathBuf {
        self.cache_home.join("rift")
    }
    pub fn default_root(&self) -> PathBuf {
        self.home.join("Rift")
    }
}

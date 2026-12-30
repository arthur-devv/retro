//! Where Rift keeps games, updates, saves and everything around them.
//!
//! See `docs/STORAGE.md` for the layout, the rules a migration follows and
//! what other parts of Rift should call.

pub mod adapters;
#[cfg(feature = "ts")]
pub mod bindings;
pub mod classify;
pub mod clean;
pub mod error;
pub mod files;
pub mod import;
pub mod integrity;
mod json;
pub mod layout;
pub mod library;
mod lock;
pub mod manager;
pub mod migrate;
pub mod provider;
pub mod reference;
pub mod saves;
pub mod storage;
pub mod usage;
pub mod xdg;

pub use error::{Error, Kind, Result};
pub use files::Task;
pub use layout::{Category, GameRef};
pub use lock::Lock;
pub use manager::Manager;
pub use reference::StorageRef;
pub use storage::Storage;
pub use xdg::Dirs;

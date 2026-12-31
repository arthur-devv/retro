//! Rift without a window: the library, progress, emulators, native versions
//! and running games. The desktop application only adds an interface.

pub mod artwork;
pub mod catalogue;
pub mod check;
pub mod covers;
pub mod emulators;
pub mod engine;
pub mod hardware;
pub mod iidb;
pub mod keys;
pub mod launch;
pub mod library;
pub mod native;
pub mod network;
pub mod performance;
pub mod pictures;
pub mod portraits;
pub mod ports;
pub mod projects;
pub mod query;
pub mod saves;
pub mod session;
pub mod state_file;
pub mod store;
pub mod titles;
pub mod version;

pub use emulators::host::Host;
pub use engine::{Engine, Event};

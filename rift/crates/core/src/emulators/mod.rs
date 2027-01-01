pub mod host;
pub mod installation;
pub mod jobs;
pub mod manager;
pub mod melon;
pub mod package;
pub mod payload;
pub mod registry;
pub mod releases;
pub mod version;
#[cfg(any(windows, test))]
mod windows;

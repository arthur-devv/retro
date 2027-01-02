//! Rift without a window: the library, progress, emulators, native versions
//! and running games. The desktop application only adds an interface.

pub mod account;
pub mod appimage;
pub mod artwork;
pub mod catalogue;
pub mod check;
pub mod covers;
pub mod emulators;
pub mod engine;
pub mod files;
pub mod gamedb;
pub mod hardware;
pub mod identity;
pub mod iidb;
pub mod keys;
pub mod launch;
pub mod library;
pub mod lookup;
pub mod native;
pub mod network;
mod output;
pub mod performance;
pub mod pictures;
pub mod portraits;
pub mod ports;
pub mod projects;
pub mod query;
pub mod release;
pub mod saves;
#[cfg_attr(windows, path = "session_windows.rs")]
pub mod session;
pub mod setup;
pub mod state_file;
pub mod store;
pub mod titles;
pub mod version;

pub use emulators::host::Host;
pub use engine::{Engine, Event};

/// Windows opens a console window for every console program a windowed one
/// starts. Helpers such as tar work without it.
pub(crate) trait Quiet {
    fn quiet(&mut self) -> &mut Self;
}

impl Quiet for std::process::Command {
    fn quiet(&mut self) -> &mut Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
            self.creation_flags(CREATE_NO_WINDOW);
        }
        self
    }
}

impl Quiet for tokio::process::Command {
    fn quiet(&mut self) -> &mut Self {
        self.as_std_mut().quiet();
        self
    }
}

#[cfg(unix)]
fn available_space(folder: &std::path::Path) -> Option<u64> {
    rustix::fs::statvfs(folder)
        .ok()
        .map(|disk| disk.f_bavail.saturating_mul(disk.f_frsize))
}

#[cfg(windows)]
fn available_space(folder: &std::path::Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path: Vec<_> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut bytes = 0;
    // The terminated path and output remain valid throughout this call.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(bytes)
}

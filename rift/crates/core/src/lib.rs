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
#[cfg_attr(windows, path = "session_windows.rs")]
pub mod session;
pub mod state_file;
pub mod store;
pub mod titles;

pub use emulators::host::Host;
pub use engine::{Engine, Event};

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

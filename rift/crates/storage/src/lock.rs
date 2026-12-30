use std::fs::File;

use rustix::fs::{FlockOperation, flock};

use crate::error::{Error, Kind, Result};
use crate::files::create_dir;
use crate::xdg::Dirs;

/// Held while files change, so that two windows never work on the storage at
/// once. The system releases it when the program ends in any way.
pub struct Lock(#[allow(dead_code)] File);

impl Lock {
    pub fn acquire(dirs: &Dirs) -> Result<Self> {
        let folder = dirs.state();
        create_dir(&folder)?;
        let path = folder.join("lock");
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| Error::io("open", &path, &e))?;
        // `held` takes the lock for a moment too, which is no reason to fail.
        for _ in 0..5 {
            if flock(&file, FlockOperation::NonBlockingLockExclusive).is_ok() {
                return Ok(Self(file));
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(Error::new(Kind::InUse, "Rift is already working on the storage."))
    }

    /// Is another Rift changing files right now?
    pub fn held(dirs: &Dirs) -> bool {
        File::open(dirs.state().join("lock")).is_ok_and(|f| flock(&f, FlockOperation::NonBlockingLockShared).is_err())
    }
}

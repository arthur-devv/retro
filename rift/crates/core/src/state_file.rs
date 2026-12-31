//! Small JSON files shared with the Qt application.
//!
//! Both applications may be open at once, so every write merges into the
//! latest file under the same lock Qt's `QLockFile` takes, and replaces the
//! file atomically. A malformed file is left alone for recovery.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(unix)]
use rustix::fs::{FlockOperation, flock};
use serde::Serialize;
use serde_json::{Map, Value};

pub type Object = Map<String, Value>;

const MAX_BYTES: u64 = 32 * 1024 * 1024;
const LOCK_WAIT: Duration = Duration::from_millis(500);

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Read at most `limit` bytes, or fail if there are more.
pub fn read_limited(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(invalid("not a regular file"));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid("the file is too large"));
    }
    Ok(bytes)
}

/// A missing file reads as an empty object. A link is refused, because the
/// atomic write would replace it.
pub fn read(path: &Path) -> io::Result<Object> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Object::new()),
        Err(e) => return Err(e),
        Ok(m) if !m.is_file() => return Err(invalid("not a regular file")),
        Ok(_) => {}
    }
    match serde_json::from_slice(&read_limited(path, MAX_BYTES)?) {
        Ok(Value::Object(object)) => Ok(object),
        _ => Err(invalid("not a JSON object")),
    }
}

pub fn update(path: &Path, edit: impl FnOnce(&mut Object)) -> io::Result<Object> {
    let folder = path.parent().ok_or_else(|| invalid("no parent folder"))?;
    fs::create_dir_all(folder)?;
    let _lock = Lock::acquire(&with_suffix(path, ".lock"), LOCK_WAIT)?;
    let mut values = read(path)?;
    edit(&mut values);

    // Four spaces, as Qt writes it.
    let mut bytes = Vec::new();
    let format = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    values.serialize(&mut serde_json::Serializer::with_formatter(
        &mut bytes, format,
    ))?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid("the file would be too large"));
    }
    write_atomic(path, &bytes, 0o600)?;
    Ok(values)
}

pub fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let temporary = with_suffix(path, &format!(".{}.tmp", std::process::id()));
    let result = (|| {
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        options.mode(mode);
        #[cfg(windows)]
        let _ = mode;
        let mut file = options
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Does a running program hold this lock?
pub fn is_locked(lock: &Path) -> bool {
    lock.exists() && !Lock::abandoned(lock)
}

/// The protocol of `QLockFile`: whoever creates the file owns it, describes
/// itself inside and holds an advisory lock on it until it is removed.
pub struct Lock {
    #[cfg(unix)]
    path: PathBuf,
    _file: File,
}

#[cfg(windows)]
impl Lock {
    // Exclusive sharing is atomic with open. Windows releases the lock
    // and deletes the file even if the process exits unexpectedly.
    pub fn acquire(path: &Path, wait: Duration) -> io::Result<Self> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;
        let start = Instant::now();
        loop {
            match OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
                .open(path)
            {
                Ok(file) => return Ok(Self { _file: file }),
                // In use, or closed just now and still being deleted.
                Err(e) if matches!(e.raw_os_error(), Some(32 | 5)) => {
                    if start.elapsed() >= wait {
                        if e.raw_os_error() == Some(5) {
                            return Err(e);
                        }
                        return Err(io::Error::new(
                            io::ErrorKind::WouldBlock,
                            "the file is in use",
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn abandoned(path: &Path) -> bool {
        Self::acquire(path, Duration::ZERO).is_ok()
    }
}

#[cfg(unix)]
impl Lock {
    /// Take the lock, waiting at most this long for its owner.
    pub fn acquire(path: &Path, wait: Duration) -> io::Result<Self> {
        let start = Instant::now();
        loop {
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o644)
                .open(path)
            {
                Ok(mut file) => {
                    let _ = flock(&file, FlockOperation::NonBlockingLockExclusive);
                    file.write_all(Self::owner().as_bytes())?;
                    return Ok(Self {
                        path: path.into(),
                        _file: file,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    if Self::abandoned(path) {
                        let _ = fs::remove_file(path);
                    } else if start.elapsed() >= wait {
                        return Err(io::Error::new(
                            io::ErrorKind::WouldBlock,
                            "the file is in use",
                        ));
                    } else {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn owner() -> String {
        let line = |path: &str| {
            fs::read_to_string(path)
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        let program = std::env::current_exe().ok();
        let program = program
            .as_deref()
            .and_then(Path::file_name)
            .unwrap_or_default();
        format!(
            "{}\n{}\n{}\n{}\n{}\n",
            std::process::id(),
            program.to_string_lossy(),
            line("/proc/sys/kernel/hostname"),
            line("/etc/machine-id"),
            line("/proc/sys/kernel/random/boot_id"),
        )
    }

    /// A live owner holds the advisory lock. Its process must also be gone,
    /// so that a file caught between its creation and its lock is kept.
    fn abandoned(path: &Path) -> bool {
        let Ok(file) = File::open(path) else {
            return false;
        };
        if flock(&file, FlockOperation::NonBlockingLockExclusive).is_err() {
            return false;
        }
        let mut text = String::new();
        if (&file).take(4096).read_to_string(&mut text).is_err() {
            return false;
        }
        match text.lines().next().and_then(|pid| pid.parse::<u32>().ok()) {
            Some(pid) => !Path::new(&format!("/proc/{pid}")).exists(),
            None => file
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|time| time.elapsed().ok())
                .is_some_and(|age| age > Duration::from_secs(30)),
        }
    }
}

#[cfg(unix)]
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_and_preserves_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deep/state.json");
        update(&path, |v| drop(v.insert("a".into(), 1.into()))).unwrap();
        update(&path, |v| drop(v.insert("b".into(), 2.into()))).unwrap();
        let values = read(&path).unwrap();
        assert_eq!((&values["a"], &values["b"]), (&1.into(), &2.into()));
        assert_eq!(
            fs::read_dir(path.parent().unwrap()).unwrap().count(),
            1,
            "nothing left behind"
        );
    }

    #[test]
    fn never_replaces_a_malformed_file_or_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        fs::write(&path, "{ broken").unwrap();
        assert!(update(&path, |_| ()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ broken");

        #[cfg(unix)]
        {
            let link = dir.path().join("link.json");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert!(update(&link, |_| ()).is_err());
        }
    }

    #[test]
    fn respects_a_live_lock_and_recovers_from_a_dead_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let lock = dir.path().join("state.json.lock");

        let held = Lock::acquire(&lock, Duration::ZERO).unwrap();
        assert!(update(&path, |_| ()).is_err());
        drop(held);

        // Above the largest process ID Linux hands out.
        fs::write(&lock, "999999999\nretro\nhost\n").unwrap();
        update(&path, |_| ()).unwrap();
        assert!(!lock.exists());
    }

    #[test]
    fn concurrent_writers_lose_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::thread::scope(|scope| {
            for n in 0..8 {
                let path = &path;
                // A slow disk can keep the file in use for longer than one
                // update waits. That changes nothing, so take another turn.
                scope.spawn(move || {
                    while let Err(e) = update(path, |v| drop(v.insert(n.to_string(), n.into()))) {
                        assert_eq!(e.kind(), io::ErrorKind::WouldBlock, "{e}");
                    }
                });
            }
        });
        assert_eq!(read(&path).unwrap().len(), 8);
    }
}

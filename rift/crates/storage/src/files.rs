//! File operations that never overwrite and never lose the original.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rustix::fs::{Advice, CWD, RenameFlags};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::error::{Error, Kind, Result};
use crate::layout::hex;

/// What unfinished copies are called. Safe to delete when nothing is running.
pub const PARTIAL: &str = ".rift-partial-";

/// How far a long operation is, and whether you asked it to stop.
pub struct Task<'a> {
    cancel: &'a AtomicBool,
    report: &'a dyn Fn(&str, u64, u64),
}

impl<'a> Task<'a> {
    /// `report` is called with what is happening, how much is done and the total.
    pub fn new(cancel: &'a AtomicBool, report: &'a dyn Fn(&str, u64, u64)) -> Self {
        Self { cancel, report }
    }
    /// Nobody is watching and it cannot be stopped.
    pub fn quiet() -> Task<'static> {
        static NEVER: AtomicBool = AtomicBool::new(false);
        Task { cancel: &NEVER, report: &|_, _, _| {} }
    }
    /// The same report, for work that must not stop halfway.
    pub fn unstoppable(&self) -> Task<'a> {
        Task { cancel: Self::quiet().cancel, report: self.report }
    }
    pub fn check(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) { Err(Error::cancelled()) } else { Ok(()) }
    }
    pub fn say(&self, what: &str, done: u64, total: u64) {
        (self.report)(what, done, total);
    }
}

/// Resolve `.` and `..` without touching the disk.
pub fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => drop(out.pop()),
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// Where a path really is, following links, even if its end does not exist.
pub fn real(path: &Path) -> PathBuf {
    let path = clean(path);
    let mut missing = Vec::new();
    let mut at = path.as_path();
    loop {
        if let Ok(found) = at.canonicalize() {
            return missing.iter().rev().fold(found, |p: PathBuf, name: &OsString| p.join(name));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_owned());
                at = parent;
            }
            _ => return path,
        }
    }
}

/// Present in any form, including a link that leads nowhere.
pub fn occupied(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

pub fn modified(meta: &fs::Metadata) -> i128 {
    i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec())
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// `20261229-231500`, in UTC, so that names sort by time.
pub fn stamp(seconds: u64) -> String {
    let (days, rest) = ((seconds / 86400) as i64, seconds % 86400);
    // Civil date from days, counting years from March.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}-{:02}{:02}{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

/// Random enough to name something nobody else has.
pub fn unique_id() -> String {
    fs::read_to_string("/proc/sys/kernel/random/uuid")
        .map(|id| id.trim().to_owned())
        .unwrap_or_else(|_| format!("{:x}-{:x}", std::process::id(), now()))
}

pub fn create_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(|e| Error::io("create", path, &e))
}

pub fn read_limited(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a regular file"));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the file is too large"));
    }
    Ok(bytes)
}

/// Wait until everything written or renamed on these disks would survive a
/// power cut. A rename alone may still be only in memory.
pub fn settle<'a>(paths: impl IntoIterator<Item = &'a Path>) {
    let mut disks = Vec::new();
    for path in paths {
        let at = exists_above(path);
        if !disks.contains(&device(at)) {
            disks.push(device(at));
            // Without support for one disk, wait for all of them.
            if File::open(at).and_then(|f| rustix::fs::syncfs(&f).map_err(Into::into)).is_err() {
                rustix::fs::sync();
            }
        }
    }
}

fn sync_folder(path: &Path) {
    // Some file systems refuse this; the rename itself still happened.
    if let Some(folder) = path.parent() {
        let _ = File::open(folder).and_then(|f| f.sync_all());
    }
}

/// A free name beside `path` for a copy in progress.
fn partial(path: &Path) -> PathBuf {
    path.with_file_name(format!("{PARTIAL}{}", unique_id()))
}

/// Replace a small file Rift owns, so that a crash leaves the old or the new.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(folder) = path.parent() {
        create_dir(folder)?;
    }
    let temporary = partial(path);
    let mode = fs::metadata(path).map_or(0o644, |m| m.mode() & 0o7777);
    let result = (|| {
        let mut file = OpenOptions::new().write(true).create_new(true).mode(mode).open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&temporary);
        return Err(Error::io("save", path, &e));
    }
    sync_folder(path);
    Ok(())
}

/// Move within one file system. Fails if anything is at `to` already.
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    match rustix::fs::renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // Some network file systems do not know the flag.
        Err(rustix::io::Errno::INVAL | rustix::io::Errno::NOSYS | rustix::io::Errno::NOTSUP) => {
            if occupied(to) {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(from, to)
        }
        result => result.map_err(Into::into),
    }
}

fn digest(file: &mut File, task: &Task, mut each: impl FnMut(&[u8]) -> io::Result<()>) -> Result<std::result::Result<String, io::Error>> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        task.check()?;
        match file.read(&mut buffer) {
            Ok(0) => return Ok(Ok(hex(&hash.finalize()))),
            Ok(n) => {
                hash.update(&buffer[..n]);
                if let Err(e) = each(&buffer[..n]) {
                    return Ok(Err(e));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Ok(Err(e)),
        }
    }
}

/// SHA-256 of a file. `each` hears how many bytes were read, piece by piece.
pub fn hash_file(path: &Path, task: &Task, each: &mut dyn FnMut(u64)) -> Result<String> {
    let mut file = File::open(path).map_err(|e| Error::io("read", path, &e))?;
    digest(&mut file, task, |b| {
        each(b.len() as u64);
        Ok(())
    })?
    .map_err(|e| Error::io("read", path, &e))
}

/// Write a copy under a temporary name and read it back from the disk.
/// Returns the copy and its checksum.
fn checked_copy(from: &Path, to: &Path, task: &Task, each: &mut dyn FnMut(u64)) -> Result<(PathBuf, String)> {
    let temporary = partial(to);
    let result = (|| {
        let read = |e: &io::Error| Error::io("read", from, e);
        let write = |e: &io::Error| Error::io("write", to, e);
        let mut source = File::open(from).map_err(|e| read(&e))?;
        let before = source.metadata().map_err(|e| read(&e))?;
        if !before.is_file() {
            return Err(Error::invalid(format!("{} is not a regular file.", from.display())));
        }
        let mut copy = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)
            .map_err(|e| write(&e))?;
        let mut failed = None;
        let sum = digest(&mut source, task, |b| {
            each(b.len() as u64);
            copy.write_all(b).inspect_err(|e| failed = Some(write(e)))
        })?
        .map_err(|e| failed.unwrap_or_else(|| read(&e)))?;
        copy.set_permissions(before.permissions()).map_err(|e| write(&e))?;
        if let Ok(time) = before.modified() {
            // The library calls this the day you added the game.
            let _ = copy.set_modified(time);
        }
        copy.sync_all().map_err(|e| write(&e))?;
        // Read the disk, not what is still in memory.
        let _ = rustix::fs::fadvise(&copy, 0, None, Advice::DontNeed);
        drop(copy);
        let after = fs::metadata(from).map_err(|e| read(&e))?;
        if (after.len(), modified(&after)) != (before.len(), modified(&before)) {
            return Err(Error::new(Kind::InUse, format!("{} changed while it was copied.", from.display())));
        }
        if hash_file(&temporary, task, &mut |_| {})? != sum {
            return Err(Error::new(Kind::Corrupt, format!("The copy of {} does not match it.", from.display())));
        }
        Ok(sum)
    })();
    match result {
        Ok(sum) => Ok((temporary, sum)),
        Err(e) => {
            let _ = fs::remove_file(&temporary);
            Err(e)
        }
    }
}

/// Copy to a place where nothing is yet, and verify it. Returns the checksum.
pub fn copy_new(from: &Path, to: &Path, task: &Task, each: &mut dyn FnMut(u64)) -> Result<String> {
    if occupied(to) {
        return Err(Error::new(Kind::Conflict, format!("{} exists already.", to.display())));
    }
    if let Some(folder) = to.parent() {
        create_dir(folder)?;
    }
    let (copy, sum) = checked_copy(from, to, task, each)?;
    if let Err(e) = rename_new(&copy, to) {
        let _ = fs::remove_file(&copy);
        return Err(Error::io("create", to, &e));
    }
    sync_folder(to);
    Ok(sum)
}

/// The same, but takes the place of what is there. Only for restoring a
/// backup after you agreed to it.
pub fn copy_over(from: &Path, to: &Path, task: &Task) -> Result<String> {
    if let Some(folder) = to.parent() {
        create_dir(folder)?;
    }
    // Write through a link rather than replacing it.
    let to = &real(to);
    let (copy, sum) = checked_copy(from, to, task, &mut |_| {})?;
    if let Err(e) = fs::rename(&copy, to) {
        let _ = fs::remove_file(&copy);
        return Err(Error::io("replace", to, &e));
    }
    sync_folder(to);
    Ok(sum)
}

/// Same size and same content.
pub fn identical(a: &Path, b: &Path, task: &Task) -> Result<bool> {
    let size = |p: &Path| fs::metadata(p).ok().filter(fs::Metadata::is_file).map(|m| m.len());
    if size(a).is_none() || size(a) != size(b) {
        return Ok(false);
    }
    Ok(hash_file(a, task, &mut |_| {})? == hash_file(b, task, &mut |_| {})?)
}

pub fn exists_above(path: &Path) -> &Path {
    path.ancestors().find(|p| p.exists()).unwrap_or(Path::new("/"))
}

/// Bytes free for you, and the size of the disk.
pub fn space(path: &Path) -> Result<(u64, u64)> {
    let at = exists_above(path);
    let s = rustix::fs::statvfs(at).map_err(|e| Error::io("measure", at, &e.into()))?;
    Ok((s.f_bavail * s.f_frsize, s.f_blocks * s.f_frsize))
}

pub fn device(path: &Path) -> Option<u64> {
    fs::metadata(exists_above(path)).ok().map(|m| m.dev())
}

/// Size and number of files below a folder, or of one file. Links are counted
/// as nothing, so that a file is never counted twice.
pub fn measure(path: &Path) -> (u64, u64) {
    WalkDir::new(real(path))
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .fold((0, 0), |(bytes, files), m| (bytes + m.len(), files + 1))
}

/// The names of programs that have something at one of these paths open, work
/// in it or were started with it.
pub fn users_of(paths: &[PathBuf], proc: &Path) -> Vec<String> {
    let paths: Vec<PathBuf> = paths.iter().flat_map(|p| [p.clone(), real(p)]).collect();
    let within = |p: &Path| paths.iter().any(|folder| p.starts_with(folder));
    let mentions = |text: &[u8]| {
        text.split(|b| *b == 0).any(|word| {
            // "--game=/path" as well as a plain path.
            let word = String::from_utf8_lossy(word);
            word.find('/').is_some_and(|i| within(Path::new(&word[i..])))
        })
    };
    let mut names = Vec::new();
    for process in fs::read_dir(proc).into_iter().flatten().flatten() {
        let pid = process.file_name();
        let Some(pid) = pid.to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        if pid == std::process::id() {
            continue;
        }
        let folder = process.path();
        let mut links = vec![folder.join("cwd"), folder.join("exe")];
        links.extend(fs::read_dir(folder.join("fd")).into_iter().flatten().flatten().map(|e| e.path()));
        let mapped = || {
            fs::read_to_string(folder.join("maps"))
                .is_ok_and(|m| m.lines().filter_map(|l| l.find('/').map(|i| &l[i..])).any(|p| within(Path::new(p))))
        };
        if links.iter().any(|l| fs::read_link(l).is_ok_and(|p| within(&p)))
            || fs::read(folder.join("cmdline")).is_ok_and(|c| mentions(&c))
            || mapped()
        {
            let name = fs::read_to_string(folder.join("comm")).unwrap_or_default().trim().to_owned();
            let name = if name.is_empty() { format!("process {pid}") } else { name };
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names.sort();
    names
}

pub fn human(bytes: u64) -> String {
    let units = ["bytes", "KB", "MB", "GB", "TB"];
    let (mut size, mut unit) = (bytes as f64, 0);
    while size >= 1000.0 && unit < units.len() - 1 {
        size /= 1000.0;
        unit += 1;
    }
    if unit == 0 || size >= 100.0 { format!("{size:.0} {}", units[unit]) } else { format!("{size:.1} {}", units[unit]) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::time::Duration;

    #[test]
    fn stamps_are_civil_dates() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(951_782_400), "20000229-000000");
        assert_eq!(stamp(1_798_586_100), "20261229-231500");
    }

    #[test]
    fn copies_keep_time_and_mode_and_never_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("deep/b"));
        fs::write(&a, "game").unwrap();
        let old = SystemTime::now() - Duration::from_secs(90_000);
        File::options().write(true).open(&a).unwrap().set_modified(old).unwrap();
        let sum = copy_new(&a, &b, &Task::quiet(), &mut |_| {}).unwrap();
        assert_eq!(sum, hash_file(&a, &Task::quiet(), &mut |_| {}).unwrap());
        let (x, y) = (fs::metadata(&a).unwrap(), fs::metadata(&b).unwrap());
        assert_eq!((modified(&x), x.mode()), (modified(&y), y.mode()));

        fs::write(&b, "mine").unwrap();
        assert_eq!(copy_new(&a, &b, &Task::quiet(), &mut |_| {}).unwrap_err().kind, Kind::Conflict);
        assert_eq!(rename_new(&a, &b).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&b).unwrap(), "mine");
        assert_eq!(fs::read_dir(b.parent().unwrap()).unwrap().count(), 1, "nothing left behind");
    }

    #[test]
    fn a_cancelled_copy_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a"), vec![1; 3 << 20]).unwrap();
        let stop = AtomicBool::new(false);
        let to = dir.path().join("to/a");
        let task = Task::new(&stop, &|_, _, _| {});
        let e = copy_new(&dir.path().join("a"), &to, &task, &mut |_| stop.store(true, Ordering::Relaxed)).unwrap_err();
        assert_eq!(e.kind, Kind::Cancelled);
        assert_eq!(fs::read_dir(to.parent().unwrap()).unwrap().count(), 0);
    }

    #[test]
    fn finds_the_real_place_of_a_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        fs::create_dir(home.join("real")).unwrap();
        symlink(home.join("real"), home.join("link")).unwrap();
        assert_eq!(real(&home.join("link/new/file")), home.join("real/new/file"));
    }

    #[test]
    fn sees_programs_that_use_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let roms = home.join("ROMs/nds");
        let process = |pid: &str, name: &str, command: &str| {
            let p = home.join("proc").join(pid);
            fs::create_dir_all(p.join("fd")).unwrap();
            fs::write(p.join("comm"), format!("{name}\n")).unwrap();
            fs::write(p.join("cmdline"), command).unwrap();
            p
        };
        symlink(roms.join("a.nds"), process("10", "melonDS", "melonDS").join("fd/3")).unwrap();
        process("11", "recomp", &format!("recomp\0--game={}/b.nds\0", roms.display()));
        process("12", "shell", &format!("ls\0{}-other\0", roms.display()));
        assert_eq!(users_of(&[roms], &home.join("proc")), ["melonDS", "recomp"]);
    }
}

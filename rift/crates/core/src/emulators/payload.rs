//! Emulators Rift downloaded: one folder each, with a receipt of what was put
//! there. Only listed files are ever deleted, so saves an emulator keeps
//! beside its program stay.
//!
//! `<store>/<id>/app` is the installed version, `previous` the old one while
//! an update replaces it. The Qt application reads and writes the same.

use std::fs;
use std::io;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use super::host::is_executable;
use crate::state_file::{Lock, read_limited, write_atomic};

const RECEIPT: &str = ".retro.json";

/// What an emulator was installed from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Origin {
    pub version: String,
    pub published: String,
    pub asset: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Installed {
    pub program: PathBuf,
    /// Empty when the emulator has updated itself.
    pub version: String,
    pub published: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Receipt {
    version: String,
    published: String,
    asset: String,
    sha256: String,
    program: String,
    // Qt writes every number as a double.
    size: f64,
    modified: f64,
    files: Vec<String>,
}

pub fn root(store: &Path, id: &str) -> PathBuf {
    store.join(id)
}
pub fn app(store: &Path, id: &str) -> PathBuf {
    root(store, id).join("app")
}
fn previous(store: &Path, id: &str) -> PathBuf {
    root(store, id).join("previous")
}
pub fn lock_path(store: &Path) -> PathBuf {
    store.join(".lock")
}

/// Nobody else may change the store while this is held.
pub fn lock(store: &Path) -> io::Result<Lock> {
    Lock::acquire(&lock_path(store), std::time::Duration::ZERO)
}

/// A link counts, wherever it leads.
fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

fn stays_inside(path: &str) -> bool {
    let mut plain = PathBuf::new();
    for part in Path::new(path).components() {
        match part {
            Component::Normal(name) => plain.push(name),
            _ => return false,
        }
    }
    #[cfg(windows)]
    let path = path.replace('/', "\\");
    !path.is_empty() && plain.as_os_str() == std::ffi::OsStr::new(&path)
}

fn receipt(folder: &Path) -> Receipt {
    read_limited(&folder.join(RECEIPT), 4 * 1024 * 1024)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn listed(folder: &Path) -> Vec<String> {
    let mut files = receipt(folder).files;
    files.retain(|f| stays_inside(f));
    files
}

fn files_under(folder: &Path) -> Vec<String> {
    let mut files: Vec<_> = walkdir::WalkDir::new(folder)
        .into_iter()
        .flatten()
        .filter(|e| !e.file_type().is_dir())
        .filter_map(|e| Some(e.path().strip_prefix(folder).ok()?.to_str()?.to_owned()))
        .filter(|f| f != RECEIPT)
        .collect();
    files.sort();
    files
}

fn modified(meta: &fs::Metadata) -> f64 {
    let time = meta.modified().ok();
    time.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0.0, |d| d.as_millis() as f64)
}

/// The emulator in this folder, if there is one Rift installed.
pub fn read(folder: &Path) -> Option<Installed> {
    let receipt = receipt(folder);
    let program = folder.join(&receipt.program);
    if !stays_inside(&receipt.program) || !is_executable(&program) {
        return None;
    }
    let meta = program.metadata().ok()?;
    let untouched = receipt.size == meta.len() as f64 && receipt.modified == modified(&meta);
    Some(Installed {
        program,
        version: if untouched {
            receipt.version
        } else {
            String::new()
        },
        published: if untouched {
            receipt.published
        } else {
            String::new()
        },
    })
}

fn remove_empty_folders(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            remove_empty_folders(&entry.path());
        }
    }
    let _ = fs::remove_dir(folder); // refuses while anything is left
}

/// Delete the files a receipt lists, and nothing else.
fn remove_listed(folder: &Path) -> bool {
    let mut removed = true;
    for file in listed(folder) {
        let path = folder.join(file);
        if exists(&path) {
            removed &= fs::remove_file(path).is_ok();
        }
    }
    if removed {
        let _ = fs::remove_file(folder.join(RECEIPT));
    }
    remove_empty_folders(folder);
    removed
}

/// Move files Rift did not install from the old version to the new one. A
/// file the new version also ships stays where it was.
fn carry_over(from: &Path, to: &Path) -> bool {
    let own = listed(from);
    let mut complete = true;
    for file in files_under(from) {
        if own.contains(&file) {
            continue;
        }
        let target = to.join(&file);
        let moved = !exists(&target)
            && fs::create_dir_all(target.parent().unwrap_or(to)).is_ok()
            && fs::rename(from.join(&file), &target).is_ok();
        complete &= moved;
    }
    complete
}

/// Put a complete, unpacked emulator in place of the installed one.
pub fn commit(
    store: &Path,
    id: &str,
    staged: &Path,
    executable: &str,
    origin: Origin,
) -> Result<(), String> {
    let program = staged.join(executable);
    let metadata = match program.symlink_metadata() {
        Ok(meta) if stays_inside(executable) && meta.is_file() => meta,
        _ => return Err("The download does not contain the program.".into()),
    };
    #[cfg(windows)]
    if !is_executable(&program) {
        return Err("The download does not contain a Windows executable.".into());
    }
    #[cfg(unix)]
    {
        let mut mode = metadata.permissions();
        mode.set_mode(mode.mode() | 0o111);
        fs::set_permissions(&program, mode)
            .map_err(|_| "Could not make the program executable.".to_owned())?;
    }

    let write = || -> io::Result<()> {
        let meta = metadata;
        let receipt = Receipt {
            version: origin.version,
            published: origin.published,
            asset: origin.asset,
            sha256: origin.sha256,
            program: executable.into(),
            size: meta.len() as f64,
            modified: modified(&meta),
            files: files_under(staged),
        };
        write_atomic(
            &staged.join(RECEIPT),
            &serde_json::to_vec_pretty(&receipt)?,
            0o600,
        )
    };
    write().map_err(|_| format!("Could not write to {}.", store.display()))?;

    recover(store, id);
    let (current, old) = (app(store, id), previous(store, id));
    let folder = root(store, id);
    let replacing = exists(&current);
    if replacing && (exists(&old) || fs::rename(&current, &old).is_err()) {
        return Err(format!(
            "Could not set the installed version aside in {}.",
            folder.display()
        ));
    }
    if fs::rename(staged, &current).is_err() {
        if replacing {
            let _ = fs::rename(&old, &current);
        }
        return Err(format!(
            "Could not move the new version into {}.",
            folder.display()
        ));
    }
    if replacing && carry_over(&old, &current) {
        remove_listed(&old);
    }
    Ok(())
}

/// Remove what was installed. Says whether files of the emulator's own stay.
pub fn remove(store: &Path, id: &str) -> Result<bool, String> {
    recover(store, id);
    let folder = app(store, id);
    if !remove_listed(&folder) {
        return Err(format!(
            "Some files in {} could not be removed.",
            folder.display()
        ));
    }
    let _ = fs::remove_dir(root(store, id));
    Ok(!files_under(&folder).is_empty())
}

/// Finish, or undo, an update that was interrupted.
pub fn recover(store: &Path, id: &str) {
    let (current, old) = (app(store, id), previous(store, id));
    if !exists(&old) {
        return;
    }
    if !exists(&current) {
        let _ = fs::rename(&old, &current);
    } else if carry_over(&old, &current) {
        remove_listed(&old);
    }
}

/// Downloads that were cut off with Rift itself.
pub fn clear_downloads(store: &Path, id: &str) {
    for entry in fs::read_dir(root(store, id))
        .into_iter()
        .flatten()
        .flatten()
    {
        let stale = entry.file_name().to_string_lossy().starts_with("download-");
        if stale && entry.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(folder: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = folder.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }
    fn origin(version: &str) -> Origin {
        Origin {
            version: version.into(),
            ..Default::default()
        }
    }

    #[test]
    fn replaces_only_what_it_installed() {
        let dir = tempfile::tempdir().unwrap();
        let (store, staged) = (dir.path().join("store"), dir.path().join("staged"));
        fs::create_dir_all(root(&store, "x")).unwrap();
        stage(
            &staged,
            &[("bin/x.exe", "one"), ("lib/old", ""), ("shared", "1")],
        );
        commit(&store, "x", &staged, "bin/x.exe", origin("1")).unwrap();
        let app = app(&store, "x");
        stage(&app, &[("saves/a.sav", "progress")]);

        stage(&staged, &[("bin/x.exe", "two"), ("shared", "2")]);
        commit(&store, "x", &staged, "bin/x.exe", origin("2")).unwrap();
        assert_eq!(read(&app).unwrap().version, "2");
        assert_eq!(
            files_under(&app).iter().map(Path::new).collect::<Vec<_>>(),
            ["bin/x.exe", "saves/a.sav", "shared"].map(Path::new)
        );
        assert!(!exists(&previous(&store, "x")));

        // One that replaced itself is still there, in a version nobody knows.
        fs::write(app.join("bin/x.exe"), "updated itself").unwrap();
        assert_eq!(read(&app).unwrap().version, "");

        assert_eq!(remove(&store, "x"), Ok(true));
        assert_eq!(read(&app), None);
        assert_eq!(
            fs::read_to_string(app.join("saves/a.sav")).unwrap(),
            "progress"
        );
    }

    #[test]
    fn recovers_an_interrupted_update() {
        let dir = tempfile::tempdir().unwrap();
        let (store, staged) = (dir.path().join("store"), dir.path().join("staged"));
        fs::create_dir_all(root(&store, "x")).unwrap();
        stage(&staged, &[("x.exe", "one")]);
        commit(&store, "x", &staged, "x.exe", origin("1")).unwrap();
        let app = app(&store, "x");
        fs::rename(&app, previous(&store, "x")).unwrap();
        assert_eq!(read(&app), None);
        recover(&store, "x");
        assert_eq!(read(&app).unwrap().version, "1");
        assert!(!exists(&previous(&store, "x")));
    }

    #[test]
    fn a_receipt_cannot_point_outside_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("x/app");
        stage(&app, &[("mine", "")]);
        stage(dir.path(), &[("outside", "")]);
        let receipt =
            r#"{"program":"../../../../../bin/sh","files":["../../outside","/etc/x","./mine"]}"#;
        fs::write(app.join(RECEIPT), receipt).unwrap();
        assert_eq!(read(&app), None);
        assert_eq!(remove(dir.path(), "x"), Ok(true));
        assert!(dir.path().join("outside").exists() && app.join("mine").exists());
        // Neither may the name of the program.
        let staged = dir.path().join("staged");
        stage(&staged, &[("x", "")]);
        assert!(commit(dir.path(), "x", &staged, "../outside", origin("1")).is_err());
    }
}

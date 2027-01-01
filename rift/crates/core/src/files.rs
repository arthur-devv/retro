//! Finding a file or a folder with a controller, where the dialog of the
//! desktop needs a mouse. The interface names a place and a row, never a path.

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use ts_rs::TS;

/// What is asked for.
#[derive(Debug, Clone, Default)]
pub struct Wanted {
    pub title: String,
    pub folder: bool,
    /// The likely ones, without the dot. Others can be packed, so they stay
    /// a choice.
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub is_folder: bool,
    /// Of the kind that is asked for.
    pub fits: bool,
}

/// An open folder: folders first, then the files that fit, then the others.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileList {
    /// Names this listing when something in it is picked.
    pub token: u32,
    pub title: String,
    /// A folder is asked for, so the open one can be the answer.
    pub folder: bool,
    /// Only to show.
    pub path: String,
    pub can_go_up: bool,
    /// Where to start: your home folder and the drives.
    pub places: Vec<String>,
    /// Why there is nothing in it.
    pub problem: String,
    pub entries: Vec<FileEntry>,
}

#[derive(Default)]
struct Open {
    wanted: Wanted,
    token: u32,
    folder: PathBuf,
    paths: Vec<PathBuf>,
    places: Vec<PathBuf>,
}

pub struct Files {
    home: PathBuf,
    open: Mutex<Open>,
}

/// Folders in which the desktop mounts drives and memory cards.
#[cfg(unix)]
fn drives() -> Vec<PathBuf> {
    let user = std::env::var("USER").unwrap_or_default();
    let mut mounts = vec![PathBuf::from("/mnt")];
    if !user.is_empty() {
        mounts.extend(["/run/media", "/media"].map(|m| Path::new(m).join(&user)));
    }
    let mut found: Vec<_> = mounts
        .iter()
        .flat_map(|m| fs::read_dir(m).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    found.sort();
    found
}

#[cfg(windows)]
fn drives() -> Vec<PathBuf> {
    ('A'..='Z')
        .map(|letter| PathBuf::from(format!("{letter}:\\")))
        .filter(|path| path.is_dir())
        .collect()
}

fn by_name(a: &FileEntry, b: &FileEntry) -> Ordering {
    b.is_folder
        .cmp(&a.is_folder)
        .then(b.fits.cmp(&a.fits))
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| a.name.cmp(&b.name))
}

impl Wanted {
    fn fits(&self, path: &Path) -> bool {
        let extension = path.extension().unwrap_or_default().to_string_lossy();
        let mut wanted = self.extensions.iter();
        self.extensions.is_empty() || wanted.any(|e| e.eq_ignore_ascii_case(&extension))
    }
}

impl Files {
    pub fn new(home: PathBuf) -> Self {
        Self {
            home,
            open: Mutex::default(),
        }
    }

    fn open(&self) -> std::sync::MutexGuard<'_, Open> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Begin where the last question ended.
    pub fn ask(&self, wanted: Wanted) -> FileList {
        let mut open = self.open();
        open.wanted = wanted;
        open.places = std::iter::once(self.home.clone()).chain(drives()).collect();
        let folder = match open.folder.is_dir() {
            true => open.folder.clone(),
            false => self.home.clone(),
        };
        show(&mut open, folder)
    }

    /// Go to one of the places.
    pub fn place(&self, index: usize) -> FileList {
        let mut open = self.open();
        let folder = open.places.get(index).cloned();
        let folder = folder.unwrap_or_else(|| open.folder.clone());
        show(&mut open, folder)
    }

    pub fn up(&self) -> FileList {
        let mut open = self.open();
        let folder = open.folder.parent().unwrap_or(&open.folder).to_owned();
        show(&mut open, folder)
    }

    /// Open a folder that was listed.
    pub fn enter(&self, token: u32, index: usize) -> FileList {
        let mut open = self.open();
        let folder = listed(&open, token, index).filter(|p| p.is_dir());
        let folder = folder.unwrap_or_else(|| open.folder.clone());
        show(&mut open, folder)
    }

    /// The listed file, or without an index the open folder, when that is
    /// what was asked for.
    pub fn answer(&self, token: u32, index: Option<usize>) -> Option<PathBuf> {
        let open = self.open();
        match index {
            Some(index) => {
                listed(&open, token, index).filter(|p| !open.wanted.folder && p.is_file())
            }
            None => (open.wanted.folder && open.token == token).then(|| open.folder.clone()),
        }
    }
}

fn listed(open: &Open, token: u32, index: usize) -> Option<PathBuf> {
    (open.token == token)
        .then(|| open.paths.get(index).cloned())
        .flatten()
}

fn show(open: &mut Open, folder: PathBuf) -> FileList {
    let (found, problem) = match fs::read_dir(&folder) {
        Ok(entries) => (Some(entries), String::new()),
        Err(e) => (None, format!("Cannot open this folder: {e}")),
    };
    let mut found: Vec<(PathBuf, FileEntry)> = found
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            // Follows links, which a folder of games often is.
            let is_folder = path.metadata().ok()?.is_dir();
            let shown = !name.starts_with('.') && (is_folder || !open.wanted.folder);
            let fits = is_folder || open.wanted.fits(&path);
            let entry = FileEntry {
                name,
                is_folder,
                fits,
            };
            shown.then_some((path, entry))
        })
        .collect();
    found.sort_by(|(_, a), (_, b)| by_name(a, b));
    let (paths, entries) = found.into_iter().unzip();
    open.token = open.token.wrapping_add(1);
    open.paths = paths;
    open.folder = folder;
    FileList {
        token: open.token,
        title: open.wanted.title.clone(),
        folder: open.wanted.folder,
        path: open.folder.display().to_string(),
        can_go_up: open.folder.parent().is_some(),
        places: open
            .places
            .iter()
            .enumerate()
            .map(|(i, place)| match place.file_name() {
                _ if i == 0 => "Home".into(),
                Some(name) => name.to_string_lossy().into_owned(),
                None => place.display().to_string(),
            })
            .collect(),
        problem,
        entries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &FileList) -> Vec<&str> {
        list.entries.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn finds_a_file_of_the_wanted_kind() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join("roms/old")).unwrap();
        for file in ["roms/b.Z64", "roms/a.z64", "roms/a.zip", "roms/.hidden.z64"] {
            fs::write(home.path().join(file), "").unwrap();
        }
        let files = Files::new(home.path().into());
        let list = files.ask(Wanted {
            title: "ROM".into(),
            folder: false,
            extensions: vec!["z64".into()],
        });
        assert_eq!(
            (names(&list), list.places[0].as_str()),
            (vec!["roms"], "Home")
        );
        assert_eq!(
            files.answer(list.token, Some(0)),
            None,
            "a folder is no file"
        );

        let roms = files.enter(list.token, 0);
        assert_eq!(names(&roms), ["old", "a.z64", "b.Z64", "a.zip"]);
        assert!(roms.entries[2].fits && !roms.entries[3].fits);
        assert_eq!(files.answer(list.token, Some(1)), None, "an old listing");
        assert_eq!(
            files.answer(roms.token, None),
            None,
            "no folder was asked for"
        );
        let rom = files.answer(roms.token, Some(1));
        assert_eq!(rom, Some(home.path().join("roms/a.z64")));

        // The next question begins where this one ended, without a filter.
        let all = files.ask(Wanted::default());
        assert_eq!(names(&all), ["old", "a.z64", "a.zip", "b.Z64"]);
        assert_eq!(names(&files.up()), ["roms"]);
    }

    #[test]
    fn a_folder_is_chosen_from_inside_it() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join("roms")).unwrap();
        fs::write(home.path().join("roms/a.z64"), "").unwrap();
        let files = Files::new(home.path().into());
        let list = files.ask(Wanted {
            folder: true,
            ..Wanted::default()
        });
        let roms = files.enter(list.token, 0);
        assert!(roms.entries.is_empty(), "files cannot be chosen");
        let chosen = files.answer(roms.token, None);
        assert_eq!(chosen, Some(home.path().join("roms")));

        // A drive that was pulled out.
        fs::remove_dir_all(home.path().join("roms")).unwrap();
        assert!(!files.place(99).problem.is_empty());
        assert_eq!(names(&files.place(0)), Vec::<&str>::new());
        assert!(files.ask(Wanted::default()).problem.is_empty());
    }
}

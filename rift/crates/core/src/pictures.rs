//! Finding a picture of your own to use as a cover. The interface names a
//! place and a row, never a path.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::artwork::suffix;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    /// The newest pictures of the three below, together.
    Recent,
    Pictures,
    Downloads,
    Desktop,
    Home,
}

const RECENT: usize = 60;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FolderEntry {
    pub name: String,
    pub is_folder: bool,
    /// In seconds.
    #[ts(type = "number")]
    pub modified: i64,
}

/// A folder and what is in it, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    /// Names this listing when something in it is picked.
    pub token: u32,
    pub place: Option<Place>,
    /// Only to show.
    pub path: String,
    pub can_go_up: bool,
    pub entries: Vec<FolderEntry>,
}

#[derive(Default)]
struct Open {
    token: u32,
    /// None for the recent pictures.
    folder: Option<PathBuf>,
    paths: Vec<PathBuf>,
}

pub struct Pictures {
    home: PathBuf,
    open: Mutex<Open>,
}

fn is_picture(path: &Path) -> bool {
    ["png", "jpg", "jpeg", "webp", "bmp", "gif"].contains(&suffix(path).as_str())
}

fn list(folder: &Path, folders: bool) -> Vec<(PathBuf, FolderEntry)> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let meta = path.metadata().ok()?;
            let wanted = if meta.is_dir() {
                folders
            } else {
                meta.is_file() && is_picture(&path)
            };
            if !wanted || name.starts_with('.') {
                return None;
            }
            let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            let entry = FolderEntry {
                name,
                is_folder: meta.is_dir(),
                modified: modified.as_secs() as i64,
            };
            Some((path, entry))
        })
        .collect()
}

impl Pictures {
    pub fn new(home: PathBuf) -> Self {
        Self {
            home,
            open: Mutex::default(),
        }
    }

    fn folder(&self, place: Place) -> Option<PathBuf> {
        #[cfg(windows)]
        if dirs::home_dir().as_ref() == Some(&self.home)
            && let Some(folder) = match place {
                Place::Pictures => dirs::picture_dir(),
                Place::Downloads => dirs::download_dir(),
                Place::Desktop => dirs::desktop_dir(),
                _ => None,
            }
        {
            return Some(folder);
        }

        match place {
            Place::Recent => None,
            Place::Pictures => Some(self.home.join("Pictures")),
            Place::Downloads => Some(self.home.join("Downloads")),
            Place::Desktop => Some(self.home.join("Desktop")),
            Place::Home => Some(self.home.clone()),
        }
    }

    fn show(&self, folder: Option<PathBuf>) -> Folder {
        let places = [Place::Pictures, Place::Downloads, Place::Desktop];
        let mut found = match &folder {
            Some(folder) => list(folder, true),
            None => places
                .iter()
                .filter_map(|p| self.folder(*p))
                .flat_map(|f| list(&f, false))
                .collect(),
        };
        found.sort_by(|(_, a), (_, b)| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
        if folder.is_none() {
            found.truncate(RECENT);
        }
        let place = match &folder {
            None => Some(Place::Recent),
            Some(_) => [places[0], places[1], places[2], Place::Home]
                .into_iter()
                .find(|p| self.folder(*p) == folder),
        };
        let (paths, entries) = found.into_iter().unzip();
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.token = open.token.wrapping_add(1);
        open.paths = paths;
        open.folder = folder.clone();
        Folder {
            token: open.token,
            place,
            path: folder
                .as_ref()
                .map(|f| f.display().to_string())
                .unwrap_or_default(),
            can_go_up: folder.is_some_and(|f| f.parent().is_some()),
            entries,
        }
    }

    /// Go to a place, or without one to where you were.
    pub fn browse(&self, place: Option<Place>) -> Folder {
        let folder = match place {
            Some(place) => self.folder(place),
            None => self.current(),
        };
        self.show(folder)
    }

    fn current(&self) -> Option<PathBuf> {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.folder.clone()
    }

    pub fn up(&self) -> Folder {
        let folder = self.current();
        let above = folder.as_ref().and_then(|f| f.parent().map(Path::to_owned));
        self.show(above.or(folder))
    }

    /// Open a folder that was listed.
    pub fn enter(&self, token: u32, index: usize) -> Folder {
        let folder = self.path(token, index).filter(|p| p.is_dir());
        self.show(folder.or_else(|| self.current()))
    }

    pub fn path(&self, token: u32, index: usize) -> Option<PathBuf> {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        (open.token == token)
            .then(|| open.paths.get(index).cloned())
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn lists_pictures_and_folders_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let put = |name: &str, age: u64| {
            let path = home.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let file = fs::File::create(&path).unwrap();
            let time = SystemTime::now() - Duration::from_secs(age);
            file.set_modified(time).unwrap();
        };
        put("Downloads/old.png", 900);
        put("Downloads/new.JPG", 10);
        put("Downloads/notes.txt", 5);
        put("Downloads/.hidden.png", 5);
        put("Pictures/middle.webp", 100);
        put("Downloads/Folder/inside.gif", 50);

        let pictures = Pictures::new(home.into());
        let names = |f: &Folder| f.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        let recent = pictures.browse(None);
        assert_eq!(recent.place, Some(Place::Recent));
        assert_eq!(names(&recent), ["new.JPG", "middle.webp", "old.png"]);
        assert!(!recent.can_go_up);

        let downloads = pictures.browse(Some(Place::Downloads));
        assert_eq!(names(&downloads), ["Folder", "new.JPG", "old.png"]);
        assert_eq!(pictures.path(recent.token, 0), None, "an old listing");
        assert_eq!(
            pictures.path(downloads.token, 1),
            Some(home.join("Downloads/new.JPG"))
        );
        let inside = pictures.enter(downloads.token, 0);
        assert_eq!(names(&inside), ["inside.gif"]);
        assert_eq!(names(&pictures.browse(None)), ["inside.gif"], "as it was");
        assert_eq!(pictures.up().place, Some(Place::Downloads));
        assert_eq!(pictures.up().place, Some(Place::Home));
        assert!(pictures.browse(Some(Place::Desktop)).entries.is_empty());
    }
}

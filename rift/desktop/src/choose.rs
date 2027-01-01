//! Asking for a file or a folder: with the dialog of the desktop, or inside
//! Rift when you hold a controller, which that dialog does not listen to.

use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use rift_core::Engine;
use rift_core::engine::Event;
use rift_core::files::{FileList, Wanted};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::window::EVENT;

type Rift<'a> = State<'a, Arc<Engine>>;

/// Who waits for the answer. Another question ends the one before it.
#[derive(Default)]
pub struct Question(Mutex<Option<Sender<Option<PathBuf>>>>);

impl Question {
    fn set(&self, next: Option<Sender<Option<PathBuf>>>) -> Option<Sender<Option<PathBuf>>> {
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut waiting, next)
    }
}

/// Only from a command, as it waits until you have chosen.
fn ask(app: &AppHandle, wanted: Wanted) -> Option<PathBuf> {
    let (answer, answered) = channel();
    app.state::<Question>().set(Some(answer));
    let list = app.state::<Arc<Engine>>().files().ask(wanted);
    app.emit(EVENT, Event::FileAsked { list }).ok()?;
    // The commands that answer need a thread as well.
    tokio::task::block_in_place(|| answered.recv().ok().flatten())
}

pub fn folder(app: &AppHandle, pad: bool, title: &str) -> Option<PathBuf> {
    if pad {
        return ask(
            app,
            Wanted {
                title: title.into(),
                folder: true,
                ..Wanted::default()
            },
        );
    }
    let dialog = app.dialog().file().set_title(title);
    dialog.blocking_pick_folder()?.into_path().ok()
}

pub fn file(app: &AppHandle, pad: bool, title: &str, extensions: &[String]) -> Option<PathBuf> {
    let extensions = extensions.iter().map(|e| e.trim_start_matches('.'));
    if pad {
        return ask(
            app,
            Wanted {
                title: title.into(),
                folder: false,
                extensions: extensions.map(String::from).collect(),
            },
        );
    }
    let extensions: Vec<_> = extensions.collect();
    let mut dialog = app.dialog().file().set_title(title);
    // Names can be written in capitals, or packed, so all files stay a choice.
    if !extensions.is_empty() {
        dialog = dialog
            .add_filter("All files", &["*"])
            .add_filter(title, &extensions);
    }
    dialog.blocking_pick_file()?.into_path().ok()
}

#[tauri::command(async)]
pub fn go_to_place(rift: Rift, index: usize) -> FileList {
    rift.files().place(index)
}

#[tauri::command(async)]
pub fn go_into_folder(rift: Rift, token: u32, index: usize) -> FileList {
    rift.files().enter(token, index)
}

#[tauri::command(async)]
pub fn go_up(rift: Rift) -> FileList {
    rift.files().up()
}

/// The listed file, the open folder without an index, or nothing when `token`
/// is missing. False when that is no answer, and the question stays.
#[tauri::command(async)]
pub fn answer_file(
    rift: Rift,
    question: State<Question>,
    token: Option<u32>,
    index: Option<usize>,
) -> bool {
    let path = match token.map(|token| rift.files().answer(token, index)) {
        Some(None) => return false,
        chosen => chosen.flatten(),
    };
    if let Some(waiting) = question.set(None) {
        let _ = waiting.send(path);
    }
    true
}

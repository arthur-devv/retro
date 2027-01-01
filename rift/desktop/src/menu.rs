//! Rift in the application menu, for a copy that was unpacked from the
//! archive. A package brings its own entry.

use std::fs;
use std::path::{Path, PathBuf};

use rift_core::Host;
use rift_core::state_file::write_atomic;

const ENTRY: &str = include_str!("../rift.desktop");
const ICON: &[u8] = include_bytes!("../../ui/public/logo.svg");
/// Only an entry with this line is Rift's to change.
const MARK: &str = "X-Rift-Entry=true";

pub struct AppMenu {
    entry: PathBuf,
    icon: PathBuf,
    program: PathBuf,
    /// What Rift was started with, so that the entry opens the same library.
    arguments: Vec<String>,
}

/// As the Desktop Entry Specification wants an argument of Exec.
fn quoted(argument: &str) -> String {
    let mut out = String::from("\"");
    for c in argument.chars() {
        match c {
            // Once for the quotes, once for the value of a key.
            '\\' => out.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out + "\""
}

impl AppMenu {
    pub fn new(host: &Host, program: PathBuf, arguments: Vec<String>) -> Self {
        Self {
            entry: host.data_home.join("applications/rift.desktop"),
            icon: host.data_home.join("icons/hicolor/scalable/apps/rift.svg"),
            program,
            arguments,
        }
    }

    /// Nothing when there is no entry to offer.
    pub fn shown(&self) -> Option<bool> {
        if cfg!(windows) || self.program.starts_with("/usr") {
            return None;
        }
        match fs::read_to_string(&self.entry) {
            Ok(text) => text.lines().any(|l| l == MARK).then_some(true),
            Err(_) => Some(false),
        }
    }

    fn text(&self) -> Result<String, String> {
        let program = self.program.to_str().filter(|p| !p.contains('\n'));
        let program = program.ok_or("The folder Rift is in has a name that is not valid text.")?;
        let words = std::iter::once(program).chain(self.arguments.iter().map(String::as_str));
        let exec = words.map(quoted).collect::<Vec<_>>().join(" ");
        let lines = ENTRY.lines().map(|line| match line {
            "Exec=rift" => format!("Exec={exec}\n{MARK}"),
            "Exec=rift --fullscreen" => format!("Exec={exec} --fullscreen"),
            "TryExec=rift" => format!("TryExec={}", program.replace('\\', "\\\\")),
            // Not every desktop looks for new icons by name.
            "Icon=rift" => format!("Icon={}", self.icon.display()),
            other => other.to_owned(),
        });
        Ok(lines.collect::<Vec<_>>().join("\n") + "\n")
    }

    pub fn show(&self, on: bool) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("Could not change the application menu: {e}.");
        if self.shown().is_none() {
            return Err("Another program made this menu entry.".into());
        }
        if !on {
            for file in [&self.entry, &self.icon] {
                match fs::remove_file(file) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(fail(e)),
                    _ => {}
                }
            }
            return Ok(());
        }
        let text = self.text()?;
        for (file, bytes) in [(&self.icon, ICON), (&self.entry, text.as_bytes())] {
            let folder = file.parent().unwrap_or(Path::new("/"));
            fs::create_dir_all(folder).map_err(fail)?;
            write_atomic(file, bytes, 0o644).map_err(fail)?;
        }
        Ok(())
    }

    /// An update is unpacked beside the old version, which is then deleted.
    /// The entry follows once the old one is gone.
    pub fn follow(&self) {
        if self.shown() != Some(true) {
            return;
        }
        let text = fs::read_to_string(&self.entry).unwrap_or_default();
        let old = text.lines().find_map(|l| l.strip_prefix("TryExec="));
        let gone = old.is_none_or(|p| !Path::new(&p.replace("\\\\", "\\")).exists());
        if gone && let Err(why) = self.show(true) {
            log::warn!("{why}");
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn menu(root: &Path, program: &Path, arguments: &[&str]) -> AppMenu {
        let host = Host {
            data_home: root.join("data"),
            ..Default::default()
        };
        let arguments = arguments.iter().map(|a| a.to_string()).collect();
        AppMenu::new(&host, program.into(), arguments)
    }

    #[test]
    fn adds_an_entry_and_takes_it_away() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("rift 1/bin/rift");
        let menu = menu(dir.path(), &program, &["--library", "/a $b/50%.json"]);
        assert_eq!(menu.shown(), Some(false));
        menu.show(true).unwrap();
        assert_eq!(menu.shown(), Some(true));
        let text = fs::read_to_string(&menu.entry).unwrap();
        let exec = format!(
            "Exec=\"{}\" \"--library\" \"/a \\\\$b/50%%.json\"",
            program.display()
        );
        assert!(text.contains(&format!("{exec}\n")), "{text}");
        assert!(text.contains(&format!("{exec} --fullscreen\n")));
        let by_name = ["Exec=rift", "TryExec=rift", "Icon=rift"];
        assert!(text.lines().all(|l| !by_name.contains(&l)), "{text}");
        assert!(menu.icon.exists());
        menu.show(false).unwrap();
        assert_eq!(menu.shown(), Some(false));
        assert!(!menu.icon.exists());
    }

    #[test]
    fn follows_an_update_but_leaves_other_entries_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old"), dir.path().join("new"));
        fs::write(&old, "").unwrap();
        menu(dir.path(), &old, &[]).show(true).unwrap();
        let updated = menu(dir.path(), &new, &[]);
        let names = |p: &Path| {
            let text = fs::read_to_string(&updated.entry).unwrap();
            text.contains(p.to_str().unwrap())
        };
        updated.follow();
        assert!(names(&old), "the old one is still there");
        fs::remove_file(&old).unwrap();
        updated.follow();
        assert!(names(&new) && !names(&old));

        fs::write(&updated.entry, "[Desktop Entry]\nExec=rift\n").unwrap();
        assert_eq!(updated.shown(), None);
        assert!(updated.show(true).is_err() && updated.show(false).is_err());
    }
}

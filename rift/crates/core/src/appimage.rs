//! Rift as an AppImage: a read-only folder mounted from the file you
//! downloaded, with its own GTK and WebKit. Those need to be told where their
//! parts are, which the programs Rift starts must never hear about.

use std::env;
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct Image {
    /// The file that was started, and that an update replaces.
    file: PathBuf,
    /// Where you were. Rift itself has to stay inside the mount.
    folder: PathBuf,
    /// What the variables were before Rift changed them.
    before: Vec<(&'static str, Option<OsString>)>,
}

static IMAGE: OnceLock<Image> = OnceLock::new();

/// Set by the AppImage runtime, for Rift alone.
const RUNTIME: [&str; 4] = ["APPIMAGE", "APPDIR", "ARGV0", "OWD"];

/// Relative to `usr` in the image, as `appimage.sh` lays it out.
const PARTS: [(&str, &str); 6] = [
    ("GDK_PIXBUF_MODULE_FILE", "lib/gdk-pixbuf/loaders.cache"),
    ("GTK_IM_MODULE_FILE", "lib/gtk/immodules.cache"),
    ("GTK_EXE_PREFIX", ""),
    ("GIO_MODULE_DIR", "lib/gio"),
    ("GSETTINGS_SCHEMA_DIR", "share/glib-2.0/schemas"),
    ("GST_PLUGIN_SYSTEM_PATH_1_0", "lib/gstreamer"),
];

/// Variables of yours that would load modules made for another GTK.
const FOREIGN: [&str; 4] = [
    "GTK_PATH",
    "GTK_MODULES",
    "GIO_EXTRA_MODULES",
    "GDK_PIXBUF_MODULEDIR",
];

/// A file that says it is an AppImage.
fn is_image(file: &Path) -> bool {
    let mut start = [0; 11];
    let read = std::fs::File::open(file).and_then(|mut f| f.read_exact(&mut start));
    read.is_ok() && start.starts_with(b"\x7fELF") && start.ends_with(b"AI\x02")
}

/// The `usr` folder of the image this program is in. Another AppImage, such
/// as a terminal, leaves its own variables to everything started from it.
fn usr(program: &Path) -> Option<&Path> {
    let usr = program.parent()?.parent()?;
    let inside = program.ends_with("usr/bin/rift") && usr.parent()?.join("AppRun").exists();
    inside.then_some(usr)
}

/// Call this before anything else starts a thread or uses a relative path.
/// Does nothing outside an AppImage.
pub fn enter() -> io::Result<()> {
    let Some(file) = env::var_os("APPIMAGE").map(PathBuf::from) else {
        return Ok(());
    };
    let program = env::current_exe()?;
    let Some(usr) = usr(&program).filter(|_| file.is_absolute() && is_image(&file)) else {
        return Ok(());
    };
    let names = PARTS.iter().map(|(name, _)| *name).chain(FOREIGN);
    let image = Image {
        file,
        folder: env::current_dir().unwrap_or_else(|_| "/".into()),
        before: names.map(|name| (name, env::var_os(name))).collect(),
    };
    // The bundled WebKit looks for its helpers from here.
    env::set_current_dir(usr)?;
    // SAFETY: the caller has not started a thread yet.
    unsafe {
        for (name, part) in PARTS {
            env::set_var(name, usr.join(part));
        }
        for name in FOREIGN {
            env::remove_var(name);
        }
    }
    let _ = IMAGE.set(image);
    Ok(())
}

/// Is Rift running from an AppImage?
pub fn inside() -> bool {
    IMAGE.get().is_some()
}

/// The file to start Rift with again: the AppImage, or the program itself.
pub fn program() -> io::Result<PathBuf> {
    match IMAGE.get() {
        Some(image) => Ok(image.file.clone()),
        None => env::current_exe(),
    }
}

/// Every program Rift starts is told about your desktop, not about the
/// inside of the image. Comes before the variables and folder of its own.
pub trait Outside {
    fn outside(&mut self) -> &mut Self;
}

fn restore(image: &Image, command: &mut std::process::Command) {
    command.current_dir(&image.folder);
    for name in RUNTIME {
        command.env_remove(name);
    }
    for (name, value) in &image.before {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
}

impl Outside for std::process::Command {
    fn outside(&mut self) -> &mut Self {
        if let Some(image) = IMAGE.get() {
            restore(image, self);
        }
        self
    }
}

impl Outside for tokio::process::Command {
    fn outside(&mut self) -> &mut Self {
        self.as_std_mut().outside();
        self
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn knows_its_own_image() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("usr/bin/rift");
        assert_eq!(usr(&program), None);
        std::fs::write(dir.path().join("AppRun"), "").unwrap();
        assert_eq!(usr(&program), Some(dir.path().join("usr").as_path()));
        assert_eq!(usr(&dir.path().join("usr/bin/terminal")), None);

        let file = dir.path().join("Rift.AppImage");
        std::fs::write(&file, b"\x7fELF\x02\x01\x01\0AI\x02 and the rest").unwrap();
        assert!(is_image(&file));
        std::fs::write(&file, b"\x7fELF\x02\x01\x01\0\0\0\0 and the rest").unwrap();
        assert!(!is_image(&file));
    }

    #[test]
    fn what_it_starts_gets_your_environment_back() {
        let image = Image {
            file: "/home/me/Rift.AppImage".into(),
            folder: "/".into(),
            before: vec![("GTK_PATH", Some("/mine".into())), ("GIO_MODULE_DIR", None)],
        };
        let mut command = std::process::Command::new("sh");
        command
            .env("APPIMAGE", "rift")
            .env("GTK_PATH", "/image")
            .env("GIO_MODULE_DIR", "/image");
        restore(&image, &mut command);
        command.args(["-c", "echo $APPIMAGE,$GTK_PATH,$GIO_MODULE_DIR,$PWD"]);
        let output = command.output().unwrap().stdout;
        assert_eq!(String::from_utf8_lossy(&output).trim(), ",/mine,,/");
    }
}

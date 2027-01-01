//! What a downloaded file really is, read from its own headers, and which of
//! them starts the game. Nothing is run to find out.

use std::fs::{self, File};
use std::io::Read;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use regex::bytes::Regex as Bytes;

use super::builds::System;
use crate::appimage::Outside;
use crate::titles::folded;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// For 64-bit PCs.
    Linux,
    /// A program of Linux that does not run here, and why.
    Foreign(&'static str),
    Windows,
    WindowsLibrary,
    AppImage,
    Script,
    Batch,
    Other,
}

fn start(path: &Path, most: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Ok(file) = File::open(path) {
        let _ = file.take(most).read_to_end(&mut bytes);
    }
    bytes
}

fn short(bytes: &[u8], place: usize) -> u16 {
    bytes
        .get(place..place + 2)
        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

pub fn form(path: &Path) -> Form {
    let bytes = start(path, 64 * 1024);
    if bytes.starts_with(b"\x7FELF") {
        if bytes.get(4) != Some(&2) || short(&bytes, 18) != 0x3E {
            return Form::Foreign("It is made for another kind of processor.");
        }
        if bytes.get(8..11) == Some(b"AI\x02") {
            return Form::AppImage;
        }
        if !matches!(short(&bytes, 16), 2 | 3) {
            return Form::Other;
        }
        let musl = b"/ld-musl-";
        if bytes.windows(musl.len()).any(|w| w == musl) {
            return Form::Foreign("It is made for a system with musl.");
        }
        return Form::Linux;
    }
    if bytes.starts_with(b"MZ") {
        let header = bytes
            .get(0x3C..0x40)
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        if bytes.get(header..header + 4) != Some(b"PE\0\0") {
            return Form::Other;
        }
        return match short(&bytes, header + 4) {
            0x8664 | 0x014C if short(&bytes, header + 22) & 0x2000 != 0 => Form::WindowsLibrary,
            0x8664 | 0x014C => Form::Windows,
            _ => Form::Foreign("It is made for another kind of processor."),
        };
    }
    if bytes.starts_with(b"#!") {
        return Form::Script;
    }
    match crate::artwork::suffix(path).as_str() {
        "bat" | "cmd" => Form::Batch,
        _ => Form::Other,
    }
}

/// The newest C library a program asks for, as in "2.38".
pub fn needed_glibc(path: &Path) -> Option<(u32, u32)> {
    static VERSION: LazyLock<Bytes> =
        LazyLock::new(|| Bytes::new(r"(?-u)\x00GLIBC_(\d{1,2})\.(\d{1,3})(?:\.\d+)?\x00").unwrap());
    let bytes = start(path, 256 * 1024 * 1024);
    // Names in this table share the zero between them.
    let mut newest = None;
    let mut place = 0;
    while let Some(found) = VERSION.captures_at(&bytes, place) {
        let number = |i: usize| std::str::from_utf8(&found[i]).ok()?.parse().ok();
        newest = newest.max(number(1).zip(number(2)));
        place = found.get(0).expect("the whole match").end() - 1;
    }
    newest
}

pub fn parse_glibc(text: &str) -> Option<(u32, u32)> {
    let (major, minor) = text.trim().rsplit(' ').next()?.split_once('.')?;
    let minor = minor.split('.').next()?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// The C library here.
pub fn own_glibc() -> Option<(u32, u32)> {
    static OWN: LazyLock<Option<(u32, u32)>> = LazyLock::new(|| {
        let mut command = std::process::Command::new("getconf");
        let output = command.outside().arg("GNU_LIBC_VERSION").output().ok()?;
        parse_glibc(&String::from_utf8_lossy(&output.stdout))
    });
    *OWN
}

pub fn runs_on(form: Form, system: System) -> bool {
    match system {
        System::Linux => matches!(form, Form::Linux | Form::Script),
        System::Windows => form == Form::Windows || (cfg!(unix) && form == Form::Batch),
    }
}

/// Every plain file, and how deep it is.
fn files(folder: &Path) -> Vec<(PathBuf, usize, u64)> {
    let entries = walkdir::WalkDir::new(folder)
        .max_depth(6)
        .sort_by_file_name();
    entries
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            let size = e.metadata().map_or(0, |m| m.len());
            (e.path().to_owned(), e.depth(), size)
        })
        .collect()
}

/// The one that most looks like the game, for a release that does not say.
pub fn guess(folder: &Path, system: System, names: &[&str]) -> Option<PathBuf> {
    static HELPER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(crash|handler|report|unins|setup|install|update|redist|dxweb|extract|convert|tool|test|server|editor|helper|ffmpeg|7z|python|shader.?comp|bench|recompiler|^(build|compile|make|fix|patch|run ?tests)|gui$)",
        )
        .unwrap()
    });
    let names: Vec<_> = names.iter().map(|n| folded(n).replace(' ', "")).collect();
    let best = files(folder)
        .into_iter()
        .filter(|(path, _, _)| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            !name.contains(".so")
        })
        .filter_map(|(path, depth, size)| {
            let form = form(&path);
            if !runs_on(form, system) {
                return None;
            }
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let stem = folded(&stem).replace(' ', "");
            let alike = |n: &String| {
                stem.len() >= 3 && !n.is_empty() && (n.contains(&stem) || stem.contains(n.as_str()))
            };
            let mut rank = 100 - 10 * depth as i64;
            let named = names.iter().any(alike);
            if named {
                rank += 40;
            }
            if HELPER.is_match(&stem) {
                // An installer or a build script alone is not a game.
                if !named {
                    return None;
                }
                rank -= 60;
            }
            if matches!(form, Form::Script | Form::Batch) {
                rank -= 15;
            }
            Some((rank, size, path))
        })
        .max_by(|a, b| (a.0, a.1, &b.2).cmp(&(b.0, b.1, &a.2)));
    best.map(|(_, _, path)| path)
}

/// Make what was unpacked harmless to have: no special files, no rights that
/// go beyond yours, and no link that leads out of its folder.
pub fn tidy(folder: &Path, keep_links: bool) -> Result<(), String> {
    let root = folder.canonicalize().map_err(|e| e.to_string())?;
    for entry in walkdir::WalkDir::new(&root) {
        let entry = entry.map_err(|_| "Could not read what was unpacked.")?;
        let kind = entry.file_type();
        if kind.is_symlink() {
            let inside = entry
                .path()
                .canonicalize()
                .is_ok_and(|target| target.starts_with(&root));
            if !inside && !keep_links {
                fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
            }
        } else if kind.is_file() || kind.is_dir() {
            #[cfg(unix)]
            {
                let mode = entry
                    .metadata()
                    .map_err(|e| e.to_string())?
                    .permissions()
                    .mode();
                let mut wanted = (mode & 0o755) | if kind.is_dir() { 0o700 } else { 0o600 };
                // An archive made on Windows does not say what is a program.
                let head = if kind.is_file() {
                    start(entry.path(), 4)
                } else {
                    vec![]
                };
                if head == b"\x7FELF" || head.starts_with(b"#!") {
                    wanted |= 0o111;
                }
                if wanted != mode & 0o7777 {
                    fs::set_permissions(entry.path(), fs::Permissions::from_mode(wanted))
                        .map_err(|e| e.to_string())?;
                }
            }
        } else {
            return Err("The download has files that are not plain files.".into());
        }
    }
    Ok(())
}

/// Many archives have everything in one folder. Take it out of there.
pub fn flatten(folder: &Path) -> std::io::Result<()> {
    for _ in 0..3 {
        let entries: Vec<_> = fs::read_dir(folder)?.flatten().collect();
        let [only] = entries.as_slice() else { break };
        if !only.file_type()?.is_dir() {
            break;
        }
        // Out of the way first: it may hold something of its own name.
        let aside = folder.with_file_name("unwrapped");
        fs::rename(only.path(), &aside)?;
        for entry in fs::read_dir(&aside)?.flatten() {
            fs::rename(entry.path(), folder.join(entry.file_name()))?;
        }
        fs::remove_dir(aside)?;
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn elf(machine: u8) -> Vec<u8> {
        let mut bytes = b"\x7FELF\x02\x01\x01".to_vec();
        bytes.resize(16, 0);
        bytes.extend([3, 0, machine, 0]);
        bytes.resize(200, 0);
        bytes
    }
    pub fn pe(machine: u16, flags: u16) -> Vec<u8> {
        let mut bytes = b"MZ".to_vec();
        bytes.resize(0x3C, 0);
        bytes.extend(0x40_u32.to_le_bytes());
        bytes.extend(b"PE\0\0");
        bytes.extend(machine.to_le_bytes());
        bytes.resize(0x40 + 22, 0);
        bytes.extend(flags.to_le_bytes());
        bytes
    }

    #[test]
    fn reads_what_a_program_is_for() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        let of = |bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();
            form(&path)
        };
        assert_eq!(of(&elf(0x3E)), Form::Linux);
        assert!(matches!(of(&elf(0xB7)), Form::Foreign(_)));
        let mut image = elf(0x3E);
        image[8..11].copy_from_slice(b"AI\x02");
        assert_eq!(of(&image), Form::AppImage);
        let musl = [elf(0x3E), b"/lib/ld-musl-x86_64.so.1\0".to_vec()].concat();
        assert!(matches!(of(&musl), Form::Foreign(_)));
        assert_eq!(of(&pe(0x8664, 0x22)), Form::Windows);
        assert_eq!(of(&pe(0x8664, 0x2022)), Form::WindowsLibrary);
        assert!(matches!(of(&pe(0xAA64, 0x22)), Form::Foreign(_)));
        assert_eq!(of(b"MZ not really"), Form::Other);
        assert_eq!(of(b"#!/bin/sh\n"), Form::Script);

        fs::write(&path, b"x\0GLIBC_2.2.5\0GLIBC_2.38\0GLIBC_2.4\0").unwrap();
        assert_eq!(needed_glibc(&path), Some((2, 38)));
        assert_eq!(parse_glibc("glibc 2.41\n"), Some((2, 41)));
    }

    #[test]
    #[cfg(unix)]
    fn guesses_the_game_among_its_files() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        let put = |name: &str, bytes: Vec<u8>| {
            let path = app.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        };
        put(
            "Star-1.0/star/crashpad_handler",
            [elf(0x3E), vec![0; 9000]].concat(),
        );
        put("Star-1.0/star/StarRecomp", elf(0x3E));
        put("Star-1.0/star/libSDL2.so", elf(0x3E));
        put("Star-1.0/star/StarRecomp.exe", pe(0x8664, 0));
        put("Star-1.0/star/readme.txt", b"hi".to_vec());
        flatten(&app).unwrap();
        assert!(app.join("StarRecomp").exists());
        let names = ["star-recomp"];
        assert_eq!(
            guess(&app, System::Linux, &names),
            Some(app.join("StarRecomp"))
        );
        assert_eq!(
            guess(&app, System::Windows, &names),
            Some(app.join("StarRecomp.exe"))
        );

        std::os::unix::fs::symlink("/etc/passwd", app.join("out")).unwrap();
        std::os::unix::fs::symlink("StarRecomp", app.join("in")).unwrap();
        fs::set_permissions(app.join("StarRecomp"), fs::Permissions::from_mode(0o6777)).unwrap();
        tidy(&app, false).unwrap();
        assert!(app.join("out").symlink_metadata().is_err() && app.join("in").exists());
        let mode = app
            .join("StarRecomp")
            .metadata()
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o7777, 0o755);
    }
}

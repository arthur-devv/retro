//! Which file of a release is for this computer. A name is only a promise:
//! what is really in it is looked at after the download.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::github::{File, Release};

/// As much as Rift downloads at once.
pub const LARGEST: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum System {
    Linux,
    Windows,
}

impl System {
    /// The one Rift runs on.
    pub const HERE: Self = if cfg!(windows) {
        Self::Windows
    } else {
        Self::Linux
    };
}

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
    };
}
pattern!(
    ARCHIVE,
    r"(?i)\.(zip|7z|rar|tar|tar\.(gz|xz|zst|bz2)|tgz|txz)$"
);
// Another processor or system, or something that is not the program.
pattern!(
    OTHER,
    r"(?ix)(^|[^a-z0-9])(arm|arm64|armv7|armhf|aarch64|riscv64
        |android|apk|ios|ipa|mac|macos|macosx|osx|darwin|apple|dmg|freebsd|openbsd
        |nro|vpk|web|wasm|emscripten|html5
        |src|source|sources|symbols|syms|pdb|pdbs|debug|dbg|dsym|headers|sdk|devel
        |checksums?|sha256|sha256sums|docs|manual)([^a-z0-9]|$)"
);
// A build for one, or just where the game comes from.
pattern!(
    CONSOLE,
    r"(?i)(^|[^a-z0-9])(nx|vita|wiiu|3ds|psp|ps[345])([^a-z0-9]|$)|[^a-z0-9]switch\.(zip|7z)$"
);
// Proton runs these too, but Linux often cannot any more.
pattern!(
    OLD,
    r"(?i)(^|[^a-z0-9])(i[36]86|x86|win32|linux32|32[-_]?bit)([^a-z0-9]|$)"
);
// Programs on Linux often have no suffix, but a version has dots too.
pattern!(BARE, r"(?i)(^[^.]*|\.(x86_64|elf)|\.\d+[-_][^.]*)$");
// A Windows installer wants to be clicked through. An archive of that name
// just holds a project that builds the game.
pattern!(INSTALLER, r"(?i)(setup|install)[^/]*\.(exe|msi)$|\.msi$");
pattern!(X64, r"(?i)x86[-_]64|x64|amd64|win64|linux64|64[-_]?bit");
pattern!(
    LINUX,
    r"(?i)linux|appimage|ubuntu|debian|fedora|steam[-_ ]?(deck|os)|(^|[^a-z])(lin|gnu|elf)([^a-z]|$)"
);
pattern!(
    WINDOWS,
    r"(?i)windows|win(64|10|11)|msvc|mingw|\.exe$|(^|[^a-z])(win|pc)([^a-z]|$)"
);

/// What this file is for. A plain zip that names no system is nearly always
/// for Windows.
pub fn system_of(name: &str) -> Option<System> {
    // "x86_64" is not "x86".
    let plain = X64.replace_all(name, "-");
    if OTHER.is_match(&plain) {
        return None;
    }
    let old = OLD.is_match(&plain);
    let lower = name.to_lowercase();
    let archive = ARCHIVE.is_match(name);
    if lower.ends_with(".appimage") {
        return Some(System::Linux);
    }
    if INSTALLER.is_match(name) {
        return None;
    }
    if lower.ends_with(".exe") {
        return Some(System::Windows);
    }
    let linux = LINUX.is_match(name);
    if !archive {
        return (linux && !old && BARE.is_match(name)).then_some(System::Linux);
    }
    if linux {
        return (!old).then_some(System::Linux);
    }
    if CONSOLE.is_match(name) && !WINDOWS.is_match(name) {
        return None;
    }
    if WINDOWS.is_match(name)
        || lower.ends_with(".zip")
        || lower.ends_with(".7z")
        || lower.ends_with(".rar")
    {
        return Some(System::Windows);
    }
    None
}

/// How well a file suits, for when a release has several.
fn rank(file: &File) -> u32 {
    let name = file.name.to_lowercase();
    let mut rank = 0_u32;
    if !file.sha256.is_empty() {
        rank += 100;
    }
    if X64.is_match(&name) {
        rank += 8;
    } else if OLD.is_match(&name) {
        rank = rank.saturating_sub(4);
    }
    if LINUX.is_match(&name) || WINDOWS.is_match(&name) {
        rank += 8;
    }
    // An archive has room for the setup file.
    if ARCHIVE.is_match(&name) {
        rank += 4;
    }
    if name.contains("portable") || name.contains("release") {
        rank += 1;
    }
    for lesser in [
        "nightly", "beta", "demo", "avx512", "avx2", "server", "tool", "shader", "ffmpeg",
        "glslang", "kit", "editor", "extras",
    ] {
        if name.contains(lesser) {
            rank = rank.saturating_sub(6);
        }
    }
    rank
}

pub fn best(release: &Release, system: System) -> Option<&File> {
    let files = release.files.iter();
    files
        .filter(|f| system_of(&f.name) == Some(system))
        .filter(|f| (1..=LARGEST).contains(&f.size))
        // The first of equals.
        .rev()
        .max_by_key(|f| rank(f))
}

/// Is there anything for a PC, even if Rift cannot install it?
pub fn for_a_pc(releases: &[Release]) -> bool {
    current(releases).is_some() || only_installers(releases)
}

/// Does a file say itself that it is for a PC?
pub fn named_for_a_pc(releases: &[Release]) -> bool {
    let mut files = releases.iter().flat_map(|r| &r.files);
    files.any(|f| {
        system_of(&f.name).is_some() && (LINUX.is_match(&f.name) || WINDOWS.is_match(&f.name))
    })
}

pub fn only_installers(releases: &[Release]) -> bool {
    let mut files = releases.iter().flat_map(|r| &r.files);
    current(releases).is_none() && files.any(|f| INSTALLER.is_match(&f.name))
}

/// The newest full release with something for this computer, or else the
/// newest test version that has.
pub fn current(releases: &[Release]) -> Option<&Release> {
    let fits =
        |r: &&Release| best(r, System::Linux).is_some() || best(r, System::Windows).is_some();
    let full = releases.iter().filter(|r| !r.test).find(fits);
    full.or_else(|| releases.iter().find(fits))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_systems_apart() {
        use System::*;
        for (name, system) in [
            ("Game-Linux-X64.zip", Some(Linux)),
            ("Game-x86_64.AppImage", Some(Linux)),
            ("game-linux-arm64.tar.gz", None),
            ("Game-aarch64.AppImage", None),
            ("game-v1.0-linux-x86_64", Some(Linux)),
            ("Game-Windows-x64.zip", Some(Windows)),
            ("game_win64.7z", Some(Windows)),
            ("Game-1.2.zip", Some(Windows)),
            ("game.exe", Some(Windows)),
            ("GameSetup-installer.exe", None),
            ("Game-Setup-linux-x64.tar.gz", Some(Linux)),
            ("release.rar", Some(Windows)),
            ("Game-macOS-universal.zip", None),
            ("Game-Darwin-x64.zip", None),
            ("game-win32.zip", Some(Windows)),
            ("game-windows-x86.zip", Some(Windows)),
            ("game-linux-i686.tar.gz", None),
            ("game-3ds.zip", None),
            ("game-3ds-linux-x86_64.tar.gz", Some(Linux)),
            ("game.apk", None),
            ("Source.zip", None),
            ("game-linux-debug-symbols.tar.xz", None),
            ("game-linux.tar.gz.sha256", None),
            ("game.deb", None),
            ("notes.txt", None),
        ] {
            assert_eq!(system_of(name), system, "{name}");
        }
    }

    #[test]
    fn prefers_a_full_release_with_a_checksum() {
        let file = |name: &str, sha256: &str| File {
            name: name.into(),
            size: 1,
            sha256: sha256.into(),
            url: String::new(),
        };
        let release = |tag: &str, test, files| Release {
            tag: tag.into(),
            published: String::new(),
            test,
            files,
        };
        let full = release(
            "1",
            false,
            vec![file("a-linux.AppImage", ""), file("a-linux.tar.gz", "x")],
        );
        assert_eq!(best(&full, System::Linux).unwrap().name, "a-linux.tar.gz");
        assert_eq!(best(&full, System::Windows), None);
        let test = release("2", true, vec![file("a.zip", "x")]);
        let empty = release("3", false, vec![]);
        assert_eq!(
            current(&[empty.clone(), test.clone(), full]).unwrap().tag,
            "1"
        );
        assert_eq!(current(&[empty, test]).unwrap().tag, "2");
    }
}

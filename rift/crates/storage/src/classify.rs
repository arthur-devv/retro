//! What a file is, from its name and, where names are not enough, its header.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

/// Console, other names its folder may have, and its file types.
const CONSOLES: &[(&str, &[&str], &[&str])] = &[
    ("nes", &["famicom", "fc"], &["nes", "unf", "unif", "zip", "7z"]),
    ("gb", &["gameboy", "dmg"], &["gb", "gbc"]),
    ("snes", &["sfc", "superfamicom", "supernintendo"], &["sfc", "smc", "fig", "swc", "bs", "zip"]),
    ("ps1", &["psx", "playstation"], &["cue", "bin", "img", "iso", "chd", "pbp", "ecm", "mds", "ccd", "m3u"]),
    ("n64", &["nintendo64"], &["z64", "n64", "v64", "zip", "7z"]),
    ("gbc", &["gameboycolor"], &["gbc", "gb"]),
    ("ps2", &["playstation2"], &["iso", "chd", "cso", "zso", "bin", "img", "mdf", "gz"]),
    ("gba", &["gameboyadvance"], &["gba", "agb", "zip", "7z"]),
    ("gamecube", &["gc", "ngc", "gcn"], &["iso", "gcm", "gcz", "ciso", "rvz", "wia", "dol", "elf", "m3u", "tgc"]),
    ("xbox", &[], &["iso", "xiso"]),
    ("nds", &["ds", "nintendods"], &["nds", "srl", "dsi", "ids", "zip", "7z", "rar"]),
    ("psp", &["playstationportable"], &["iso", "cso", "chd", "pbp", "elf", "prx"]),
    ("xbox360", &["x360"], &["iso", "xex", "zar"]),
    ("ps3", &["playstation3"], &["bin", "self", "elf", "iso", "pkg"]),
    ("wii", &["nintendowii"], &["iso", "gcm", "gcz", "ciso", "rvz", "wia", "dol", "elf", "m3u", "wbfs", "wad", "nfs"]),
    ("n3ds", &["3ds", "nintendo3ds"], &["3ds", "cci", "cxi", "app", "3dsx", "zcci", "zcxi", "z3dsx", "elf", "axf", "cia", "zcia"]),
    ("psvita", &["vita", "playstationvita"], &["bin", "vpk", "zip", "pkg"]),
    ("wiiu", &["nintendowiiu"], &["wua", "wud", "wux", "wuhb", "rpx", "iso"]),
    ("ps4", &["playstation4"], &["bin", "elf", "oelf", "pkg"]),
    ("switch", &["ns", "nintendoswitch"], &["nsp", "xci", "nca", "nro", "nso", "nsz", "xcz"]),
    ("arcade", &["mame"], &["zip", "7z"]),
    ("megadrive", &["genesis", "md", "segamegadrive", "segagenesis"], &["md", "gen", "smd", "bin", "zip"]),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum FileKind {
    Game,
    Update,
    Dlc,
    Save,
    SaveState,
    Artwork,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Class {
    pub kind: FileKind,
    /// `None` when several consoles use this file type and nothing tells.
    pub console: Option<&'static str>,
    /// The title ID of the game itself, also for its updates and DLC.
    pub title: Option<String>,
}

pub fn suffix(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

/// A console by its ID or by what people call its folder.
pub fn console(name: &str) -> Option<&'static str> {
    let name: String = name.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    CONSOLES.iter().find(|(id, names, _)| *id == name || names.contains(&name.as_str())).map(|c| c.0)
}

fn consoles_with(suffix: &str) -> Vec<&'static str> {
    CONSOLES.iter().filter(|c| c.2.contains(&suffix)).map(|c| c.0).collect()
}

/// Is this a save written next to a game?
pub fn save_kind(path: &Path) -> Option<FileKind> {
    static STATE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(ss\d|state\d*|st\d|sn\d|ml\d|s\d|00\d|p2s|ppst|savestate)$").unwrap());
    let suffix = suffix(path);
    match suffix.as_str() {
        "sav" | "srm" | "eep" | "fla" | "sra" | "mpk" | "mcr" | "mcd" | "gci" | "dsv" | "rtc" => Some(FileKind::Save),
        _ if STATE.is_match(&suffix) => Some(FileKind::SaveState),
        _ => None,
    }
}

/// `(kind, the game's own ID)`. Nintendo numbers updates and DLC after their
/// game.
fn title(name: &str) -> Option<(FileKind, String)> {
    static ID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)(?:^|[^0-9a-f])(0100[0-9a-f]{12}|000[45]00[0-9a-f]{10})(?:[^0-9a-f]|$)").unwrap());
    let id = ID.captures(name)?[1].to_lowercase();
    let low = &id[8..];
    let (kind, base) = match &id[..8] {
        "00050000" | "00040000" => (FileKind::Game, id.clone()),
        "0005000e" => (FileKind::Update, format!("00050000{low}")),
        "0004000e" => (FileKind::Update, format!("00040000{low}")),
        "0005000c" => (FileKind::Dlc, format!("00050000{low}")),
        "0004008c" => (FileKind::Dlc, format!("00040000{low}")),
        switch if switch.starts_with("0100") => {
            let number = u64::from_str_radix(&id, 16).ok()?;
            // A game ends in 000 and an even digit before it, its update in
            // 800, and its DLC counts up from the odd digit.
            match (number & 0xFFF, number & 0x1000) {
                (0, 0) => (FileKind::Game, id.clone()),
                (0x800, 0) => (FileKind::Update, format!("{:016x}", number & !0xFFF)),
                _ => (FileKind::Dlc, format!("{:016x}", (number & !0xFFF) & !0x1000)),
            }
        }
        _ => return None,
    };
    Some((kind, base))
}

/// `hint` is a console the file is known to belong to, for example from the
/// folder it is in.
pub fn classify(path: &Path, hint: Option<&'static str>) -> Class {
    static UPDATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[\[(](upd|update|patch)\b[^\])]*[\])]").unwrap());
    static DLC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[\[(](dlc|add-?on)\b[^\])]*[\])]").unwrap());

    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let suffix = suffix(path);
    let plain = |kind| Class { kind, console: hint, title: None };
    if ["png", "jpg", "jpeg", "webp", "gif", "bmp"].contains(&suffix.as_str()) {
        return plain(FileKind::Artwork);
    }
    let known = consoles_with(&suffix);
    let console = match hint {
        Some(hint) if known.contains(&hint) => Some(hint),
        _ if known.len() == 1 => Some(known[0]),
        // A Game Boy emulator plays both, but the file says which it is.
        _ if suffix == "gb" => Some("gb"),
        _ if suffix == "gbc" => Some("gbc"),
        _ if suffix == "md" || suffix == "gen" => Some("megadrive"),
        _ if !known.is_empty() => sniff(path),
        _ => None,
    };
    if known.is_empty() {
        return plain(save_kind(path).unwrap_or(FileKind::Other));
    }
    let (mut kind, title) = title(&name).map_or((FileKind::Game, None), |(k, id)| (k, Some(id)));
    if kind == FileKind::Game {
        if DLC.is_match(&name) {
            kind = FileKind::Dlc;
        } else if UPDATE.is_match(&name) {
            kind = FileKind::Update;
        }
    }
    Class { kind, console, title }
}

/// Tell disc images apart that share an extension.
fn sniff(path: &Path) -> Option<&'static str> {
    let mut file = File::open(path).ok()?;
    let mut at = |offset: u64, want: &[u8]| {
        let mut got = vec![0; want.len()];
        file.seek(SeekFrom::Start(offset)).is_ok() && file.read_exact(&mut got).is_ok() && got == want
    };
    let compressed = at(0, b"RVZ\x01") || at(0, b"WIA\x01");
    [
        ("wii", at(0x18, &[0x5D, 0x1C, 0x9E, 0xA3])),
        ("gamecube", at(0x1C, &[0xC2, 0x33, 0x9F, 0x3D])),
        ("gamecube", compressed && at(0x48, &[0, 0, 0, 1])),
        ("wii", compressed && at(0x48, &[0, 0, 0, 2])),
        ("xbox", at(0x10000, b"MICROSOFT*XBOX*MEDIA")),
        ("psp", at(0x8008, b"PSP GAME")),
    ]
    .into_iter()
    .find_map(|(console, yes)| yes.then_some(console))
}

/// Failed downloads are often an error page saved under the game's name.
pub fn is_web_page(path: &Path) -> bool {
    let mut start = Vec::new();
    let read = File::open(path).and_then(|f| f.take(256).read_to_end(&mut start));
    let start = String::from_utf8_lossy(&start).trim_start().to_lowercase();
    read.is_ok() && (start.starts_with("<!doctype html") || start.starts_with("<html"))
}

/// The other files a playlist or cue sheet needs, by name. They have to stay
/// in the same folder. `None` if one of them is somewhere else.
pub fn parts(path: &Path) -> Option<HashSet<String>> {
    static CUE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?im)^\s*FILE\s+(?:"([^"\r\n]+)"|(\S+))"#).unwrap());
    let read = || crate::files::read_limited(path, 1024 * 1024).map(|b| String::from_utf8_lossy(&b).into_owned());
    let names: HashSet<String> = match suffix(path).as_str() {
        "cue" => CUE
            .captures_iter(&read().ok()?)
            .filter_map(|c| c.get(1).or_else(|| c.get(2)).map(|m| m.as_str().to_owned()))
            .collect(),
        "m3u" => read()
            .ok()?
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(str::to_owned)
            .collect(),
        "ccd" | "mds" => {
            // These two name their data after themselves.
            let pair = if suffix(path) == "ccd" { ["img", "sub"] } else { ["mdf", "mdf"] };
            pair.iter()
                .map(|s| path.with_extension(s))
                .filter(|p| p.is_file())
                .filter_map(|p| Some(p.file_name()?.to_str()?.to_owned()))
                .collect()
        }
        _ => HashSet::new(),
    };
    names.iter().all(|n| crate::layout::check_name(n).is_ok()).then_some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(name: &str, hint: Option<&'static str>) -> (FileKind, Option<&'static str>, Option<String>) {
        let c = classify(Path::new(name), hint);
        (c.kind, c.console, c.title)
    }

    #[test]
    fn separates_games_updates_and_dlc() {
        let game = Some("0100152000022000".to_owned());
        assert_eq!(class("Mario Kart 8 [0100152000022000][v0].nsp", None), (FileKind::Game, Some("switch"), game.clone()));
        assert_eq!(class("Mario Kart 8 [0100152000022800][v65536].nsp", None), (FileKind::Update, Some("switch"), game.clone()));
        assert_eq!(class("Mario Kart 8 [0100152000023001].nsp", None), (FileKind::Dlc, Some("switch"), game));
        let u = Some("000500001010ed00".to_owned());
        assert_eq!(class("MK8 [0005000E1010ED00].wua", None), (FileKind::Update, Some("wiiu"), u));
        assert_eq!(class("Thing [DLC].nsp", None).0, FileKind::Dlc);
        assert_eq!(class("Thing (Update 1.2).nsp", None).0, FileKind::Update);
        assert_eq!(class("Updated Adventures.nsp", None).0, FileKind::Game);
    }

    #[test]
    fn admits_when_the_console_is_unclear() {
        assert_eq!(class("a.nds", None).1, Some("nds"));
        assert_eq!(class("a.iso", None).1, None);
        assert_eq!(class("a.iso", Some("ps2")).1, Some("ps2"));
        assert_eq!(class("a.nds", Some("ps2")).1, Some("nds"), "a hint does not override the file type");
        assert_eq!(console("GameCube"), Some("gamecube"));
        assert_eq!(console("DS"), Some("nds"));
        assert_eq!(console("Holiday photos"), None);
    }

    #[test]
    fn reads_disc_headers_and_sheets() {
        let dir = tempfile::tempdir().unwrap();
        let iso = dir.path().join("a.iso");
        let mut disc = vec![0; 64];
        disc[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
        std::fs::write(&iso, disc).unwrap();
        assert_eq!(classify(&iso, None).console, Some("gamecube"));
        let cue = dir.path().join("a.cue");
        std::fs::write(&cue, "FILE \"a (Track 1).bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\nFILE b.bin BINARY\r\n").unwrap();
        assert_eq!(parts(&cue).unwrap(), HashSet::from(["a (Track 1).bin".into(), "b.bin".into()]));
        std::fs::write(&cue, "FILE \"../../x.bin\" BINARY\n").unwrap();
        assert!(parts(&cue).is_none());
    }

    #[test]
    fn knows_saves_beside_games() {
        assert_eq!(save_kind(Path::new("a.SRM")), Some(FileKind::Save));
        assert_eq!(save_kind(Path::new("a.ss3")), Some(FileKind::SaveState));
        assert_eq!(save_kind(Path::new("a.txt")), None);
    }
}

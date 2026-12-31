//! Which game a copy is, read from the copy itself, and whether that is the
//! one a project asks for. Copies are only ever read.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::manifest::{Check, Dump, Input};
use crate::artwork::suffix;
use crate::ports::copy::{CopyCheck, Verdict, cartridge};

/// Much more than any header or folder on a disc.
const PIECE: usize = 4 * 1024 * 1024;
const SECTOR: u64 = 2048;

fn at(file: &mut File, place: u64, size: usize) -> Option<Vec<u8>> {
    if size > PIECE {
        return None;
    }
    let mut bytes = vec![0; size];
    file.seek(SeekFrom::Start(place)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn little(bytes: &[u8], place: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(place..place + 4)?.try_into().ok()?,
    ))
}
fn big(bytes: &[u8], place: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(place..place + 4)?.try_into().ok()?,
    ))
}

/// Letters and digits only, or nothing.
fn plain(bytes: &[u8]) -> Option<String> {
    let sound = !bytes.is_empty() && bytes.iter().all(u8::is_ascii_alphanumeric);
    sound.then(|| String::from_utf8_lossy(bytes).into_owned())
}

/// Dashes, spaces and case do not count.
fn bare(id: &str) -> String {
    let kept = id.chars().filter(char::is_ascii_alphanumeric);
    kept.collect::<String>().to_uppercase()
}

// ── discs ────────────────────────────────────────────────────────────

/// An ISO 9660 disc image, also one with raw CD sectors.
struct Iso {
    file: File,
    sector: u64,
    skip: u64,
}

impl Iso {
    fn open(path: &Path) -> Option<Self> {
        let mut file = File::open(path).ok()?;
        for (sector, skip) in [(SECTOR, 0), (2352, 24), (2352, 16), (2336, 8), (2448, 24)] {
            if at(&mut file, 16 * sector + skip, 6)? == *b"\x01CD001" {
                return Some(Self { file, sector, skip });
            }
        }
        None
    }

    fn read(&mut self, block: u64, size: usize) -> Option<Vec<u8>> {
        if size > PIECE {
            return None;
        }
        let mut bytes = Vec::with_capacity(size + SECTOR as usize);
        for i in 0..(size as u64).div_ceil(SECTOR) {
            let place = (block + i) * self.sector + self.skip;
            bytes.extend(at(&mut self.file, place, SECTOR as usize)?);
        }
        bytes.truncate(size);
        Some(bytes)
    }

    /// The beginning of a file on the disc.
    fn find(&mut self, path: &str, most: usize) -> Option<Vec<u8>> {
        let volume = self.read(16, SECTOR as usize)?;
        let mut entry = (little(&volume, 158)? as u64, little(&volume, 166)? as usize);
        let mut parts = path.split('/').peekable();
        while let Some(part) = parts.next() {
            let folder = self.read(entry.0, entry.1)?;
            entry = Self::entry(&folder, part, parts.peek().is_some())?;
        }
        self.read(entry.0, entry.1.min(most))
    }

    fn entry(folder: &[u8], name: &str, is_folder: bool) -> Option<(u64, usize)> {
        let mut place = 0;
        while place < folder.len() {
            let size = folder[place] as usize;
            if size == 0 {
                // An entry never spans two sectors.
                place = (place / SECTOR as usize + 1) * SECTOR as usize;
                continue;
            }
            let entry = folder.get(place..place + size)?;
            let length = *entry.get(32)? as usize;
            let found = String::from_utf8_lossy(entry.get(33..33 + length)?);
            let found = found.split(';').next().unwrap_or_default();
            if found.trim_end_matches('.').eq_ignore_ascii_case(name)
                && (entry[25] & 2 != 0) == is_folder
            {
                return Some((little(entry, 2)? as u64, little(entry, 10)? as usize));
            }
            place += size;
        }
        None
    }
}

/// The file system of Xbox discs.
pub struct Xdvdfs {
    file: File,
    base: u64,
    root: (u64, usize),
}

impl Xdvdfs {
    pub fn open(path: &Path) -> Option<Self> {
        let mut file = File::open(path).ok()?;
        for base in [0, 0x0FD9_0000, 0x0208_0000, 0x1830_0000] {
            let Some(volume) = at(&mut file, base + 32 * SECTOR, 28) else {
                continue;
            };
            if volume.starts_with(b"MICROSOFT*XBOX*MEDIA") {
                let root = (little(&volume, 20)? as u64, little(&volume, 24)? as usize);
                return Some(Self { file, base, root });
            }
        }
        None
    }

    /// Where a file on the disc begins, and its size.
    fn find(&mut self, path: &str) -> Option<(u64, u64)> {
        let mut folder = self.root;
        let mut parts = path.split(['/', '\\']).peekable();
        loop {
            let part = parts.next()?;
            let table = at(&mut self.file, self.base + folder.0 * SECTOR, folder.1)?;
            let (sector, size) = Self::entry(&table, part)?;
            if parts.peek().is_none() {
                return Some((self.base + sector * SECTOR, size as u64));
            }
            folder = (sector, size);
        }
    }

    /// Every file: its path, where it begins and its size.
    pub fn files(&mut self) -> Option<Vec<(PathBuf, u64, u64)>> {
        let mut all = Vec::new();
        let mut folders = vec![(PathBuf::new(), self.root)];
        while let Some((path, (sector, size))) = folders.pop() {
            if size == 0 {
                continue;
            }
            // Much more than a disc has. It must be damaged.
            if all.len() + folders.len() > 200_000 || path.components().count() > 32 {
                return None;
            }
            let table = at(&mut self.file, self.base + sector * SECTOR, size)?;
            for (name, sector, size, is_folder) in Self::entries(&table) {
                if !super::manifest::inside(&name) || name.contains('/') {
                    return None;
                }
                let path = path.join(name);
                if is_folder {
                    folders.push((path, (sector, size)));
                } else {
                    all.push((path, self.base + sector * SECTOR, size as u64));
                }
            }
        }
        Some(all)
    }

    fn entry(table: &[u8], name: &str) -> Option<(u64, usize)> {
        let mut entries = Self::entries(table).into_iter();
        let found = entries.find(|(n, ..)| n.eq_ignore_ascii_case(name))?;
        Some((found.1, found.2))
    }

    /// The entries form a tree. Each is seen once, whatever they point to.
    fn entries(table: &[u8]) -> Vec<(String, u64, usize, bool)> {
        let mut out = Vec::new();
        let mut waiting = vec![0_usize];
        let mut seen = std::collections::HashSet::new();
        while let Some(place) = waiting.pop() {
            let Some(entry) = table.get(place..place + 14) else {
                continue;
            };
            if !seen.insert(place) || entry[..2] == [0xFF, 0xFF] {
                continue;
            }
            let length = entry[13] as usize;
            if let (Some(name), Some(sector), Some(size)) = (
                table.get(place + 14..place + 14 + length),
                little(entry, 4),
                little(entry, 8),
            ) {
                let name = String::from_utf8_lossy(name).into_owned();
                out.push((name, sector as u64, size as usize, entry[12] & 0x10 != 0));
            }
            for side in [0, 2] {
                let next = u16::from_le_bytes([entry[side], entry[side + 1]]) as usize * 4;
                if next != 0 {
                    waiting.push(next);
                }
            }
        }
        out
    }
}

// ── files that say what they are ─────────────────────────────────────

/// `TITLE_ID` of a PlayStation parameter file.
fn title_id(sfo: &[u8]) -> Option<String> {
    if !sfo.starts_with(b"\0PSF") {
        return None;
    }
    let (keys, values) = (little(sfo, 8)? as usize, little(sfo, 12)? as usize);
    for i in 0..little(sfo, 16)?.min(256) as usize {
        let entry = sfo.get(20 + i * 16..36 + i * 16)?;
        let key = keys + u16::from_le_bytes([entry[0], entry[1]]) as usize;
        let is = |name: &[u8]| sfo.get(key..key + name.len()) == Some(name);
        if is(b"TITLE_ID\0") || is(b"DISC_ID\0") {
            let value = sfo.get(values + little(entry, 12)? as usize..)?;
            let end = value.iter().position(|b| *b == 0)?;
            return plain(&value[..end.min(32)]);
        }
    }
    None
}

/// The title ID in an Xbox 360 or Xbox program that begins at `base`.
fn xbox_title(file: &mut File, base: u64) -> Option<String> {
    let start = at(file, base, 0x180)?;
    let id = match &start[..4] {
        b"XEX2" => {
            let count = big(&start, 0x14)?.min(256) as usize;
            let headers = at(file, base + 0x18, count * 8)?;
            let entry = headers
                .as_chunks::<8>()
                .0
                .iter()
                .find(|h| big(*h, 0) == Some(0x0004_0006))?;
            big(&at(file, base + big(entry, 4)? as u64, 24)?, 12)?
        }
        b"XBEH" => {
            let certificate = little(&start, 0x118)?.checked_sub(little(&start, 0x104)?)?;
            little(&at(file, base + certificate as u64, 12)?, 8)?
        }
        _ => return None,
    };
    Some(format!("{id:08X}"))
}

static IN_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\[(0[14]00[0-9a-f]{12}|0005[0-9a-f]{12})\]").unwrap());

fn from_name(path: &Path) -> Vec<String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    IN_NAME
        .captures_iter(&name)
        .map(|c| c[1].to_uppercase())
        .collect()
}

/// A Switch package lists its tickets by name, and that begins with the ID.
fn from_package(file: &mut File) -> Option<Vec<String>> {
    let start = at(file, 0, 16)?;
    let (count, names) = (little(&start, 4)?.min(4096), little(&start, 8)?);
    let table = at(file, 16 + 24 * count as u64, names as usize)?;
    let ids = table
        .split(|b| *b == 0)
        .filter(|n| n.ends_with(b".tik"))
        .filter_map(|n| plain(n.get(..16)?));
    Some(ids.map(|i| i.to_uppercase()).collect())
}

fn of_folder(folder: &Path) -> Vec<String> {
    let small = |p: &str| crate::state_file::read_limited(&folder.join(p), PIECE as u64).ok();
    for sfo in ["sce_sys/param.sfo", "PARAM.SFO", "PS3_GAME/PARAM.SFO"] {
        if let Some(id) = small(sfo).and_then(|b| title_id(&b)) {
            return vec![id];
        }
    }
    if let Some(json) = small("sce_sys/param.json") {
        let json: serde_json::Value = serde_json::from_slice(&json).unwrap_or_default();
        return json["titleId"]
            .as_str()
            .map(Into::into)
            .into_iter()
            .collect();
    }
    for program in ["default.xex", "default.xbe"] {
        let file = File::open(folder.join(program)).ok();
        if let Some(id) = file.and_then(|mut f| xbox_title(&mut f, 0)) {
            return vec![id];
        }
    }
    if let Some(npdm) = small("exefs/main.npdm") {
        let id = little(&npdm, 0x70)
            .and_then(|place| npdm.get(place as usize + 0x10..place as usize + 0x18))
            .and_then(|b| b.try_into().ok())
            .map(u64::from_le_bytes);
        return id.map(|id| format!("{id:016X}")).into_iter().collect();
    }
    if let Some(meta) = small("meta/meta.xml") {
        static ID: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"<title_id[^>]*>([0-9A-Fa-f]{16})<").unwrap());
        let meta = String::from_utf8_lossy(&meta).into_owned();
        return ID
            .captures(&meta)
            .map(|c| c[1].to_uppercase())
            .into_iter()
            .collect();
    }
    from_name(folder)
}

pub(super) fn of_file(path: &Path) -> Option<Vec<String>> {
    let mut file = File::open(path).ok()?;
    let start = at(&mut file, 0, 0x200)?;
    let one = |id: Option<String>| Some(id.into_iter().collect());
    let nintendo = |bytes: &[u8]| -> Option<String> {
        let gamecube = big(bytes, 0x1C) == Some(0xC233_9F3D);
        let wii = big(bytes, 0x18) == Some(0x5D1C_9EA3);
        (gamecube || wii).then(|| plain(&bytes[..6]))?
    };
    match &start[..4] {
        [0x80, 0x37, 0x12, 0x40] | [0x37, 0x80, 0x40, 0x12] | [0x40, 0x12, 0x37, 0x80] => {
            let word = match start[0] {
                0x80 => 1,
                0x37 => 2,
                _ => 4,
            };
            let mut header = start[..0x40].to_vec();
            header.chunks_exact_mut(word).for_each(<[u8]>::reverse);
            return one(plain(&header[0x3B..0x3F]));
        }
        // After both headers comes a copy of the start of the disc.
        b"RVZ\x01" | b"WIA\x01" => return one(plain(&start[0x58..0x5E])),
        b"WBFS" => {
            let header = at(&mut file, 1 << (start[8] & 31), 0x20)?;
            return one(nintendo(&header));
        }
        b"CISO" if suffix(path) != "cso" => {
            return one(nintendo(&at(&mut file, 0x8000, 0x20)?));
        }
        b"PFS0" => return from_package(&mut file).map(|ids| [ids, from_name(path)].concat()),
        b"XEX2" | b"XBEH" => return one(xbox_title(&mut file, 0)),
        // The name of a PlayStation package holds the ID.
        b"\x7FPKG" => return one(plain(&start[0x37..0x40])),
        b"\x7FCNT" => return one(plain(&start[0x47..0x50])),
        b"\0PBP" => {
            let sfo = at(&mut file, little(&start, 8)? as u64, 0x1000)?;
            return one(title_id(&sfo));
        }
        _ => {}
    }
    if let Some(id) = nintendo(&start) {
        return Some(vec![id]);
    }
    if matches!(&start[0x100..0x104], b"NCSD" | b"NCCH") {
        let place = if &start[0x100..0x104] == b"NCSD" {
            0x108
        } else {
            0x118
        };
        let id = u64::from_le_bytes(start[place..place + 8].try_into().ok()?);
        return Some(vec![format!("{id:016X}")]);
    }
    match suffix(path).as_str() {
        "gba" if start[0xB2] == 0x96 => return one(plain(&start[0xAC..0xB0])),
        "nds" | "dsi" => return one(plain(&start[0x0C..0x10])),
        "cia" => {
            // Headers, certificates and then the ticket, each rounded up.
            let round = |n: u32| (n as u64).next_multiple_of(64);
            let ticket = round(little(&start, 0)?) + round(little(&start, 8)?);
            let id = at(&mut file, ticket + 0x1DC, 8)?;
            return Some(vec![format!(
                "{:016X}",
                u64::from_be_bytes(id.try_into().ok()?)
            )]);
        }
        _ => {}
    }
    drop(file);
    if let Some(mut iso) = Iso::open(path) {
        for sfo in ["PSP_GAME/PARAM.SFO", "PS3_GAME/PARAM.SFO"] {
            if let Some(id) = iso.find(sfo, PIECE).and_then(|b| title_id(&b)) {
                return Some(vec![id]);
            }
        }
        if let Some(config) = iso.find("SYSTEM.CNF", 4096) {
            static BOOT: LazyLock<Regex> = LazyLock::new(|| {
                Regex::new(
                    r"(?i)BOOT2?\s*=\s*cdrom0?:\\*(?:[^\;\r\n]*\\)*([A-Z]{4})[_-](\d{3})\.(\d{2})",
                )
                .unwrap()
            });
            let config = String::from_utf8_lossy(&config).into_owned();
            let found = BOOT.captures(&config);
            return one(found.map(|c| format!("{}-{}{}", &c[1], &c[2], &c[3])));
        }
    }
    if let Some(mut disc) = Xdvdfs::open(path) {
        for program in ["default.xex", "default.xbe"] {
            if let Some((place, _)) = disc.find(program) {
                return one(xbox_title(&mut disc.file, place));
            }
        }
    }
    Some(from_name(path))
}

/// The data tracks a sheet names, or the file itself.
pub fn tracks(path: &Path) -> Vec<PathBuf> {
    static FILE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?im)^\s*FILE\s+"?([^"\r\n]+?)"?\s+\w+\s*$\s*TRACK\s+\d+\s+(\w+)"#).unwrap()
    });
    let kind = suffix(path);
    if !matches!(kind.as_str(), "cue" | "gdi" | "m3u") {
        return vec![path.to_owned()];
    }
    let text = crate::state_file::read_limited(path, 1024 * 1024).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let folder = path.parent().unwrap_or(Path::new("/"));
    let names: Vec<String> = match kind.as_str() {
        "cue" => FILE
            .captures_iter(&text)
            .filter(|c| !c[2].eq_ignore_ascii_case("audio"))
            .map(|c| c[1].to_owned())
            .collect(),
        "gdi" => text
            .lines()
            .skip(1)
            .filter(|l| l.split_whitespace().nth(2) == Some("4"))
            .filter_map(|l| match l.split('"').nth(1) {
                Some(quoted) => Some(quoted.to_owned()),
                None => l.split_whitespace().nth(4).map(Into::into),
            })
            .collect(),
        _ => {
            let discs = text.lines().map(str::trim);
            let discs = discs.filter(|l| !l.is_empty() && !l.starts_with('#'));
            let first = discs.take(1).map(|l| folder.join(l));
            // A list of lists would never end.
            let first = first.filter(|p| suffix(p) != "m3u");
            return first.flat_map(|p| tracks(&p)).collect();
        }
    };
    names.into_iter().map(|n| folder.join(n)).collect()
}

/// The IDs of a copy, or none when Rift cannot read this kind.
pub fn ids(path: &Path) -> Vec<String> {
    if path.is_dir() {
        return of_folder(path);
    }
    let Some(track) = tracks(path).into_iter().next() else {
        return vec![];
    };
    of_file(&track).unwrap_or_default()
}

/// Do these mean the same game? The first letters of a disc stand for every
/// region of it.
pub fn same(wanted: &str, id: &str) -> bool {
    let (wanted, id) = (bare(wanted), bare(id));
    wanted == id || (id.len() == 6 && wanted.len() >= 3 && id.starts_with(&wanted))
}

// ── checking ─────────────────────────────────────────────────────────

fn answer(verdict: Verdict, text: impl Into<String>) -> CopyCheck {
    CopyCheck {
        verdict,
        text: text.into(),
    }
}

/// Does the kind of file fit what an input takes?
pub fn accepts(input: &Input, path: &Path) -> bool {
    let kind = if path.is_dir() { "folder" } else { "file" };
    let end = suffix(path);
    input.formats.is_empty()
        || input.formats.iter().any(|f| {
            let known = |e: &String| e.trim_start_matches('.').eq_ignore_ascii_case(&end);
            f.kind == kind
                && (kind == "folder" || f.extensions.is_empty() || f.extensions.iter().any(known))
        })
}

fn inside_folder(folder: &Path, check: &Check, contains: &[String]) -> Result<(), String> {
    let needed = Some(&check.file).filter(|f| !f.is_empty());
    for path in needed.into_iter().chain(contains) {
        let path = path.trim_end_matches('/');
        if !super::manifest::inside(path) || !folder.join(path).exists() {
            return Err(format!("There is no {path} in this folder."));
        }
    }
    Ok(())
}

pub(super) fn n64(path: &Path, check: &Check) -> Option<CopyCheck> {
    if check.n64_id.is_empty() && check.n64_region.is_empty() && check.n64_rev.is_none() {
        return None;
    }
    let Some(mut rom) = File::open(path).ok().and_then(|mut f| at(&mut f, 0, 64)) else {
        return Some(answer(Verdict::Refused, "It could not be read."));
    };
    let word = match &rom[..4] {
        [0x80, 0x37, 0x12, 0x40] => 1,
        [0x37, 0x80, 0x40, 0x12] => 2,
        [0x40, 0x12, 0x37, 0x80] => 4,
        _ => {
            return Some(answer(
                Verdict::Refused,
                "Choose an unpacked Nintendo 64 cartridge.",
            ));
        }
    };
    rom.chunks_exact_mut(word).for_each(<[u8]>::reverse);
    let id = String::from_utf8_lossy(&rom[0x3C..0x3E]).into_owned();
    let region = String::from_utf8_lossy(&rom[0x3E..0x3F]).into_owned();
    let differs = |wanted: &str, has: &str| !wanted.is_empty() && !wanted.eq_ignore_ascii_case(has);
    if differs(&check.n64_id, &id) {
        return Some(answer(Verdict::Refused, "This is another game."));
    }
    if differs(&check.n64_region, &region) || check.n64_rev.is_some_and(|r| r != rom[0x3F]) {
        return Some(answer(
            Verdict::Refused,
            "This is the right game, but another region or revision.",
        ));
    }
    Some(answer(
        Verdict::Accepted,
        "Your copy has the ID it asks for.",
    ))
}

/// A quick look: headers and names, never the whole file.
pub fn check(input: &Input, path: &Path) -> CopyCheck {
    if !path.exists() {
        return answer(Verdict::Refused, "It is no longer there.");
    }
    if !accepts(input, path) {
        let mut kinds = Vec::new();
        for format in &input.formats {
            match format.kind.as_str() {
                "folder" => kinds.push("a folder".to_owned()),
                _ if format.extensions.is_empty() => kinds.push("a file".to_owned()),
                _ => kinds.extend(format.extensions.iter().map(|e| format!(".{e}"))),
            }
        }
        return answer(Verdict::Refused, format!("It takes {}.", kinds.join(", ")));
    }
    let rules = &input.check;
    if path.is_dir()
        && let Err(why) = inside_folder(path, rules, &input.contains)
    {
        return answer(Verdict::Refused, why);
    }
    if path.is_file()
        && let Some(found) = n64(path, rules)
    {
        return found;
    }
    if !rules.ids.is_empty() {
        let own = ids(path);
        if own.iter().any(|id| rules.ids.iter().any(|w| same(w, id))) {
            return answer(
                Verdict::Accepted,
                format!("Your copy has an ID it asks for ({}).", own[0]),
            );
        }
        if let Some(id) = own.first() {
            return answer(
                Verdict::Refused,
                format!("Your copy is {id}. It asks for {}.", rules.ids.join(", ")),
            );
        }
    }
    if path.is_file() {
        let track = tracks(path).into_iter().next();
        let track = track.as_deref().unwrap_or(path);
        if !rules.iso9660.is_empty()
            && let Some(mut iso) = Iso::open(track)
        {
            return match iso.find(&rules.iso9660, 1) {
                Some(_) => answer(Verdict::Accepted, "Your disc has the file it asks for."),
                None => answer(Verdict::Refused, "This disc is of another game or region."),
            };
        }
        if !rules.xdvdfs.is_empty()
            && let Some(mut disc) = Xdvdfs::open(track)
            && disc.find(&rules.xdvdfs).is_none()
        {
            return answer(Verdict::Refused, "This disc is of another game or region.");
        }
    }
    answer(
        Verdict::Unknown,
        "Rift cannot tell which copy this is. The project checks it itself.",
    )
}

/// Read a copy whole and compare it with the known ones. `None` when there is
/// nothing to compare with.
pub fn verify(dumps: &[Dump], path: &Path) -> Option<Result<String, String>> {
    if dumps.is_empty() || !path.is_file() {
        return None;
    }
    let tracks = tracks(path);
    let size: u64 = tracks
        .iter()
        .filter_map(|t| t.metadata().ok())
        .map(|m| m.len())
        .sum();
    let other = "This is not one of the copies it was tested with. It may still work.";
    if dumps.iter().all(|d| d.size.is_some_and(|s| s != size)) {
        return Some(Err(other.into()));
    }
    let mut hash = crc32fast::Hasher::new();
    if let ([track], Ok(rom)) = (&*tracks, cartridge(path))
        && track == path
    {
        hash.update(&rom);
    } else {
        let mut piece = vec![0; 1024 * 1024];
        for track in &tracks {
            let mut file = File::open(track).ok()?;
            loop {
                match file.read(&mut piece) {
                    Ok(0) => break,
                    Ok(n) => hash.update(&piece[..n]),
                    Err(e) => return Some(Err(format!("Could not read your copy: {e}"))),
                }
            }
        }
    }
    let crc32 = format!("{:08x}", hash.finalize());
    let known = dumps.iter().find(|d| d.crc32.eq_ignore_ascii_case(&crc32));
    Some(known.map(|d| d.name.clone()).ok_or_else(|| other.into()))
}

/// The size of a copy, with everything in it.
pub fn size(path: &Path) -> u64 {
    if path.is_file() {
        return fs::metadata(path).map_or(0, |m| m.len());
    }
    let files = walkdir::WalkDir::new(path).into_iter().flatten();
    files
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::manifest::Format;

    fn sfo(id: &str) -> Vec<u8> {
        let mut out = b"\0PSF\x01\x01\0\0".to_vec();
        for n in [36_u32, 48, 1] {
            out.extend(n.to_le_bytes());
        }
        out.extend([0; 16]);
        out.extend(b"TITLE_ID\0\0\0\0");
        out.extend(id.as_bytes());
        out.push(0);
        out
    }

    /// An image with one file in its top folder, in sectors of this shape.
    fn iso(name: &str, content: &[u8], sector: usize, skip: usize) -> Vec<u8> {
        let mut blocks = vec![vec![0_u8; 2048]; 20];
        blocks[16][..6].copy_from_slice(b"\x01CD001");
        blocks[16][158..162].copy_from_slice(&18_u32.to_le_bytes());
        blocks[16][166..170].copy_from_slice(&2048_u32.to_le_bytes());
        let name = format!("{name};1");
        let size = 33 + name.len();
        let entry = &mut blocks[18][..size];
        entry[0] = size as u8;
        entry[2..6].copy_from_slice(&19_u32.to_le_bytes());
        entry[10..14].copy_from_slice(&(content.len() as u32).to_le_bytes());
        entry[32] = name.len() as u8;
        entry[33..].copy_from_slice(name.as_bytes());
        blocks[19][..content.len()].copy_from_slice(content);
        let mut out = Vec::new();
        for block in blocks {
            out.extend(vec![0; skip]);
            out.extend(block);
            out.extend(vec![0; sector - skip - 2048]);
        }
        out
    }

    #[test]
    fn reads_ids_of_many_consoles() {
        let dir = tempfile::tempdir().unwrap();
        let read = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut bytes = bytes.to_vec();
            bytes.resize(bytes.len().max(0x400), 0);
            fs::write(&path, bytes).unwrap();
            ids(&path)
        };
        let mut n64 = vec![0x80, 0x37, 0x12, 0x40];
        n64.resize(0x3B, 0);
        n64.extend(b"NSME\0");
        assert_eq!(read("a.z64", &n64), ["NSME"]);
        for pair in n64.as_chunks_mut::<2>().0 {
            pair.reverse();
        }
        assert_eq!(read("a.v64", &n64), ["NSME"]);

        let mut disc = b"GZ2E01".to_vec();
        disc.resize(0x1C, 0);
        disc.extend([0xC2, 0x33, 0x9F, 0x3D]);
        assert_eq!(read("a.iso", &disc), ["GZ2E01"]);
        let mut gba = vec![0; 0xAC];
        gba.extend(b"BPEE01\x96");
        assert_eq!(read("a.gba", &gba), ["BPEE"]);
        let mut n3ds = vec![0; 0x100];
        n3ds.extend(b"NCSD\0\0\0\0");
        n3ds.extend(0x0004_0000_0003_0100_u64.to_le_bytes());
        assert_eq!(read("a.3ds", &n3ds), ["0004000000030100"]);

        let boot = b"BOOT2 = cdrom0:\\SLUS_215.01;1\r\nVER = 1.00\r\n";
        assert_eq!(
            read("b.iso", &iso("SYSTEM.CNF", boot, 2048, 0)),
            ["SLUS-21501"]
        );
        assert_eq!(
            read("b.bin", &iso("SYSTEM.CNF", boot, 2352, 24)),
            ["SLUS-21501"]
        );
        fs::write(
            dir.path().join("b.cue"),
            "FILE \"b.bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\nFILE \"c.bin\" BINARY\r\n  TRACK 02 AUDIO\r\n",
        )
        .unwrap();
        assert_eq!(ids(&dir.path().join("b.cue")), ["SLUS-21501"]);
        assert_eq!(tracks(&dir.path().join("b.cue")).len(), 1);

        read("ps4/sce_sys/param.sfo", &sfo("CUSA00242"));
        assert_eq!(ids(&dir.path().join("ps4")), ["CUSA00242"]);
        assert_eq!(
            read("Game [0100F2C0115B6000][v0].xci", b""),
            ["0100F2C0115B6000"]
        );
        let name = b"0100f2c0115b60000000000000000003.tik\0";
        let mut nsp = b"PFS0\x01\0\0\0".to_vec();
        nsp.extend((name.len() as u32).to_le_bytes());
        nsp.extend([0; 28]);
        nsp.extend(name);
        assert_eq!(read("a.nsp", &nsp), ["0100F2C0115B6000"]);
        assert!(read("a.chd", b"MComprHD").is_empty());
        assert!(ids(&dir.path().join("gone")).is_empty());
    }

    #[test]
    fn reads_an_xbox_360_disc() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.iso");
        let mut disc = vec![0_u8; 40 * 2048];
        let volume = 32 * 2048;
        disc[volume..volume + 20].copy_from_slice(b"MICROSOFT*XBOX*MEDIA");
        disc[volume + 20..volume + 24].copy_from_slice(&33_u32.to_le_bytes());
        disc[volume + 24..volume + 28].copy_from_slice(&2048_u32.to_le_bytes());
        let entry = 33 * 2048;
        disc[entry + 4..entry + 8].copy_from_slice(&34_u32.to_le_bytes());
        disc[entry + 8..entry + 12].copy_from_slice(&2048_u32.to_le_bytes());
        disc[entry + 13] = 11;
        disc[entry + 14..entry + 25].copy_from_slice(b"default.xex");
        let xex = 34 * 2048;
        disc[xex..xex + 4].copy_from_slice(b"XEX2");
        disc[xex + 0x17] = 1;
        disc[xex + 0x18..xex + 0x20].copy_from_slice(&[0, 4, 0, 6, 0, 0, 0, 0x40]);
        disc[xex + 0x4C..xex + 0x50].copy_from_slice(&[0x4D, 0x53, 0x07, 0xE6]);
        fs::write(&path, disc).unwrap();
        assert_eq!(ids(&path), ["4D5307E6"]);
    }

    #[test]
    fn checks_a_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.iso");
        fs::write(&path, iso("SLUS_215.01", b"x", 2048, 0)).unwrap();
        let mut input = Input {
            formats: vec![Format {
                kind: "file".into(),
                extensions: vec!["iso".into()],
                requires: vec![],
            }],
            ..Default::default()
        };
        assert_eq!(check(&input, &path).verdict, Verdict::Unknown);
        input.check.iso9660 = "SLUS_215.01".into();
        assert_eq!(check(&input, &path).verdict, Verdict::Accepted);
        input.check.iso9660 = "SLES_000.00".into();
        assert_eq!(check(&input, &path).verdict, Verdict::Refused);
        input.formats[0].extensions = vec!["chd".into()];
        assert!(check(&input, &path).text.contains(".chd"));
        input.formats[0].kind = "folder".into();
        input.contains = vec!["a.iso".into(), "b".into()];
        assert!(check(&input, dir.path()).text.contains("no b"));

        let bytes = fs::read(&path).unwrap();
        let dump = |crc32: String| Dump {
            name: "USA".into(),
            size: Some(bytes.len() as u64),
            crc32,
        };
        let right = dump(format!("{:08X}", crc32fast::hash(&bytes)));
        assert_eq!(verify(&[right], &path), Some(Ok("USA".into())));
        assert!(verify(&[dump("00000000".into())], &path).unwrap().is_err());
        assert_eq!(verify(&[], &path), None);
        assert!(same("GZ2", "GZ2E01") && same("slus21501", "SLUS-21501"));
        assert!(!same("BPE", "BPEE") && !same("GZ", "GZ2E01"));
    }
}

//! Every game of a console, from the databases libretro collects: No-Intro and
//! Redump for what was sold, GameTDB, and the sets of MAME and FinalBurn Neo.
//!
//! A file is known by its name first. What its name does not say, the ID on the
//! disc or card does, or the checksum of the whole.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::artwork::suffix;
use crate::library::Game;
use crate::projects::identify;
use crate::projects::naming::alike;
use crate::titles;

/// Nothing larger came on a card with a checksum worth reading it for.
const MOST_HASHED: u64 = 64 * 1024 * 1024;

/// Where the games of a console are listed, the best list first.
const LISTS: &[(&str, &[&str])] = &[
    (
        "nes",
        &["no-intro/Nintendo - Nintendo Entertainment System"],
    ),
    (
        "snes",
        &["no-intro/Nintendo - Super Nintendo Entertainment System"],
    ),
    ("n64", &["no-intro/Nintendo - Nintendo 64"]),
    ("gb", &["no-intro/Nintendo - Game Boy"]),
    ("gbc", &["no-intro/Nintendo - Game Boy Color"]),
    ("gba", &["no-intro/Nintendo - Game Boy Advance"]),
    (
        "nds",
        &[
            "no-intro/Nintendo - Nintendo DS",
            "gametdb/Nintendo - Nintendo DS",
        ],
    ),
    (
        "n3ds",
        &[
            "no-intro/Nintendo - Nintendo 3DS",
            "no-intro/Nintendo - Nintendo 3DS (Digital)",
            "gametdb/Nintendo - Nintendo 3DS",
        ],
    ),
    (
        "gamecube",
        &["redump/Nintendo - GameCube", "gametdb/Nintendo - GameCube"],
    ),
    (
        "wii",
        &[
            "redump/Nintendo - Wii",
            "gametdb/Nintendo - Wii",
            "no-intro/Nintendo - Wii (Digital)",
        ],
    ),
    (
        "wiiu",
        &[
            "gametdb/Nintendo - Wii U",
            "no-intro/Nintendo - Wii U (Digital)",
        ],
    ),
    ("switch", &["gametdb/Nintendo - Nintendo Switch"]),
    ("ps1", &["redump/Sony - PlayStation"]),
    ("ps2", &["redump/Sony - PlayStation 2"]),
    (
        "ps3",
        &[
            "redump/Sony - PlayStation 3",
            "gametdb/Sony - PlayStation 3",
            "no-intro/Sony - PlayStation 3 (PSN)",
        ],
    ),
    (
        "psp",
        &[
            "redump/Sony - PlayStation Portable",
            "no-intro/Sony - PlayStation Portable (PSN)",
        ],
    ),
    ("psvita", &["no-intro/Sony - PlayStation Vita"]),
    ("xbox", &["redump/Microsoft - Xbox"]),
    (
        "xbox360",
        &[
            "redump/Microsoft - Xbox 360",
            "no-intro/Microsoft - Xbox 360 (Digital)",
        ],
    ),
    ("megadrive", &["no-intro/Sega - Mega Drive - Genesis"]),
    ("arcade", &["fbneo-split/FBNeo - Arcade Games", "mame/MAME"]),
];

/// Lists of one fact each, by checksum. Only consoles with cards have them.
const FACTS: [&str; 4] = ["releaseyear", "developer", "publisher", "genre"];

/// Consoles whose games have a code that differs only in its last letter from
/// country to country. On Wii U small games were given the same ones.
pub fn has_codes(console: &str) -> bool {
    ["n64", "gb", "gbc", "gba", "nds", "n3ds", "gamecube", "wii"].contains(&console)
}

/// The files that say what a console has, without ".dat".
pub fn lists(console: &str) -> Vec<String> {
    let found = LISTS.iter().find(|(id, _)| *id == console);
    let lists = found.map_or(&[][..], |(_, lists)| lists);
    let mut all: Vec<_> = lists.iter().map(|&l| l.to_owned()).collect();
    const CARDS: [&str; 8] = ["nes", "snes", "n64", "gb", "gbc", "gba", "megadrive", "psp"];
    if CARDS.contains(&console) {
        let (_, system) = lists[0].split_once('/').expect("a folder and a file");
        all.extend(FACTS.iter().map(|f| format!("{f}/{system}")));
    }
    all
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    /// With its region and version, as "Comet (USA) (Rev 1)".
    pub name: String,
    pub year: i32,
    /// The day, when it is known.
    pub release: String,
    pub developer: String,
    pub publisher: String,
    pub genre: String,
    /// What the same game is called in other countries.
    pub others: Vec<String>,
}

/// How sure it is which game a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// The file has its name.
    Name,
    /// The set, the ID or the checksum: the name may be anything.
    Content,
}

#[derive(Clone, Copy, PartialEq)]
struct Release {
    country: char,
    /// Cards and downloads have codes of their own, so one may be two games.
    download: Option<bool>,
    at: u32,
}

#[derive(Default)]
pub struct Database {
    entries: Vec<Entry>,
    names: HashMap<String, u32>,
    titles: HashMap<String, Vec<u32>>,
    ids: HashMap<String, u32>,
    sums: HashMap<u32, u32>,
    sets: HashMap<String, u32>,
    /// Releases by the part of their code that is the same everywhere.
    codes: HashMap<String, Vec<Release>>,
}

/// Letters and digits of an ID, however it is written.
fn bare(id: &str) -> String {
    let letters = id.chars().filter(char::is_ascii_alphanumeric);
    letters.map(|c| c.to_ascii_uppercase()).collect()
}

/// What is listed beside games and is none.
fn is_game(name: &str) -> bool {
    static OTHER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\[BIOS\]|\((?:[^)]*\b)?(?:DLC|Update|Addon|Theme|Avatar|System|Title Update|Manual|Updates?)\b[^)]*\)")
            .unwrap()
    });
    !name.is_empty() && !OTHER.is_match(name)
}

impl Database {
    /// Read the lists in the order of `lists`.
    pub fn read<'a>(texts: impl IntoIterator<Item = &'a str>, codes: bool) -> Self {
        let mut all = Self::default();
        for text in texts {
            all.add(text);
        }
        for of_one in std::mem::take(&mut all.codes).into_values() {
            if codes {
                all.join(&of_one);
            }
        }
        for (i, entry) in all.entries.iter().enumerate() {
            for title in names_of(&entry.name) {
                all.titles.entry(title).or_default().push(i as u32);
            }
        }
        all
    }

    /// Give each release of a game the names of the others. Codes were used
    /// again too, so what does not look like one game is left alone.
    fn join(&mut self, releases: &[Release]) {
        let all: Vec<_> = releases
            .iter()
            .map(|&release| {
                let entry = &self.entries[release.at as usize];
                let title = titles::from_file_name(&entry.name).title;
                (release, entry.year, names_of(&entry.name), title)
            })
            .collect();
        let same = |a: &[String], b: &[String]| a.iter().any(|n| b.contains(n));
        let reused = all.iter().enumerate().any(|(i, a)| {
            let mut before = all[..i].iter();
            before.any(|b| {
                let sold = a.0.download.zip(b.0.download);
                let apart = sold.is_some_and(|(a, b)| a != b);
                (a.0.country == b.0.country || apart) && !same(&a.2, &b.2)
            })
        });
        if reused {
            return;
        }
        // Neither a word of the title nor of its makers in common.
        let strangers = |a: &Release, b: &Release| {
            let [a, b] = [a, b].map(|r| &self.entries[r.at as usize]);
            let [ours, theirs] = [a, b].map(|e| words(&format!("{} {}", e.developer, e.publisher)));
            let title = |e: &Entry| words(&titles::from_file_name(&e.name).title);
            !ours.is_empty()
                && !theirs.is_empty()
                && ours.is_disjoint(&theirs)
                && title(a).is_disjoint(&title(b))
        };
        let mut joined = Vec::new();
        for a in &all {
            for b in &all {
                let years_apart = a.1 > 0 && b.1 > 0 && (a.1 - b.1).abs() > 3;
                if !same(&a.2, &b.2)
                    && !years_apart
                    && number(&a.2[0]) == number(&b.2[0])
                    && !strangers(&a.0, &b.0)
                {
                    joined.push((a.0.at, b.3.clone()));
                }
            }
        }
        for (at, name) in joined {
            let others = &mut self.entries[at as usize].others;
            if !others.contains(&name) {
                others.push(name);
            }
        }
    }

    fn add(&mut self, text: &str) {
        static SUM: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\bcrc ([0-9A-Fa-f]{8})").unwrap());
        static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bsize (\d+)").unwrap());
        static SET: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"\bname "?([\w-]+)\.zip\b"#).unwrap());
        for block in text.split("\ngame (").skip(1) {
            let mut entry = Entry::default();
            let (mut serial, mut comment) = ("", "");
            let (mut month, mut day) = (0u32, 0u32);
            for line in block.lines() {
                // What is deeper belongs to a file of it.
                let Some(line) = line.strip_prefix('\t').filter(|l| !l.starts_with('\t')) else {
                    continue;
                };
                let Some((field, value)) = line.split_once(' ') else {
                    continue;
                };
                let value = value.trim().trim_matches('"');
                match field {
                    "name" => entry.name = value.into(),
                    "comment" => comment = value,
                    "serial" => serial = value,
                    "year" | "releaseyear" => entry.year = value.parse().unwrap_or_default(),
                    "releasemonth" => month = value.parse().unwrap_or_default(),
                    "releaseday" => day = value.parse().unwrap_or_default(),
                    "developer" => entry.developer = value.into(),
                    "publisher" | "manufacturer" => entry.publisher = value.into(),
                    "genre" => entry.genre = value.into(),
                    _ => {}
                }
            }
            if entry.year > 0 && (1..=12).contains(&month) && (1..=31).contains(&day) {
                entry.release = format!("{:04}-{month:02}-{day:02}", entry.year);
            }
            let size = SIZE.captures(block).and_then(|c| c[1].parse::<u64>().ok());
            let sum = SUM
                .captures(block)
                .filter(|_| size.is_none_or(|s| s <= MOST_HASHED));
            let sum = sum.and_then(|c| u32::from_str_radix(&c[1], 16).ok());
            let at = if entry.name.is_empty() {
                // One fact about a game listed before.
                let known = sum.and_then(|s| self.sums.get(&s));
                match known.or_else(|| self.names.get(comment)) {
                    Some(at) => *at,
                    None => continue,
                }
            } else if is_game(&entry.name) {
                *self.names.entry(entry.name.clone()).or_insert_with(|| {
                    self.entries.push(Entry {
                        name: entry.name.clone(),
                        ..Default::default()
                    });
                    self.entries.len() as u32 - 1
                })
            } else {
                continue;
            };
            let known = &mut self.entries[at as usize];
            if known.year == 0 {
                (known.year, known.release) = (entry.year, entry.release);
            }
            for (own, new) in [
                (&mut known.developer, entry.developer),
                (&mut known.publisher, entry.publisher),
                (&mut known.genre, entry.genre),
            ] {
                if own.is_empty() && !new.starts_with(['<', '?']) {
                    *own = new;
                }
            }
            if let Some(sum) = sum {
                self.sums.entry(sum).or_insert(at);
            }
            if let Some(set) = SET.captures(block) {
                self.sets.entry(set[1].to_lowercase()).or_insert(at);
            }
            // "NTR-ADAE-USA" is ADAE in the file.
            let parts = serial
                .split(['-', ' ', ','])
                .filter(|p| matches!(p.len(), 4 | 6));
            let codes = parts.filter(|p| *p == bare(p) && !p.starts_with("SL"));
            let codes: Vec<_> = codes.collect();
            for code in &codes {
                let of_one = self.codes.entry(code[..3].to_owned()).or_default();
                let release = Release {
                    country: code.as_bytes()[3] as char,
                    download: match serial.split('-').nth(1) {
                        Some("N") => Some(true),
                        Some("P") => Some(false),
                        _ => None,
                    },
                    at,
                };
                if !of_one.contains(&release) {
                    of_one.push(release);
                }
            }
            for id in codes
                .into_iter()
                .map(str::to_owned)
                .chain(serial.split(", ").map(bare))
            {
                if id.len() >= 4 {
                    self.ids.entry(id).or_insert(at);
                }
            }
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Which game this is. Reads the file only when its name says nothing.
    pub fn identify(&self, game: &Game) -> Option<(&Entry, By)> {
        let stem = game.file.file_stem().unwrap_or_default().to_string_lossy();
        let at = |i: &u32| &self.entries[*i as usize];
        // Sets have small letters: "Meteor" may be the title of another game.
        if let Some(found) = self.sets.get(&*stem) {
            return Some((at(found), By::Content));
        }
        if let Some(found) = self.names.get(&*stem) {
            return Some((at(found), By::Name));
        }
        let titles = names_of(&game.title);
        if let Some(found) = titles.iter().find_map(|t| self.titles.get(t)) {
            let found: Vec<_> = found.iter().map(at).collect();
            let names: Vec<_> = found.iter().map(|e| e.name.as_str()).collect();
            return nearest(&names, &stem, &game.tags).map(|i| (found[i], By::Name));
        }
        if let Some(found) = self.sets.get(&stem.to_lowercase()) {
            return Some((at(found), By::Content));
        }
        let content = self.by_id(&game.file).or_else(|| self.by_sum(&game.file));
        content.map(|i| (at(&i), By::Content))
    }

    fn by_id(&self, file: &Path) -> Option<u32> {
        if self.ids.is_empty() || !file.exists() {
            return None;
        }
        let ids = identify::ids(file);
        ids.iter().find_map(|id| {
            let id = bare(id);
            let found = self.ids.get(&id);
            // The last two letters are who published it.
            let short = || (id.len() == 6).then(|| self.ids.get(&id[..4])).flatten();
            found.or_else(short).copied()
        })
    }

    fn by_sum(&self, file: &Path) -> Option<u32> {
        if self.sums.is_empty() {
            return None;
        }
        sums(file).iter().find_map(|s| self.sums.get(s).copied())
    }
}

/// The words that say something, in small letters.
fn words(text: &str) -> HashSet<String> {
    const EMPTY: [&str; 9] = [
        "the",
        "and",
        "inc",
        "ltd",
        "games",
        "game",
        "entertainment",
        "software",
        "interactive",
    ];
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2 && !EMPTY.contains(w))
        .map(str::to_owned)
        .collect()
}

/// Which of a series a title says it is.
fn number(title: &str) -> String {
    title.chars().filter(char::is_ascii_digit).collect()
}

/// The names a game may be listed by, the whole title first: sets may number
/// their files, and give a game both of the names it was sold by.
pub fn names_of(name: &str) -> Vec<String> {
    static EXTRA: LazyLock<Regex> = LazyLock::new(|| {
        // Of arcade sets, such as "(World, set 1)", and of editions that have
        // the same game.
        Regex::new(r"(?i) - (?:black edition|greatest hits|platinum|player's choice)$").unwrap()
    });
    let title = titles::from_file_name(name).title;
    let mut names = vec![alike(&title)];
    let numbered = title.split_once(" - ");
    let numbered = numbered.filter(|(n, _)| n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit()));
    names.extend(numbered.map(|(_, rest)| alike(rest)));
    for apart in [" ~ ", " / "] {
        if title.contains(apart) {
            names.extend(title.split(apart).map(alike));
        }
    }
    if let Some(found) = EXTRA.find(&title) {
        names.push(alike(&title[..found.start()]));
    }
    names.retain(|n| !n.is_empty());
    names.dedup();
    names
}

/// Of the releases of one game, the one with the name of the file, then of its
/// region, then one most people know.
pub fn nearest(names: &[&str], stem: &str, tags: &[String]) -> Option<usize> {
    let file = titles::thumbnail_name(&titles::without_disc(stem));
    let of = |i: &usize| {
        let name = names[*i];
        let own = titles::from_file_name(name).tags;
        let has = |words: &[&str]| own.iter().any(|t| words.iter().any(|w| t.contains(w)));
        let unfinished = has(&[
            "Beta", "Proto", "Demo", "Sample", "Hack", "Pirate", "Unl", "Kiosk",
        ]);
        let same = own.first().is_some_and(|t| tags.contains(t));
        let known = ["USA", "World", "Europe"].iter().position(|r| has(&[r]));
        (
            titles::thumbnail_name(name) != file,
            unfinished,
            !same,
            known.unwrap_or(3),
            name.len(),
        )
    };
    (0..names.len()).min_by_key(of)
}

// ── checksums ────────────────────────────────────────────────────────

/// What the lists may have this file under. A card on its own is read whole,
/// and an archive already says it.
fn sums(file: &Path) -> Vec<u32> {
    match suffix(file).as_str() {
        "zip" => archived(file).unwrap_or_default(),
        "7z" | "rar" | "chd" | "iso" | "cue" | "rvz" | "wbfs" | "cso" | "pkg" => vec![],
        _ => hashed(file).unwrap_or_default(),
    }
}

fn hashed(path: &Path) -> Option<Vec<u32>> {
    let mut file = File::open(path).ok()?;
    let about = file.metadata().ok()?;
    if !about.is_file() || !(1..=MOST_HASHED).contains(&about.len()) {
        return None;
    }
    let mut bytes = Vec::with_capacity(about.len() as usize);
    file.by_ref()
        .take(MOST_HASHED)
        .read_to_end(&mut bytes)
        .ok()?;
    let mut sums = vec![crc32fast::hash(&bytes)];
    // What a copier or an emulator put in front is not part of the card.
    let header = match &bytes[..] {
        [b'N', b'E', b'S', 0x1A, ..] => 16,
        _ if bytes.len() % 1024 == 512 => 512,
        _ => 0,
    };
    if header > 0 && bytes.len() > header {
        sums.push(crc32fast::hash(&bytes[header..]));
    }
    Some(sums)
}

/// The checksums a ZIP file lists for what is in it.
fn archived(path: &Path) -> Option<Vec<u32>> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let end = length.min(66_000);
    file.seek(SeekFrom::Start(length - end)).ok()?;
    let mut tail = Vec::new();
    file.by_ref().take(end).read_to_end(&mut tail).ok()?;
    let at = tail.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let four = |b: &[u8], i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let two = |b: &[u8], i: usize| {
        Some(usize::from(u16::from_le_bytes(
            b.get(i..i + 2)?.try_into().ok()?,
        )))
    };
    let (size, start) = (four(&tail, at + 12)?, four(&tail, at + 16)?);
    let mut list = Vec::new();
    file.seek(SeekFrom::Start(start.into())).ok()?;
    file.take(u64::from(size).min(1024 * 1024))
        .read_to_end(&mut list)
        .ok()?;
    let (mut sums, mut at) = (Vec::new(), 0);
    while list.get(at..at + 4) == Some(b"PK\x01\x02") && sums.len() < 64 {
        sums.push(four(&list, at + 16)?);
        at += 46 + two(&list, at + 28)? + two(&list, at + 30)? + two(&list, at + 32)?;
    }
    Some(sums)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const LIST: &str = r#"clrmamepro (
	name "Test"
)
game (
	name "Comet & Co (USA)"
	serial "NTR-ACCE-USA"
	rom ( name "Comet & Co (USA).nds" size 9 crc CBF43926 serial "ACCE" )
)
game (
	name "Suisei (Japan)"
	serial "NTR-ACCJ-JPN"
	releaseyear 1999
	releasemonth 2
	releaseday 3
	rom ( name "x.nds" size 8 crc 00000002 )
)
game (
	name "Comet & Co (USA) (Update)"
	rom ( name "y" size 8 crc 00000003 )
)
game (
	name "Moon Golf (US set 1)"
	year "1981"
	rom ( name mgolf.zip size 22302 crc E9335A18 )
)
"#;
    const YEARS: &str = "x\ngame (\n\tcomment \"Another name\"\n\treleaseyear \"1998\"\n\trom ( crc CBF43926 )\n)\n";

    fn game(file: &Path) -> Game {
        let stem = file.file_stem().unwrap().to_string_lossy();
        let clean = titles::from_file_name(&stem);
        Game {
            title: clean.title,
            tags: clean.tags,
            file: file.into(),
            ..Default::default()
        }
    }

    #[test]
    fn knows_a_file_by_name_set_id_and_sum() {
        let all = Database::read([LIST, YEARS], true);
        assert_eq!(all.entries().len(), 3);
        let name = |file: &Path| {
            let found = all.identify(&game(file));
            found.map(|(e, by)| (e.name.clone(), by))
        };
        let usa = || "Comet & Co (USA)".to_owned();
        let by_name = |n: &str| name(Path::new(n));
        assert_eq!(by_name("/r/comet and co.nds"), Some((usa(), By::Name)));
        assert_eq!(
            by_name("/r/suisei [!].nds"),
            Some(("Suisei (Japan)".into(), By::Name))
        );
        assert_eq!(
            by_name("/r/mgolf.zip"),
            Some(("Moon Golf (US set 1)".into(), By::Content))
        );
        assert!(by_name("/r/MGOLF.ZIP").is_some());
        assert_eq!(by_name("/r/Comet.nds"), None);

        let dir = tempfile::tempdir().unwrap();
        let card = dir.path().join("whatever.bin");
        std::fs::write(&card, "123456789").unwrap();
        assert_eq!(name(&card), Some((usa(), By::Content)));
        // The same with a header in front.
        let mut file = File::create(&card).unwrap();
        file.write_all(b"NES\x1a............123456789").unwrap();
        assert_eq!(name(&card), Some((usa(), By::Content)));
        let (found, _) = all.identify(&game(&card)).unwrap();
        assert_eq!(found.year, 1998);
        assert_eq!(found.others, ["Suisei"]);

        let mut card = vec![0; 0x200];
        card[0x0C..0x10].copy_from_slice(b"ACCJ");
        let file = dir.path().join("my copy.nds");
        std::fs::write(&file, card).unwrap();
        let found = all.identify(&game(&file)).unwrap();
        assert_eq!((&*found.0.release, found.1), ("1999-02-03", By::Content));
    }

    #[test]
    fn a_code_used_again_joins_nothing() {
        let list = |games: &[(&str, &str)]| {
            let games = games
                .iter()
                .map(|(name, code)| format!("\ngame (\n\tname \"{name}\"\n\tserial \"{code}\"\n)"));
            let all = Database::read([&*games.collect::<String>()], true);
            let others = all.entries.into_iter().map(|e| e.others);
            others.collect::<Vec<_>>()
        };
        let joined = list(&[("Comet 2 (USA)", "ACCE"), ("Suisei 2 (Japan)", "ACCJ")]);
        assert_eq!(joined, [["Suisei 2"], ["Comet 2"]]);
        let none = [Vec::<String>::new(), vec![]];
        let two = [
            ("Comet (USA)", "CTR-N-ACCE"),
            ("Golf (Japan)", "CTR-P-ACCJ"),
        ];
        assert_eq!(list(&two), none);

        let made = |golf: &str| {
            let list = format!(
                "\ngame (\n\tname \"Comet (Europe)\"\n\tserial \"ACCP\"\n\tpublisher \"Dusk Games\"\n)\
                 \ngame (\n\tname \"Suisei (Japan)\"\n\tserial \"ACCJ\"\n\tpublisher \"{golf}\"\n)"
            );
            Database::read([&*list], true).entries[0].others.len()
        };
        assert_eq!((made("Dusk Japan"), made("Golf Games")), (1, 0));
        assert_eq!(
            list(&[("Comet (USA)", "ACCE"), ("Comet 2 (Japan)", "ACCJ")]),
            none
        );
        assert_eq!(
            list(&[("Comet (USA)", "ACCE"), ("Golf (USA)", "ACCE")]),
            none
        );
    }

    #[test]
    fn reads_the_sums_of_an_archive() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.zip");
        // One stored file "a" that holds "123456789".
        let mut zip = b"PK\x03\x04".to_vec();
        zip.extend([0; 26]);
        zip.extend(b"a123456789");
        let start = zip.len() as u32;
        zip.extend(b"PK\x01\x02");
        zip.extend([0; 12]);
        zip.extend(0xCBF4_3926_u32.to_le_bytes());
        zip.extend([0; 8]);
        zip.extend([1, 0]);
        zip.extend([0; 16]);
        zip.extend(b"a");
        let size = zip.len() as u32 - start;
        zip.extend(b"PK\x05\x06");
        zip.extend([0; 8]);
        zip.extend(size.to_le_bytes());
        zip.extend(start.to_le_bytes());
        zip.extend([0; 2]);
        std::fs::write(&file, zip).unwrap();
        assert_eq!(sums(&file), [0xCBF4_3926]);
        std::fs::write(&file, "no archive").unwrap();
        assert!(sums(&file).is_empty());
    }

    #[test]
    fn knows_a_game_by_each_of_its_names() {
        assert_eq!(names_of("1942 - Comet"), ["1942comet", "comet"]);
        assert_eq!(
            names_of("Bare Moon ~ Comet (Japan)")[1..],
            ["baremoon", "comet"]
        );
        assert_eq!(names_of("Comet - Dusk"), ["cometdusk"]);
        assert_eq!(names_of("Comet - Black Edition")[1..], ["comet"]);
    }
}

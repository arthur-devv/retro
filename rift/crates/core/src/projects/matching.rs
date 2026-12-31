//! Which of your games a project plays. The ID in your copy decides when the
//! project names one; otherwise the whole title has to be there, and nothing
//! may speak for another console.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use ts_rs::TS;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::Project;
use super::identify::same;
use super::words;
use crate::emulators::registry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Evidence {
    /// The same title, but it asks for another version of it.
    OtherCopy,
    /// The same title.
    Title,
    /// Your copy has an ID the project names.
    Id,
}

/// A game of yours, as far as matching needs it.
#[derive(Debug, Clone)]
pub struct Owned {
    pub id: String,
    pub title: String,
    pub console: String,
    pub file: PathBuf,
    /// Read from the copy itself.
    pub ids: Vec<String>,
}

// ── consoles ─────────────────────────────────────────────────────────

static SPOKEN: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    [
        ("n64", r"n64|nintendo 64|n64\s?recomp"),
        ("nes", r"nes|famicom|nes\s?recomp"),
        (
            "snes",
            r"snes|super nintendo|super nes|super famicom|snes\s?recomp",
        ),
        ("gb", r"gb|dmg|game ?boy"),
        ("gbc", r"gbc|game ?boy colou?r"),
        ("gba", r"gba|game ?boy advance|gba\s?recomp"),
        ("gamecube", r"gamecube|game cube|gcn|ngc|gc\s?recomp"),
        ("wii", r"wii"),
        ("wiiu", r"wii ?u|wiiu"),
        ("nds", r"nds|nintendo ds"),
        ("n3ds", r"3ds|nintendo 3ds"),
        (
            "switch",
            r"nintendo switch|switch (2|game|version|edition|recomp\w*)|(on|for) switch|\(switch|nx",
        ),
        ("ps1", r"ps1|psx|ps ?one|playstation( 1| one)?|psx\s?recomp"),
        ("ps2", r"ps2|playstation 2|ps2\s?recomp"),
        ("ps3", r"ps3|playstation 3"),
        ("ps4", r"ps4|playstation 4"),
        ("psp", r"psp|playstation portable"),
        ("psvita", r"ps ?vita|vita"),
        ("xbox", r"(og|original) xbox|xbox"),
        ("xbox360", r"xbox ?360|x360|xbla|xenon ?recomp|rexglue|rex"),
        ("megadrive", r"mega ?drive|genesis"),
        ("arcade", r"arcade|mame|cps[123]?|neo ?geo"),
        // Ones Rift has no library for still speak against the others.
        ("dreamcast", r"dreamcast"),
        ("saturn", r"saturn"),
    ]
    .map(|(id, words)| (id, Regex::new(&format!(r"\b({words})\b")).unwrap()))
    .into()
});

const SUFFIXES: [(&str, &[&str]); 16] = [
    ("n64", &["z64", "n64", "v64"]),
    ("nes", &["nes"]),
    ("snes", &["sfc", "smc"]),
    ("gb", &["gb"]),
    ("gbc", &["gbc"]),
    ("gba", &["gba"]),
    ("gamecube", &["gcm", "gcz"]),
    ("wii", &["wbfs"]),
    ("wiiu", &["wua", "wux", "wud"]),
    ("nds", &["nds"]),
    ("n3ds", &["3ds", "cci", "cxi", "cia"]),
    ("switch", &["nsp", "xci", "nsz", "xcz", "nup"]),
    ("xbox360", &["xex"]),
    ("xbox", &["xbe"]),
    ("megadrive", &["md", "gen", "smd"]),
    ("psvita", &["vpk"]),
];

/// The consoles an ID can be of.
fn of_id(id: &str) -> &'static [&'static str] {
    static SHAPES: LazyLock<Vec<(Regex, &[&str])>> = LazyLock::new(|| {
        let shapes: [(&str, &[&str]); 10] = [
            (r"^(CUSA|PLAS|PLJ[SM])", &["ps4"]),
            (r"^(BL|BC|NP)[A-Z]{2}\d{5}$", &["ps3"]),
            (r"^PCS[A-Z]\d{5}$", &["psvita"]),
            (r"^U[LC][A-Z]{2}\d{5}$", &["psp"]),
            (r"^S[CL][A-Z]{2}\d{5}$", &["ps1", "ps2"]),
            (r"^0[14]00[0-9A-F]{12}$", &["switch"]),
            (r"^0004[0-9A-F]{12}$", &["n3ds"]),
            (r"^0005[0-9A-F]{12}$", &["wiiu"]),
            (r"^[0-9A-F]{8}$", &["xbox360", "xbox"]),
            (r"^[A-Z0-9]{6}$", &["gamecube", "wii"]),
        ];
        shapes.map(|(r, c)| (Regex::new(r).unwrap(), c)).into()
    });
    let bare: String = id.chars().filter(char::is_ascii_alphanumeric).collect();
    let bare = bare.to_uppercase();
    let shape = SHAPES.iter().find(|(shape, _)| shape.is_match(&bare));
    shape.map_or(&[], |(_, consoles)| consoles)
}

/// Every console this project speaks of. What its setup file accepts counts
/// more than what is said about it.
pub fn consoles(project: &Project) -> BTreeSet<&'static str> {
    let mut found = BTreeSet::new();
    let hear = |text: &str, found: &mut BTreeSet<&'static str>| {
        let text = text.to_lowercase().replace(['-', '_'], " ");
        found.extend(
            SPOKEN
                .iter()
                .filter(|(_, r)| r.is_match(&text))
                .map(|(c, _)| *c),
        );
        // "Xbox 360" is not an Xbox, and so on.
        for (longer, shorter) in [
            ("xbox360", "xbox"),
            ("wiiu", "wii"),
            ("gba", "gb"),
            ("gbc", "gb"),
            ("psp", "ps1"),
            ("ps2", "ps1"),
            ("ps3", "ps1"),
            ("ps4", "ps1"),
        ] {
            if found.contains(longer) {
                found.remove(shorter);
            }
        }
    };
    if let Some(manifest) = &project.manifest {
        for title in &manifest.games {
            hear(&title.console, &mut found);
            if title.console.is_empty() {
                found.extend(of_id(&title.title_id));
            }
        }
        for input in &manifest.inputs {
            if !matches!(
                input.role,
                super::manifest::Role::Game | super::manifest::Role::Disc
            ) {
                continue;
            }
            let suffixes = || input.formats.iter().flat_map(|f| &f.extensions);
            for (console, known) in SUFFIXES {
                if suffixes().any(|s| known.contains(&s.to_lowercase().trim_start_matches('.'))) {
                    found.insert(console);
                }
            }
            for id in &input.check.ids {
                found.extend(of_id(id));
            }
            if !input.check.n64_id.is_empty() {
                found.insert("n64");
            }
            if !input.check.xdvdfs.is_empty() || input.check.file.ends_with(".xex") {
                found.insert("xbox360");
            }
        }
    }
    if found.is_empty() {
        let name = project.repository.short_name();
        hear(&words(name), &mut found);
        hear(&project.repository.topics.join(" "), &mut found);
        hear(&project.repository.about, &mut found);
    }
    found
}

// ── titles ───────────────────────────────────────────────────────────

/// Stands for a comma, a bracket or the end.
const BREAK: &str = "|";
/// What follows can be the rest of a title.
const COLON: &str = ":";

/// The words of a text, written one way: "Part II" and "part 2" are the same.
fn tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut word = String::new();
    let finish = |word: &mut String, out: &mut Vec<String>| {
        let done = std::mem::take(word);
        let number = match done.as_str() {
            "" | "the" | "and" | "a" => return,
            "ii" => "2",
            "iii" => "3",
            "iv" => "4",
            "vi" => "6",
            "vii" => "7",
            "viii" => "8",
            "ix" => "9",
            "xii" => "12",
            "xiii" => "13",
            _ => return out.push(done),
        };
        out.push(number.into());
    };
    for c in text.nfkd().flat_map(char::to_lowercase) {
        match c {
            c if is_combining_mark(c) => {}
            '\'' | '\u{2019}' => {}
            c if c.is_alphanumeric() => word.push(c),
            _ => {
                finish(&mut word, &mut out);
                let ends = !c.is_whitespace() && !matches!(c, '-' | '&' | '_' | '+' | '/' | '.');
                if ends && out.last().is_some_and(|l| l != BREAK && l != COLON) {
                    out.push(if c == ':' { COLON } else { BREAK }.into());
                }
            }
        }
    }
    finish(&mut word, &mut out);
    out
}

fn without_breaks(tokens: Vec<String>) -> Vec<String> {
    tokens
        .into_iter()
        .filter(|t| t != BREAK && t != COLON)
        .collect()
}

/// Says something about a version of a game, not which game it is.
fn is_noise(word: &str) -> bool {
    static NOISE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?x)^(a?recomp\w*|n64recomp|static|native|port\w*|pc|decomp\w*|linux|windows|win
            |project|unofficial|for|on|to|modern|enhanced|version|x64|x86|64bit|rexglue|rex|glue
            |xenon|n64|nes|snes|gb|gba|gbc|gc|gcn|gamecube|wii|wiiu|u|ds|nds|3ds|switch|nx|ps1|psx
            |ps2|ps3|ps4|psp|vita|psvita|xbox|xbla|360|x360|genesis|megadrive|md|game|recompilation
            |reimplementation|usa?|eur?|pal|ntsc|jp|of|deck|steam|build|sdl2?|vulkan)$",
        )
        .unwrap()
    });
    NOISE.is_match(word)
}

/// May stand right before or after a title in a sentence.
fn joins(word: &str) -> bool {
    static JOINS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?x)^(\||in|is|by|with|from|using|via|as|into|that|which|this|your|play|plays|playable
            |running|runs|build|built|powered|based|classic|original|nintendos?|segas?|capcoms?
            |konamis?|rares?|sonys?|ports|through|made|now|at|an|own|full|complete|title|games?
            |platformer|rpg|playstation|gameboy|decompiled|remake|fan|wip|experimental|or|1|gen)$",
        )
        .unwrap()
    });
    is_noise(word) || JOINS.is_match(word)
}

/// The ways a title is written.
struct Spelling {
    words: Vec<String>,
    /// Only the last part of the title, so it needs more to go with it.
    part: bool,
}

fn spellings(title: &str) -> Vec<Spelling> {
    let cut = title.find(['(', '[']).filter(|c| *c > 0);
    let title = &title[..cut.unwrap_or(title.len())];
    let mut all = vec![Spelling {
        words: without_breaks(tokens(title)),
        part: false,
    }];
    if let Some((_, part)) = title.split_once(" - ").or_else(|| title.split_once(": ")) {
        let words = without_breaks(tokens(part));
        if words.len() >= 2 {
            all.push(Spelling { words, part: true });
        }
    }
    all.retain(|s| !s.words.is_empty());
    all
}

/// Is this name the title and nothing else?
fn is_named(own: &[String], title: &[String]) -> bool {
    // What looks like noise can be part of the title: "Mario Kart 64".
    let kept = |words: &[String]| -> Vec<String> {
        words.iter().filter(|w| !is_noise(w)).cloned().collect()
    };
    if own == title {
        return true;
    }
    let start = own.windows(title.len()).position(|w| w == title);
    if let Some(start) = start {
        let mut rest = own[..start].iter().chain(&own[start + title.len()..]);
        return rest.all(|w| is_noise(w));
    }
    let squeezed: String = title.concat();
    squeezed.len() >= 6 && kept(own).concat() == squeezed
}

/// Does this sentence speak of exactly this title?
fn is_mentioned(text: &[String], title: &[String]) -> bool {
    // A series written before its title has a colon that the title may lack.
    let plain: Vec<_> = text.iter().filter(|t| *t != COLON).cloned().collect();
    let is_colon = |at: usize| {
        let colons = text.iter().enumerate().filter(|(_, t)| *t == COLON);
        colons.enumerate().any(|(n, (i, _))| i - n == at)
    };
    plain.windows(title.len()).enumerate().any(|(start, w)| {
        let end = start + title.len();
        let before = start.checked_sub(1).map(|i| plain[i].as_str());
        let after = plain.get(end).map(String::as_str);
        w == title && (before.is_none_or(joins) || is_colon(start)) && after.is_none_or(joins)
    })
}

/// What a project says about itself, taken apart once.
#[derive(Default)]
pub struct Reader {
    names: Vec<Vec<String>>,
    cartridges: Vec<super::manifest::Check>,
    about: Vec<String>,
    consoles: BTreeSet<&'static str>,
    ids: Vec<String>,
}

impl Reader {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn new(project: &Project) -> Self {
        let mut names = vec![words(project.repository.short_name())];
        let mut ids = Vec::new();
        let mut cartridges = Vec::new();
        if let Some(manifest) = &project.manifest {
            ids.extend(
                manifest
                    .games
                    .iter()
                    .map(|g| g.title_id.clone())
                    .filter(|id| !id.is_empty()),
            );
            names.push(manifest.name.clone());
            names.extend(manifest.games.iter().map(|g| g.name.clone()));
            for input in &manifest.inputs {
                use super::manifest::Role;
                if !matches!(input.role, Role::Game | Role::Disc) {
                    continue;
                }
                ids.extend(input.check.ids.iter().cloned());
                if !input.check.n64_id.is_empty()
                    || !input.check.n64_region.is_empty()
                    || input.check.n64_rev.is_some()
                {
                    cartridges.push(input.check.clone());
                }
            }
        }
        names.retain(|n| !n.is_empty());
        Self {
            names: names.iter().map(|n| without_breaks(tokens(n))).collect(),
            cartridges,
            about: tokens(&project.repository.about),
            consoles: consoles(project),
            ids,
        }
    }

    pub fn consoles(&self) -> &BTreeSet<&'static str> {
        &self.consoles
    }

    pub fn plays(&self, game: &Owned) -> Option<Evidence> {
        self.compare(game, &OnceCell::new())
    }

    fn compare(&self, game: &Owned, titles: &OnceCell<Vec<Spelling>>) -> Option<Evidence> {
        let console = registry::console(&game.console).map_or(&*game.console, |c| c.id.as_str());
        if !self.consoles.is_empty() && !self.consoles.contains(console) {
            return None;
        }
        let titled = || self.titled(titles.get_or_init(|| spellings(&game.title)));
        let by_id = game
            .ids
            .iter()
            .any(|id| self.ids.iter().any(|wanted| same(wanted, id)));
        if console == "n64" && !self.cartridges.is_empty() {
            let code = game.ids.iter().find_map(|id| id.get(1..3));
            let mut related = false;
            for check in &self.cartridges {
                let named = !check.n64_id.is_empty();
                if named && code.is_some_and(|id| !check.n64_id.eq_ignore_ascii_case(id)) {
                    continue;
                }
                let exact = named && code.is_some();
                related |= exact;
                if !exact && !by_id && !titled() {
                    continue;
                }
                let result = super::identify::n64(&game.file, check)?;
                if result.verdict == crate::ports::copy::Verdict::Accepted {
                    return Some(if exact || by_id {
                        Evidence::Id
                    } else {
                        Evidence::Title
                    });
                }
            }
            return (related || by_id || titled()).then_some(Evidence::OtherCopy);
        }
        if by_id {
            return Some(Evidence::Id);
        }
        if !titled() {
            return None;
        }
        // An ID of the same console that is not the one it names.
        let other = game.ids.iter().any(|i| {
            let consoles = of_id(i);
            self.ids.iter().any(|w| match consoles {
                [] => i.len() == 4 && w.len() == 4,
                _ => of_id(w) == consoles,
            })
        });
        Some(if other {
            Evidence::OtherCopy
        } else {
            Evidence::Title
        })
    }

    fn titled(&self, titles: &[Spelling]) -> bool {
        titles.iter().any(|spelling| {
            let title = &spelling.words;
            let certain = !self.consoles.is_empty();
            if spelling.part && !certain {
                return false;
            }
            // One short word is in too many sentences.
            let distinct = title.len() >= 2 || (certain && title[0].len() >= 6);
            self.names.iter().any(|n| is_named(n, title))
                || (distinct && is_mentioned(&self.about, title))
        })
    }
}

/// The projects for each game, best first.
pub fn matches(projects: &[Project], games: &[Owned]) -> HashMap<String, Vec<(usize, Evidence)>> {
    compare_games(projects, games.iter())
}

pub(super) fn compare_games<'a>(
    projects: &[Project],
    games: impl Iterator<Item = &'a Owned>,
) -> HashMap<String, Vec<(usize, Evidence)>> {
    let mut found = HashMap::<String, Vec<(usize, Evidence)>>::new();
    for game in games {
        let titles = OnceCell::new();
        for (index, project) in projects.iter().enumerate() {
            if let Some(evidence) = project.reader.compare(game, &titles) {
                found
                    .entry(game.id.clone())
                    .or_default()
                    .push((index, evidence));
            }
        }
    }
    for list in found.values_mut() {
        list.sort_by_key(|(index, evidence)| {
            let p = &projects[*index];
            std::cmp::Reverse((
                *evidence,
                if cfg!(windows) {
                    p.windows.is_some()
                } else {
                    p.linux.is_some()
                },
                p.manifest.is_some(),
                p.repository.stars,
            ))
        });
    }
    found
}

/// Forks that publish the very same files, and copies of a project that was
/// renamed, are one project. Prefer an active original before comparing stars.
pub fn without_doubles(mut projects: Vec<Project>) -> Vec<Project> {
    projects.sort_by_key(|p| {
        let r = &p.repository;
        (
            r.archived,
            !r.fork_of.is_empty(),
            std::cmp::Reverse(r.stars),
            r.id,
        )
    });
    let mut files = HashSet::new();
    let mut ids = HashSet::new();
    projects.retain(|p| {
        let digests: Vec<_> = [&p.linux, &p.windows]
            .into_iter()
            .flatten()
            .map(|f| f.sha256.clone())
            .filter(|d| !d.is_empty())
            .collect();
        let double = digests.iter().any(|d| files.contains(d));
        if double || !ids.insert(p.repository.id) {
            return false;
        }
        files.extend(digests);
        true
    });
    projects.sort_by_cached_key(|p| (p.title.to_lowercase(), p.repository.id));
    projects
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::github::Repository;

    fn project(name: &str, about: &str, manifest: Option<&str>) -> Project {
        Project::new(Repository {
            name: format!("someone/{name}"),
            about: about.into(),
            manifest: manifest.map(Into::into),
            ..Default::default()
        })
    }

    fn game(title: &str, console: &str, ids: &[&str]) -> Owned {
        Owned {
            id: title.into(),
            title: title.into(),
            console: console.into(),
            file: PathBuf::new(),
            ids: ids.iter().map(|i| i.to_string()).collect(),
        }
    }

    #[test]
    fn finds_a_game_by_its_title() {
        let ports = [
            ("MarioKart64Recomp", ""),
            ("mk64", "Mario Kart 64 for PC, recompiled"),
            (
                "a",
                "Static recompilation of The Legend of Zelda: Majora's Mask (N64)",
            ),
            ("b", "Unofficial PC port of Majora’s Mask for N64"),
            ("StarFoxAdventures", "GameCube recompilation"),
            ("x", "A native port of Kirby & The Amazing Mirror"),
            ("x", "Super Metroid: a native port"),
        ];
        let games = [
            game("Mario Kart 64", "n64", &[]),
            game("Mario Kart 64", "n64", &[]),
            game("The Legend of Zelda - Majora's Mask", "n64", &[]),
            game("The Legend of Zelda - Majora's Mask", "n64", &[]),
            game("Star Fox Adventures", "gamecube", &[]),
            game("Kirby and the Amazing Mirror", "gba", &[]),
            game("Super Metroid", "snes", &[]),
        ];
        for ((name, about), game) in ports.iter().zip(&games) {
            let found = project(name, about, None).reader.plays(game);
            assert_eq!(found, Some(Evidence::Title), "{name} {about}");
        }
    }

    #[test]
    fn does_not_mistake_one_game_for_another() {
        for (name, about, title, console) in [
            ("a", "Recompilation of Mario Party 2", "Mario Party", "n64"),
            (
                "a",
                "PC port of New Super Mario Bros.",
                "Super Mario Bros.",
                "nes",
            ),
            (
                "a",
                "PC port of Super Mario Bros. Deluxe",
                "Super Mario Bros.",
                "nes",
            ),
            (
                "a",
                "PC port of Sonic Adventure (Dreamcast)",
                "Sonic Adventure",
                "gamecube",
            ),
            (
                "a",
                "Recompilation of The Legend of Zelda: The Minish Cap",
                "The Legend of Zelda",
                "nes",
            ),
            (
                "a",
                "Recompilation of the Ocarina of Time remake on Switch 2",
                "Ocarina of Time",
                "n64",
            ),
            ("MarioParty2Recomp", "", "Mario Party", "n64"),
            ("Tetris99", "", "Tetris", "gb"),
            ("a", "It explodes in every direction", "Explode", "gb"),
            (
                "a",
                "PC port of a hack of Pokemon Emerald Rogue",
                "Pokemon Emerald",
                "gba",
            ),
            (
                "a",
                "PC port of A Link to the Past",
                "The Legend of Zelda - A Link to the Past",
                "snes",
            ),
        ] {
            let found = project(name, about, None)
                .reader
                .plays(&game(title, console, &[]));
            assert_eq!(found, None, "{name} {about}");
        }
    }

    #[test]
    fn an_id_says_more_than_a_title() {
        let file = r#"{"format":1,"name":"Paper Port","inputs":[{"id":"game","label":"",
            "check":{"ids":["G8ME01"]}}]}"#;
        let port = project("paper", "", Some(file));
        let plays = |title, ids: &[&str]| port.reader.plays(&game(title, "gamecube", ids));
        assert_eq!(plays("Anything", &["G8ME01"]), Some(Evidence::Id));
        assert_eq!(plays("Paper", &["G8MP01"]), Some(Evidence::OtherCopy));
        assert_eq!(plays("Paper", &[]), Some(Evidence::Title));
        assert_eq!(plays("Anything", &["GZ2E01"]), None);
        // The file says GameCube, whatever else is said.
        assert_eq!(port.reader.plays(&game("Paper", "n64", &[])), None);
    }

    #[test]
    fn cartridge_region_and_revision_are_part_of_the_match() {
        let dir = tempfile::tempdir().unwrap();
        let file = r#"{"format":1,"inputs":[{"id":"game","check":{"n64_id":"SM","n64_region":"E","n64_rev":1}}]}"#;
        let port = project("Star", "", Some(file));
        let mut own = game("Translated", "n64", &[]);
        own.file = dir.path().join("game.v64");
        for (region, rev, expected) in [
            (b'E', 1, Evidence::Id),
            (b'P', 1, Evidence::OtherCopy),
            (b'E', 2, Evidence::OtherCopy),
        ] {
            let mut bytes = vec![0; 512];
            bytes[..4].copy_from_slice(&[0x80, 0x37, 0x12, 0x40]);
            bytes[59..64].copy_from_slice(&[b'N', b'S', b'M', region, rev]);
            bytes.chunks_exact_mut(2).for_each(<[u8]>::reverse);
            std::fs::write(&own.file, bytes).unwrap();
            own.ids = super::super::identify::ids(&own.file);
            assert_eq!(port.reader.plays(&own), Some(expected));
        }
    }

    #[test]
    fn an_add_on_cannot_identify_the_game_or_override_its_console() {
        let file = r#"{"format":1,"inputs":[{"id":"game","check":{"ids":["G8ME01"]}},{"id":"extra","role":"dlc","check":{"ids":["DLC1"]}}]}"#;
        let port = project("Paper", "", Some(file));
        assert_eq!(
            port.reader.plays(&game("Other", "gamecube", &["DLC1"])),
            None
        );
        assert_eq!(port.reader.plays(&game("Paper", "gba", &["G8ME01"])), None);
    }

    #[test]
    fn joins_doubles() {
        let build = |id: u64, stars: u32, fork_of: &str, sha: &str| {
            let mut p = project("p", "", None);
            p.repository.id = id;
            p.repository.stars = stars;
            p.repository.fork_of = fork_of.into();
            p.linux = Some(crate::projects::github::File {
                sha256: sha.into(),
                ..Default::default()
            });
            p
        };
        let mut archived = build(7, 200, "", "b");
        archived.repository.archived = true;
        let left = without_doubles(vec![
            archived,
            build(1, 0, "", "a"),
            build(2, 9, "", "a"),
            build(3, 99, "x/y", "a"),
            build(4, 0, "x/y", "b"),
            build(5, 0, "", ""),
            build(6, 0, "", ""),
        ]);
        let mut ids: Vec<_> = left.iter().map(|p| p.repository.id).collect();
        ids.sort();
        assert_eq!(ids, [2, 4, 5, 6]);
    }
}

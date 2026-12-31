//! Is this repository a game made to run natively? A setup file says so
//! itself. Without one, its own words have to.

use std::sync::LazyLock;

use regex::Regex;

use super::github::Repository;
use super::{builds, words};

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
    };
}
// Said about nothing but games made native.
pattern!(
    CERTAIN,
    r"(?x)\b(static(ally)?\ recomp\w*|recomp|n64\ ?recomp|recompiled\ (port|game|version)
        |(native|pc|linux|windows|source|unofficial|fan)\ (pc\ |linux\ |windows\ )?ports?
        |ports?\ (of|for)\ .*\b(to|for|on)\ (pc|windows|linux|modern)
        |engine\ (reimplementation|recreation|remake|rewrite)
        |(re-?implementation|re-?creation)\ of\ (the\ )?(game|engine|classic)
        |open[-\ ]source\ (re-?implementation|port|engine\ for|remake\ of)
        |bring\ your\ own|no\ (original\ )?(game|rom)\ (files?|data|assets)|game\ (files?|data)\ not\ included
        |(your|an?)\ own(ed)?\ ([\w\-]+\ ){0,3}(copy|copies|dis[ck]s?|dump|rom|cartridge|iso)|native\ (pc|windows|linux)
        |natively\ on\ (pc|windows|linux)|(unofficial|native|fan)\ (pc|windows|linux)\ (version|build)
        |rebuilt\ (from|as|in)|recompiled\ (by|for|to|from|using|with)|recompiled$|ported\ to\ (pc|windows|linux|modern)|(open\ ?-?source|faithful|full|complete)\ (rebuild|remake|recreation|rewrite)
        |game\ engine\ (for|recreation|reimplementation)
        |decomp(ilation)?\ (project|port|of)|sm64\ ?port|rexglue|xenonrecomp|unleashed\ ?recomp
        |ps2recomp|psxrecomp|n64modernruntime|gbarecomp|snesrecomp|nesrecomp|gcrecomp)\b"
);
// Often said about games made native, and about much else.
pattern!(
    LIKELY,
    r"\b(recompil\w*|decompil\w*|decomp|re-?implement\w*|re-?creation|recreat\w*|rebuil[dt]|natively|remake|remaster(ed)?|reverse[- ]engineer\w*|port|ported)\b"
);
// Says that a game is what this is about.
pattern!(
    GAME,
    r"(?x)\b(games?|video\ ?games?|nintendo|n64|snes|nes|gba|gbc|game\ ?boy|game\ ?cube|gcn|wii|3ds
        |nds|ds|playstation|psx|ps1|ps2|ps3|psp|vita|xbox|x360|sega|genesis|mega\ ?drive|dreamcast
        |saturn|arcade|sdl2?|zelda|mario|pokemon|sonic)\b"
);
// In a name, these say that it is something else.
pattern!(
    OTHER_NAME,
    r"(?x)\b(emu|emulator|launcher|frontend|toolkit|toolchain|tools?|recompiler|decompiler
        |disassembler|debugger|framework|sdk|plugins?|template|tracker|randomi[sz]er|editor
        |textures?|mods?|trainer|awesome|bios|firmware|docs?|wiki|website|minecraft|archipelago
        |docker|kernel|installer|converter|extractor|assets?|patcher|translations?|presence|rpc|discord
        |loader|optimizer|booster|unlocker|cheats?|hacks?)\b"
);
// A description speaks of many things, so here only what it says it is.
pattern!(
    OTHER,
    r"(?x)(^(an?\ |the\ )?([\w\-+/]+\ ){0,4}(emulator|launcher|frontend|toolkit|recompiler
            |decompiler|disassembler|debugger|framework|library|plugin|extension|template|tracker
            |randomi[sz]er|editor|mod\ (manager|loader)|trainer|compiler|wrapper|texture\ pack)\b
            (\ (for|written|that|to|of|and|with|in)\b|\W*$)
        |\bminecraft\b|\blanguage\ server\b|\b(recompiler|framework)\ (for|that)\b|^tools?\b|\barchipelago\b|\bpackage\ manager\b)"
);

// Programs about games, that only have words like "native" in common.
pattern!(
    UTILITY,
    r"(?x)\b(utility|configuration\ tool|optimizer|booster|rich\ presence|mod\ loader|dll\ proxy|port\ scanner
        |matchmaking|autorun|unpacker|\(un\)packer|gaming\ (mouse|mice|keyboard)|drive\ sharing|cloud\ gaming
        |memory\ cleaner|discord\ game|turns\ .*\ into\ native|workbench|retroachievements\ (for|account)|shelf\ for)\b"
);
// For another system than a computer.
pattern!(
    ELSEWHERE,
    r"(?x)\b(switch\ homebrew|nintendo\ switch\ (\([^)]*\)\ )?(static[-\ ]recompilation\ )?port|nintendo-switch\ homebrew
        |ports?\ (to|for)\ (the\ )?(nintendo\ )?switch|for\ (the\ )?nintendo\ switch\ \(homebrew|portmaster|arkos
        |miyoo|colecovision|xbox\ 360\ port\ of|for\ macos$)\b"
);

/// What no hint makes a game for this computer. Also asked about what was
/// found with earlier rules.
pub fn is_something_else(repository: &Repository) -> bool {
    let about = repository.about.to_lowercase();
    // The same few words over and over are there to be found, not to be read.
    let said: Vec<&str> = about.split_whitespace().collect();
    let different: std::collections::HashSet<_> = said.iter().collect();
    if said.len() >= 12 && different.len() * 5 < said.len() * 2 {
        return true;
    }
    if repository.manifest.is_some() {
        return false;
    }
    let name = words(repository.short_name()).to_lowercase();
    if OTHER_NAME.is_match(&name) || OTHER.is_match(&about) || UTILITY.is_match(&about) {
        return true;
    }
    let topics = repository.topics.join(" ");
    let homebrew = repository
        .topics
        .iter()
        .any(|t| t == "homebrew" || t == "deko3d")
        && topics.contains("switch");
    let elsewhere = homebrew || ELSEWHERE.is_match(&about.replace(" homebrew port", " port"));
    elsewhere && !builds::named_for_a_pc(&repository.releases)
}

/// Why it counts, or `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// It has a setup file of its own.
    Described,
    Recognised,
}

/// `hinted` is one that was found by words only such projects use, which can
/// be in its long description that Rift does not read.
pub fn classify(repository: &Repository, hinted: bool) -> Option<Kind> {
    if !builds::for_a_pc(&repository.releases) {
        return None;
    }
    if is_something_else(repository) {
        return None;
    }
    if repository.manifest.is_some() {
        return Some(Kind::Described);
    }
    (hinted || speaks_of_a_port(repository)).then_some(Kind::Recognised)
}

/// Judged by its name, description and topics alone, which a search already
/// shows.
pub fn speaks_of_a_port(repository: &Repository) -> bool {
    let name = repository.short_name();
    let own = words(&format!("{name} {}", repository.about)).to_lowercase();
    let topics = repository.topics.join(" ").replace('-', " ");
    let all = format!("{own} {topics}");
    let certain = CERTAIN.is_match(&all) || name.to_lowercase().contains("recomp");
    let likely = LIKELY.is_match(&all) && GAME.is_match(&all);
    certain || likely
}

#[cfg(test)]
mod tests {
    use super::super::github::{File, Release};
    use super::*;

    fn repository(name: &str, about: &str, topics: &[&str]) -> Repository {
        let file = File {
            name: "a-linux-x64.zip".into(),
            size: 1,
            ..Default::default()
        };
        Repository {
            name: format!("someone/{name}"),
            about: about.into(),
            topics: topics.iter().map(|t| t.to_string()).collect(),
            releases: vec![Release {
                files: vec![file],
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn knows_a_game_from_a_tool() {
        for (name, about, topics) in [
            ("StarRecomp", "A static recompilation of Star Game", &[][..]),
            ("star-port", "Native PC port of Star Game (GameCube)", &[]),
            ("star", "Decompilation of a game", &["n64", "decompilation"]),
            ("OpenStar", "Open source reimplementation of the game", &[]),
            ("star2", "Star 2 for Windows. Bring your own disc.", &[]),
        ] {
            let found = classify(&repository(name, about, topics), false);
            assert_eq!(found, Some(Kind::Recognised), "{name}");
        }
        for (name, about) in [
            ("N64Recomp", "Tool: a recompiler for N64 games"),
            ("star-emu", "A game emulator with static recompilation"),
            ("star-tracker", "Item tracker for the star recomp"),
            ("jq", "Command-line JSON processor"),
            ("bash-port", "Port of bash"),
            (
                "star-6",
                "STAR 6 STAR6 STAR VI STAR 6 STAR6 STAR VI native port STAR 6 STAR6 STAR VI STAR 6",
            ),
            ("star-boost", "Native Windows optimizer for games"),
            ("star-discord", "PC port of Star with a status on Discord"),
        ] {
            assert_eq!(
                classify(&repository(name, about, &[]), false),
                None,
                "{name}"
            );
        }
        let mut homebrew = repository("star", "Nintendo Switch port of Star, native", &[]);
        assert!(classify(&homebrew, false).is_some());
        homebrew.releases[0].files[0].name = "star.zip".into();
        assert_eq!(classify(&homebrew, false), None);
        let mut plain = repository("anything", "", &[]);
        plain.manifest = Some("{}".into());
        assert_eq!(classify(&plain, false), Some(Kind::Described));
        plain.releases.clear();
        assert_eq!(classify(&plain, false), None);
    }
}

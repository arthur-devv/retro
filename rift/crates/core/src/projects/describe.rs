//! What a repository says about itself, in a few words to sort and filter by.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::github::Repository;
use super::words;

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
    };
}

/// How the game was made to run on a computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Making {
    Recompilation,
    Decompilation,
    Port,
}

/// How far a project says it is. Nobody at Rift has tried it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Maturity {
    /// It has a full release, numbered 1 or higher.
    Released,
    Beta,
    /// It calls itself an alpha, an experiment or work in progress.
    Early,
    /// Its developer has closed it.
    Archived,
}

pattern!(RECOMPILED, r"re-?comp(il|\b|s\b)|rexglue");
pattern!(DECOMPILED, r"decomp(il|\b)");

/// Its name counts most, then its description, then its topics.
pub fn making(repository: &Repository) -> Making {
    let name = repository.short_name();
    let texts = [
        // Also inside a word, as in `sm64recomp`.
        name.to_lowercase(),
        repository.about.to_lowercase(),
        repository.topics.join(" ").to_lowercase(),
    ];
    for text in texts {
        let decompiled = DECOMPILED.is_match(&text);
        if RECOMPILED.is_match(&text) {
            return Making::Recompilation;
        }
        if decompiled {
            return Making::Decompilation;
        }
    }
    Making::Port
}

pattern!(
    EARLY,
    r"(?x)\b(pre-?alpha|alpha|experiment(al)?|prototype|proof[ -]of[ -]concept|wip|work[ -]in[ -]progress
        |nightly|devel\w*-build|tech(nical)?\ demo|not\ (yet\ )?playable|unplayable)\b"
);
pattern!(
    BETA,
    r"(\b|\d)(beta|rc|pre|preview|dev)([-. ]?\d+)?\b|\b(in|under) (active )?development\b"
);
pattern!(NUMBER, r"\d+");

pub fn maturity(repository: &Repository, version: &str, test: bool) -> Maturity {
    if repository.archived {
        return Maturity::Archived;
    }
    let version = version.to_lowercase();
    let about = repository.about.to_lowercase();
    if EARLY.is_match(&version) || EARLY.is_match(&about) {
        return Maturity::Early;
    }
    let first = NUMBER.find(&version).and_then(|n| n.as_str().parse().ok());
    let full = first.is_some_and(|n: u64| n > 0);
    if test || !full || BETA.is_match(&version) || BETA.is_match(&about) {
        return Maturity::Beta;
    }
    Maturity::Released
}

pattern!(
    OF,
    r"(?i)\b(?:re-?comp\w*|decomp\w*|ports?|version|recreation|re-?implementation|remake|rebuild|rewrite)(?: project)? of (.+)|\bproject for (.+)"
);
pattern!(
    EDITION,
    r"(?i)^.*\b(?:version|release|edition|build|port|decompilation) of "
);
pattern!(
    END,
    r"(?i)[(\[|·;,]|\. |\.$| [-–—] | (?:to|for|on|using|via|with|by|into|through|that|which|made|created|running|runs|built|as|in|from|natively|based|and its) .*$|, .*$"
);
pattern!(
    RUNS,
    r"(?i)^(.+?) (?:running natively|recompiled|statically recompiled|as a native|native pc port|pc port|decompiled)\b"
);
pattern!(
    EXTRA,
    r"(?ix)\b(?:(?:n64|nes|snes|gb|gba|gc|psx|ps2|x360|xbox)?re-?comp\w*|decomp\w*|pc|ports?|native|static|unofficial|project
        |windows|linux|macos|xbox|xbox\ ?360|360|x360|xbla|ps[1-5x]|psp|n64|gc|gcn|gamecube|wii\ ?u?|switch\ ?2?|dreamcast
        |android|rexglue|xbe|launcher)\b"
);

/// A name with nothing around it that is not part of it, or `None`.
fn sound(name: &str) -> Option<String> {
    let name = name.trim().trim_matches(['"', '\'', '“', '”', '*', '`']);
    let name = name.strip_prefix("the original ").unwrap_or(name).trim();
    let starts = name
        .strip_prefix("the ")
        .unwrap_or(name)
        .starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit());
    let general = ["windows", "linux", "pc", "nintendo", "playstation", "xbox"];
    (starts
        && (2..=70).contains(&name.chars().count())
        && !["A ", "An "].iter().any(|a| name.starts_with(a))
        && !EXTRA.replace_all(name, "").trim().is_empty()
        && !general.contains(&name.to_lowercase().as_str()))
    .then(|| name.to_owned())
}

fn cut(text: &str) -> &str {
    &text[..END.find(text).map_or(text.len(), |m| m.start())]
}

/// The game this is of, as its description says it.
pub fn game_of(about: &str) -> Option<String> {
    let spoken = OF.captures(about).and_then(|c| {
        let rest = c.get(1).or(c.get(2))?.as_str();
        let name = cut(rest);
        sound(&EDITION.replace(name, ""))
    });
    spoken.or_else(|| sound(cut(RUNS.captures(about)?.get(1)?.as_str())))
}

/// What is left of a project's own name without words like "recomp".
pub fn bare(title: &str) -> Option<String> {
    let left = EXTRA.replace_all(&words(title), " ").into_owned();
    let left = left.split_whitespace().collect::<Vec<_>>().join(" ");
    sound(left.trim_matches([' ', '-', ':', '(', ')']))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repository(name: &str, about: &str) -> Repository {
        Repository {
            name: format!("someone/{name}"),
            about: about.into(),
            ..Default::default()
        }
    }

    #[test]
    fn says_how_a_game_was_made() {
        for (name, about, wanted) in [
            (
                "StarRecomp",
                "Built on a decompilation",
                Making::Recompilation,
            ),
            (
                "star",
                "Static recompilation of Star",
                Making::Recompilation,
            ),
            ("star-decomp", "PC port of Star", Making::Decompilation),
            ("star", "Native PC port of Star", Making::Port),
        ] {
            assert_eq!(making(&repository(name, about)), wanted, "{name} {about}");
        }
    }

    #[test]
    fn says_how_far_a_project_is() {
        for (version, about, wanted) in [
            ("v1.2.0", "", Maturity::Released),
            ("Goldeneye1.2.4", "", Maturity::Released),
            ("v0.9.1", "", Maturity::Beta),
            ("v1.0.0-rc1", "", Maturity::Beta),
            ("1.0beta2", "", Maturity::Beta),
            ("latest", "", Maturity::Beta),
            ("v2.0.0-alpha.1", "", Maturity::Early),
            ("v1.0", "A highly WIP recompilation", Maturity::Early),
        ] {
            let found = maturity(&repository("a", about), version, false);
            assert_eq!(found, wanted, "{version} {about}");
        }
        let mut closed = repository("a", "");
        closed.archived = true;
        assert_eq!(maturity(&closed, "v1", false), Maturity::Archived);
    }

    #[test]
    fn finds_the_name_of_the_game() {
        for (about, wanted) in [
            (
                "Static recompilation of The Legend of Zelda: Tears of the Kingdom to native Windows",
                Some("The Legend of Zelda: Tears of the Kingdom"),
            ),
            (
                "An unofficial PC port of the Xbox 360 version of Sonic Unleashed created through",
                Some("Sonic Unleashed"),
            ),
            (
                "Native PC port of Star Game (PS4, CUSA00223)",
                Some("Star Game"),
            ),
            (
                "Star Game running natively on Windows, no emulator",
                Some("Star Game"),
            ),
            (
                "Recompilation project for Star Quest: Night of the Moon",
                Some("Star Quest: Night of the Moon"),
            ),
            ("Native PC port (Linux/Windows) of it", None),
            ("A cozy game recompiled to run on Windows", None),
            ("PC port of a hack of something", None),
            ("Zelda", None),
        ] {
            assert_eq!(game_of(about).as_deref(), wanted, "{about}");
        }
        assert_eq!(bare("Fable-2-Recomp").as_deref(), Some("Fable 2"));
        assert_eq!(bare("LostOdysseyRecomp").as_deref(), Some("Lost Odyssey"));
    }
}

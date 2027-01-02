//! Readable titles from the file names of common dump sets.

use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

#[derive(Debug, Default, PartialEq)]
pub struct Clean {
    pub title: String,
    pub sort_title: String,
    pub tags: Vec<String>,
}

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
    };
}
pattern!(TRANSLATION, r"^T[+-]([A-Za-z]{2,3})");
pattern!(NUMBERED, r"^([abfhopt])[0-9]*$");
pattern!(HACK, r"^h[0-9A-Za-z]{0,3}$");
pattern!(
    TRAILING_ARTICLE,
    r"^(.+?), (The|A|An|Le|La|Les|Die|Der|Das|El|Il)((?: - |: ).*)?$"
);
pattern!(LEADING_ARTICLE, r"^(?:The|A|An) (\S)");
pattern!(
    DISC,
    r"(?i)^(?:disc|disk|cd|dvd)\s*([0-9]{1,2}|[a-z])(?:\s*of\s*[0-9]+)?$"
);
pattern!(
    DISC_GROUP,
    r"(?i)\s*[(\[](?:disc|disk|cd|dvd)\s*(?:[0-9]{1,2}|[a-z])(?:\s*of\s*[0-9]+)?[)\]]"
);
// How the file is packed, as in "Comet (USA).nkit.iso".
pattern!(PACKED, r"(?i)\s*\.(?:nkit|xiso|trim|dec|decrypted)$");
pattern!(GROUP, r"\(([^()]*)\)|\[([^\[\]]*)\]");

/// GoodTools marks dumps with short bracketed codes. "[!]", a verified dump,
/// is the normal case and says nothing worth showing.
fn dump_tag(code: &str) -> String {
    if code == "!" {
        return String::new();
    }
    if let Some(found) = TRANSLATION.captures(code) {
        return format!("Translated ({})", &found[1]);
    }
    if let Some(found) = NUMBERED.captures(code) {
        return match &found[1] {
            "a" => "Alternate",
            "b" => "Bad dump",
            "f" => "Fixed",
            "h" => "Hack",
            "o" => "Overdump",
            "p" => "Pirate",
            _ => "Trainer",
        }
        .into();
    }
    if HACK.is_match(code) {
        "Hack".into()
    } else {
        code.into()
    }
}

pub fn simplified(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Only the letters and numbers, without case or accents.
pub fn folded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.nfkd().flat_map(char::to_lowercase) {
        if is_combining_mark(c) || c == '\'' || c == '\u{2019}' {
            continue;
        }
        out.push(if c.is_alphanumeric() { c } else { ' ' });
    }
    simplified(&out)
}

pub fn from_file_name(base: &str) -> Clean {
    let mut name = base.to_owned();
    // Some sets use underscores for every space.
    if !name.contains(' ') {
        name = name.replace('_', " ");
    }

    let mut tags: Vec<String> = Vec::new();
    let mut title = String::new();
    let mut end = 0;
    for found in GROUP.captures_iter(&name) {
        let whole = found.get(0).unwrap();
        title += &name[end..whole.start()];
        end = whole.end();
        let tag = match found.get(2) {
            Some(code) => dump_tag(code.as_str().trim()),
            None => found[1].trim().to_owned(),
        };
        if !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    title += &name[end..];
    title = simplified(&PACKED.replace(&title, ""));
    // A name of nothing but tags is better shown as it was on disk.
    if !title.chars().any(char::is_alphanumeric) {
        return Clean {
            title: base.into(),
            sort_title: base.into(),
            tags: vec![],
        };
    }
    while let Some(shorter) = title.strip_suffix(" -").or_else(|| title.strip_suffix(',')) {
        title = shorter.trim().to_owned();
    }
    if let Some(found) = TRAILING_ARTICLE.captures(&title) {
        title = format!(
            "{} {}{}",
            &found[2],
            &found[1],
            found.get(3).map_or("", |m| m.as_str())
        );
    }
    let sort_title = sort_title(&title);
    Clean {
        title,
        sort_title,
        tags,
    }
}

/// Which disc of a game a tag such as "Disc 2" or "Disc B" says it is.
pub fn disc(tag: &str) -> Option<u32> {
    let number = DISC.captures(tag.trim())?[1].to_lowercase();
    number.parse().ok().or_else(|| {
        let letter = number.chars().next()?;
        Some(letter as u32 - 'a' as u32 + 1)
    })
}

/// The name of a file or folder without which disc it is.
pub fn without_disc(name: &str) -> String {
    DISC_GROUP.replace(name, "").into_owned()
}

pub fn sort_title(title: &str) -> String {
    LEADING_ARTICLE.replace(title, "$1").into_owned()
}

/// The name libretro's thumbnail packs give a title.
pub fn thumbnail_name(base: &str) -> String {
    base.chars()
        .map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c })
        .collect()
}

/// A title reduced to what two sources agree on: no tags, accents,
/// punctuation or case.
pub fn comparable(title: &str) -> String {
    let title = match title.find(['(', '[']) {
        Some(cut) if cut > 0 => &title[..cut],
        _ => title,
    };
    let mut out = String::with_capacity(title.len());
    for c in title.nfkd().flat_map(char::to_lowercase) {
        if unicode_normalization::char::is_combining_mark(c) || c == '\'' || c == '\u{2019}' {
            continue;
        }
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_dump_names() {
        let clean = from_file_name("Legend of Zelda, The - A Link to the Past (USA) (Rev 1) [!]");
        assert_eq!(clean.title, "The Legend of Zelda - A Link to the Past");
        assert_eq!(clean.sort_title, "Legend of Zelda - A Link to the Past");
        assert_eq!(clean.tags, ["USA", "Rev 1"]);
        assert_eq!(
            from_file_name("Super_Mario_World_(U)_[T+Fre1.0][h1C]").tags,
            ["U", "Translated (Fre)", "Hack"]
        );
        assert_eq!(from_file_name("Comet (USA).nkit").title, "Comet");
        assert_eq!(
            from_file_name("Super_Mario_World_(U)").title,
            "Super Mario World"
        );
        assert_eq!(from_file_name("(USA) [!]").title, "(USA) [!]");
        assert_eq!(from_file_name("Game, - (E)").title, "Game");
    }

    #[test]
    fn compares_loosely() {
        assert_eq!(comparable("Pokémon Émeraude (France)"), "pokemon emeraude");
        assert_eq!(comparable("Majora’s Mask"), comparable("Majora's Mask"));
        assert_eq!(
            comparable("Zelda: Link's  Awakening"),
            "zelda links awakening"
        );
    }

    #[test]
    fn names_thumbnails() {
        assert_eq!(thumbnail_name("Q*bert: A/B"), "Q_bert_ A_B");
    }
}

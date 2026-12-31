//! Which game a project is of, to find its cover. Developers write this in
//! many ways, so this only proposes names, likeliest first. A name counts
//! once a catalogue has a game of exactly that name, see `art`.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use super::{Project, describe, words};
use crate::portraits::comparable;
use crate::titles::folded;

/// More would only ask for ever shorter pieces of the same sentence.
const MOST: usize = 6;

macro_rules! pattern {
    ($name:ident, $($text:expr),+) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new(&[$($text),+].concat()).unwrap());
    };
}

const SYSTEMS: &str = r"(?:microsoft |sony |sega |nintendo |original |apple )?(?:pc|windows|win(?:32|64)|linux|mac ?os|macs?|android|ios|iphone|steam ?(?:deck|os|frame)?|browser|desktop|arm64|aarch64|x86|x64|xbox(?: ?360| ?one| ?series| live arcade)?|x360|xbla|playstation ?[1-5]?|ps ?[1-5x]|psp|ps ?vita|vita|nintendo|n64|snes|nes|super nes|super nintendo|nintendo 64|super famicom|famicom|gb[ac]?|game ?boy(?: color| advance)?|boy (?:color|advance)|nds|3ds|ds|gc|gcn|gamecube|wii ?u?|wiiware|switch ?2?|ns2|nsw|dreamcast|saturn|mega drive|genesis|master system|sega ?cd|game gear|arcade|dos|ms-dos|amiga|atari|neo ?geo|turbografx(?:-16)?|psx|cd-?i|c64|commodore 64|r36s|apple silicon)";
const MADE: &str = r"(?:static(?:ally)?|re-?comp\w*|decomp\w*|native(?:ly)?|unofficial|fan(?:-made)?|port(?:s|ed)?|reimplement\w*|rebuilt|rewritten|reverse|running|runs|playable|compiled|powered|launcher|setup)";

// Where the name of a game begins.
pattern!(
    OF,
    r"(?i)\b(?:re-?comp\w*|decomp\w*|ports?|versions?|recreation|re-?implementation|remake|remaster|rebuild|rewrite|edition|release|conversion|build|copy|dump|fork|project|mods?|patch\w*|translation|tool\w*|launcher|installer|support|playthrough|engine|runtime|disassembly|preview|study|recreations?|fix\w*)(?: projects?)?(?: \([^)]*\))? (?:of|for|to play) |\b(?:porting|recompiling|decompiling|rewriting) |\b(?:ports?|recompila\w*|recomp|vers[aãi]\w*)(?: [^ .,()]+){0,4}? (?:de|do|del|di|da) (?:jeu |juego |jogo |game )?"
);
pattern!(
    KIND,
    r"(?i)\b(?:the|an?|of|for) (?:[\w']+ ){0,3}(?:game|title|classic|shooter|platformer|rpg) "
);
pattern!(QUOTED, "[\"“]([^\"“”]{3,70})[\"”]");
pattern!(COPY, r"(?i)\byour (?:own |legal |us |usa |pal )*(.{3,120})");
// What stands before it without being part of it.
pattern!(
    BEFORE,
    r"(?i)^(?:(?:the|an?|your|my|its?|his|her)\s+)?(?:(?:",
    SYSTEMS,
    r"|own|your|extracted|unmodified|(?:disc|disk|cd)(?: image)?|folder|(?:19|20)\d\d|legal(?:ly)?|dumped|classic|heavily|in progress|open-source|source-only|unreleased|decompiled|amateur|optimized|mit|unofficial|official|experimental|fan-?made|full|complete|original|classic|retail|decrypted|native|run|play|overclocked|installs?|game|games|title|dump|copy|version|edition|release|port|konami's|capcom's|apogee's|sega's|nintendo's|ea's|ubisoft's|rockstar's|bungie's|rare's|namco's|treasure's|disney[^\w\s]?\s?pixar(?:'s)?)(?:\s+(?:of|for))?\s+)+"
);
// Where it certainly ends.
pattern!(
    END,
    r"(?i)\s*[(\[{|·;•→]|:? (?:CUSA|SLUS|SLES|SCUS|SCES|SLPS|BCES|BLES|BLUS|BCUS|PCSE|PPSA|NPUB)[-_]?\d|\s+(?:disc|disk|cd|folder|dump|iso|rom|package|apk)\s*:|\s+(?:—|//)+\s|\s[-–/]\s+(?-i:[a-z])|(?::|\s[-–])\s+(?:an?\s+(?:[\w-]+\s+){0,3}(?:mod|patch|launcher|tool|engine|clone|roguelike|game|program|build|version|",
    SYSTEMS,
    r"|",
    MADE,
    r")|",
    MADE,
    r"|",
    SYSTEMS,
    r")\b|:\s+(?-i:(?:source|the|its|your|play|now|native|with|in|bring|this|from)\b)|\s+by\s+(?-i:[A-Z])|,\s+(?-i:[a-z0-9(])|[a-z0-9][.!?]+(?:\s|$)|\.$|\s+(?:is|are|was|has|that|which|using|via|through|featuring|made|created|built|brought|para|pour|por|sans|sem|sin|without|so|based|achieved|done|starring lara|",
    MADE,
    r"|recomp\w*)\b|\s(?:to|for|on|into|onto|as|in|with|from|by|de)\s+(?:(?:an?|your|its|this|the ",
    SYSTEMS,
    r")\b|c\b|c\+\+|modern|full|real|widescreen|online|",
    MADE,
    r"|",
    SYSTEMS,
    r"|\w*recomp)\b|\s+",
    SYSTEMS,
    r"\s+(?:game|version|edition|title|disc|rom|iso|dump|build|usa?|eur\w*|jap\w*|pal|ntsc|",
    MADE,
    r")\b|\s+v?\d+\.\d+(?:\.\d+)*\b"
);
// Where it may end.
pattern!(
    PERHAPS,
    r"(?i)\s+(?:to|for|on|into|as|in|with|from|by|and|&|\+|or|/)\s+|/|,\s"
);
pattern!(
    MARK,
    r"(?ix)(?:x360|xbox|xbla|n64|snes|nes|gba|gbc|psx|ps[1-5]|xex|xbe|nx)?re-?comp(?:il\w*|s)?|(?:un|re-?)?decomp(?:il\w*)?|(?:native)?ports?|static"
);
pattern!(
    NOISE,
    r"(?i)\b(?:",
    SYSTEMS,
    r"|re|port(?:s|ed|able)?|native|unofficial|project|launcher|releases?|public|source|online|enhanced|plus|builds?|setup|modern|remastered|reborn|mod|fork|test|beta|alpha|main|master|repo|update[rs]?|installer|collection|fix|ntsc|pal|usa?|jp|eu)\b"
);
pattern!(
    NOT_A_GAME,
    r"(?i)\b(?:recompiler|toolkit|toolchain|sdk|library|libraries|framework|compress\w*|docker|container|kubernetes|javascript|typescript|jpe?g|pdf|website|plugin|decompiler|bytecode|homebrew app)\b"
);
pattern!(YEAR, r"\b(19[7-9]\d|20[0-3]\d)\b");
pattern!(NAMED, r"(?i)\b([a-z0-9+]*re?comp(?:iled)?)\b");

/// What developers shorten, as whole words. Only what means one game or
/// series in this company: "MM" or "PD" alone could be anything.
const SHORT: &[(&str, &str)] = &[
    ("las", "The Legend of Zelda: Link's Awakening"),
    ("links awakening", "The Legend of Zelda: Link's Awakening"),
    ("ladx", "The Legend of Zelda: Link's Awakening DX"),
    ("oot", "The Legend of Zelda: Ocarina of Time"),
    ("oot 3 d", "The Legend of Zelda: Ocarina of Time 3D"),
    ("ocarina of time", "The Legend of Zelda: Ocarina of Time"),
    ("majoras mask", "The Legend of Zelda: Majora's Mask"),
    ("alttp", "The Legend of Zelda: A Link to the Past"),
    ("albw", "The Legend of Zelda: A Link Between Worlds"),
    ("botw", "The Legend of Zelda: Breath of the Wild"),
    ("totk", "The Legend of Zelda: Tears of the Kingdom"),
    ("sf 64", "Star Fox 64"),
    ("sm 64", "Super Mario 64"),
    ("sm 64 ds", "Super Mario 64 DS"),
    ("nsmbw", "New Super Mario Bros. Wii"),
    ("new super mario bros ds", "New Super Mario Bros."),
    ("nsmb", "New Super Mario Bros."),
    ("mk 64", "Mario Kart 64"),
    ("mkw", "Mario Kart Wii"),
    ("mk 8", "Mario Kart 8"),
    ("mk 8 deluxe", "Mario Kart 8 Deluxe"),
    ("mkdd", "Mario Kart: Double Dash!!"),
    ("smo", "Super Mario Odyssey"),
    ("smw", "Super Mario World"),
    ("mvdk", "Mario vs. Donkey Kong"),
    ("dkr", "Diddy Kong Racing"),
    ("dkc", "Donkey Kong Country"),
    ("dkc 2", "Donkey Kong Country 2: Diddy's Kong Quest"),
    (
        "dkc 3",
        "Donkey Kong Country 3: Dixie Kong's Double Trouble!",
    ),
    ("ssbb", "Super Smash Bros. Brawl"),
    ("ssbm", "Super Smash Bros. Melee"),
    ("acnh", "Animal Crossing: New Horizons"),
    ("acnl", "Animal Crossing: New Leaf"),
    ("fe 3 h", "Fire Emblem: Three Houses"),
    ("gen 1 recomp", "Pokémon Red"),
    ("gen 1", "Pokémon Red"),
    ("gen 2", "Pokémon Gold"),
    ("pokecrystal", "Pokémon Crystal"),
    ("pokeemerald", "Pokémon Emerald"),
    ("pokefirered", "Pokémon FireRed"),
    ("pokered", "Pokémon Red"),
    ("gta sa", "Grand Theft Auto: San Andreas"),
    ("gta san andreas", "Grand Theft Auto: San Andreas"),
    ("gta vc", "Grand Theft Auto: Vice City"),
    ("gta lcs", "Grand Theft Auto: Liberty City Stories"),
    ("lcs", "Grand Theft Auto: Liberty City Stories"),
    ("ge", "GoldenEye 007"),
    ("goldeneye", "GoldenEye 007"),
    ("golden eye", "GoldenEye 007"),
    ("bm hero", "Bomberman Hero"),
    ("doax 2", "Dead or Alive Xtreme 2"),
    ("bt 2", "Dragon Ball Z: Budokai Tenkaichi 2"),
    ("bt 3", "Dragon Ball Z: Budokai Tenkaichi 3"),
    ("dk 64", "Donkey Kong 64"),
    ("btvs", "Buffy the Vampire Slayer"),
    ("msr", "Metropolis Street Racer"),
    ("sonic hedgehog cd", "Sonic CD"),
    ("sonic the hedgehog cd", "Sonic CD"),
    ("iss deluxe", "International Superstar Soccer Deluxe"),
    ("ratchet clank 2", "Ratchet & Clank: Going Commando"),
    ("ratchet clank 3", "Ratchet & Clank: Up Your Arsenal"),
    ("sonic 2", "Sonic the Hedgehog 2"),
    ("sonic 3", "Sonic the Hedgehog 3"),
    ("sonic 3 knuckles", "Sonic the Hedgehog 3 & Knuckles"),
    ("superman 64", "Superman: The New Adventures"),
    ("rage wars", "Turok: Rage Wars"),
    ("svr 06", "WWE SmackDown! vs. Raw 2006"),
    ("svr 07", "WWE SmackDown vs. Raw 2007"),
    ("svr 08", "WWE SmackDown vs. Raw 2008"),
    ("svr 2007", "WWE SmackDown vs. Raw 2007"),
    ("svr 2006", "WWE SmackDown! vs. Raw 2006"),
    ("svr 2011", "WWE SmackDown vs. Raw 2011"),
    ("freedom unite", "Monster Hunter Freedom Unite"),
    ("cvlod", "Castlevania: Legacy of Darkness"),
    ("cv 64", "Castlevania"),
    ("sdoj", "DoDonPachi SaiDaiOuJou"),
    ("xml 1", "X-Men Legends"),
    ("xml 2", "X-Men Legends II: Rise of Apocalypse"),
    ("galaxy", "Super Mario Galaxy"),
    ("galaxy 2", "Super Mario Galaxy 2"),
    ("prime", "Metroid Prime"),
    ("bm 64", "Bomberman 64"),
    ("oot 3d", "The Legend of Zelda: Ocarina of Time 3D"),
    ("mhgu", "Monster Hunter Generations Ultimate"),
    ("mh 3 u", "Monster Hunter 3 Ultimate"),
    ("gta vcs", "Grand Theft Auto: Vice City Stories"),
    ("rdr", "Red Dead Redemption"),
    ("rdr 2", "Red Dead Redemption 2"),
    ("mgr", "Metal Gear Rising: Revengeance"),
    ("mgs", "Metal Gear Solid"),
    ("mgs 2", "Metal Gear Solid 2: Sons of Liberty"),
    ("mgs 3", "Metal Gear Solid 3: Snake Eater"),
    ("mgs 4", "Metal Gear Solid 4: Guns of the Patriots"),
    ("mgspw", "Metal Gear Solid: Peace Walker"),
    ("def jam ffny", "Def Jam: Fight for NY"),
    ("la recomp", "Midnight Club: Los Angeles"),
    ("mcla", "Midnight Club: Los Angeles"),
    ("sotc", "Shadow of the Colossus"),
    ("tloz", "The Legend of Zelda"),
    ("sotn", "Castlevania: Symphony of the Night"),
    ("shsm", "Silent Hill: Shattered Memories"),
    ("sssv", "Space Station Silicon Valley"),
    ("nfsmw", "Need for Speed: Most Wanted"),
    ("nfsu", "Need for Speed: Underground"),
    ("nfsu 2", "Need for Speed: Underground 2"),
    ("nfshp 2", "Need for Speed: Hot Pursuit 2"),
    ("recv", "Resident Evil Code: Veronica"),
    ("recvx", "Resident Evil Code: Veronica X"),
];
/// The first words of a longer name.
const SERIES: &[(&str, &str)] = &[
    ("gta", "Grand Theft Auto"),
    ("cod", "Call of Duty"),
    ("co d", "Call of Duty"),
    ("nfs", "Need for Speed"),
    ("moh", "Medal of Honor"),
    ("mgs", "Metal Gear Solid"),
    ("gow", "God of War"),
    ("dbz", "Dragon Ball Z"),
    ("ff", "Final Fantasy"),
    ("dq", "Dragon Quest"),
    ("dmc", "Devil May Cry"),
    ("kh", "Kingdom Hearts"),
    ("mua", "Marvel: Ultimate Alliance"),
    ("tmnt", "Teenage Mutant Ninja Turtles"),
    ("smt", "Shin Megami Tensei"),
    ("sh", "Silent Hill"),
    ("re", "Resident Evil"),
    ("gt", "Gran Turismo"),
    ("ac", "Armored Core"),
    ("mk", "Mortal Kombat"),
    ("doa", "Dead or Alive"),
    ("zelda", "The Legend of Zelda"),
    ("legend of zelda", "The Legend of Zelda"),
    ("lotr", "The Lord of the Rings"),
    ("kof", "The King of Fighters"),
    ("c c", "Command & Conquer"),
    ("fnaf", "Five Nights at Freddy's"),
];

/// A name to look for, and what its answer is kept under. Projects that say
/// the same share it.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub title: String,
    pub key: String,
    pub years: Years,
}

/// What a project's words say about when its game came out.
pub type Years = Option<(i32, i32)>;

const ERAS: &[(&str, (i32, i32))] = &[
    (r"arcade", (1975, 2004)),
    (r"nes|famicom", (1983, 1996)),
    (r"snes|super nes|super nintendo|super famicom", (1990, 2000)),
    (r"n64|nintendo 64", (1996, 2002)),
    (r"gb|game ?boy", (1989, 2001)),
    (r"gbc|game ?boy color", (1998, 2003)),
    (r"gba|game ?boy advance", (2001, 2008)),
    (r"nds|ds|nintendo ds", (2004, 2014)),
    (r"3ds|nintendo 3ds", (2011, 2020)),
    (r"gc|gcn|gamecube", (2001, 2007)),
    (r"wii|wiiware", (2006, 2015)),
    (r"wii ?u", (2012, 2018)),
    (r"switch|nintendo switch|nsw", (2017, 2040)),
    (r"ps1|psx|playstation(?: 1)?", (1994, 2004)),
    (r"ps2|playstation 2", (2000, 2013)),
    (r"ps3|playstation 3", (2004, 2015)),
    (r"ps4|playstation 4", (2013, 2040)),
    (r"psp", (2004, 2015)),
    (r"ps ?vita", (2011, 2022)),
    (r"xbox|original xbox|og xbox", (2001, 2008)),
    (r"xbox ?360|x360|xbla", (2005, 2017)),
    (r"genesis|mega drive|megadrive|sega genesis", (1988, 1999)),
    (r"saturn|sega saturn", (1994, 2001)),
    (r"dreamcast|sega dreamcast", (1998, 2004)),
];

pub fn years(project: &Project) -> Years {
    static ERA: LazyLock<Vec<(Regex, (i32, i32))>> = LazyLock::new(|| {
        let whole = |t| Regex::new(&format!(r"(?i)^(?:{t})$")).unwrap();
        ERAS.iter().map(|(t, y)| (whole(t), *y)).collect()
    });
    pattern!(PLACE, r"(?i)\(([^()]*)\)|\b(", SYSTEMS, r")\b");
    // What it was made for, not what it was made from.
    pattern!(
        TARGET,
        r"(?i)\b(?:for|to|on|onto)(?: (?:the|an?|original|new|your|any))*\s*$"
    );
    // Each of these translates the games of one console.
    pattern!(
        WITH,
        r"(?i)(psx|ps1|ps2|ps3|snes|nes|gba|gb|n64|xbox|xbe|xex)[ -]?re?comp|(rexglue)"
    );
    let about = &project.repository.about;
    let era = |text: &str| {
        let (text, close) = (text.trim(), text.replace(' ', ""));
        let fits = |r: &Regex| r.is_match(text) || r.is_match(&close);
        ERA.iter().find(|(r, _)| fits(r)).map(|(_, y)| *y)
    };
    for found in PLACE.captures_iter(about) {
        if let Some(inside) = found.get(1) {
            if let Some(year) = YEAR.find(inside.as_str()) {
                let year: i32 = year.as_str().parse().unwrap_or(0);
                return Some((year - 2, year + 2));
            }
            if let Some(years) = inside.as_str().split([',', '/']).find_map(era) {
                return Some(years);
            }
        } else if let Some(system) = found.get(2)
            && !TARGET.is_match(&about[..system.start()])
            && let Some(years) = era(system.as_str())
        {
            return Some(years);
        }
    }
    let name = words(&project.repository.name);
    let named = PLACE
        .captures_iter(&name)
        .filter_map(|c| era(c.get(2)?.as_str()));
    let made = format!("{about} {}", project.repository.name);
    let made = WITH.captures(&made).and_then(|c| match c.get(1) {
        Some(m) => match m.as_str().to_lowercase().as_str() {
            "xbe" => era("xbox"),
            "xex" => era("xbox 360"),
            other => era(other),
        },
        None => era("xbox 360"),
    });
    named.last().or(made)
}

/// Written the way two catalogues agree on: no spaces, "II" as 2. "V" and
/// "X" stay, because Mega Man X is not Mega Man 10.
pub fn alike(title: &str) -> String {
    let text = comparable(title);
    let text = ["disneys ", "disney pixar ", "disney ", "marvels "]
        .iter()
        .find_map(|p| text.strip_prefix(p).filter(|r| r.contains(' ')))
        .unwrap_or(&text);
    text.split(' ')
        .map(|w| match w {
            "ii" => "2",
            "iii" => "3",
            "iv" => "4",
            "vi" => "6",
            "vii" => "7",
            "viii" => "8",
            "ix" => "9",
            "xi" => "11",
            "xii" => "12",
            "xiii" => "13",
            "and" | "vs" | "versus" => "",
            other => other,
        })
        .collect()
}

fn general(name: &str) -> bool {
    pattern!(
        ONLY,
        r"(?i)^(?:work in progress|",
        SYSTEMS,
        r"|",
        MADE,
        r"|64|open|beta|extended|definitive|special|ultimate|deluxe|dashboard|flight|atari st|disney(?:['’]s)?|pixar|studio|visit|suyu|yuzu|ryujinx|xenia|rpcs3|emulators?|games?|fighting|fighter|racing|racer|puzzle|rpgs?|shooters?|platformers?|action|adventure|horror|open[- ]world|indie|retro|the|an?|own|rom|iso|this|that|it|use|personal|classic|video|mods?|unknown|free|full|new|of|for|and|with|to|on|your|my|copy|source|code|project|version|editions?|hd|online|tools?|engine|disc|disk|image|file|files|folder|cartridge|dump|usa?|pal|recompiled|popular|personal|hobbyist|simple|cancell?ed|moved|deprecated|archived|experimental|work|updated?|simplified|arabic|spanish|chinese|french|german|translation|patch|cross-platform|source-only|standalone|template|based|easy|pcs|today's|other|handhelds?|homebrew|matching|unmodified|extracted|from|each|every|platforms?|six|into|turns?|sony|capcom|or|all|these|some|playstation|consoles?|not|included|are|is|needed|programs?|titles?|runtime|launcher|various|issues|steam ?os)(?:[ :,/]|$)+"
    );
    let mut left = name.trim();
    while let Some(found) = ONLY.find(left) {
        if found.end() == 0 {
            break;
        }
        left = left[found.end()..].trim_start();
    }
    left.is_empty()
}

fn tidy(name: &str) -> Option<String> {
    let name = name.trim();
    // Catalogues leave these out, and so do searches.
    let name = ["A ", "a ", "An ", "an ", "the "]
        .iter()
        .find_map(|a| name.strip_prefix(a))
        .unwrap_or(name);
    if ["and ", "or ", "& "].iter().any(|w| name.starts_with(w)) {
        return None;
    }
    let name = name
        .strip_suffix("'s")
        .or(name.strip_suffix("’s"))
        .unwrap_or(name);
    let name = name.trim_matches(|c: char| {
        c.is_whitespace()
            || "\"'“”*`.,:;-–—/!?&+".contains(c)
            || (!c.is_ascii() && !c.is_alphanumeric())
    });
    let count = name.split_whitespace().count();
    let lower = !name.chars().any(|c| c.is_uppercase() || c.is_ascii_digit());
    let fits = (2..=80).contains(&name.chars().count()) && count <= 12;
    // A sentence, not a name.
    let small = |w: &&str| {
        w.starts_with(char::is_lowercase)
            && !["of", "the", "and", "to", "in", "a", "for", "by", "no", "vs"].contains(w)
    };
    let prose = !lower && count > 3 && name.split_whitespace().filter(small).count() * 2 >= count;
    let made = name.to_lowercase().contains("recomp") || name.contains("://");
    (fits && !(lower && count < 2) && !prose && !made && !general(name)).then(|| {
        pattern!(THREE_D, r"\b3 D\b");
        THREE_D.replace(name, "3D").into_owned()
    })
}

/// Names a text may start with, the longest first.
fn starts(text: &str) -> Vec<String> {
    // "SMW: Super Mario Bros. Wonder" says it twice.
    pattern!(INITIALS, r"^[A-Z][A-Z0-9]{1,7}: ");
    let text = &text[INITIALS.find(text).map_or(0, |m| m.end())..];
    // "Run and Gun" is a game, "Run Star Quest" is not, so both are tried.
    let bare = &text[BEFORE.find(text).map_or(0, |m| m.end())..];
    let mut names = cuts(text, false);
    if bare.len() == text.len() {
        return cuts(text, true);
    } else {
        let gone = text[..text.len() - bare.len()].trim().to_lowercase();
        let article = ["the", "a", "an", "your", "my"].contains(&gone.as_str());
        if article {
            names.clear();
        }
        names.retain(|n| n.split(' ').count() <= 4);
        names.extend(cuts(bare, true));
    }
    names
}

fn cuts(rest: &str, shorter: bool) -> Vec<String> {
    let brief = |m: &regex::Match| {
        let sofar = rest[..m.end()].trim_end().to_lowercase();
        let short = [
            "bros.", "bros", " dr.", " mrs.", " no.", " vol.", " feat.", " vs.", " st.", " jr.",
            " mr.",
        ];
        // "S.T.U.N. Runner"
        let last = sofar.rsplit(' ').next().unwrap_or_default();
        short.iter().any(|b| sofar.ends_with(b))
            || (last.ends_with('.') && last.trim_end_matches('.').contains('.'))
    };
    let end = END.find_iter(rest).find(|m| !brief(m));
    let end = end.map_or(rest.len(), |m| {
        // The end mark can take the last letters of the name with it.
        let kept = m.as_str().find(|c: char| ".!?".contains(c));
        let word = m.as_str().starts_with(|c: char| c.is_alphanumeric());
        m.start() + if word { kept.unwrap_or(0) } else { 0 }
    });
    let whole = &rest[..end];
    let mut names: Vec<_> = tidy(whole).into_iter().collect();
    let places: Vec<_> = PERHAPS.find_iter(whole).filter(|_| shorter).collect();
    for cut in places.iter().rev() {
        let part = &whole[..cut.start()];
        if part.split_whitespace().count() >= 2 {
            names.extend(tidy(part));
        }
    }
    names
}

/// The full name of something shortened.
fn spelled(name: &str) -> Option<String> {
    let text = folded(&words(name));
    if let Some((_, whole)) = SHORT.iter().find(|(short, _)| *short == text) {
        return Some((*whole).into());
    }
    SERIES.iter().find_map(|(short, whole)| {
        let rest = text.strip_prefix(short)?.strip_prefix(' ')?;
        // Two letters mean a series only before a number.
        let certain = short.len() > 2 || rest.starts_with(|c: char| c.is_ascii_digit());
        let full = format!("{whole} {rest}");
        (certain && folded(&full) != text).then_some(full)
    })
}

/// A project's own name without how it was made.
fn stem(name: &str) -> String {
    let name = MARK.replace_all(name, " ");
    let name = words(&name);
    let left = NOISE.replace_all(&name, " ").into_owned();
    crate::titles::simplified(&left)
}

fn key(name: &str) -> String {
    folded(&words(name)).replace(' ', "")
}

/// What the words around it say, without looking at other projects.
fn told(project: &Project) -> Vec<String> {
    let about = project.repository.about.as_str();
    let mut names = Vec::new();
    for found in OF.find_iter(about) {
        names.extend(starts(&about[found.end()..]));
    }
    for found in KIND.find_iter(about) {
        names.extend(
            starts(&about[found.end()..])
                .into_iter()
                .filter(|n| n.chars().any(char::is_uppercase)),
        );
    }
    // "Star Quest (N64) running natively", but not "Codename: a port of it".
    let first = starts(about);
    let after = first.first().and_then(|n| {
        about
            .find(n.as_str())
            .map(|at| about[at + n.len()..].trim_start())
    });
    // Said of a game. After a colon or a dash it may be of the project.
    pattern!(
        PLAIN,
        r"(?i)^[)!.]*\s*(?:[(\[]|for |on |as an? |(?:[-—–] )?(?:",
        SYSTEMS,
        "|",
        MADE,
        r")\b)"
    );
    let plain = after.is_some_and(|a| PLAIN.is_match(a));
    // Setup files are copied from one project to the next, descriptions not.
    let single = names.is_empty();
    let fits = |n: &String| n.contains(' ') || (plain && single);
    let mut bold: Vec<_> = first.into_iter().filter(fits).collect();
    if plain {
        names.append(&mut bold);
    }
    if let Some(manifest) = &project.manifest {
        names.extend(manifest.games.iter().map(|g| g.name.clone()).take(1));
        names.extend(manifest.inputs.iter().take(1).flat_map(|i| {
            COPY.captures(&i.label)
                .map(|c| starts(&c[1]))
                .unwrap_or_default()
                .into_iter()
                .filter(|n| n.chars().any(char::is_uppercase))
                .collect::<Vec<_>>()
        }));
    }
    if !names.is_empty() {
        names.extend(QUOTED.captures_iter(about).filter_map(|c| tidy(&c[1])));
    }
    if names.is_empty() {
        names = bold;
    }
    names
}

/// The names to look for, likeliest first, from all that is known.
pub fn settle(projects: &mut [Project]) {
    let first = each(projects, told);
    // The same short name means the same game in forks, mods and mirrors.
    let mut votes = HashMap::<String, HashMap<String, (u32, &String)>>::new();
    for (project, names) in projects.iter().zip(&first) {
        let Some(name) = names.first() else { continue };
        let stem = key(&stem(project.repository.short_name()));
        if stem.len() < 2 || is_tool(project) {
            continue;
        }
        let said = votes.entry(stem).or_default();
        said.entry(alike(name)).or_insert((0, name)).0 += 1 + project.repository.stars;
    }
    let most = |said: HashMap<String, (u32, &String)>| {
        let best = said.into_iter().max_by_key(|(n, (v, _))| (*v, n.clone()));
        best.map(|(_, (_, name))| name.clone())
    };
    let known = votes.into_iter();
    let mut known: HashMap<String, String> = known
        .filter_map(|(stem, said)| Some((stem, most(said)?)))
        .collect();
    for port in crate::ports::ports() {
        let name = key(&stem(&port.name));
        known.extend(port.titles.first().map(|title| (name, title.to_string())));
    }
    let told: Vec<_> = projects.iter().zip(&first).collect();
    let all = each(&told, |(project, told)| {
        let years = years(project);
        let span = years.map_or(String::new(), |(from, to)| format!("{from}-{to}"));
        let names = names(project, told, &known).into_iter();
        let names = names.map(|title| Name {
            key: format!("{} {span}", alike(&title)),
            title,
            years,
        });
        names.collect()
    });
    for (project, names) in projects.iter_mut().zip(all) {
        project.cover_names = names;
    }
}

/// Thousands of descriptions, on all cores.
fn each<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let size = all.len().div_ceil(cores).max(64);
    let work = &work;
    std::thread::scope(|scope| {
        let parts: Vec<_> = all
            .chunks(size)
            .map(|part| scope.spawn(move || part.iter().map(work).collect::<Vec<_>>()))
            .collect();
        let parts = parts.into_iter();
        parts
            .flat_map(|p| p.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    })
}

fn is_tool(project: &Project) -> bool {
    pattern!(
        MADE_WITH,
        r"(?i)\b(?:made|built|powered|created) (?:with|on|by|using)\b"
    );
    let about = &project.repository.about;
    NOT_A_GAME.is_match(&words(project.repository.short_name()))
        || (NOT_A_GAME.is_match(about) && !MADE_WITH.is_match(about))
}

fn names(project: &Project, told: &[String], known: &HashMap<String, String>) -> Vec<String> {
    let repository = &project.repository;
    let about = repository.about.as_str();
    let short = repository.short_name();
    let mut names: Vec<String> = Vec::new();
    // A guide of Rift's own knows best.
    let port = crate::ports::ports()
        .iter()
        .find(|p| p.is_at(&repository.name));
    names.extend(port.and_then(|p| p.titles.first().cloned()));
    // A mod names the project it is for in its own name.
    names.extend(
        short
            .split(['-', '_', '.'])
            .chain(NAMED.find_iter(about).map(|m| m.as_str()))
            .filter(|w| MARK.is_match(w))
            .find_map(|w| {
                let text = folded(&words(w));
                SHORT
                    .iter()
                    .find(|(s, _)| *s == text)
                    .map(|(_, whole)| (*whole).into())
            }),
    );
    // "BattleShip" by the project of that name may be called anything.
    let codename = |name: &str| {
        !name.contains(' ')
            && !MARK.is_match(short)
            && key(name) == key(short)
            && !about
                .to_lowercase()
                .contains(&format!(" of {}", name.to_lowercase()))
    };
    for name in told.iter().filter(|n| !codename(n)) {
        // Called by the name of another project here: "Starship co-op".
        let (key, own) = (key(name), alike(name));
        let other = known.get(&key).filter(|k| {
            let game = alike(k);
            let same = game.chars().zip(own.chars()).take_while(|(a, b)| a == b);
            // "Star Quest 2" is not the codename of "Star Quest".
            (!name.contains(' ') || same.count() < 4) && !game.contains(&own)
        });
        names.push(other.unwrap_or(name).clone());
    }

    let stem = stem(short);
    let own = key(&stem);
    let marked = MARK.is_match(short);
    let tool = is_tool(project);
    let said = own.len() >= 3 && key(about).contains(&own);
    let title: Vec<_> = stem
        .split(' ')
        .map(|w| {
            let mut letters = w.chars();
            let first = letters.next().map(|c| c.to_uppercase().to_string());
            first.unwrap_or_default() + letters.as_str()
        })
        .collect();
    let title = title.join(" ");
    let bare = tidy(&title).or_else(|| describe::bare(&title));
    let whole = spelled(&stem);
    // A name no description backs may be made up: "Starship" is Star Fox 64.
    // Beside one it has to be nearly all of it: "Secret" is not a game.
    let full = told.first().map(|t| self::key(t)).unwrap_or_default();
    let close = |name: &str| {
        let part = self::key(name);
        name.contains(' ') && said && (!full.contains(&part) || part.len() * 10 >= full.len() * 7)
    };
    if told.is_empty() {
        names.extend(known.get(&own).cloned());
        names.extend(whole.clone());
    }
    let alone = told.is_empty() && marked;
    if !tool && (alone || bare.as_deref().is_some_and(close)) {
        names.extend(bare.filter(|b| b.chars().count() > 3));
    }
    // The description may have said nothing useful.
    if marked && SHORT.iter().any(|(s, _)| *s == folded(&stem)) {
        names.extend(whole);
    }
    // A mod, or a tool for another project here.
    if names.len() < 2 {
        let mentioned = NAMED.captures_iter(about).map(|c| c[1].to_owned());
        let parts = short.split(['-', '_']).map(str::to_owned);
        // Its own name may be that of another project, with another game.
        let text = alike(about);
        let agrees = |k: &&String| text.contains(&alike(k));
        for word in mentioned.chain(parts) {
            let stem = self::stem(&word);
            let found = spelled(&stem).or_else(|| {
                (MARK.is_match(&word) && key(&stem).len() > 2 && !general(&stem))
                    .then(|| known.get(&key(&stem)))
                    .flatten()
                    .filter(|k| told.is_empty() || key(&stem) != own || agrees(k))
                    .cloned()
            });
            names.extend(found);
        }
    }
    // A remake nobody has art for is still that game.
    pattern!(
        EDITION,
        r"(?i)(?:\s+(?:remakes?|1|series|trilogy|games?|goty(?: edition)?|dump|folder|disc image|cd image|usa?|pal|cartridge|collection|remaster(?:ed)?|hd(?: remaster(?:ed)?)?|(?:nintendo )?switch 2.*|(?:cd |disc |disk )?image|disc|demo|prototype|rom|iso|package|minigame|base|(?:for )?(?:pc|windows|linux|psx|n64|ps ?[1-5]|(?:original )?xbox(?: ?360)?|xbla)(?:/xbla)?|[-–] (?:[\w']+ ){1,3}edition))+$"
    );
    let plain = |n: &String| {
        let cut = EDITION.find(n).map(|m| n[..m.start()].to_owned());
        cut.filter(|c| c.contains(' ') || c.len() > 4)
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for name in names {
        let plain = plain(&name);
        let all = [
            spelled(&name),
            Some(name),
            plain.as_deref().and_then(spelled),
            plain,
        ];
        // "Codename: Star Quest" by the project of that name.
        let own = |n: &String| {
            let (code, game) = n.split_once(": ")?;
            let code_name = key(code) == own || code.starts_with("Project ");
            code_name.then(|| tidy(game)).flatten()
        };
        let game = all.iter().flatten().find_map(own);
        for name in all.into_iter().flatten().chain(game) {
            let like = alike(&name);
            if like.len() >= 2 && seen.insert(like) {
                out.push(name);
            }
        }
    }
    // Never the series when the whole title is there.
    let longer: Vec<_> = out.iter().map(|n: &String| n.to_lowercase()).collect();
    out.retain(|n| {
        let start = n.to_lowercase();
        let rest = longer.iter().filter_map(|l| l.strip_prefix(&start));
        !rest
            .into_iter()
            .any(|r| [":", " -", " –"].iter().any(|d| r.starts_with(d)))
    });
    out.truncate(MOST);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::github::Repository;

    fn project(name: &str, about: &str) -> Project {
        Project::new(Repository {
            name: format!("someone/{name}"),
            about: about.into(),
            ..Default::default()
        })
    }

    fn named(name: &str, about: &str) -> Vec<String> {
        let mut projects = [project(name, about)];
        settle(&mut projects);
        let [project] = projects;
        project.cover_names.into_iter().map(|n| n.title).collect()
    }

    #[test]
    fn the_game_is_proposed_first() {
        for (name, about, game) in [
            (
                "x",
                "A native PC port of Astral Chain for Windows and Linux",
                "Astral Chain",
            ),
            (
                "x",
                "Static recompilation of Kid Icarus: Uprising (3DS)",
                "Kid Icarus: Uprising",
            ),
            (
                "x",
                "Unofficial native PC port of The Order: 1886 for Windows",
                "Order: 1886",
            ),
            (
                "x",
                "Bayonetta 3. Builds the game from your own copy",
                "Bayonetta 3",
            ),
            (
                "x",
                "Super Mario Bros. Wonder running natively on PC",
                "Super Mario Bros. Wonder",
            ),
            (
                "x",
                "A native port of Kirby & The Amazing Mirror",
                "Kirby & The Amazing Mirror",
            ),
            (
                "x",
                "Portage natif de Rayman 2 pour PC: port de Rayman 2",
                "Rayman 2",
            ),
            // Shortened, with nothing else to go by.
            ("LAS-Recomp", "", "The Legend of Zelda: Link's Awakening"),
            (
                "LARecomp",
                "A static recompilation project for Windows, MacOS and Linux",
                "Midnight Club: Los Angeles",
            ),
            ("gta-vc-port", "", "Grand Theft Auto: Vice City"),
            ("GoldenEyeRecomp", "", "GoldenEye 007"),
            ("Splatoon-Recomp", "", "Splatoon"),
        ] {
            let names = named(name, about);
            let all: Vec<_> = names.iter().map(|n| alike(n)).collect();
            let at = all.iter().position(|n| *n == alike(game));
            assert!(at.is_some_and(|at| at < 2), "{name}, {about}: {names:?}");
        }
    }

    #[test]
    fn a_codename_is_told_apart_from_the_game() {
        let names = named(
            "Soulbrandt",
            "Soulbrandt: Demon's Souls, running natively on PC",
        );
        assert!(names.contains(&"Demon's Souls".to_owned()), "{names:?}");
        // "Star Quest: Rebirth" is a game, and not the same as "Rebirth".
        let names = named("sq", "A PC port of Star Quest: Rebirth");
        assert_eq!(names, ["Star Quest: Rebirth"]);
    }

    #[test]
    fn projects_learn_from_each_other() {
        let mut projects = [
            project("Starship", "A PC port of Star Fox 64"),
            project("Starship", ""),
            project("starship-coop", "Co-op mod for Starship"),
        ];
        settle(&mut projects);
        let [first, fork, _] = &projects;
        assert_eq!(alike(&first.cover_names[0].title), "starfox64");
        assert_eq!(alike(&fork.cover_names[0].title), "starfox64");
        assert_eq!(first.cover_names[0].key, fork.cover_names[0].key);
    }

    #[test]
    fn a_number_is_not_a_codename() {
        let mut projects = [
            project("StarQuest2", "A PC port of Star Quest (N64)"),
            project("nova", "Star Quest 2 (N64) recompiled for PC"),
            project("nova3", "Star Quest 3 Deluxe recompiled for PC"),
        ];
        settle(&mut projects);
        assert_eq!(projects[1].cover_names[0].title, "Star Quest 2");
        assert_eq!(projects[2].cover_names[0].title, "Star Quest 3 Deluxe");
    }

    #[test]
    fn what_is_no_game_has_no_name() {
        for (name, about) in [
            ("psxrecomp", "Static recompiler toolkit for PlayStation"),
            (
                "ps3recomp",
                "Static recompilation runtime libraries for PlayStation 3 titles.",
            ),
            ("x", "A work in progress"),
            ("ports", "Native ports for Windows, Linux and Steam Deck"),
        ] {
            assert_eq!(named(name, about), [""; 0], "{name}");
        }
    }

    #[test]
    fn the_console_says_when_it_was() {
        let of = |about| years(&project("x", about));
        assert_eq!(of("Port of Star Quest (N64)"), Some((1996, 2002)));
        assert_eq!(
            of("Port of Star Quest (PS4, CUSA00001)"),
            Some((2013, 2040))
        );
        assert_eq!(of("Port of Star Quest (2008)"), Some((2006, 2010)));
        assert_eq!(of("Port of Star Quest"), None);
        assert_eq!(of("Port of Star Quest for the Nintendo Switch"), None);
        assert_eq!(of("Made with PSXRecomp"), Some((1994, 2004)));
        assert_eq!(years(&project("apocalypse-ps1", "")), Some((1994, 2004)));
    }
}

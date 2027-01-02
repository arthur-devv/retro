//! How many games of every console Rift recognises and has art for, without
//! any of them: `coverage <folder> <games of each console>`. The names come
//! from the databases, and only lists are fetched. Writes one line per game to
//! `coverage.tsv`, and keeps what it fetched, so a second run is quick.
use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use rift_core::library::Game;
use rift_core::lookup::{Lookup, NoAnswer, Thumbnail};
use rift_core::network::Https;
use rift_core::{gamedb, titles};
use sha2::{Digest, Sha256};

const CONSOLES: [&str; 21] = [
    "nes",
    "snes",
    "n64",
    "gamecube",
    "wii",
    "wiiu",
    "switch",
    "gb",
    "gbc",
    "gba",
    "nds",
    "n3ds",
    "ps1",
    "ps2",
    "ps3",
    "psp",
    "psvita",
    "xbox",
    "xbox360",
    "megadrive",
    "arcade",
];

/// As the scan of a folder makes it.
fn game(console: &str, file: &str) -> Game {
    let clean = titles::from_file_name(file);
    Game {
        id: format!("{console}/{file}"),
        title: clean.title,
        tags: clean.tags,
        file: format!("/nowhere/{file}.bin").into(),
        from_file: true,
        console: console.into(),
        ..Default::default()
    }
}

/// The ways people write the same name.
fn rewritten(name: &str) -> Vec<String> {
    let title = titles::from_file_name(name).title;
    vec![
        title.clone(),
        title.to_lowercase(),
        title.replace(' ', "_"),
        title.replace(" - ", ": ").replace('\'', "’"),
        title.replace(" - ", " ").replace(['\'', '!', ',', '.'], ""),
        title.replace('&', "and"),
        format!("{title} (U) [!]"),
        format!("{title} (Europe) (En,Fr,De) (Rev 1)"),
    ]
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, folder, most] = &args[..] else {
        panic!("coverage <folder> <games of each console>");
    };
    let (folder, most) = (Path::new(folder), most.parse::<usize>().unwrap());
    std::fs::create_dir_all(folder).unwrap();
    let lookup = Lookup::new(
        folder.join("details.json"),
        folder.join("names"),
        Arc::new(Https::default()),
    );
    let mut out = std::fs::File::create(folder.join("coverage.tsv")).unwrap();
    let (mut asked, mut right, mut wrong) = (0, 0, 0);
    for console in CONSOLES {
        let Ok(all) = lookup.database(console).await else {
            eprintln!("{console}: no answer");
            continue;
        };
        // One release of each game that was sold.
        let mut titles_seen = BTreeMap::new();
        for entry in all.entries() {
            let clean = titles::from_file_name(&entry.name);
            let unsold = [
                "Beta",
                "Proto",
                "Demo",
                "Sample",
                "Kiosk",
                "Unl",
                "Pirate",
                "Aftermarket",
                "Hack",
                "Program",
                "Debug",
                "Test",
                "bootleg",
                "hack",
                "Putative",
            ];
            if !clean
                .tags
                .iter()
                .any(|t| unsold.iter().any(|u| t.contains(u)))
            {
                let key = gamedb::names_of(&entry.name).into_iter().next();
                let better = clean
                    .tags
                    .iter()
                    .any(|t| t.contains("USA") || t.contains("World"));
                let place = titles_seen.entry(key).or_insert((entry, better));
                if better && !place.1 {
                    *place = (entry, better);
                }
            }
        }
        let total = titles_seen.len();
        // Any of them, but the same ones each time.
        let mut entries: Vec<_> = titles_seen.into_values().map(|(e, _)| e).collect();
        entries.sort_by_cached_key(|e| Sha256::digest(&e.name).to_vec());
        entries.truncate(most);

        for entry in &entries {
            let known: HashSet<_> = gamedb::names_of(&entry.name).into_iter().collect();
            for name in rewritten(&entry.name) {
                asked += 1;
                match all.identify(&game(console, &name)) {
                    Some((found, _))
                        if gamedb::names_of(&found.name)
                            .iter()
                            .any(|n| known.contains(n)) =>
                    {
                        right += 1
                    }
                    Some((found, _)) => {
                        wrong += 1;
                        eprintln!("WRONG {console}: {name:?} is not {:?}", found.name);
                    }
                    None => {}
                }
            }
        }

        let games: Vec<_> = entries.iter().map(|e| game(console, &e.name)).collect();
        for some in games.chunks(500) {
            for _ in 0..3 {
                if !matches!(lookup.recognise(some).await, Err(NoAnswer)) {
                    break;
                }
                eprintln!("{console}: busy");
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        }
        lookup.save();
        for (game, entry) in games.iter().zip(&entries) {
            let facts = lookup.facts(game).unwrap_or_default();
            let mut art = Vec::new();
            for kind in [Thumbnail::Box, Thumbnail::Logo, Thumbnail::Scene] {
                let found = lookup.has_thumbnail(game, kind).await;
                art.push(found.ok().flatten().unwrap_or_default());
            }
            let steam: Vec<_> = facts.steam.iter().map(u32::to_string).collect();
            writeln!(
                out,
                "{console}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                entry.name,
                entry.year,
                facts.entity,
                facts.year,
                entry.developer,
                facts.developer,
                entry.publisher,
                facts.publisher,
                art[0],
                art[1],
                art[2],
                steam.join(","),
                facts.image,
                facts.description.len()
            )
            .unwrap();
        }
        lookup.forget_lists().await;
        eprintln!("{console}: {} of {total} games", games.len());
    }
    eprintln!("rewritten names: {asked}, recognised {right}, as another game {wrong}");
}

//! Completes a library the way Rift does in the background, and says what was
//! found: `complete <library.json> <folder>`. The folder keeps the results and,
//! in `config/steamgriddb.json`, may have a key.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rift_core::library::Source;
use rift_core::{Engine, Host};

#[tokio::main]
async fn main() {
    let args: Vec<PathBuf> = std::env::args_os().map(PathBuf::from).collect();
    let [_, library, folder] = &args[..] else {
        panic!("complete <library.json> <folder>");
    };
    let host = Host {
        home: folder.join("home"),
        data_home: folder.join("data"),
        cache_home: folder.join("cache"),
        store: folder.join("emulators"),
        ..Default::default()
    };
    let source = Source::Config(library.clone());
    let engine = Engine::open(host, folder.join("config"), source, Arc::new(|_| ())).unwrap();
    let began = Instant::now();
    engine.find_portraits();
    while engine.portraits().view().busy {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    eprintln!(
        "{:?}: {}",
        began.elapsed(),
        engine.portraits().view().status
    );
    for game in engine.snapshot().games {
        let d = engine.details(&game.id).unwrap();
        let own = engine.picture("backdrop", &game.id, 0);
        let hero = own.and_then(|p| image::load_from_memory(&p.bytes).ok());
        let mark = |has: bool, letter: &'static str| if has { letter } else { "-" };
        println!(
            "{}{}{}{}\t{}\t{}\t{}\t{}\t{}",
            mark(!game.cover.is_empty(), "C"),
            mark(hero.is_some_and(|h| h.width() > 300), "H"),
            mark(d.has_logo, "L"),
            mark(!d.description.is_empty(), "D"),
            game.console,
            game.title,
            d.release_year,
            d.developer,
            d.genre
        );
    }
}

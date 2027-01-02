//! Finds a cover for every project of a copy of the index, the way Rift does
//! in the background, and says what was found and why the rest was not.
//! Without a key it only says what is known.
//! `covers <index.db> <cache folder> <config folder with steamgriddb.json> [most]`
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rift_core::covers::Covers;
use rift_core::lookup::Lookup;
use rift_core::network::Https;
use rift_core::portraits::Finder;
use rift_core::projects::art::Art;
use rift_core::projects::index::Index;
use rift_core::projects::matching::without_doubles;
use rift_core::projects::{Project, naming};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, index, cache, config, rest @ ..] = &args[..] else {
        panic!("covers <index.db> <cache> <config> [most]");
    };
    let all = Index::open(Path::new(index)).unwrap().accepted().unwrap();
    let mut all = without_doubles(all.into_iter().map(Project::new).collect());
    let began = Instant::now();
    naming::settle(&mut all);
    eprintln!("{} projects named in {:?}", all.len(), began.elapsed());
    let covers = Arc::new(Covers::new(
        Path::new(cache).join("own"),
        Path::new(cache).join("drawn"),
    ));
    let finder = Finder::new(
        Path::new(config),
        covers,
        Lookup::new(
            Path::new(cache).join("details.json"),
            Path::new(cache).join("names"),
            Arc::new(Https::default()),
        ),
        Arc::new(Https::default()),
        Box::new(|_| ()),
        Box::new(|_| ()),
        Box::new(|| ()),
    );
    let art = Art::new(Path::new(cache), finder);
    all.sort_by_key(|p| std::cmp::Reverse(p.repository.stars));
    let most = rest
        .first()
        .and_then(|m| m.parse().ok())
        .unwrap_or(all.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = async || {
        loop {
            let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some(project) = all.get(at).filter(|_| at < most) else {
                return;
            };
            if !art.has_key() {
                return;
            }
            if !art.open(&project.cover_names) {
                continue;
            }
            while !art.look(&project.cover_names).await {
                eprintln!("resting at {at}");
                tokio::time::sleep(Duration::from_secs(20)).await;
            }
            if at % 250 == 0 {
                eprintln!("{at} after {:?}", began.elapsed());
            }
            tokio::time::sleep(Duration::from_millis(600)).await;
        }
    };
    tokio::join!(work(), work());
    eprintln!("done in {:?}", began.elapsed());
    for p in all.iter().take(most) {
        let file = art.file(&p.cover_names);
        let names: Vec<_> = p.cover_names.iter().map(|n| &n.title).collect();
        println!(
            "{}",
            serde_json::json!({ "repo": p.repository.name, "about": p.repository.about,
                "stars": p.repository.stars, "names": names, "file": file, "art": art.version(&p.cover_names) })
        );
    }
}

//! Packs what `discover` found into the file Rift fetches:
//! `catalogue <index.db> <projects.json.gz> [least] [published]`. Fails when
//! there are fewer than `least` projects, or a fifth fewer than are published,
//! so that a bad day does not empty Discover.

use rift_core::projects::index::Index;
use rift_core::projects::shared::{pack, unpack};

fn main() {
    let mut words = std::env::args().skip(1);
    let index = words.next().expect("the index");
    let out = words.next().expect("where to put it");
    let least: usize = words.next().map_or(1, |n| n.parse().expect("a number"));
    let published = words.next().and_then(|p| std::fs::read(p).ok());
    let published = published.and_then(|p| unpack(&p).ok());
    let least = least.max(published.map_or(0, |p| p.projects.len() * 4 / 5));
    let index = Index::open(index.as_ref()).expect("the index opens");
    let packed = pack(&index).expect("what was found can be packed");
    let count = unpack(&packed)
        .expect("what was packed can be read")
        .projects
        .len();
    println!("{count} projects, {} KB", packed.len() / 1000);
    assert!(count >= least, "expected at least {least} projects");
    std::fs::write(out, packed).expect("the file can be written");
}

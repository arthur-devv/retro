//! Packs what `discover` found, and what is published already, into the file
//! Rift fetches: `catalogue <index.db> <projects.json.gz> [published]`. Can be
//! run while a search goes on. Fails when a fifth of the published projects
//! would be lost, which is never the truth.

use rift_core::projects::index::Index;
use rift_core::projects::shared::{pack, unpack};

fn main() {
    let mut words = std::env::args().skip(1);
    let index = words.next().expect("the index");
    let out = words.next().expect("where to put it");
    let published = words.next().and_then(|p| std::fs::read(p).ok());
    // One that cannot be read must not be replaced by less.
    let published = published.map(|p| unpack(&p).expect("what is published can be read"));
    let before = published.as_ref().map_or(0, |p| p.projects.len());
    let index = Index::open(index.as_ref()).expect("the index opens");
    let packed = pack(&index, published).expect("what was found can be packed");
    let count = unpack(&packed)
        .expect("what was packed can be read")
        .projects
        .len();
    println!(
        "{before} projects before, {count} now, {} KB",
        packed.len() / 1000
    );
    assert!(
        count > 0 && count >= before * 4 / 5,
        "too much would be lost"
    );
    std::fs::write(out, packed).expect("the file can be written");
}

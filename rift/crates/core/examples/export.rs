//! Writes the central catalogue as the file Rift starts with:
//! `export <projects.json.gz> [published]`. What is published stays, unless the
//! database says that it is gone. Needs only the public key. Fails when a fifth
//! of the published projects would be lost, or when the service that fills it
//! was not heard of for two hours.

use rift_core::account::Project;
use rift_core::network::Https;
use rift_core::projects::shared::{export, last_heard, unpack};

#[tokio::main]
async fn main() {
    let mut words = std::env::args().skip(1);
    let out = words.next().expect("where to put it");
    let published = words.next().and_then(|p| std::fs::read(p).ok());
    let published = published.map(|p| unpack(&p).expect("what is published can be read"));
    let before = published.as_ref().map_or(0, |p| p.projects.len());
    let project = Project::current().expect("there is a database");
    let age = last_heard(&Https::default(), &project)
        .await
        .expect("the database answers");
    assert!(
        age < 2 * 60 * 60,
        "the service was last heard of {age} s ago"
    );
    let packed = export(&Https::default(), &project, published)
        .await
        .expect("the database answers");
    let count = unpack(&packed).expect("it can be read").projects.len();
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

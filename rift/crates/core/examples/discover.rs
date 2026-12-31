//! Runs a discovery without the application: `discover <index.db>`, with a
//! GitHub token in `GITHUB_TOKEN`.

use std::path::PathBuf;
use std::sync::Arc;

use rift_core::network::Https;
use rift_core::projects::discover::{Run, Tally};
use rift_core::projects::github::GitHub;
use rift_core::projects::index::Index;

#[tokio::main]
async fn main() {
    let path = PathBuf::from(std::env::args().nth(1).expect("where to keep the index"));
    let token = std::env::var("GITHUB_TOKEN").unwrap_or_default();
    let github = GitHub::new(Arc::new(Https::default()), token);
    let mut index = Index::open(&path).expect("the index opens");
    let began = std::time::Instant::now();
    let mut last = Tally::default();
    let mut report = |tally: &Tally| {
        if tally.done != last.done || tally.looked_at > last.looked_at + 2000 {
            println!("{:>5} s  {tally:?}", began.elapsed().as_secs());
            last = tally.clone();
        }
        true
    };
    let mut run = Run::new(&github, &mut index, &mut report).expect("the index is readable");
    let outcome = run.everywhere().await;
    let tally = run.tally.clone();
    println!("{:>5} s  {tally:?} {outcome:?}", began.elapsed().as_secs());
}

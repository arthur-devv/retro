//! Runs a discovery without the application: `discover <index.db>`, with a
//! GitHub token in `GITHUB_TOKEN`.

use std::path::PathBuf;
use std::sync::Arc;

use rift_core::network::Https;
use rift_core::projects::discover::{Run, Tally};
use rift_core::projects::github::GitHub;
use rift_core::projects::index::Index;

/// Says why it waits.
struct Log;

impl log::Log for Log {
    fn enabled(&self, about: &log::Metadata) -> bool {
        about.target().starts_with("rift_core")
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            println!("        {}", record.args());
        }
    }
    fn flush(&self) {}
}

#[tokio::main]
async fn main() {
    let _ = log::set_logger(&Log).map(|()| log::set_max_level(log::LevelFilter::Debug));
    let path = PathBuf::from(std::env::args().nth(1).expect("where to keep the index"));
    let token = std::env::var("GITHUB_TOKEN").unwrap_or_default();
    let github = GitHub::new(Arc::new(Https::default()), token);
    let mut index = Index::open(&path).expect("the index opens");
    let began = std::time::Instant::now();
    let mut last = Tally::default();
    let mut said = began;
    let mut report = |tally: &Tally| {
        if tally.done != last.done
            || tally.looked_at > last.looked_at + 2000
            || said.elapsed().as_secs() >= 30
        {
            println!("{:>5} s  {tally:?}", began.elapsed().as_secs());
            last = tally.clone();
            said = std::time::Instant::now();
        }
        true
    };
    let mut run = Run::new(&github, &mut index, &mut report).expect("the index is readable");
    let outcome = run.everywhere().await;
    let tally = run.tally.clone();
    println!("{:>5} s  {tally:?} {outcome:?}", began.elapsed().as_secs());
}

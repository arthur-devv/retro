//! Runs a discovery without the application: `discover <index.db> [published]`,
//! with a GitHub token in `GITHUB_TOKEN`. An empty index starts with what the
//! published catalogue has. Goes on after GitHub's longer limits, until it is
//! done or stopped.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rift_core::network::Https;
use rift_core::projects::discover::{Run, Tally};
use rift_core::projects::github::{GitHub, Trouble};
use rift_core::projects::index::Index;
use rift_core::projects::shared::{merge, unpack};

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
    if let Some(published) = std::env::args().nth(2).filter(|p| !p.is_empty())
        && index.seen().expect("the index is readable").is_empty()
        && let Ok(packed) = std::fs::read(published)
    {
        match unpack(&packed).and_then(|known| merge(&mut index, &known.projects)) {
            Ok(count) => println!("Starting with {count} published projects"),
            Err(why) => println!("Starting with nothing: {why}"),
        }
    }
    let began = Instant::now();
    let mut last = Tally::default();
    let mut said = began;
    let mut report = |tally: &Tally| {
        if tally.done != last.done
            || tally.looked_at > last.looked_at + 2000
            || said.elapsed().as_secs() >= 30
        {
            println!("{:>5} s  {tally:?}", began.elapsed().as_secs());
            github
                .usage()
                .iter()
                .for_each(|line| println!("        {line}"));
            last = tally.clone();
            said = Instant::now();
        }
        true
    };
    loop {
        let mut run = Run::new(&github, &mut index, &mut report).expect("the index is readable");
        run.forgets = true;
        let outcome = run.everywhere().await;
        let tally = run.tally.clone();
        println!("{:>5} s  {tally:?} {outcome:?}", began.elapsed().as_secs());
        github
            .usage()
            .iter()
            .for_each(|line| println!("        {line}"));
        match outcome {
            Ok(_) => return,
            Err(Trouble::SignIn) => std::process::exit(1),
            // What was found is kept, and the next round goes on from there.
            Err(_) => tokio::time::sleep(Duration::from_secs(120)).await,
        }
    }
}

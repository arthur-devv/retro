//! Do the guides still fit what the projects publish? Downloads about 800 MB:
//! `cargo test --test guides -- --ignored`. GitHub runs it once a week.

use rift_core::Host;
use rift_core::emulators::jobs::{Job, Outcome};
use rift_core::emulators::payload;
use rift_core::ports::{Guide, ports};

/// Install the release that is out today, and remove it again.
async fn try_out(guides: Vec<(&str, Guide)>) {
    let dir = tempfile::tempdir().unwrap();
    let host = Host {
        store: dir.path().into(),
        ..Host::current()
    };
    let network = rift_core::network::Https::default();
    let mut wrong = Vec::new();
    for (id, guide) in guides {
        let (_keep, cancel) = tokio::sync::watch::channel(false);
        let job = Job::Download {
            id: id.into(),
            release: guide.release,
        };
        let outcome = job.run(&host, &network, cancel, &|_| ()).await;
        match payload::read(&payload::app(&host.store, id)) {
            Some(found) if outcome == Outcome::Done(String::new()) => {
                println!("{id} {}", found.version);
            }
            _ => wrong.push(format!("{id}: {outcome:?}")),
        }
        let _ = payload::remove(&host.store, id);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn every_guided_project_can_be_installed_today() {
    let guides = ports().iter();
    let guides = guides.filter_map(|p| Some((p.id.as_str(), p.guide.clone()?)));
    try_out(guides.collect()).await;
}

/// On Windows the guides above are these already.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn every_guided_project_can_be_installed_on_windows_today() {
    let guides = ports().iter();
    let guides = guides.filter_map(|p| Some((p.id.as_str(), p.guide.clone()?.for_windows()?)));
    try_out(guides.collect()).await;
}

//! Keeps Rift's central catalogue up to date, on a server. It searches GitHub
//! all the time, and what it finds is in the database seconds later.
//!
//! `rift-catalogue run` or `rift-catalogue status`. See `docs/CATALOGUE.md`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rift_core::account::Project;
use rift_core::network::Https;
use rift_core::projects::discover::{Run, Tally};
use rift_core::projects::github::{GitHub, Trouble};
use rift_core::projects::index::Index;
use rift_core::projects::service::{Central, Ledger, Progress, publish};
use rift_core::projects::shared;

/// How often changes are sent, and the progress with them.
const SEND: Duration = Duration::from_secs(10);
/// How long to rest after everything was looked at, unless told otherwise.
const REST: u64 = 30 * 60;
/// The database hears at least this often that the service is there.
const HEARTBEAT: Duration = Duration::from_secs(5 * 60);
/// A search that says nothing for this long hangs. GitHub may ask for an hour.
const HANGS: Duration = Duration::from_secs(90 * 60);

struct Log;

impl log::Log for Log {
    fn enabled(&self, about: &log::Metadata) -> bool {
        about.target().starts_with("rift")
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            println!("{}: {}", record.level(), record.args());
        }
    }
    fn flush(&self) {}
}

/// A value from the environment, or from the file systemd hands over, so that
/// a secret need not be in the environment.
fn setting(name: &str) -> Option<String> {
    let file = std::env::var_os("CREDENTIALS_DIRECTORY").map(|d| PathBuf::from(d).join(name));
    let read = file.and_then(|f| std::fs::read_to_string(f).ok());
    let value = read.or_else(|| std::env::var(name).ok())?;
    Some(value.trim().to_owned()).filter(|v| !v.is_empty())
}

fn needed(name: &str) -> String {
    setting(name).unwrap_or_else(|| {
        eprintln!("{name} is not set. See docs/CATALOGUE.md.");
        std::process::exit(2)
    })
}

fn now() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_secs() as i64)
}

type Shared = Arc<Mutex<Progress>>;

fn with<T>(progress: &Shared, change: impl FnOnce(&mut Progress) -> T) -> T {
    change(&mut progress.lock().unwrap_or_else(|e| e.into_inner()))
}

#[tokio::main]
async fn main() {
    let _ = log::set_logger(&Log).map(|()| log::set_max_level(log::LevelFilter::Debug));
    let folder = setting("STATE_DIRECTORY").map_or_else(|| "catalogue-state".into(), PathBuf::from);
    match std::env::args().nth(1).as_deref() {
        Some("run") => run(&folder).await,
        Some("status") => match std::fs::read_to_string(folder.join("status.json")) {
            Ok(text) => {
                println!("{text}");
                let file = folder.join("status.json").metadata();
                let age = file.and_then(|m| m.modified()).ok();
                let age = age.and_then(|t| t.elapsed().ok()).unwrap_or_default();
                // For a monitor: 0 is well, 1 is not.
                let well = age < HEARTBEAT * 2 && !text.contains("\"trouble\"");
                std::process::exit(i32::from(!well))
            }
            Err(why) => {
                eprintln!("{}: {why}", folder.display());
                std::process::exit(1)
            }
        },
        _ => {
            eprintln!("rift-catalogue run | status");
            std::process::exit(2)
        }
    }
}

async fn run(folder: &Path) {
    let network = Arc::new(Https::default());
    let github = GitHub::new(network.clone(), needed("GITHUB_TOKEN"));
    let project = Project::current().expect("Rift is built with a database");
    let central = Central::new(network.clone(), project, needed("CATALOGUE_KEY"));
    let central = central.unwrap_or_else(|why| {
        eprintln!("{why}");
        std::process::exit(2)
    });
    let rest = setting("REST_SECONDS").and_then(|n| n.parse().ok());
    let rest = Duration::from_secs(rest.unwrap_or(REST).max(60));
    std::fs::create_dir_all(folder).expect("the state folder can be made");
    let path = folder.join("index.db");
    let progress = Shared::default();

    let searching = search(&github, &network, &path, rest, &progress);
    let sending = send(&central, folder, &path, rest, &progress);
    tokio::select! {
        () = searching => {}
        () = sending => {}
        // Nothing to tidy up: everything that matters is on the disk.
        () = stopped() => println!("Stopping. It goes on here the next time."),
    }
}

async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut end = signal(SignalKind::terminate()).expect("signals can be heard");
        tokio::select! {
            _ = end.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

/// Search, rest, and search again for what is new.
async fn search(github: &GitHub, network: &Https, path: &Path, rest: Duration, progress: &Shared) {
    let mut troubles = 0;
    loop {
        let mut index = match Index::open(path) {
            Ok(index) => index,
            Err(why) => {
                with(progress, |p| trouble(p, why.to_string()));
                tokio::time::sleep(Duration::from_secs(60)).await;
                continue;
            }
        };
        if index.seen().is_ok_and(|seen| seen.is_empty()) {
            // Begin with what there is already.
            let known = shared::fetch(network).await;
            match known.and_then(|k| shared::merge(&mut index, &k.projects)) {
                Ok(count) => println!("Starting with {count} published projects"),
                Err(why) => println!("Starting with nothing: {why}"),
            }
        }
        let began = Instant::now();
        with(progress, |p| {
            p.state = "searching".into();
            p.note.clear();
            p.began = now();
        });
        let mut report = |tally: &Tally| {
            with(progress, |p| {
                p.searches = tally.searches;
                p.done = tally.done;
                p.looked_at = tally.looked_at;
                p.found = tally.found;
            });
            true
        };
        let outcome = match Run::new(github, &mut index, &mut report) {
            Ok(mut run) => {
                run.forgets = true;
                run.everywhere().await
            }
            Err(why) => Err(why),
        };
        println!("{} s, {outcome:?}", began.elapsed().as_secs());
        github.usage().iter().for_each(|line| println!("  {line}"));
        match outcome {
            Ok(_) => {
                troubles = 0;
                with(progress, |p| p.state = "waiting".into());
                tokio::time::sleep(rest).await;
            }
            Err(why) => {
                // Longer each time, but never long after GitHub is back.
                troubles = (troubles + 1).min(5);
                let note = match why {
                    Trouble::SignIn => "GitHub does not accept the token.".into(),
                    why => why.text(),
                };
                with(progress, |p| trouble(p, note));
                tokio::time::sleep(Duration::from_secs(60 * troubles)).await;
            }
        }
    }
}

/// Without systemd this does nothing.
fn tell_systemd(what: &str) {
    #[cfg(unix)]
    if let Some(path) = std::env::var_os("NOTIFY_SOCKET")
        && let Ok(socket) = std::os::unix::net::UnixDatagram::unbound()
    {
        let _ = socket.send_to(what.as_bytes(), path);
    }
    #[cfg(not(unix))]
    let _ = what;
}

fn trouble(progress: &mut Progress, why: String) {
    eprintln!("{why}");
    progress.state = "trouble".into();
    progress.note = why;
}

/// Send what was found since the last time, while the search goes on.
async fn send(central: &Central, folder: &Path, index: &Path, rest: Duration, progress: &Shared) {
    let mut ledger = Ledger::open(&folder.join("sent.db")).expect("the state can be written");
    let mut last = Progress::default();
    let mut failed = 0;
    let mut seen = Default::default();
    let mut told_at = Instant::now();
    let mut moved = Instant::now();
    tell_systemd("READY=1");
    loop {
        // After trouble a little longer each time, up to five minutes.
        tokio::time::sleep(SEND * 2u32.pow(failed)).await;
        // Reading the whole index takes a moment, so only after something
        // happened in it.
        let place = with(progress, |p| {
            (p.state.clone(), p.done, p.looked_at, p.found)
        });
        let sent = match failed == 0 && place == seen {
            true => Ok(0),
            false => publish(central, index, &mut ledger).await,
        };
        seen = place;
        if let Ok(count @ 1..) = &sent {
            println!("{count} changes published");
        }
        let mut now = with(progress, |p| {
            p.published = ledger.published();
            p.clone()
        });
        if now != last {
            moved = Instant::now();
        }
        // Without this for a while, systemd starts the service again.
        if moved.elapsed() < HANGS.max(rest * 2) {
            tell_systemd("WATCHDOG=1");
        }
        let quiet = now == last && told_at.elapsed() < HEARTBEAT;
        let told = match &sent {
            Ok(_) if now.state.is_empty() || quiet => Ok(()),
            Ok(_) => central.progress(&now).await,
            Err(why) => Err(why.clone()),
        };
        match told {
            Ok(()) => {
                failed = 0;
                if !quiet {
                    told_at = Instant::now();
                }
                last = now.clone();
            }
            Err(why) => {
                eprintln!("{why}");
                failed = (failed + 1).min(5);
                now.note = why;
            }
        }
        let text = serde_json::to_string_pretty(&now).unwrap_or_default();
        let new = folder.join("status.json.new");
        let written = std::fs::write(&new, text)
            .and_then(|()| std::fs::rename(&new, folder.join("status.json")));
        if let Err(why) = written {
            eprintln!("{}: {why}", folder.display());
        }
    }
}

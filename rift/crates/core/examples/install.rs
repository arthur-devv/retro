//! Installs one discovered project the way Rift does, in a home of its own:
//! `install <index.db> <owner/name> <linux|windows> <home> [play] [input=path]…`.
//! With `play` it also starts it, and ends it after ten seconds.

use std::path::PathBuf;

use rift_core::Host;
use rift_core::network::Https;
use rift_core::projects::builds::System;
use rift_core::projects::index::Index;
use rift_core::projects::{Project, install, setup};
use tokio::sync::watch;

#[tokio::main]
async fn main() {
    let mut arguments = std::env::args().skip(1);
    let mut next = || arguments.next().expect("four arguments");
    let (index, name, system, home) = (next(), next(), next(), PathBuf::from(next()));
    let rest: Vec<String> = arguments.collect();
    let system = match &*system {
        "linux" => System::Linux,
        _ => System::Windows,
    };
    // Proton and the graphics drivers are still the ones of this computer.
    let host = Host {
        data_home: home.join("data"),
        cache_home: home.join("cache"),
        ..Host::current()
    };
    let index = Index::open(&PathBuf::from(index)).expect("the index opens");
    let found = index.accepted().expect("it is readable").into_iter();
    let found = found.map(Project::new).find(|p| p.repository.name == name);
    let project = found.expect("it was discovered");
    println!(
        "{} {} ({:?})",
        project.title,
        project.version,
        project.file(system)
    );
    let (_keep, cancel) = watch::channel(false);
    let network = Https::default();
    let told = install::install(&project, system, &host, &network, cancel.clone(), &|_| {});
    if let Err(why) = told.await {
        return println!("not installed: {why:?}");
    }
    let one = setup::installed(&host).remove(&project.repository.id);
    let mut one = one.expect("it is installed");
    println!("installed: {}", one.program.display());
    println!("manifest: {:?}", one.manifest.as_ref().map(|m| &m.name));
    let given = rest.iter().filter_map(|r| r.split_once('='));
    for (id, path) in given {
        match install::give(&one, &host, [(id.into(), Some(path.into()))].into()) {
            Ok(new) => one = new,
            Err(why) => println!("{id} was refused: {why}"),
        }
    }
    println!("needs: {:?}", one.needs("", &host));
    if one.needs("", &host) == [setup::Need::Preparation] {
        let last = std::sync::Mutex::new(String::new());
        let say = |part: Option<f64>, text: &str| {
            let mut last = last.lock().unwrap();
            if *last != text {
                println!("  {:>4.0}% {text}", part.unwrap_or(0.0) * 100.0);
                *last = text.into();
            }
        };
        match install::prepare(&one, "", &host, cancel, &say).await {
            Ok(notes) => {
                println!("prepared {notes:?}");
                one.setup.prepared = one.recipe("", &host);
                install::save(&one, &host).expect("it can be saved");
            }
            Err(why) => return println!("not prepared: {why:?}"),
        }
        println!("needs: {:?}", one.needs("", &host));
    }
    one.write_config(&host)
        .expect("its settings can be written");
    let command = match one.command("", &host) {
        Ok(command) => command,
        Err(why) => return println!("cannot start: {why}"),
    };
    println!(
        "command: {} {:?}",
        command.program.display(),
        command.arguments
    );
    if rest.iter().any(|r| r == "play") {
        let (handle, done) = rift_core::session::start(&command, true).expect("it starts");
        let mut done = std::pin::pin!(done);
        let early = tokio::time::timeout(std::time::Duration::from_secs(10), &mut done).await;
        match early {
            Ok(exit) => println!("it ended by itself: {:?}", exit.code),
            Err(_) => {
                println!("it runs");
                handle.stop(true);
                done.await;
            }
        }
    }
    println!("saves: {:?}", one.saves(&host).files());
}

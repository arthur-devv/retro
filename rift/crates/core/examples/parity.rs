//! Compares what Rift discovered with a copy of another catalogue. Prints
//! numbers only: `parity <index.db> <catalogue.json> [config.json of the
//! library, or export:<a Pegasus export>]`.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use rift_core::Host;
use rift_core::library::{Library, Source};
use rift_core::projects::builds::System;
use rift_core::projects::index::Index;
use rift_core::projects::matching::{Evidence, Owned, matches, without_doubles};
use rift_core::projects::setup::Installed;
use rift_core::projects::{Project, identify, setup};
use serde_json::Value;

fn main() {
    let mut arguments = std::env::args().skip(1).map(PathBuf::from);
    let index = Index::open(&arguments.next().expect("the index")).expect("it opens");
    let theirs = std::fs::read(arguments.next().expect("the catalogue")).expect("it is there");
    let theirs: Value = serde_json::from_slice(&theirs).expect("it is JSON");
    let miss = std::env::var_os("SHOW_MISSES").is_some();

    let found: Vec<Project> = index
        .accepted()
        .expect("it is readable")
        .into_iter()
        .map(Project::new)
        .collect();
    let names: HashSet<String> = found
        .iter()
        .map(|p| p.repository.name.to_lowercase())
        .collect();
    let seen = index.seen().expect("it is readable").len();
    println!("looked at {seen}, accepted {}", found.len());
    let count = |what: &str, test: &dyn Fn(&Project) -> bool| {
        println!("{:>6}  {what}", found.iter().filter(|p| test(p)).count());
    };
    let ready = |p: &Project, s| p.refusal(s).is_none();
    let any = |p: &Project| ready(p, System::Linux) || ready(p, System::Windows);
    count("have a build for Linux", &|p| p.linux.is_some());
    count("have a build for Windows", &|p| p.windows.is_some());
    count("can be installed", &any);
    count("can be installed as Linux builds", &|p| {
        ready(p, System::Linux)
    });
    count("can only be installed through Proton", &|p| {
        ready(p, System::Windows) && !ready(p, System::Linux)
    });
    count("have no checksum", &|p| !any(p) && p.problem.is_empty());
    count("have a setup file in their repository", &|p| {
        p.repository.manifest.is_some()
    });
    count("have a setup file Rift can read", &|p| p.manifest.is_some());
    count("are test versions", &|p| p.test);
    let mut problems = BTreeMap::<String, u32>::new();
    for p in found.iter().filter(|p| !p.problem.is_empty()) {
        let short: String = p.problem.chars().take(110).collect();
        *problems.entry(short).or_default() += 1;
    }
    for (problem, n) in problems {
        println!("        {n} × {problem}");
    }

    // Theirs, as repositories on GitHub with a build for a PC.
    let mut total = 0;
    let mut have = 0;
    let mut linux = (0, 0);
    let mut described = (0, 0);
    let mut installable = 0;
    let by_name: std::collections::HashMap<String, &Project> = found
        .iter()
        .map(|p| (p.repository.name.to_lowercase(), p))
        .collect();
    let mut unique = HashSet::new();
    for app in theirs["apps"].as_array().expect("a list") {
        let repo = app["repo"].as_str().unwrap_or_default().to_lowercase();
        let platforms = app["systems"].to_string();
        let on_pc = platforms.contains("linux") || platforms.contains("windows");
        if repo.is_empty() || !on_pc || !unique.insert(repo.clone()) {
            continue;
        }
        total += 1;
        let hit = names.contains(&repo);
        have += u32::from(hit);
        installable += u32::from(by_name.get(&repo).is_some_and(|p| any(p)));
        if platforms.contains("linux") {
            linux.0 += 1;
            linux.1 += u32::from(hit);
        }
        if app["launcher_from"] == "release" {
            described.0 += 1;
            described.1 += u32::from(hit);
        }
        if miss && !hit {
            println!("miss {repo}");
        }
    }
    println!("theirs: {total}, found {have}, installable {installable}");
    println!("theirs with Linux: {}, found {}", linux.0, linux.1);
    println!(
        "theirs with a setup file: {}, found {}",
        described.0, described.1
    );
    let other = names.iter().filter(|n| !unique.contains(*n)).count();
    println!("only found by Rift: {other}");

    let Some(folder) = arguments.next() else {
        return;
    };
    let source = match folder.to_str().and_then(|f| f.strip_prefix("export:")) {
        Some(path) => Source::Export {
            path: path.into(),
            trust_commands: false,
        },
        None => Source::Config(folder),
    };
    let library = Library::load(&source).expect("a library");
    let games: Vec<Owned> = library
        .games
        .iter()
        .map(|g| Owned {
            id: g.id.clone(),
            title: g.title.clone(),
            console: g.console.clone(),
            file: g.file.clone(),
            ids: identify::ids(&g.file),
        })
        .collect();
    let projects = without_doubles(found);
    println!("without doubles: {}", projects.len());
    let matched = matches(&projects, &games);
    let some = |test: &dyn Fn(&Project, Evidence) -> bool| {
        let lists = matched.values();
        lists
            .filter(|l| l.iter().any(|(i, e)| test(&projects[*i], *e)))
            .count()
    };
    println!(
        "library: {} games, {} with an ID",
        games.len(),
        games.iter().filter(|g| !g.ids.is_empty()).count()
    );
    println!("  with a project: {}", matched.len());
    println!("  matched by ID: {}", some(&|_, e| e == Evidence::Id));
    println!("  with one that can be installed: {}", some(&|p, _| any(p)));
    println!(
        "  with one for Linux that can: {}",
        some(&|p, _| ready(p, System::Linux))
    );
    println!(
        "  with one that has a setup file: {}",
        some(&|p, _| p.manifest.is_some())
    );
    // Would the copy be accepted as it is, and is nothing else asked for?
    let host = Host::current();
    let direct = games.iter().filter(|game| {
        let list = matched.get(&game.id).into_iter().flatten();
        list.into_iter().any(|(i, _)| {
            let project = &projects[*i];
            let Some(manifest) = project.manifest.clone().filter(|_| any(project)) else {
                return false;
            };
            let Some(copy) = manifest.copy("").cloned() else {
                return false;
            };
            let mut one = Installed {
                slug: String::new(),
                setup: setup::Setup::default(),
                manifest: Some(manifest),
                program: PathBuf::new(),
                version: String::new(),
            };
            let fits = Installed::check(&copy, &game.file).verdict
                != rift_core::ports::copy::Verdict::Refused;
            one.setup.inputs.insert(copy.id, game.file.clone());
            let needs = one.needs("", &host);
            fits && needs.iter().all(|n| *n == setup::Need::Preparation)
        })
    });
    println!("  ready with nothing but the copy: {}", direct.count());
    if std::env::var_os("SHOW_MATCHES").is_some() {
        for game in &games {
            for (i, evidence) in matched.get(&game.id).into_iter().flatten() {
                let p = &projects[*i];
                println!(
                    "{evidence:?} | {} ({}) | {} | {}",
                    game.title, game.console, p.repository.name, p.repository.about
                );
            }
        }
    }
}

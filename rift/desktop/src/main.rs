// Without this, Windows opens a terminal beside Rift that closes it too.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(test)]
mod bindings;
mod choose;
mod cli;
mod commands;
mod gamepad;
mod menu;
mod window;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, mpsc};

use rift_core::{Engine, Event, Host, check};

use cli::{Action, Options};

fn main() -> ExitCode {
    // Started from a terminal, a windowed program still has to ask for it.
    // Fails without one, and leaves redirected output alone.
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
    log::set_logger(&Stderr).expect("the first logger");
    log::set_max_level(log::LevelFilter::Warn);
    let mut options = match cli::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::from(2);
        }
    };
    options.from_here();
    if let Err(why) = rift_core::appimage::enter() {
        eprintln!("Could not open the AppImage: {why}");
        return ExitCode::FAILURE;
    }
    #[cfg(windows)]
    if options.shot.is_some() {
        eprintln!("--shot is only available on Linux.");
        return ExitCode::from(2);
    }
    let host = Host::current();
    // Shared with the Qt application until that is retired.
    let config = host
        .config_home
        .join(if cfg!(windows) { "rift" } else { "retro/retro" });
    match &options.action {
        Action::Help => print!("{}", cli::HELP),
        Action::Version => println!("rift {}", env!("CARGO_PKG_VERSION")),
        Action::Check => match options.source(&config, &host) {
            rift_core::library::Source::Config(path) => {
                let (report, ready) = check::check(&path, &host);
                print!("{report}");
                return if ready {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                };
            }
            _ => {
                eprintln!(
                    "--check reads a folder configuration. Use it with --config or the default library.json."
                );
                return ExitCode::from(2);
            }
        },
        Action::PadTest => return pad_test(config.join("pad.json")),
        Action::Launch(query) => return launch(query, &options, host, config),
        Action::Open => {
            let source = options.source(&config, &host);
            if let Err(why) = window::run(options, host, config, source) {
                eprintln!("{why}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

struct Stderr;
impl log::Log for Stderr {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        eprintln!("rift: {}", record.args());
    }
    fn flush(&self) {}
}

/// Play one game without a window, and keep the time it took.
fn launch(query: &str, options: &Options, host: Host, config: PathBuf) -> ExitCode {
    let play = || -> Result<(), String> {
        let (sender, events) = mpsc::channel();
        let source = options.source(&config, &host);
        let engine: Arc<Engine> = Engine::open(
            host,
            config,
            source,
            Arc::new(move |e| drop(sender.send(e))),
        )?;
        let id = match engine.matching(query)?.as_slice() {
            [] => return Err(format!("No game with this title or ID: {query}")),
            [(id, _)] => id.clone(),
            several => {
                let list: Vec<_> = several
                    .iter()
                    .map(|(id, file)| format!("  {id}  {file}"))
                    .collect();
                let list = list.join("\n");
                return Err(format!(
                    "Several games have this title. Launch one by ID or file name:\n{list}"
                ));
            }
        };
        let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        let _inside = runtime.enter();
        engine.launch(&id, None, false);
        let mut closed = false;
        loop {
            match events.recv().map_err(|e| e.to_string())? {
                Event::LaunchProblem { problem, .. } => return Err(problem.message),
                Event::RunningChanged { running: None } => closed = true,
                // The last word on a game that has closed, unless it failed.
                Event::GamesChanged { .. } if closed => {
                    return match events.recv_timeout(std::time::Duration::from_millis(200)) {
                        Ok(Event::LaunchProblem { problem, .. }) => Err(problem.message),
                        Ok(Event::Notice { text }) => Err(text),
                        _ => Ok(()),
                    };
                }
                _ => {}
            }
        }
    };
    match play() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn pad_test(path: PathBuf) -> ExitCode {
    let buttons = gamepad::load(&path);
    println!(
        "\n  Map:   {}\n\n  Press buttons to see what this pad calls them.\n  Ctrl-C to stop.\n",
        path.display()
    );
    let watched = gamepad::watch(
        &buttons,
        || false,
        |input| match input {
            gamepad::Input::Controller(Some((name, ..))) => println!("  Found: {name}\n"),
            gamepad::Input::Controller(None) => println!("  No controller found.\n"),
            gamepad::Input::Button(button, key) => {
                println!(
                    "    {button:<16}  ->  {}",
                    key.as_deref().unwrap_or("(unbound)")
                );
            }
            gamepad::Input::Key(_) => {}
        },
    );
    if let Err(why) = watched {
        eprintln!("SDL would not start: {why}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

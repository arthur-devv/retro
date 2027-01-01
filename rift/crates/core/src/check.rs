//! `--check`: what a folder configuration finds, before you play anything.

use std::fmt::Write;
use std::path::Path;

use crate::emulators::host::Host;
use crate::emulators::installation::locate;
use crate::emulators::registry;
use crate::library::{Library, Source};

/// The report, and whether everything needed is in place.
pub fn check(config: &Path, host: &Host) -> (String, bool) {
    let mut out = format!("Checking {}\n\n", config.display());
    let library = match Library::load(&Source::Config(config.into())) {
        Ok(library) => library,
        Err(why) => return (out + "  Problem: " + &why + "\n", false),
    };
    if library.consoles.is_empty() {
        out += "  Problem: the systems array is empty. Add a console to start your shelf.\n";
        return (out, false);
    }
    let (mut problems, mut warnings) = (0, 0);
    for console in &library.consoles {
        let mut row =
            |label: &str, value: String| writeln!(out, "    {label:<10} {value}").unwrap();
        row(
            &format!("{} ({})", console.name, console.short_name),
            String::new(),
        );
        row("Folder", console.directory.display().to_string());
        if !console.problem.is_empty() {
            problems += 1;
            row("Games", format!("PROBLEM: {}", console.problem));
        } else if console.count == 0 {
            warnings += 1;
            row(
                "Games",
                "none found — check the folder and the extensions".into(),
            );
        } else {
            row("Games", console.count.to_string());
            row(
                "Covers",
                format!(
                    "{} of {} found automatically",
                    console.covers, console.count
                ),
            );
        }
        if let Some(emulator) = registry::emulator(&console.emulator) {
            row(
                "Emulator",
                match locate(emulator, host) {
                    Some(found) => format!("{} ({})", emulator.name, found.program.display()),
                    None => format!("{} — not installed", emulator.name),
                },
            );
        } else if console.program.is_empty() {
            row(
                "Emulator",
                "none — games can be browsed but not played".into(),
            );
        } else {
            match host.resolve_program(&console.program) {
                Some(path) => row("Emulator", path.display().to_string()),
                None => {
                    problems += 1;
                    row(
                        "Emulator",
                        format!(
                            "PROBLEM: cannot find {} on PATH or at that path",
                            console.program
                        ),
                    );
                }
            }
            // An absolute path is almost always a core, BIOS or config file.
            let command = library
                .games
                .iter()
                .find(|g| g.console == console.short_name)
                .map(|g| &g.command[1..]);
            for argument in command.unwrap_or_default() {
                if Path::new(argument).is_absolute()
                    && !argument.contains("{file.")
                    && !Path::new(argument).exists()
                {
                    problems += 1;
                    row(
                        "",
                        format!("PROBLEM: argument path does not exist: {argument}"),
                    );
                }
            }
        }
        out.push('\n');
    }
    let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    if problems + warnings == 0 {
        writeln!(
            out,
            "Ready: {}, {}.",
            count(library.consoles.len(), "console"),
            count(library.games.len(), "game")
        )
    } else {
        writeln!(
            out,
            "{}, {}.",
            count(problems, "problem"),
            count(warnings, "warning")
        )
    }
    .unwrap();
    (out, problems == 0)
}

//! `rift-storage`: the storage from the command line, and for Rift's
//! interface.
//!
//! Every line on standard output is a JSON object with a `type`: `progress`
//! while it works, then one `result` or `error`. SIGTERM and SIGINT cancel; a
//! migration that is cancelled puts everything back before it exits.

use std::io::{IsTerminal, Write};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use rift_storage::error::{Error, Result};
use rift_storage::library::Source;
use rift_storage::{Dirs, Manager, Task, usage};
use serde_json::{Value, json};

const HELP: &str = "\
rift-storage [--library FILE | --library-config FILE] COMMAND

  status                       Folders, history and anything interrupted
  usage                        What takes up space, and where
  init [--replace]             Make the storage folders
  set-root FOLDER              Use another storage folder
  set-location CATEGORY [FOLDER]
                               Keep one category elsewhere, or put it back
  scan FOLDER [--console ID]   Find games. Changes nothing
  import FOLDER [--console ID] [--move]
                               Copy the new games it finds into the library
  duplicates                   Library files with the same content
  verify [--accept]            Compare stored files with their checksums
  clean [--apply]              Unfinished downloads and caches
  backup                       Copy all saves and emulator settings
  backups                      List the backups
  restore ID [--replace]       Put a backup back
  migrate plan [--console ID]... [--no-links]
                               Preview moving the library. Changes nothing
  migrate apply ID             Do what the preview said
  migrate undo ID              Take a finished migration back
  migrate recover              Clean up after an interrupted one
";

struct Arguments {
    words: Vec<String>,
    flags: Vec<String>,
    consoles: Vec<String>,
    source: Option<Source>,
}

fn arguments() -> Result<Arguments> {
    let mut found = Arguments { words: vec![], flags: vec![], consoles: vec![], source: None };
    let mut args = std::env::args_os().skip(1);
    let mut plain = false;
    while let Some(arg) = args.next() {
        let text = arg.to_str().ok_or_else(|| Error::invalid("Arguments must be valid text."))?.to_owned();
        let mut value = || {
            args.next().and_then(|v| v.into_string().ok()).ok_or_else(|| Error::invalid(format!("{text} needs a value.")))
        };
        match text.as_str() {
            _ if plain => found.words.push(text),
            "--" => plain = true,
            "--library" => found.source = Some(Source::Export(value()?.into())),
            "--library-config" => found.source = Some(Source::Config(value()?.into())),
            "--console" => found.consoles.push(value()?),
            "--replace" | "--move" | "--accept" | "--apply" | "--no-links" | "--help" => found.flags.push(text),
            _ if text.starts_with('-') => return Err(Error::invalid(format!("Unknown option {text}."))),
            _ => found.words.push(text),
        }
    }
    Ok(found)
}

fn to_json(value: impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(|e| Error::invalid(e.to_string()))
}

fn run(args: &Arguments, task: &Task) -> Result<Value> {
    let flag = |name: &str| args.flags.iter().any(|f| f == name);
    let word = |i: usize, what: &str| {
        args.words.get(i).map(String::as_str).ok_or_else(|| Error::invalid(format!("Say which {what}. See --help.")))
    };
    let absolute = |text: &str| std::path::absolute(text).map_err(|e| Error::invalid(e.to_string()));
    let console = args.consoles.first().map(String::as_str);
    let mut rift = Manager::new(Dirs::current(), args.source.clone());
    // Until the discovery engine reports what is installed.
    rift.installed = usage::recomp_launcher(&rift.dirs);
    match word(0, "command")? {
        "status" => to_json(rift.overview()?),
        "usage" => to_json(rift.usage(task)?),
        "init" => to_json(rift.create(flag("--replace"))?),
        "set-root" => to_json(rift.set_root(&absolute(word(1, "folder")?)?)?),
        "set-location" => {
            let place = args.words.get(2).map(|p| absolute(p)).transpose()?;
            to_json(rift.set_location(word(1, "category")?.parse()?, place.as_deref())?)
        }
        "scan" => to_json(rift.scan(&absolute(word(1, "folder")?)?, console, task)?),
        "import" => to_json(rift.import(&absolute(word(1, "folder")?)?, console, flag("--move"), task)?),
        "duplicates" => to_json(rift.duplicates(task)?),
        "verify" => to_json(rift.verify(flag("--accept"), task)?),
        "clean" if flag("--apply") => to_json(rift.clean(task)?),
        "clean" => to_json(rift.junk()?),
        "backup" => to_json(rift.back_up("Made by you", task)?),
        "backups" => to_json(rift.backups()?),
        "restore" => to_json(rift.restore(word(1, "backup")?, flag("--replace"), task)?),
        "migrate" => match word(1, "step")? {
            "plan" => to_json(rift.plan(args.consoles.clone(), !flag("--no-links"), task)?),
            "apply" => to_json(rift.apply(word(2, "migration")?, task)?),
            "undo" => to_json(rift.undo(word(2, "migration")?, task)?),
            "recover" => to_json(rift.recover(task)?),
            other => Err(Error::invalid(format!("Unknown step {other}. See --help."))),
        },
        other => Err(Error::invalid(format!("Unknown command {other}. See --help."))),
    }
}

/// Rift may have been closed. That must not stop a migration halfway.
fn say(line: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

fn main() -> ExitCode {
    let cancel = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        let _ = signal_hook::flag::register(signal, cancel.clone());
    }
    let last = std::cell::RefCell::new((Instant::now() - Duration::from_secs(1), String::new()));
    let quiet = std::io::stdout().is_terminal();
    let report = |what: &str, done: u64, total: u64| {
        let mut last = last.borrow_mut();
        // Ten a second is plenty, but always say what is new.
        if quiet || (last.1 == what && last.0.elapsed() < Duration::from_millis(100)) {
            return;
        }
        *last = (Instant::now(), what.into());
        say(&json!({ "type": "progress", "what": what, "done": done, "total": total }));
    };
    let result = arguments().and_then(|args| {
        if args.flags.iter().any(|f| f == "--help") {
            print!("{HELP}");
            return Ok(None);
        }
        run(&args, &Task::new(&cancel, &report)).map(Some)
    });
    match result {
        Ok(None) => ExitCode::SUCCESS,
        Ok(Some(data)) => {
            if quiet {
                println!("{data:#}");
            } else {
                say(&json!({ "type": "result", "data": data }));
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            if quiet {
                eprintln!("{e}");
            } else {
                say(&json!({ "type": "error", "kind": e.kind, "message": e.message }));
            }
            ExitCode::FAILURE
        }
    }
}


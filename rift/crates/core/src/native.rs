//! Native ways to play a game: ports, decompilations and recompilations,
//! including Windows builds through Wine or Proton.
//!
//! Rift links to a copy you installed, or to one it installed for you from
//! `ports`. Their saves stay apart from the emulator's.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::artwork::suffix;
use crate::emulators::host::{Host, is_executable};
use crate::launch::{Command, Problem, appimage_environment};
use crate::ports;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Runner {
    Windows,
    Linux,
    Wine,
    Proton,
}

impl Runner {
    pub fn key(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::Wine => "wine",
            Self::Proton => "proton",
        }
    }
    pub fn from_key(key: &str) -> Self {
        match key {
            "windows" => Self::Windows,
            "wine" => Self::Wine,
            "proton" => Self::Proton,
            _ => Self::Linux,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NativeVersion {
    #[ts(type = "number")]
    pub id: i64,
    #[serde(skip)]
    pub game: String,
    pub name: String,
    pub program: String,
    pub arguments: Vec<String>,
    pub runner: Runner,
    /// The Proton folder, for that runner.
    pub proton: String,
    /// The project it is, when Rift installed it.
    pub port: String,
}

/// What Windows programs can run with here.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WindowsRunner {
    pub runner: Runner,
    pub name: String,
    pub path: String,
}

pub(crate) fn steam_roots(host: &Host) -> Vec<PathBuf> {
    [
        host.home.join(".steam/steam"),
        host.data_home.join("Steam"),
        host.home
            .join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ]
    .into_iter()
    .filter_map(|p| p.canonicalize().ok())
    .collect()
}

/// Proton first, newest first, then Wine.
pub fn windows_runners(host: &Host) -> Vec<WindowsRunner> {
    if host.os == "windows" {
        return vec![WindowsRunner {
            runner: Runner::Windows,
            name: "Directly on Windows".into(),
            path: String::new(),
        }];
    }
    static LIBRARY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""path"\s+"([^"]+)""#).unwrap());
    let mut folders = vec![PathBuf::from("/usr/share/steam/compatibilitytools.d")];
    for root in steam_roots(host) {
        folders.push(root.join("compatibilitytools.d"));
        folders.push(root.join("steamapps/common"));
        let libraries =
            fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        folders.extend(
            LIBRARY
                .captures_iter(&libraries)
                .map(|c| Path::new(&c[1]).join("steamapps/common")),
        );
    }
    let mut found: Vec<PathBuf> = folders
        .iter()
        .filter_map(|f| fs::read_dir(f).ok())
        .flatten()
        .flatten()
        .filter_map(|e| e.path().canonicalize().ok())
        .filter(|p| is_executable(&p.join("proton")))
        .collect();
    found.sort();
    found.dedup();

    let name = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let version = |p: &Path| -> Vec<u32> {
        name(p)
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse().ok())
            .collect()
    };
    found.sort_by_key(|p| std::cmp::Reverse(version(p)));
    let mut runners: Vec<_> = found
        .iter()
        .map(|p| WindowsRunner {
            runner: Runner::Proton,
            name: name(p),
            path: p.to_string_lossy().into_owned(),
        })
        .collect();
    if host.find("wine").is_some() {
        runners.push(WindowsRunner {
            runner: Runner::Wine,
            name: "Wine".into(),
            path: String::new(),
        });
    }
    runners
}

/// Each Windows program gets a prefix of its own, which holds its saves.
pub fn prefix(id: i64, host: &Host) -> PathBuf {
    host.data_home.join("rift/prefixes").join(id.to_string())
}

/// Why this cannot be linked, before it is stored.
pub fn validate(version: &NativeVersion, host: &Host) -> Result<(), String> {
    let program = Path::new(&version.program);
    if version.name.trim().is_empty() {
        return Err("Give this version a name.".into());
    }
    if !program.is_absolute() || !program.is_file() {
        return Err("Choose the program that starts the game.".into());
    }
    if host.os == "windows" {
        return if version.runner == Runner::Windows && suffix(program) == "exe" {
            Ok(())
        } else {
            Err("Choose a Windows executable (.exe).".into())
        };
    }
    let windows = matches!(suffix(program).as_str(), "exe" | "bat" | "msi");
    match version.runner {
        Runner::Windows => Err("Choose Proton or Wine on Linux.".into()),
        Runner::Linux if windows => {
            Err("This is a Windows program. Choose Proton or Wine to run it.".into())
        }
        Runner::Linux if !is_executable(program) => Err(
            "This file is not marked as a program. Allow it to run in its properties first.".into(),
        ),
        Runner::Wine | Runner::Proton if !windows => {
            Err("Proton and Wine only run Windows programs.".into())
        }
        Runner::Proton
            if !windows_runners(host)
                .iter()
                .any(|r| r.runner == Runner::Proton && r.path == version.proton) =>
        {
            Err("This version of Proton is not installed.".into())
        }
        _ => Ok(()),
    }
}

/// `game` is the file of the original, for a project that is told which.
pub fn command(version: &NativeVersion, game: &Path, host: &Host) -> Result<Command, Problem> {
    validate(version, host).map_err(|why| Problem::failed(format!("{}: {why}", version.name)))?;
    let program = PathBuf::from(&version.program);
    let mut command = Command {
        directory: program.parent().unwrap_or(Path::new("/")).to_owned(),
        environment: appimage_environment(&program, host),
        arguments: version.arguments.clone(),
        name: version.name.clone(),
        program,
        exits: vec![],
    };
    if let Some(guide) = ports::port(&version.port).and_then(|p| p.guide.as_ref()) {
        guide
            .complete(&mut command, game, host)
            .map_err(|e| Problem::failed(format!("Could not prepare {}: {e}", version.name)))?;
    }
    if matches!(version.runner, Runner::Linux | Runner::Windows) {
        return Ok(command);
    }

    let prefix = prefix(version.id, host);
    windows_command(command, version.runner, &version.proton, &prefix, host)
        .map_err(Problem::failed)
}

/// Have Proton or Wine run a program of Windows.
pub fn windows_command(
    mut command: Command,
    runner: Runner,
    proton: &str,
    prefix: &Path,
    host: &Host,
) -> Result<Command, String> {
    if host.os == "windows" {
        if runner != Runner::Windows || suffix(&command.program) != "exe" {
            return Err("Choose a Windows executable (.exe).".into());
        }
        return Ok(command);
    }
    let umu = host.find("umu-run");
    if runner != Runner::Wine && umu.is_none() {
        return proton_command(command, "waitforexitandrun", proton, prefix, host);
    }
    fs::create_dir_all(prefix)
        .map_err(|e| format!("Could not create {}: {e}", prefix.display()))?;
    let prefix = prefix.to_string_lossy().into_owned();
    let mut arguments = vec![command.program.to_string_lossy().into_owned()];
    let mut set = |pairs: &[(&str, &str)]| {
        let pairs = pairs.iter();
        let pairs = pairs.map(|(k, v)| (k.to_string(), v.to_string()));
        command.environment.extend(pairs);
    };
    if runner == Runner::Wine {
        set(&[("WINEPREFIX", &prefix)]);
        command.program = host.find("wine").ok_or("Wine is not installed.")?;
    } else if let Some(umu) = umu {
        // Runs Proton inside the Steam runtime it was built for.
        set(&[
            ("WINEPREFIX", &prefix),
            ("PROTONPATH", proton),
            ("GAMEID", "umu-default"),
        ]);
        command.program = umu;
    }
    arguments.append(&mut command.arguments);
    command.arguments = arguments;
    Ok(command)
}

/// Have Proton itself run a program, without the Steam runtime around it.
/// `verb` is what Proton calls the way to do that.
pub fn proton_command(
    mut command: Command,
    verb: &str,
    proton: &str,
    prefix: &Path,
    host: &Host,
) -> Result<Command, String> {
    fs::create_dir_all(prefix)
        .map_err(|e| format!("Could not create {}: {e}", prefix.display()))?;
    // Steam does not have to run, but Proton asks where it is.
    let steam = steam_roots(host).into_iter().next().unwrap_or_default();
    command.environment.extend(
        [
            ("STEAM_COMPAT_DATA_PATH", prefix),
            ("STEAM_COMPAT_CLIENT_INSTALL_PATH", &steam),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_string_lossy().into_owned())),
    );
    let program = command.program.to_string_lossy().into_owned();
    command.arguments.splice(0..0, [verb.into(), program]);
    command.program = Path::new(proton).join("proton");
    Ok(command)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn program(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "#!/bin/sh\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn version(program: &Path, runner: Runner, proton: &Path) -> NativeVersion {
        NativeVersion {
            id: 7,
            game: "g".into(),
            name: "Port".into(),
            program: program.to_string_lossy().into(),
            arguments: vec!["--a".into()],
            runner,
            proton: proton.to_string_lossy().into(),
            port: String::new(),
        }
    }

    #[test]
    fn builds_a_command_for_each_runner() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let host = Host {
            home: home.clone(),
            data_home: home.join("data"),
            path: vec![home.join("bin")],
            ..Default::default()
        };
        let proton = home.join("data/Steam/steamapps/common/Proton 9.0");
        program(&proton.join("proton"));
        program(&home.join("data/Steam/compatibilitytools.d/GE-Proton10-4/proton"));
        program(&home.join("bin/wine"));
        let names: Vec<_> = windows_runners(&host).into_iter().map(|r| r.name).collect();
        assert_eq!(names, ["GE-Proton10-4", "Proton 9.0", "Wine"]);

        let (linux, exe) = (home.join("game"), home.join("game.exe"));
        program(&linux);
        program(&exe);
        assert_eq!(
            command(
                &version(&linux, Runner::Linux, &proton),
                Path::new("/g"),
                &host
            )
            .unwrap()
            .arguments,
            ["--a"]
        );
        assert!(
            command(
                &version(&exe, Runner::Linux, &proton),
                Path::new("/g"),
                &host
            )
            .is_err()
        );
        assert!(
            command(
                &version(&linux, Runner::Wine, &proton),
                Path::new("/g"),
                &host
            )
            .is_err()
        );
        assert!(
            command(
                &version(&exe, Runner::Proton, &home),
                Path::new("/g"),
                &host
            )
            .is_err()
        );

        let run = command(
            &version(&exe, Runner::Proton, &proton),
            Path::new("/g"),
            &host,
        )
        .unwrap();
        assert_eq!(run.program, proton.join("proton"));
        assert_eq!(
            run.arguments,
            ["waitforexitandrun", exe.to_str().unwrap(), "--a"]
        );
        let prefix = home.join("data/rift/prefixes/7");
        assert!(run.environment.contains(&(
            "STEAM_COMPAT_DATA_PATH".into(),
            prefix.to_string_lossy().into()
        )));

        program(&home.join("bin/umu-run"));
        let run = command(
            &version(&exe, Runner::Proton, &proton),
            Path::new("/g"),
            &host,
        )
        .unwrap();
        assert_eq!(
            (run.program, run.arguments[0].as_str()),
            (home.join("bin/umu-run"), exe.to_str().unwrap())
        );
    }
}

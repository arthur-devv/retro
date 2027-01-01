//! Changes to what is installed. Each runs to its end, or cleans up after
//! itself when it is cancelled.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

#[cfg(unix)]
use rustix::process::{Pid, Signal, kill_process_group};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use crate::Quiet;
use crate::appimage::Outside;

use super::host::Host;
use super::installation::Installation;
use super::payload::{self, Origin};
use super::registry::{Emulator, Release, Source};
use super::releases::{Asset, explain, fetch, latest_release};
use crate::network::Network;

const FLATHUB: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";
pub(crate) const BUSY: &str =
    "Another Rift window is installing something. Wait for it to finish, then retry.";

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// With something to tell, or empty.
    Done(String),
    Cancelled,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress {
    /// The total is 0 until it is known.
    Downloading {
        received: u64,
        total: u64,
        speed: u64,
    },
    Installing,
}

/// How far a download is, in words.
pub fn describe(received: u64, total: u64, speed: u64) -> String {
    if total == 0 {
        return "Looking up the latest release".into();
    }
    let mb = |bytes: u64| format!("{:.1}", bytes as f64 / 1e6);
    let mut text = format!("{} of {} MB", mb(received), mb(total));
    if speed > 0 {
        let left = total.saturating_sub(received).div_ceil(speed);
        text += &format!("  ·  {} MB/s  ·  ", mb(speed));
        text += &if left < 90 {
            format!("{left} s left")
        } else {
            format!("{} min left", (left + 30) / 60)
        };
    }
    text
}

pub type Cancel = watch::Receiver<bool>;

pub(crate) async fn cancelled(cancel: &mut Cancel) {
    if cancel.wait_for(|c| *c).await.is_err() {
        std::future::pending::<()>().await; // nobody is left who could
    }
}

// ── what to run ──────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub program: PathBuf,
    pub arguments: Vec<String>,
}

#[derive(Debug)]
pub enum Job {
    /// Through a package manager. One that runs as root is never interrupted.
    Commands {
        steps: Vec<Step>,
        cancellable: bool,
    },
    Download {
        id: String,
        release: Release,
    },
    Remove {
        id: String,
    },
}

fn step(program: PathBuf, arguments: &[&str], packages: &[&str]) -> Step {
    let arguments = arguments.iter().chain(packages);
    Step {
        program,
        arguments: arguments.map(|a| (*a).into()).collect(),
    }
}

impl Job {
    pub fn install(emulators: &[&Emulator], source: Source, host: &Host) -> Option<Self> {
        host.supports(source).ok()?;
        if source == Source::Upstream {
            let [emulator] = emulators else { return None };
            return Some(Self::Download {
                id: emulator.id.clone(),
                release: emulator.method(source)?.release.clone()?,
            });
        }
        let packages: Vec<_> = emulators
            .iter()
            .map(|e| e.package(source))
            .collect::<Option<_>>()?;
        Some(Self::Commands {
            steps: install_steps(&packages, source, host)?,
            cancellable: source != Source::System,
        })
    }

    pub fn update(emulator: &Emulator, installed: &Installation, host: &Host) -> Option<Self> {
        let package = installed.package.as_str();
        let steps = match installed.source {
            Source::Upstream => return Self::install(&[emulator], Source::Upstream, host),
            Source::Aur => install_steps(&[package], Source::Aur, host)?,
            Source::Flatpak => vec![flatpak("update", installed)],
            // Arch does not support updating one package on its own.
            Source::System | Source::External => return None,
        };
        Some(Self::Commands {
            steps,
            cancellable: true,
        })
    }

    pub fn remove(emulator: &Emulator, installed: &Installation, host: &Host) -> Option<Self> {
        let steps = match installed.source {
            Source::Upstream => {
                return Some(Self::Remove {
                    id: emulator.id.clone(),
                });
            }
            Source::System | Source::Aur => {
                host.supports(Source::System).ok()?;
                let pacman = host.find("pacman")?;
                let arguments = [&*pacman.to_string_lossy(), "-Rs", "--noconfirm", "--"];
                vec![step(
                    host.find("pkexec")?,
                    &arguments,
                    &[&installed.package],
                )]
            }
            // Without --delete-data, so saves in ~/.var/app stay.
            Source::Flatpak => vec![flatpak("uninstall", installed)],
            Source::External => return None,
        };
        Some(Self::Commands {
            steps,
            cancellable: false,
        })
    }

    pub fn can_cancel(&self) -> bool {
        match self {
            Self::Commands { cancellable, .. } => *cancellable,
            Self::Download { .. } => true,
            Self::Remove { .. } => false,
        }
    }

    pub async fn run(
        self,
        host: &Host,
        network: &dyn Network,
        cancel: Cancel,
        progress: &(dyn Fn(Progress) + Send + Sync),
    ) -> Outcome {
        match self {
            Self::Commands { steps, cancellable } => {
                progress(Progress::Installing);
                run_steps(steps, cancellable, cancel).await
            }
            Self::Download { id, release } => {
                download(&id, &release, host, network, cancel, progress).await
            }
            Self::Remove { id } => {
                progress(Progress::Installing);
                let Ok(_lock) = payload::lock(&host.store) else {
                    return Outcome::Failed(BUSY.into());
                };
                match payload::remove(&host.store, &id) {
                    Ok(false) => Outcome::Done(String::new()),
                    Ok(true) => Outcome::Done(format!(
                        "Files it saved were kept in {}.",
                        payload::app(&host.store, &id).display()
                    )),
                    Err(why) => Outcome::Failed(why),
                }
            }
        }
    }
}

fn install_steps(packages: &[&str], source: Source, host: &Host) -> Option<Vec<Step>> {
    host.supports(source).ok()?;
    let steps = match source {
        Source::System => {
            let pacman = host.find("pacman")?;
            let arguments = [
                &*pacman.to_string_lossy(),
                "-S",
                "--needed",
                "--noconfirm",
                "--",
            ];
            vec![step(host.find("pkexec")?, &arguments, packages)]
        }
        // The helper builds as the user and only installs through pkexec.
        Source::Aur => {
            let arguments = ["-S", "--needed", "--noconfirm", "--sudo", "pkexec", "--"];
            vec![step(host.aur_helper()?, &arguments, packages)]
        }
        // The user's own installation, which never needs an administrator.
        Source::Flatpak => {
            let flatpak = host.find("flatpak")?;
            let remote = [
                "remote-add",
                "--user",
                "--if-not-exists",
                "flathub",
                FLATHUB,
            ];
            let install = [
                "install",
                "--user",
                "--noninteractive",
                "--assumeyes",
                "flathub",
            ];
            vec![
                step(flatpak.clone(), &remote, &[]),
                step(flatpak, &install, packages),
            ]
        }
        Source::Upstream | Source::External => return None,
    };
    Some(steps)
}

fn flatpak(action: &str, installed: &Installation) -> Step {
    let place = if installed.per_user {
        "--user"
    } else {
        "--system"
    };
    step(
        installed.program.clone(),
        &[action, place, "--noninteractive", "--assumeyes"],
        &[&installed.package],
    )
}

// ── package managers ─────────────────────────────────────────────────

async fn run_steps(steps: Vec<Step>, cancellable: bool, mut cancel: Cancel) -> Outcome {
    // Into a file, not a pipe: a pacman that outlives Rift must not be
    // stopped by output nobody reads any more.
    let Ok(mut output) = tempfile::tempfile() else {
        return Outcome::Failed("Could not create a temporary file.".into());
    };
    for Step { program, arguments } in steps {
        if cancellable && *cancel.borrow() {
            return Outcome::Cancelled;
        }
        let name = program
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let start = || {
            output.set_len(0)?;
            (&output).seek(SeekFrom::Start(0))?;
            let mut process = tokio::process::Command::new(&program);
            process
                .outside()
                .args(&arguments)
                .env("LC_ALL", "C.UTF-8")
                .stdin(Stdio::null())
                .stdout(output.try_clone()?)
                .stderr(output.try_clone()?)
                .quiet();
            #[cfg(unix)]
            process
                // Its own group, so cancelling reaches what it started.
                .process_group(0);
            process.spawn()
        };
        let mut child = match start() {
            Ok(child) => child,
            Err(e) => return Outcome::Failed(format!("Could not start {name}: {e}")),
        };
        #[cfg(unix)]
        let group = child.id().and_then(|id| Pid::from_raw(id as i32));
        #[cfg(unix)]
        let signal = |signal| {
            if let Some(group) = group {
                let _ = kill_process_group(group, signal);
            }
        };
        let status = tokio::select! {
            status = child.wait() => status,
            () = cancelled(&mut cancel), if cancellable => {
                #[cfg(windows)]
                let _ = child.kill().await;
                #[cfg(unix)]
                {
                    signal(Signal::INT);
                    if tokio::time::timeout(Duration::from_secs(10), child.wait()).await.is_err() {
                        signal(Signal::TERM);
                        let _ = child.wait().await;
                    }
                }
                return Outcome::Cancelled;
            }
        };
        let code = status.ok().and_then(|s| s.code()).unwrap_or(-1);
        if code != 0 {
            return Outcome::Failed(explain_failure(&name, code, &tail(&mut output)));
        }
    }
    Outcome::Done(String::new())
}

fn tail(file: &mut File) -> String {
    let size = file.metadata().map_or(0, |m| m.len());
    let mut bytes = Vec::new();
    let _ = file.seek(SeekFrom::Start(size.saturating_sub(16 * 1024)));
    let _ = file.read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

fn explain_failure(name: &str, code: i32, output: &str) -> String {
    let says = |texts: &[&str]| texts.iter().any(|t| output.contains(t));
    // pkexec reserves the first two for itself.
    if name == "pkexec" && code == 126 {
        return "Permission was not given, so nothing was changed.".into();
    }
    if name == "pkexec" && code == 127 {
        return "Permission could not be requested. Check that a polkit agent is running.".into();
    }
    if says(&["unable to lock database"]) {
        return "Another package manager is running. Wait for it to finish, then retry.".into();
    }
    if says(&[
        "target not found",
        "failed retrieving file",
        "failed to retrieve some files",
    ]) {
        return "Your package lists are out of date. Update your system with pacman -Syu, then retry."
            .into();
    }
    if says(&["breaks dependency"]) {
        return "Another package needs it, so it was not removed.".into();
    }
    let lines = || output.lines().rev().filter(|l| !l.trim().is_empty());
    let last = lines()
        .find(|l| l.to_lowercase().contains("error"))
        .or_else(|| lines().next());
    match last {
        Some(line) => {
            let line: String = line.trim().chars().take(200).collect();
            format!("{name} failed: {line}")
        }
        None => format!("{name} exited with status {code}."),
    }
}

// ── official releases ────────────────────────────────────────────────

async fn download(
    id: &str,
    release: &Release,
    host: &Host,
    network: &dyn Network,
    mut cancel: Cancel,
    progress: &(dyn Fn(Progress) + Send + Sync),
) -> Outcome {
    let store = &host.store;
    let root = payload::root(store, id);
    if fs::create_dir_all(&root).is_err() {
        return Outcome::Failed(format!("Could not write to {}.", store.display()));
    }
    let Ok(_lock) = payload::lock(store) else {
        return Outcome::Failed(BUSY.into());
    };
    payload::clear_downloads(store, id);
    let folder = tempfile::Builder::new()
        .prefix("download-")
        .tempdir_in(&root)
        .and_then(|folder| fs::create_dir(folder.path().join("app")).map(|()| folder));
    let outcome = match folder {
        Err(_) => Outcome::Failed(format!("Could not write to {}.", root.display())),
        Ok(folder) => {
            let staged = tokio::select! {
                staged = stage(id, release, host, network, folder.path(), progress) => Some(staged),
                () = cancelled(&mut cancel) => None,
            };
            // From here on it is only moved into place.
            match staged {
                None => Outcome::Cancelled,
                Some(Err(why)) => Outcome::Failed(why),
                Some(Ok(asset)) => {
                    let executable = match release.member.as_str() {
                        "" => format!("{id}.AppImage"),
                        member => member.into(),
                    };
                    let origin = Origin {
                        version: asset.version,
                        published: asset.published,
                        asset: asset.name,
                        sha256: asset.sha256,
                    };
                    let staged = folder.path().join("app");
                    match payload::commit(store, id, &staged, &executable, origin) {
                        Ok(()) => Outcome::Done(String::new()),
                        Err(why) => Outcome::Failed(why),
                    }
                }
            }
        }
    };
    // Gone unless the emulator, or an older version of it, is there.
    let _ = fs::remove_dir(&root);
    outcome
}

/// Download, verify and unpack into `folder/app`.
async fn stage(
    id: &str,
    release: &Release,
    host: &Host,
    network: &dyn Network,
    folder: &Path,
    progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<Asset, String> {
    progress(Progress::Downloading {
        received: 0,
        total: 0,
        speed: 0,
    });
    let asset = latest_release(network, release).await?;
    // Room for the download and an unpacked copy of it.
    if crate::available_space(folder).is_some_and(|bytes| bytes < asset.size.saturating_mul(3)) {
        return Err(format!(
            "Not enough free space in {}.",
            host.store.display()
        ));
    }
    // A fixed name, so nothing in the release decides a path here.
    let path = match release.member.as_str() {
        "" => folder.join("app").join(format!("{id}.AppImage")),
        _ => folder.join("archive"),
    };
    let mut file =
        File::create(&path).map_err(|_| format!("Could not write to {}.", folder.display()))?;
    receive(&asset, network, &mut file, progress).await?;
    drop(file);

    progress(Progress::Installing);
    if !release.member.is_empty() {
        let app = folder.join("app");
        unpack(&path, &app, host).await?;
        #[cfg(windows)]
        {
            crate::projects::program::flatten(&app).map_err(|e| e.to_string())?;
            crate::projects::program::tidy(&app, false)?;
            if crate::projects::program::form(&app.join(&release.member))
                != crate::projects::program::Form::Windows
            {
                return Err("The release does not contain the expected Windows executable.".into());
            }
        }
        if !release.inner.is_empty() {
            let inner = app.join(&release.inner);
            unpack(&inner, &app, host).await?;
            let _ = fs::remove_file(inner);
        }
    }
    Ok(asset)
}

pub(crate) async fn receive(
    asset: &Asset,
    network: &dyn Network,
    file: &mut File,
    progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<(), String> {
    let unsaved = |e| format!("Could not save the download: {e}");
    let mut reply = fetch(network, asset.url.clone()).await?;
    let mut hash = Sha256::new();
    let (mut received, mut measured, mut speed) = (0, 0, 0.0);
    let mut clock = Instant::now();
    let report = |received, speed| {
        progress(Progress::Downloading {
            received,
            total: asset.size,
            speed: speed as u64,
        });
    };
    report(0, 0.0);
    while let Some(piece) = reply.body.recv().await {
        let piece = piece.map_err(|e| explain(e, asset.url.host_str().unwrap_or_default()))?;
        received += piece.len() as u64;
        if received > asset.size {
            return Err("The download is larger than its release says.".into());
        }
        file.write_all(&piece).map_err(unsaved)?;
        hash.update(&piece);
        // Smoothed, or the remaining time jumps about with every piece.
        let elapsed = clock.elapsed();
        if elapsed >= Duration::from_millis(250) {
            let current = (received - measured) as f64 / elapsed.as_secs_f64();
            speed = if speed > 0.0 {
                0.8 * speed + 0.2 * current
            } else {
                current
            };
            measured = received;
            clock = Instant::now();
            report(received, speed);
        }
    }
    file.sync_all().map_err(unsaved)?;
    if received != asset.size {
        return Err("The download is incomplete. Retry to start again.".into());
    }
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if digest != asset.sha256 {
        return Err(
            "The download does not match its published checksum, so it was deleted.".into(),
        );
    }
    Ok(())
}

pub(crate) async fn unpack(archive: &Path, target: &Path, host: &Host) -> Result<(), String> {
    let mut start = [0; 2];
    let zip = File::open(archive)
        .and_then(|mut f| f.read_exact(&mut start))
        .is_ok()
        && start == *b"PK";
    // GNU tar unpacks everything but zip.
    let tar = host
        .find("bsdtar")
        .or_else(|| host.find("tar").filter(|_| cfg!(windows) || !zip));
    let mut command = if let Some(tar) = tar {
        let mut command = tokio::process::Command::new(tar);
        command.arg("-xf").arg(archive).arg("-C").arg(target);
        command
    } else if let Some(unzip) = host.find("unzip").filter(|_| zip) {
        let mut command = tokio::process::Command::new(unzip);
        command.arg("-q").arg(archive).arg("-d").arg(target);
        command
    } else {
        return Err("Install bsdtar to unpack this download, then retry.".into());
    };
    let status = command
        .outside()
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .quiet()
        .status()
        .await;
    match status {
        Ok(status) if status.success() => Ok(()),
        _ => Err("Could not unpack the download.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explains_what_went_wrong() {
        let locked = "error: failed to init transaction (unable to lock database)";
        for (name, code, output, expected) in [
            ("pkexec", 126, "", "Permission was not given"),
            ("pkexec", 127, "", "polkit"),
            ("pkexec", 1, locked, "Another package manager"),
            ("pkexec", 1, "error: target not found: x", "pacman -Syu"),
            (
                "flatpak",
                1,
                "Working\nerror: No remote\n",
                "flatpak failed: error: No remote",
            ),
            ("paru", 1, "a\nb\n\n", "paru failed: b"),
            ("paru", 3, "", "paru exited with status 3."),
        ] {
            let text = explain_failure(name, code, output);
            assert!(text.contains(expected), "{text}");
        }
    }
}

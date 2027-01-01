//! From a file on GitHub to a program that can start: download, compare,
//! unpack, look at what is really in there, and only then put it in place.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, BufReader};
use url::Url;

use super::builds::System;
use super::github;
use super::identify::{self, Xdvdfs};
use super::manifest::Input;
use super::program::{Form, flatten, form, guess, needed_glibc, own_glibc, runs_on, tidy};
use super::sandbox;
#[cfg(unix)]
use super::sandbox::MISSING;
use super::setup::{Installed, NO_RUNNER, Setup, place_of, read_manifest, root, slug};
use super::{Project, store};
use crate::Quiet;
use crate::appimage::Outside;
use crate::emulators::host::Host;
use crate::emulators::jobs::{BUSY, Cancel, Progress, cancelled, receive, unpack};
use crate::emulators::payload::{self, Origin};
use crate::emulators::releases::Asset;
use crate::native::{Runner, proton_command, windows_command};
use crate::network::Network;
use crate::ports::copy::{Verdict, hex};

/// How a job went that was not simply done.
#[derive(Debug, Clone, PartialEq)]
pub enum Stop {
    Cancelled,
    Failed(String),
    /// The project says one of your files is not right.
    Input(String, String),
}

impl From<String> for Stop {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}
impl From<&str> for Stop {
    fn from(why: &str) -> Self {
        Self::Failed(why.into())
    }
}

type Report<'a> = &'a (dyn Fn(Progress) + Send + Sync);

fn asset(project: &Project, file: &github::File) -> Result<Asset, String> {
    let url = Url::parse(&file.url).ok();
    let url = url.filter(|u| u.scheme() == "https" && u.host_str() == Some("github.com"));
    Ok(Asset {
        version: project.version.clone(),
        published: project.published.clone(),
        name: file.name.clone(),
        url: url.ok_or("The release information is not what Rift expects.")?,
        size: file.size,
        sha256: file.sha256.clone(),
    })
}

fn has_room(folder: &Path, bytes: u64) -> bool {
    crate::available_space(folder).is_some_and(|space| space >= bytes)
}

/// Install a project, or replace what is installed with its present release.
/// Your files, settings and saves of the old version go with it.
pub async fn install(
    project: &Project,
    system: System,
    host: &Host,
    network: &dyn Network,
    mut cancel: Cancel,
    progress: Report<'_>,
) -> Result<(), Stop> {
    if let Some(why) = project.refusal(system) {
        return Err(why.into());
    }
    let file = project.file(system).ok_or("It has no build for this.")?;
    let asset = asset(project, file)?;
    let store = store(host);
    let old = super::setup::installed(host).remove(&project.repository.id);
    let slug = old.as_ref().map_or_else(
        || slug(&project.repository.name, project.repository.id),
        |o| o.slug.clone(),
    );
    let root = root(host, &slug);
    fs::create_dir_all(&root)
        .map_err(|e| format!("Could not write to {}: {e}", store.display()))?;
    let _lock = payload::lock(&store).map_err(|_| BUSY)?;
    payload::clear_downloads(&store, &slug);
    let folder = tempfile::Builder::new()
        .prefix("download-")
        .tempdir_in(&root)
        .map_err(|e| format!("Could not write to {}: {e}", root.display()))?;

    let result = async {
        let staged = tokio::select! {
            staged = stage(project, &asset, system, host, network, folder.path(), progress) => staged?,
            () = cancelled(&mut cancel) => return Err(Stop::Cancelled),
        };
        let app = folder.path().join("app");
        let kept = folder.path().join("kept");
        if let Some(old) = &old {
            set_aside(old, &kept, host)?;
        }
        let origin = Origin {
            version: project.version.clone(),
            published: project.published.clone(),
            asset: asset.name.clone(),
            sha256: asset.sha256.clone(),
        };
        let mut setup = old.map(|o| o.setup).unwrap_or_default();
        setup.repository = project.repository.id;
        setup.name = project.repository.name.clone();
        setup.title = staged.title;
        setup.published = project.published.clone();
        setup.system = system;
        setup.image = staged.image;
        payload::commit(&store, &slug, &app, &staged.program, origin)?;
        // Only now, so they do not count as part of the release.
        copy_over(&kept, &root.join("app"))?;
        setup.write(&root)?;
        Ok(())
    }
    .await;
    drop(folder);
    // Gone unless something is installed in it.
    let _ = fs::remove_dir(&root);
    result
}

struct Staged {
    /// Below the program folder.
    program: String,
    title: String,
    image: bool,
}

/// Settings and saves the project keeps among its programs. An update must
/// not replace them with the ones it ships.
fn set_aside(old: &Installed, kept: &Path, host: &Host) -> Result<(), String> {
    let app = old.app(host);
    let paths = old.paths(host);
    let configs = old.manifest.iter().flat_map(|m| &m.config);
    let configs = configs.filter_map(|c| paths.first(&c.file));
    let place = old.saves(host);
    let saves = place.files();
    let saves = saves
        .iter()
        .map(|(root, file)| place.roots[*root].folder.join(file));
    for file in configs.chain(saves).filter(|f| f.is_file()) {
        let Ok(relative) = file.strip_prefix(&app) else {
            continue;
        };
        let target = kept.join(relative);
        fs::create_dir_all(target.parent().unwrap_or(kept))
            .and_then(|()| fs::copy(&file, &target))
            .map_err(|e| format!("Could not keep {}: {e}", file.display()))?;
    }
    Ok(())
}

fn copy_over(kept: &Path, app: &Path) -> Result<(), String> {
    for entry in walkdir::WalkDir::new(kept).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let target = app.join(entry.path().strip_prefix(kept).unwrap_or(Path::new("")));
        let _ = fs::remove_file(&target); // it may be a link
        fs::create_dir_all(target.parent().unwrap_or(app))
            .and_then(|()| fs::rename(entry.path(), &target))
            .map_err(|e| format!("Could not keep {}: {e}", target.display()))?;
    }
    Ok(())
}

async fn stage(
    project: &Project,
    asset: &Asset,
    system: System,
    host: &Host,
    network: &dyn Network,
    folder: &Path,
    progress: Report<'_>,
) -> Result<Staged, Stop> {
    if !has_room(folder, asset.size.saturating_mul(3)) {
        return Err(format!("Not enough free space in {}.", store(host).display()).into());
    }
    let app = folder.join("app");
    let download = folder.join("download");
    fs::create_dir(&app).map_err(|e| e.to_string())?;
    let mut file = File::create(&download).map_err(|e| e.to_string())?;
    receive(asset, network, &mut file, progress).await?;
    drop(file);
    progress(Progress::Installing);

    let mut image = false;
    let alone = form(&download);
    match alone {
        Form::AppImage => {
            unpack_image(&download, folder, host).await?;
            image = true;
        }
        Form::Foreign(why) => return Err(why.into()),
        Form::Linux | Form::Windows | Form::Script => {
            if cfg!(windows) && !super::manifest::inside(&asset.name) {
                return Err("Invalid Windows executable name.".into());
            }
            fs::rename(&download, app.join(plain_name(&asset.name))).map_err(|e| e.to_string())?;
        }
        _ => {
            unpack(&download, &app, host).await?;
            let _ = fs::remove_file(&download);
            image = unpack_inner(folder, system, host).await?;
        }
    }
    flatten(&app).map_err(|e| e.to_string())?;
    tidy(&app, image)?;

    let manifest = match read_manifest(&app) {
        Some(manifest) => Some(manifest?),
        None => None,
    };
    if cfg!(windows) && manifest.as_ref().is_some_and(|m| m.prepare.is_some()) {
        return Err(WINDOWS_SETUP.into());
    }
    let title = manifest.as_ref().map(|m| m.name.trim().to_owned());
    let title = title
        .filter(|t| !t.is_empty())
        .unwrap_or(project.title.clone());
    let named = manifest.iter().flat_map(|m| &m.start.program);
    let named = named.filter_map(|p| {
        if image && p.to_lowercase().ends_with(".appimage") {
            return Some(app.join("AppRun"));
        }
        // Anything but a place in the release does not count here.
        let path = p.strip_prefix("{install}/").unwrap_or(p);
        super::manifest::inside(path).then(|| app.join(path))
    });
    let mut program = named
        .into_iter()
        .find(|p| p.is_file() && runs_on(form(p), system));
    if program.is_none() && image && app.join("AppRun").is_file() {
        program = Some(app.join("AppRun"));
    }
    let names = [project.repository.short_name(), &title];
    let program = program
        .or_else(|| guess(&app, system, &names))
        .ok_or("There is no program for this computer in the download.")?;
    // A link inside is as good as the file it leads to.
    let program = program.canonicalize().map_err(|e| e.to_string())?;
    let home = app.canonicalize().map_err(|e| e.to_string())?;
    let relative = program
        .strip_prefix(&home)
        .map_err(|_| "The program is not in the download.")?;
    if system == System::Linux
        && let (Some(needed), Some(own)) = (needed_glibc(&program), own_glibc())
        && needed > own
    {
        return Err(format!(
            "It needs glibc {}.{}, and this system has {}.{}.",
            needed.0, needed.1, own.0, own.1
        )
        .into());
    }
    if system == System::Windows && crate::native::windows_runners(host).is_empty() {
        return Err(NO_RUNNER.into());
    }
    Ok(Staged {
        program: relative
            .to_str()
            .ok_or("The program has a strange name.")?
            .into(),
        title,
        image,
    })
}

const WINDOWS_SETUP: &str = "This project needs a sandboxed setup program. On Windows, set it up separately and link its executable as a native version.";

/// A file name that is nothing but one.
fn plain_name(name: &str) -> String {
    let kept = name.chars().filter(|c| !matches!(c, '/' | '\\' | '\0'));
    let name: String = kept.collect();
    if name.starts_with('.') || name.is_empty() {
        "game".into()
    } else {
        name
    }
}

/// Some archives hold nothing but another archive, or an AppImage.
async fn unpack_inner(folder: &Path, system: System, host: &Host) -> Result<bool, Stop> {
    let app = folder.join("app");
    flatten(&app).map_err(|e| e.to_string())?;
    if app.join(super::setup::MANIFEST).exists() && system == System::Windows {
        return Ok(false);
    }
    let files: Vec<PathBuf> = fs::read_dir(&app)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    let images: Vec<_> = files.iter().filter(|p| form(p) == Form::AppImage).collect();
    if let ([image], System::Linux) = (images.as_slice(), system) {
        let aside = folder.join("inner");
        fs::rename(image, &aside).map_err(|e| e.to_string())?;
        // What came beside it, such as the setup file, goes on top.
        let beside = folder.join("beside");
        fs::rename(&app, &beside).map_err(|e| e.to_string())?;
        fs::create_dir(&app).map_err(|e| e.to_string())?;
        unpack_image(&aside, folder, host).await?;
        for entry in fs::read_dir(&beside).into_iter().flatten().flatten() {
            let target = app.join(entry.file_name());
            if target.symlink_metadata().is_err() {
                fs::rename(entry.path(), target).map_err(|e| e.to_string())?;
            }
        }
        return Ok(true);
    }
    let packed = |p: &PathBuf| {
        let name = p.to_string_lossy().to_lowercase();
        [
            ".zip", ".7z", ".tar", ".tar.gz", ".tgz", ".tar.xz", ".tar.zst", ".tar.bz2",
        ]
        .iter()
        .any(|end| name.ends_with(end))
    };
    if let [only] = files.as_slice()
        && packed(only)
        && fs::read_dir(&app).is_ok_and(|d| d.count() == 1)
    {
        let aside = folder.join("inner");
        fs::rename(only, &aside).map_err(|e| e.to_string())?;
        unpack(&aside, &app, host).await?;
        let _ = fs::remove_file(aside);
    }
    Ok(false)
}

#[cfg(windows)]
async fn unpack_image(_: &Path, _: &Path, _: &Host) -> Result<(), Stop> {
    Err("AppImages require Linux.".into())
}

/// An AppImage unpacks itself, which means running it. It gets to see nothing
/// but the folder it writes to.
#[cfg(unix)]
async fn unpack_image(image: &Path, folder: &Path, host: &Host) -> Result<(), Stop> {
    use std::os::unix::fs::PermissionsExt;
    let place = folder.join("image");
    fs::create_dir(&place).map_err(|e| e.to_string())?;
    let program = place.join("x.AppImage");
    fs::rename(image, &program)
        .and_then(|()| fs::set_permissions(&program, fs::Permissions::from_mode(0o700)))
        .map_err(|e| e.to_string())?;
    let sandbox = sandbox::Box {
        host,
        writable: vec![place.clone()],
        readable: vec![],
        instead: vec![],
        network: false,
        folder: place.clone(),
    };
    let mut command = sandbox.command(&program, &["--appimage-extract".into()])?;
    command.stdout(Stdio::null()).stderr(Stdio::null());
    let status = command.status().await.map_err(|_| MISSING)?;
    // DwarFS images call their folder differently.
    let unpacked = ["squashfs-root", "AppDir"].map(|n| place.join(n));
    let unpacked = unpacked.into_iter().find(|p| p.is_dir());
    let Some(unpacked) = unpacked.filter(|_| status.success()) else {
        return Err("Could not unpack the AppImage.".into());
    };
    let app = folder.join("app");
    // A folder may be a link to where it was unpacked.
    let unpacked = unpacked.canonicalize().map_err(|e| e.to_string())?;
    if !unpacked.starts_with(&place.canonicalize().map_err(|e| e.to_string())?) {
        return Err("Could not unpack the AppImage.".into());
    }
    fs::remove_dir(&app)
        .and_then(|()| fs::rename(&unpacked, &app))
        .map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(place);
    Ok(())
}

pub fn remove(installed: &Installed, host: &Host) -> Result<bool, String> {
    let store = store(host);
    let _lock = payload::lock(&store).map_err(|_| BUSY)?;
    let kept = payload::remove(&store, &installed.slug)?;
    let root = root(host, &installed.slug);
    // Nothing of yours is in an empty folder.
    let _ = fs::remove_dir(root.join("data"));
    let data = root.join("data").exists() || root.join("prefix").exists();
    if !kept && !data {
        let _ = fs::remove_file(root.join("setup.json"));
        let _ = fs::remove_dir(&root);
    }
    Ok(kept || data)
}

// ── setting up ───────────────────────────────────────────────────────

/// Put your files where the project wants them, and let it do its own part.
/// `say` is told what it does and how far that is.
pub async fn prepare(
    installed: &Installed,
    game: &str,
    host: &Host,
    mut cancel: Cancel,
    say: &(dyn Fn(Option<f64>, &str) + Send + Sync),
) -> Result<Vec<String>, Stop> {
    if cfg!(windows)
        && installed
            .manifest
            .as_ref()
            .is_some_and(|m| m.prepare.is_some())
    {
        return Err(WINDOWS_SETUP.into());
    }
    let mut notes = Vec::new();
    let app = installed.app(host);
    for (input, _) in installed.asked(game) {
        let Some(own) = installed.setup.inputs.get(&input.id) else {
            continue;
        };
        if !own.exists() {
            continue; // what is needed was asked for before
        }
        say(None, &format!("Checking {}", input.label));
        let check = Installed::check(input, own);
        if check.verdict == Verdict::Refused {
            return Err(Stop::Input(input.id.clone(), check.text));
        }
        let (wanted, own_file) = (input.clone(), own.clone());
        let place = place_of(input, own).map(|p| app.join(p));
        let quit = cancel.clone();
        let work = move || place_input(&wanted, &own_file, place.as_deref(), &quit);
        let note = tokio::task::spawn_blocking(work)
            .await
            .map_err(|e| e.to_string())??;
        notes.extend(note);
        if *cancel.borrow() {
            return Err(Stop::Cancelled);
        }
    }
    let Some(step) = installed.step(host)? else {
        return Ok(notes);
    };
    if !has_room(&app, 1024 * 1024 * 1024) {
        return Err("Setting it up needs at least 1 GB of free space.".into());
    }
    let paths = installed.paths(host);
    let scratch = root(host, &installed.slug).join("scratch");
    let _ = fs::remove_dir_all(&scratch);
    for folder in [&paths.data, &scratch] {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let mut writable = vec![paths.install.clone(), paths.data.clone(), scratch.clone()];
    let mut readable: Vec<PathBuf> = Vec::new();
    let mut instead = Vec::new();
    for own in installed.setup.inputs.values().filter(|p| p.exists()) {
        // The parts of a disc are beside its sheet.
        let parts = identify::tracks(own);
        readable.extend(parts.into_iter().filter(|p| p != own && p.exists()));
        readable.push(own.clone());
    }
    let mut command = crate::launch::Command {
        program: step.program.clone(),
        arguments: step.arguments,
        environment: step.environment,
        directory: step.program.parent().unwrap_or(&app).to_owned(),
        ..Default::default()
    };
    let temporary = if step.windows {
        super::manifest::windows_path(&scratch)
    } else {
        scratch.to_string_lossy().into_owned()
    };
    for name in ["TMPDIR", "TEMP", "TMP"] {
        command.environment.push((name.into(), temporary.clone()));
    }
    if step.windows {
        let (runner, proton) = installed.runner(host).ok_or(NO_RUNNER)?;
        let prefix = installed.prefix(host);
        // The Steam runtime makes a sandbox itself, which this one does not
        // allow. Building something can do without it.
        command = if runner == Runner::Proton {
            get_proton_ready(&proton, &prefix, host).await?;
            // The other ways lose what the program says.
            proton_command(command, "runinprefix", &proton, &prefix, host)?
        } else {
            windows_command(command, runner, &proton, &prefix, host)?
        };
        writable.push(prefix);
        readable.extend(Some(PathBuf::from(&proton)).filter(|p| p.is_dir()));
        readable.extend(Installed::steam(host));
        // Proton locks itself with a file among its own, which stay as they are.
        let lock = Path::new(&proton).join("dist.lock");
        if lock.is_file() {
            let own = scratch.join("proton.lock");
            File::create(&own).map_err(|e| e.to_string())?;
            instead.push((own, lock));
        }
    }
    let sandbox = sandbox::Box {
        host,
        writable,
        readable,
        instead,
        network: step.network,
        folder: command.directory.clone(),
    };
    say(None, label(installed));
    let mut process = sandbox.command(&command.program, &command.arguments)?;
    process
        .envs(command.environment)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let log = root(host, &installed.slug).join("setup.log");
    let outcome = follow(process, installed, &log, &mut cancel, say).await;
    let _ = fs::remove_dir_all(&scratch);
    let prefix = installed.prefix(host);
    if step.windows
        && outcome.is_err()
        && !prefix.join("pfx/system.reg").exists()
        && !prefix.join("system.reg").exists()
        && !matches!(outcome, Err(Stop::Cancelled))
    {
        // Whatever number it ended with, it is not the project's.
        return Err(format!(
            "Proton could not start its setup. {} says more.",
            log.display()
        )
        .into());
    }
    outcome?;
    let prepare = installed.manifest.as_ref().and_then(|m| m.prepare.as_ref());
    let missing = prepare.into_iter().flat_map(|p| &p.done);
    let missing = missing.filter(|d| !paths.resolve(d).is_some_and(|p| p.exists()));
    if missing.count() > 0 {
        return Err("Its setup finished, but the files it makes are not there.".into());
    }
    Ok(notes)
}

/// Proton finishes its own files the first time it runs, which it cannot in
/// the sandbox, and makes the prefix. Let it do that before anything of the
/// project runs.
async fn get_proton_ready(proton: &str, prefix: &Path, host: &Host) -> Result<(), Stop> {
    let made = |name: &str| Path::new(proton).join(name).exists();
    let fixed = !made("steampipe_fixups.json") || made("files/steampipe_fixups_mtime");
    let own = fs::read_to_string(Path::new(proton).join("proton")).unwrap_or_default();
    let current = fs::read_to_string(prefix.join("version"))
        .is_ok_and(|v| !v.trim().is_empty() && own.contains(&format!("\"{}\"", v.trim())));
    if made("dist.lock") && fixed && current {
        return Ok(());
    }
    let nothing = crate::launch::Command {
        program: "cmd".into(),
        arguments: vec!["/c".into(), "exit".into()],
        ..Default::default()
    };
    let command = proton_command(nothing, "waitforexitandrun", proton, prefix, host)?;
    let mut process = tokio::process::Command::new(&command.program);
    process
        .outside()
        .args(&command.arguments)
        .envs(command.environment)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let longest = std::time::Duration::from_secs(300);
    match tokio::time::timeout(longest, process.status()).await {
        Ok(Ok(_)) => Ok(()),
        _ => Err("Proton does not start. Play a Windows game with it in Steam first.".into()),
    }
}

fn label(installed: &Installed) -> &str {
    let prepare = installed.manifest.as_ref().and_then(|m| m.prepare.as_ref());
    let label = prepare.map(|p| p.label.as_str()).unwrap_or_default();
    if label.is_empty() {
        "Setting up"
    } else {
        label
    }
}

/// Listen to what the step prints until it ends.
async fn follow(
    mut process: tokio::process::Command,
    installed: &Installed,
    log: &Path,
    cancel: &mut Cancel,
    say: &(dyn Fn(Option<f64>, &str) + Send + Sync),
) -> Result<(), Stop> {
    // Everything it says, for when it goes wrong.
    let mut log = File::create(log).ok();
    let mut room = 8 * 1024 * 1024_usize;
    let mut child = process
        .spawn()
        .map_err(|e| format!("Could not start its setup: {e}"))?;
    let (sender, mut lines) = tokio::sync::mpsc::channel::<String>(64);
    let out = child
        .stdout
        .take()
        .map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Send + Unpin>);
    let err = child
        .stderr
        .take()
        .map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Send + Unpin>);
    for stream in [out, err].into_iter().flatten() {
        let sender = sender.clone();
        tokio::spawn(async move {
            let mut stream = BufReader::new(stream);
            let mut line = Vec::new();
            // A line without an end must not fill the memory.
            loop {
                line.clear();
                let mut part = tokio::io::AsyncReadExt::take(&mut stream, 64 * 1024);
                match part.read_until(b'\n', &mut line).await {
                    Ok(0) | Err(_) => return,
                    Ok(_) => {}
                }
                let text = spoken(&line).trim().to_owned();
                if !text.is_empty() && sender.send(text).await.is_err() {
                    return;
                }
            }
        });
    }
    drop(sender);
    let mut last = Vec::<String>::new();
    let mut wrong = None;
    let status = loop {
        tokio::select! {
            line = lines.recv() => match line {
                Some(line) => {
                    if let Some(log) = log.as_mut().filter(|_| room > line.len()) {
                        room -= line.len();
                        let _ = writeln!(log, "{line}");
                    }
                    match said(&line) {
                    Said::Progress(part, text) => {
                        let text = if text.is_empty() { label(installed) } else { &text };
                        say(Some(part), text);
                    }
                    Said::Wrong(id, why) => wrong = Some((id, why)),
                    Said::Other => {
                        last.push(line.chars().take(300).collect());
                        if last.len() > 10 {
                            last.remove(0);
                        }
                    }
                }}
                None => break child.wait().await,
            },
            () = cancelled(cancel) => {
                // The sandbox ends with everything in it.
                let _ = child.kill().await;
                return Err(Stop::Cancelled);
            }
        }
    };
    let code = status.map_err(|e| e.to_string())?.code();
    if code == Some(0) {
        return Ok(());
    }
    if let Some((id, why)) = wrong
        && installed
            .manifest
            .as_ref()
            .is_some_and(|m| m.input(&id).is_some())
    {
        let why = if why.is_empty() {
            "The project does not accept this file.".into()
        } else {
            why
        };
        return Err(Stop::Input(id, why));
    }
    let known = code.and_then(|c| {
        let codes = &installed.manifest.as_ref()?.exit_codes;
        codes.get(&c.to_string()).filter(|t| *t != "ok").cloned()
    });
    Err(Stop::Failed(known.unwrap_or_else(|| {
        let code = code.map_or("without a status".into(), |c| format!("with status {c}"));
        format!("Its setup stopped {code}.\n{}", last.join("\n"))
    })))
}

/// Programs for Windows often write in its old alphabet.
fn spoken(line: &[u8]) -> String {
    let old = |b: &u8| match b {
        0x85 => '\u{2026}',
        0x91 | 0x92 => '\'',
        0x93 | 0x94 => '"',
        0x96 | 0x97 => '-',
        b => char::from(*b),
    };
    match std::str::from_utf8(line) {
        Ok(text) => text.into(),
        Err(_) => line.iter().map(old).collect(),
    }
}

enum Said {
    Progress(f64, String),
    Wrong(String, String),
    Other,
}

fn said(line: &str) -> Said {
    let mut words = line.splitn(3, ' ');
    let (first, second) = (words.next(), words.next().unwrap_or_default());
    let rest = words.next().unwrap_or_default().trim();
    match first {
        Some("progress") => match second.parse::<f64>() {
            Ok(part) if part.is_finite() => {
                Said::Progress(part.clamp(0.0, 1.0), rest.chars().take(200).collect())
            }
            _ => Said::Other,
        },
        Some("wrong-input") if !second.is_empty() => {
            Said::Wrong(second.into(), rest.chars().take(300).collect())
        }
        _ => Said::Other,
    }
}

/// Compare one of your files and copy it to its place. Yours stays as it is.
fn place_input(
    input: &Input,
    own: &Path,
    place: Option<&Path>,
    cancel: &Cancel,
) -> Result<Option<String>, Stop> {
    if !input.sha256.is_empty() && own.is_file() {
        let mut hash = Sha256::new();
        let mut file = File::open(own).map_err(|e| e.to_string())?;
        copy(
            &mut file,
            |bytes| {
                hash.update(bytes);
                Ok(())
            },
            cancel,
        )?;
        if !hex(&hash.finalize()).eq_ignore_ascii_case(&input.sha256) {
            return Err(Stop::Input(
                input.id.clone(),
                "This is another version of the file.".into(),
            ));
        }
    }
    let note = match identify::verify(&input.dumps, own) {
        Some(Ok(name)) => Some(format!("Your copy is a known good one: {name}.")),
        Some(Err(why)) => Some(why),
        None => None,
    };
    let Some(place) = place else {
        return Ok(note);
    };
    let failed = |e: std::io::Error| Stop::Failed(format!("Could not copy {}: {e}", own.display()));
    let size = identify::size(own);
    if !has_room(
        place.ancestors().find(|p| p.exists()).unwrap_or(place),
        size,
    ) {
        return Err(format!("Not enough free space for {}.", input.label).into());
    }
    if !input.extract.is_empty() && own.is_file() {
        fs::create_dir_all(place).map_err(failed)?;
        return extract(input, own, place, cancel).map(|()| note);
    }
    if own.is_dir() {
        for entry in walkdir::WalkDir::new(own).follow_links(true) {
            let entry = entry.map_err(|e| Stop::Failed(e.to_string()))?;
            let target = place.join(entry.path().strip_prefix(own).unwrap_or(Path::new("")));
            if entry.file_type().is_dir() {
                fs::create_dir_all(target).map_err(failed)?;
            } else if entry.file_type().is_file() {
                copy_file(entry.path(), &target, cancel)?;
            }
        }
    } else {
        copy_file(own, place, cancel)?;
    }
    Ok(note)
}

fn copy(
    from: &mut impl Read,
    mut to: impl FnMut(&[u8]) -> std::io::Result<()>,
    cancel: &Cancel,
) -> Result<(), Stop> {
    let mut piece = vec![0; 1024 * 1024];
    loop {
        if *cancel.borrow() {
            return Err(Stop::Cancelled);
        }
        match from.read(&mut piece).map_err(|e| e.to_string())? {
            0 => return Ok(()),
            n => to(&piece[..n]).map_err(|e| e.to_string())?,
        }
    }
}

/// A copy of its own, never a link: some projects write to what they get.
fn copy_file(from: &Path, to: &Path, cancel: &Cancel) -> Result<(), Stop> {
    let size = from.metadata().map_err(|e| e.to_string())?.len();
    if to.metadata().is_ok_and(|m| m.is_file() && m.len() == size) {
        return Ok(()); // it is there since the last time
    }
    fs::create_dir_all(to.parent().unwrap_or(Path::new("/"))).map_err(|e| e.to_string())?;
    let aside = to.with_extension("rift-part");
    let mut source = File::open(from).map_err(|e| e.to_string())?;
    let mut target = File::create(&aside).map_err(|e| e.to_string())?;
    // On btrfs and XFS this takes no time and no space.
    #[cfg(windows)]
    let copied = copy(&mut source, |bytes| target.write_all(bytes), cancel);
    #[cfg(unix)]
    let copied = match rustix::fs::ioctl_ficlone(&target, &source) {
        Ok(()) => Ok(()),
        Err(_) => copy(&mut source, |bytes| target.write_all(bytes), cancel),
    };
    if copied.is_err() {
        let _ = fs::remove_file(&aside);
    }
    copied?;
    fs::rename(aside, to).map_err(|e| Stop::Failed(e.to_string()))
}

/// Unpack a disc image of yours.
fn extract(input: &Input, own: &Path, place: &Path, cancel: &Cancel) -> Result<(), Stop> {
    if input.extract == "xdvdfs" {
        let unreadable = "This is not a disc image Rift can unpack.";
        let mut disc = Xdvdfs::open(own).ok_or(unreadable)?;
        for (name, begin, size) in disc.files().ok_or(unreadable)? {
            let target = place.join(name);
            if target.metadata().is_ok_and(|m| m.len() == size) {
                continue;
            }
            fs::create_dir_all(target.parent().unwrap_or(place)).map_err(|e| e.to_string())?;
            let mut from = File::open(own).map_err(|e| e.to_string())?;
            from.seek(SeekFrom::Start(begin))
                .map_err(|e| e.to_string())?;
            let mut to = File::create(&target).map_err(|e| e.to_string())?;
            copy(&mut from.take(size), |bytes| to.write_all(bytes), cancel)?;
        }
        return Ok(());
    }
    let mut child = std::process::Command::new(if cfg!(windows) { "tar.exe" } else { "bsdtar" })
        .outside()
        .arg("-xf")
        .arg(own)
        .arg("-C")
        .arg(place)
        .stdin(Stdio::null())
        .quiet()
        .spawn()
        .map_err(|_| "Install bsdtar to unpack your disc image.")?;
    let began = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if status.success() {
                return Ok(());
            }
            return Err("Could not unpack your disc image.".into());
        }
        if *cancel.borrow() || began.elapsed() > Duration::from_secs(3600) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Stop::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The files you gave it, and from where, for the next version to use.
pub fn give(
    installed: &Installed,
    host: &Host,
    changes: BTreeMap<String, Option<PathBuf>>,
) -> Result<Installed, String> {
    let mut now = installed.clone();
    let manifest = installed.manifest.as_ref();
    for (id, file) in changes {
        let input = manifest
            .and_then(|m| m.input(&id))
            .ok_or("It does not ask for this file.")?;
        // What was put in place of the old one goes, but never your own file.
        if let Some(old) = now.setup.inputs.get(&id)
            && file.as_ref() != Some(old)
            && let Some(place) = place_of(input, old)
        {
            let placed = installed.app(host).join(place);
            if placed.is_file() && placed != *old {
                let _ = fs::remove_file(placed);
            }
        }
        match file {
            None => {
                now.setup.inputs.remove(&id);
            }
            Some(file) => {
                if !file.is_absolute() {
                    return Err("Choose a file or a folder.".into());
                }
                let check = Installed::check(input, &file);
                if check.verdict == Verdict::Refused {
                    return Err(check.text);
                }
                now.setup.inputs.insert(id, file);
            }
        }
    }
    now.setup.write(&root(host, &now.slug))?;
    Ok(now)
}

/// Save how it is set up.
pub fn save(installed: &Installed, host: &Host) -> Result<(), String> {
    let setup: &Setup = &installed.setup;
    setup.write(&root(host, &installed.slug))
}

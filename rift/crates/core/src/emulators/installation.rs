//! Where an emulator is installed and whether it has its firmware.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use super::host::Host;
use super::payload;
#[cfg(unix)]
use super::registry::Base;
use super::registry::{Emulator, Firmware, FirmwareCheck, Location, Source};
use crate::Quiet;
use crate::appimage::Outside;

#[derive(Debug, Clone, PartialEq)]
pub struct Installation {
    pub source: Source,
    pub program: PathBuf,
    /// Empty when nobody knows.
    pub version: String,
    /// When an official release came out.
    pub published: String,
    /// What the package manager calls it.
    pub package: String,
    /// Of a Flatpak: installed for this user alone.
    pub per_user: bool,
}

pub fn locate(emulator: &Emulator, host: &Host) -> Option<Installation> {
    let found = |source, program| Installation {
        source,
        program,
        version: String::new(),
        published: String::new(),
        package: String::new(),
        per_user: false,
    };
    if let Some(receipt) = payload::read(&payload::app(&host.store, &emulator.id)) {
        return Some(Installation {
            version: receipt.version,
            published: receipt.published,
            ..found(Source::Upstream, receipt.program)
        });
    }
    #[cfg(windows)]
    return super::windows::locate(emulator, host).map(|program| found(Source::External, program));
    #[cfg(unix)]
    {
        if let Some(program) = emulator.executables.iter().find_map(|name| host.find(name)) {
            return Some(found(Source::External, program));
        }
        let app = emulator.package(Source::Flatpak)?;
        let flatpak = host.find("flatpak")?;
        let root = host
            .flatpak_roots
            .iter()
            .position(|root| root.join("app").join(app).join("current").exists())?;
        Some(Installation {
            package: app.into(),
            per_user: root == 0,
            ..found(Source::Flatpak, flatpak)
        })
    }
}

/// What a program prints, or nothing if it fails to finish.
async fn output_of(program: &Path, arguments: &[&str]) -> String {
    let run = tokio::process::Command::new(program)
        .outside()
        .args(arguments)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .quiet()
        .output();
    match tokio::time::timeout(Duration::from_secs(15), run).await {
        Ok(Ok(output)) => String::from_utf8_lossy(&output.stdout).into_owned(),
        _ => String::new(),
    }
}

/// Program to package and version, from "/usr/bin/x is owned by x 1:2-1".
fn pacman_owners(output: &str) -> HashMap<&str, (&str, &str)> {
    output
        .lines()
        .filter_map(|line| {
            let (program, owner) = line.rsplit_once(" is owned by ")?;
            let owner = owner.split_once(' ')?;
            program.starts_with('/').then_some((program, owner))
        })
        .collect()
}

/// Application to version. The user's own copy is the one that starts.
fn flatpak_versions(output: &str) -> HashMap<&str, &str> {
    let mut apps = HashMap::new();
    for line in output.lines() {
        let columns: Vec<_> = line.split('\t').map(str::trim).collect();
        let [app, version, place] = columns[..] else {
            continue;
        };
        if place == "user" || !apps.contains_key(app) {
            apps.insert(app, version);
        }
    }
    apps
}

/// Ask the package managers whose the programs are, and which version.
pub async fn identify(found: &mut [Installation], host: &Host) {
    let programs: Vec<String> = found
        .iter()
        .filter(|i| i.source == Source::External)
        .map(|i| i.program.to_string_lossy().into_owned())
        .collect();
    if !programs.is_empty()
        && host.uses_pacman()
        && let Some(pacman) = host.find("pacman")
    {
        let mut arguments = vec!["-Qo", "--"];
        arguments.extend(programs.iter().map(String::as_str));
        let output = output_of(&pacman, &arguments).await;
        let owners = pacman_owners(&output);
        let foreign = if owners.is_empty() {
            String::new()
        } else {
            output_of(&pacman, &["-Qmq"]).await
        };
        for installation in found.iter_mut().filter(|i| i.source == Source::External) {
            let Some((package, version)) =
                owners.get(installation.program.to_string_lossy().as_ref())
            else {
                continue;
            };
            installation.source = if foreign.lines().any(|l| l == *package) {
                Source::Aur
            } else {
                Source::System
            };
            installation.package = (*package).into();
            installation.version = (*version).into();
        }
    }

    if let Some(flatpak) = found.iter().find(|i| i.source == Source::Flatpak) {
        let columns = "--columns=application,version,installation";
        let output = output_of(&flatpak.program, &["list", "--app", columns]).await;
        let versions = flatpak_versions(&output);
        for installation in found.iter_mut().filter(|i| i.source == Source::Flatpak) {
            let version = versions.get(installation.package.as_str());
            installation.version = version.copied().unwrap_or_default().into();
        }
    }
}

pub async fn is_running(installation: &Installation, host: &Host) -> bool {
    if installation.source == Source::Flatpak {
        let apps = output_of(&installation.program, &["ps", "--columns=application"]).await;
        return apps.lines().any(|l| l.trim() == installation.package);
    }
    program_runs(&installation.program, host)
}

#[cfg(windows)]
pub fn program_runs(named: &Path, _: &Host) -> bool {
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::{
        ProcessStatus::K32EnumProcesses, Threading::QueryFullProcessImageNameW,
    };

    let Ok(program) = named.canonicalize() else {
        return false;
    };
    let mut ids = vec![0; 1024];
    loop {
        let capacity = std::mem::size_of_val(&ids[..]) as u32;
        let mut bytes = 0;
        // K32EnumProcesses reports how many bytes of the buffer it filled.
        if unsafe { K32EnumProcesses(ids.as_mut_ptr(), capacity, &mut bytes) } == 0 {
            return false;
        }
        if bytes < capacity {
            ids.truncate(bytes as usize / size_of::<u32>());
            break;
        }
        ids.resize(ids.len() * 2, 0);
    }
    let mut name = vec![0u16; 32768];
    ids.into_iter()
        .filter(|id| *id != std::process::id())
        .any(|id| {
            let Some(process) = crate::session::process(id) else {
                return false;
            };
            let mut len = name.len() as u32;
            let ok = unsafe {
                QueryFullProcessImageNameW(process.as_raw_handle(), 0, name.as_mut_ptr(), &mut len)
            };
            if ok == 0 {
                return false;
            }
            let path = PathBuf::from(std::ffi::OsString::from_wide(&name[..len as usize]));
            path.file_name() == program.file_name()
                && path.canonicalize().is_ok_and(|p| p == program)
        })
}

#[cfg(unix)]
pub fn program_runs(named: &Path, host: &Host) -> bool {
    let Ok(program) = named.canonicalize() else {
        return false;
    };
    let names = [program.as_path(), named].map(|p| p.as_os_str().as_encoded_bytes());
    let image = [b"APPIMAGE=", names[0]].concat();
    let own = std::process::id();
    fs::read_dir(&host.proc)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let pid = entry.file_name().to_str().and_then(|n| n.parse().ok());
            if pid.is_none_or(|pid: u32| pid == own) {
                return false;
            }
            let has = |file: &str, count: usize, test: &dyn Fn(&[u8]) -> bool| {
                fs::read(entry.path().join(file))
                    .is_ok_and(|b| b.split(|c| *c == 0).take(count).any(test))
            };
            // A wrapper script runs as its interpreter with the script as an
            // argument. An AppImage runs from a mount and names itself in the
            // environment.
            fs::read_link(entry.path().join("exe")).is_ok_and(|exe| exe == program)
                || has("cmdline", 2, &|a| names.contains(&a))
                || has("environ", usize::MAX, &|v| v == image)
        })
}

#[cfg(windows)]
pub fn resolve(location: &Location, installation: &Installation, host: &Host) -> Option<PathBuf> {
    let mut choices = location
        .paths
        .iter()
        .map(|path| super::windows::location(path, &installation.program, host));
    let first = choices.next()?;
    if first.exists() {
        return Some(first);
    }
    Some(choices.find(|p| p.exists()).unwrap_or(first))
}

#[cfg(unix)]
pub fn resolve(location: &Location, installation: &Installation, host: &Host) -> Option<PathBuf> {
    let first = location.paths.first()?;
    let share = host.home.join(".local/share");
    let base = if installation.source == Source::Flatpak {
        let root = host.home.join(".var/app").join(&installation.package);
        match location.base {
            Base::Config | Base::ConfigIfSet => root.join("config"), // always exported there
            Base::Data => root.join("data"),
            Base::Home => root,
        }
    } else {
        match location.base {
            Base::Config => host.config_home.clone(),
            Base::ConfigIfSet if host.config_home_set => host.config_home.clone(),
            Base::ConfigIfSet => share,
            Base::Data => host.data_home.clone(),
            Base::Home => host.home.clone(),
        }
    };
    let existing = location
        .paths
        .iter()
        .map(|p| base.join(p))
        .find(|p| p.exists());
    Some(existing.unwrap_or_else(|| base.join(first)))
}

/// One value of an INI or simple TOML file.
fn read_setting(path: &Path, section: &str, key: &str) -> Option<String> {
    let text = crate::state_file::read_limited(path, 4 * 1024 * 1024).ok()?;
    let text = String::from_utf8_lossy(&text);
    let mut current = "";
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name.trim();
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if current != section || name.trim() != key {
            continue;
        }
        let value = value.trim();
        for quote in ['"', '\''] {
            if value.len() > 1 && value.starts_with(quote) && value.ends_with(quote) {
                let inner = &value[1..value.len() - 1];
                return Some(if quote == '"' {
                    inner.replace("\\\\", "\\")
                } else {
                    inner.into()
                });
            }
        }
        return Some(value.into());
    }
    None
}

/// Where firmware is, or where it would go. `None` when that is chosen in
/// the emulator and nothing has been.
pub fn firmware_path(
    firmware: &Firmware,
    installation: &Installation,
    host: &Host,
) -> Option<PathBuf> {
    let setting = || {
        let file = resolve(&firmware.settings, installation, host)?;
        read_setting(&file, &firmware.section, &firmware.key).filter(|v| !v.is_empty())
    };
    if firmware.check == FirmwareCheck::Setting {
        return setting().map(Into::into);
    }
    let path = resolve(&firmware.location, installation, host)?;
    match setting() {
        // Relative to the emulator's data folder, the default's parent.
        Some(chosen) if !firmware.key.is_empty() => {
            Some(path.parent().unwrap_or(&path).join(chosen))
        }
        _ => Some(path),
    }
}

pub fn has_firmware(firmware: &Firmware, installation: &Installation, host: &Host) -> bool {
    let Some(path) = firmware_path(firmware, installation, host) else {
        return false;
    };
    match firmware.check {
        FirmwareCheck::Setting => path.is_file(),
        FirmwareCheck::Exists => match path.metadata() {
            Ok(m) if m.is_dir() => fs::read_dir(&path).is_ok_and(|mut d| d.next().is_some()),
            Ok(m) => m.is_file() && m.len() > 0,
            Err(_) => false,
        },
        FirmwareCheck::FileOfSize => fs::read_dir(&path).is_ok_and(|files| {
            files
                .flatten()
                .any(|f| accepts_firmware(firmware, &f.path()))
        }),
    }
}

/// Could this file be that firmware?
pub fn accepts_firmware(firmware: &Firmware, file: &Path) -> bool {
    // Follows links, which entries of read_dir do not.
    let Ok(meta) = fs::metadata(file) else {
        return false;
    };
    let size = meta.len();
    meta.is_file()
        && size > 0
        && (firmware.check != FirmwareCheck::FileOfSize
            || firmware.sizes.contains(&size)
            || (firmware.maximum_size > 0
                && (firmware.minimum_size..=firmware.maximum_size).contains(&size)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_package_managers() {
        let owners = pacman_owners(
            "/usr/bin/dolphin-emu is owned by dolphin-emu 1:2609-1\nerror: No package owns /opt/x\n",
        );
        assert_eq!(owners.len(), 1);
        assert_eq!(owners["/usr/bin/dolphin-emu"], ("dolphin-emu", "1:2609-1"));

        let apps =
            flatpak_versions("a.b.C\t1.2\tsystem\na.b.C\t1.3\tuser\nd.e.F\t\tsystem\nbroken\n");
        assert_eq!(apps, HashMap::from([("a.b.C", "1.3"), ("d.e.F", "")]));
    }
}

//! Windows overrides for the common console and emulator registry.
use std::path::{Path, PathBuf};

use super::host::{Host, windows_executable};
use super::registry::{Emulator, Method, Release, Source};

pub fn configure(player: &mut Emulator) {
    // Never offer an AppImage, Flatpak or distribution package on Windows.
    player.methods.clear();
    let (names, archive): (&[&str], Option<&str>) = match player.id.as_str() {
        "mesen" => {
            player.limitations = "Choose a data folder on first launch.".into();
            (&["Mesen", "MesenCE"], None)
        }
        "snes9x" => (&["snes9x-x64", "snes9x"], None),
        "duckstation" => (
            &[
                "duckstation-qt-x64-ReleaseLTCG",
                "duckstation-qt-x64-Release",
                "duckstation-qt",
            ],
            Some(r"^duckstation-windows-x64-release\.zip$"),
        ),
        "pcsx2" => (&["pcsx2-qt", "pcsx2"], None),
        "mgba" => (&["mGBA"], None),
        "dolphin" => (&["Dolphin"], None),
        "melonds" => (&["melonDS"], Some(r"^melonDS-[0-9.]+-windows-x86_64\.zip$")),
        "xemu" => (&["xemu"], Some(r"^xemu-[0-9.]+-windows-x86_64\.zip$")),
        "ppsspp" => (&["PPSSPPWindows64", "PPSSPPWindows"], None),
        "xenia" => {
            player.limitations = "Experimental.".into();
            (&["xenia_canary", "xenia"], None)
        }
        // Cemu does not publish a digest for its Windows ZIP.
        "cemu" => (&["Cemu"], None),
        _ => (&[], None),
    };
    if !names.is_empty() {
        player.executables = names.iter().map(|name| name.to_string()).collect();
    }
    for name in &mut player.executables {
        name.push_str(".exe");
    }
    if let Some(asset) = archive {
        player.methods.push(Method {
            source: Source::Upstream,
            package: String::new(),
            release: Some(Release {
                repository: player
                    .repository
                    .trim_start_matches("https://github.com/")
                    .into(),
                asset: asset.into(),
                member: player.executables[0].clone(),
                inner: String::new(),
                version: if player.id == "duckstation" {
                    "date"
                } else {
                    "tag"
                }
                .into(),
            }),
        });
    }
}

pub fn locate(player: &Emulator, host: &Host) -> Option<PathBuf> {
    let local = host.store.join(&player.id);
    let find = |folder: &Path| {
        player
            .executables
            .iter()
            .map(|name| folder.join(name))
            .find(|path| windows_executable(path))
    };
    if let Some(program) = find(&local) {
        return Some(program);
    }
    // Explorer's Extract All can keep the official archive's versioned folder.
    // Only consider one level and never search arbitrary downloads or backups.
    if player.id == "sameboy" {
        let nested = std::fs::read_dir(&local)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?.to_ascii_lowercase();
                let version = name.strip_prefix("sameboy_winsdl_v")?;
                if !version
                    .split('.')
                    .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
                    || !entry.file_type().ok()?.is_dir()
                {
                    return None;
                }
                Some((version.to_owned(), find(&entry.path())?))
            })
            .max_by(|a, b| super::version::compare(&a.0, &b.0));
        if let Some((_, program)) = nested {
            return Some(program);
        }
    }
    let mut folders = Vec::new();
    for root in ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .chain([host.data_home.join("Programs")])
    {
        folders.push(root.join(&player.name));
        folders.push(root.join(&player.id));
        if player.id == "dolphin" {
            folders.push(root.join("Dolphin Emulator"));
        }
    }
    folders.extend(host.path.iter().cloned());
    folders.iter().find_map(|folder| find(folder))
}

// Registry paths begin with the emulator's Linux data directory. Keep the
// relative part (e.g. memcards or bios) under the corresponding Windows root.
#[cfg(windows)]
pub fn location(path: &str, program: &Path, host: &Host) -> PathBuf {
    let app = program.parent().unwrap_or(&host.home);
    let (name, rest) = path.split_once('/').unwrap_or((path, ""));
    let base = match name {
        "duckstation" | "PCSX2"
            if app.join("portable.txt").is_file() || app.join("portable.ini").is_file() =>
        {
            app.to_owned()
        }
        "duckstation" | "PCSX2" | "Xenia" | "MesenCE" | "Mesen2" => host.documents().join(name),
        "dolphin-emu" if app.join("portable.txt").is_file() => app.join("User"),
        "dolphin-emu" => host.config_home.join("Dolphin Emulator"),
        "ppsspp" if app.join("memstick").is_dir() => app.join("memstick"),
        "ppsspp" => host.documents().join("PPSSPP"),
        "rpcs3" | "snes9x" | ".mame" => app.to_owned(),
        "Cemu" if app.join("portable").is_dir() => app.join("portable"),
        "Cemu" if app.join("mlc01").is_dir() => app.to_owned(),
        "melonDS" if app.join("melonDS.toml").is_file() => app.to_owned(),
        "shadPS4" => app.join("user"),
        _ => host.config_home.join(name),
    };
    if rest.is_empty() {
        base
    } else {
        base.join(rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn sameboy_prefers_the_flat_package_then_the_latest_extracted_release() {
        let tmp = tempfile::tempdir().unwrap();
        let host = Host {
            store: tmp.path().join("Local AppData/Rift/emulators"),
            data_home: tmp.path().into(),
            os: "windows".into(),
            ..Default::default()
        };
        let player = super::super::registry::emulator("sameboy").unwrap().clone();
        #[cfg(unix)]
        let player = {
            let mut player = player;
            configure(&mut player);
            player
        };
        assert_eq!(player.executables, ["sameboy.exe"]);
        assert!(player.methods.is_empty());
        let folder = host.store.join("sameboy");
        let package = |name: &str| {
            let dir = folder.join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("SDL2.dll"), []).unwrap();
            let exe = dir.join("sameboy.exe");
            fs::write(&exe, []).unwrap();
            exe
        };
        let older = package("sameboy_winsdl_v1.0.5");
        package("backup");
        package("sameboy_winsdl_v3.0.0/extra");
        package("sameboy_winsdl_v4.old");
        assert_eq!(locate(&player, &host), Some(older));
        let newer = package("sameboy_winsdl_v1.0.10");
        assert_eq!(locate(&player, &host), Some(newer));
        let direct = package("");
        assert_eq!(locate(&player, &host), Some(direct));
    }
}

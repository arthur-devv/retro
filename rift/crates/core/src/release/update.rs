//! Only official packages opt in. An AppImage is replaced as a whole. No paths, commands or download URLs from IPC.
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ring::signature::{ED25519, UnparsedPublicKey};
use same_file::Handle;
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use url::Url;

use crate::appimage;
use crate::emulators::releases::fetch;
use crate::network::Network;
#[cfg(windows)]
use crate::version::VERSION;

const MAX: usize = 128 * 1024 * 1024;
const KEY: &str = include_str!("public-key.hex");
const PLATFORM: &str = if cfg!(windows) {
    "windows-x86_64"
} else {
    "linux-x86_64"
};

/// An AppImage has updates of its own, because it brings its libraries.
const IMAGE: &str = "linux-x86_64-appimage";

pub(super) struct Target {
    platform: &'static str,
    path: PathBuf,
    original: Handle,
    key: [u8; 32],
}

impl Target {
    pub(super) fn current() -> Option<Self> {
        if !cfg!(all(
            feature = "self-update",
            target_arch = "x86_64",
            any(windows, target_os = "linux"),
            not(any(debug_assertions, test))
        )) {
            return None;
        }
        let path = appimage::program().ok()?;
        if path.starts_with("/usr") || path.starts_with("/app") || path.starts_with("/nix/store") {
            return None;
        }
        Some(Self {
            platform: if appimage::inside() { IMAGE } else { PLATFORM },
            original: Handle::from_path(&path).ok()?,
            path,
            key: public_key(),
        })
    }
}

fn public_key() -> [u8; 32] {
    std::array::from_fn(|i| u8::from_str_radix(&KEY[2 * i..2 * i + 2], 16).expect("release key"))
}

fn verify<'a>(
    data: &'a [u8],
    key: &[u8],
    platform: &str,
    version: &str,
    beta: bool,
) -> Result<&'a [u8], String> {
    let (signature, program) = data.split_at_checked(64).ok_or("Incomplete Rift update.")?;
    let channel = if beta { "beta" } else { "stable" };
    let message = format!(
        "rift-update-v1\n{version}\n{channel}\n{platform}\n{:x}\n",
        Sha256::digest(program)
    );
    UnparsedPublicKey::new(&ED25519, key)
        .verify(message.as_bytes(), signature)
        .map_err(|_| "The Rift update signature is invalid.")?;
    if program.is_empty() {
        return Err("Empty Rift update.".into());
    }
    Ok(program)
}

impl Target {
    pub(super) async fn download(
        &self,
        network: &dyn Network,
        version: &str,
        beta: bool,
    ) -> Result<NamedTempFile, String> {
        let target = self.path.clone();
        let key = self.key;
        let platform = self.platform;
        let url = format!(
            "https://github.com/arthur-devv/rift/releases/download/rift-v{version}/rift-{version}-{platform}.update"
        );
        let transfer = async {
            let mut reply = fetch(
                network,
                Url::parse(&url).map_err(|_| "Invalid update address.")?,
            )
            .await?;
            let mut data = Vec::new();
            while let Some(chunk) = reply.body.recv().await {
                let chunk = chunk.map_err(|_| "Rift update interrupted.")?;
                if chunk.len() > MAX - data.len() {
                    return Err("Rift update too large.".to_string());
                }
                data.extend(chunk);
            }
            Ok(data)
        };
        let data = tokio::time::timeout(Duration::from_secs(1200), transfer)
            .await
            .map_err(|_| "Rift update timed out.")??;
        let version = version.to_owned();
        tokio::task::spawn_blocking(move || {
            let program = verify(&data, &key, platform, &version, beta)?;
            stage(&target, program).map_err(|e| format!("Cannot write the Rift update: {e}"))
        })
        .await
        .map_err(|_| "Could not prepare the Rift update.")?
    }

    pub(super) fn install(&self, file: NamedTempFile) -> Result<(), String> {
        replace(&self.path, &self.original, file)
            .map_err(|e| format!("Could not install Rift: {e}"))
    }
}

fn stage(target: &Path, program: &[u8]) -> io::Result<NamedTempFile> {
    let mut file = NamedTempFile::new_in(target.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    file.write_all(program)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(target)?.permissions().mode() & 0o777;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(mode))?;
    }
    file.as_file().sync_all()?;
    Ok(file)
}

fn replace(target: &Path, original: &Handle, file: NamedTempFile) -> io::Result<()> {
    // Only the first instance still running this build can commit the update.
    original.as_file().try_lock().map_err(io::Error::from)?;
    let result = replace_locked(target, original, file);
    if let Err(e) = original.as_file().unlock() {
        log::warn!("Unlocking the previous Rift executable: {e}");
    }
    result
}

fn replace_locked(target: &Path, original: &Handle, file: NamedTempFile) -> io::Result<()> {
    if Handle::from_path(target)? != *original {
        return Err(io::Error::other("Rift has already changed"));
    }
    #[cfg(windows)]
    {
        // Windows allows moving a running image but not overwriting it.
        let previous = target.with_extension(format!("exe.{VERSION}.previous"));
        if previous.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Previous version already exists",
            ));
        }
        fs::rename(target, &previous)?;
        if let Err(error) = file.into_temp_path().persist_noclobber(target) {
            fs::rename(&previous, target)?;
            return Err(error.error);
        }
    }
    #[cfg(not(windows))]
    file.persist(target).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::{Answer, Reply, Request};
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use same_file::Handle;
    use std::sync::Arc;

    fn signed() -> ([u8; 32], Vec<u8>) {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let program = b"next build";
        let message = format!(
            "rift-update-v1\n999.0.0\nstable\n{PLATFORM}\n{:x}\n",
            Sha256::digest(program)
        );
        let mut asset = pair.sign(message.as_bytes()).as_ref().to_vec();
        asset.extend(program);
        (pair.public_key().as_ref().try_into().unwrap(), asset)
    }

    #[test]
    fn rejects_corruption_wrong_key_version_and_channel() {
        let (key, mut data) = signed();
        assert_eq!(
            verify(&data, &key, PLATFORM, "999.0.0", false).unwrap(),
            b"next build"
        );
        assert!(verify(&data, &public_key(), PLATFORM, "999.0.0", false).is_err());
        assert!(verify(&data, &key, PLATFORM, "999.0.1", false).is_err());
        assert!(verify(&data, &key, PLATFORM, "999.0.0", true).is_err());
        assert!(verify(&data, &key, IMAGE, "999.0.0", false).is_err());
        assert!(verify(&data[..12], &key, PLATFORM, "999.0.0", false).is_err());
        data[64] ^= 1;
        assert!(verify(&data, &key, PLATFORM, "999.0.0", false).is_err());
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn replacement_keeps_the_running_process_alive() {
        use std::process::{Command, Stdio};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rift.exe");
        #[cfg(windows)]
        let helper = std::env::var_os("ComSpec").unwrap();
        #[cfg(target_os = "linux")]
        let helper = "/bin/cat";
        fs::copy(helper, &path).unwrap();
        let mut running = Command::new(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let original = Handle::from_path(&path).unwrap();
        let file = stage(&path, b"replacement").unwrap();
        let result = replace(&path, &original, file);
        let alive = running.try_wait().unwrap().is_none();
        drop(running.stdin.take());
        running.wait().unwrap();
        result.unwrap();
        assert!(alive);
        assert_eq!(fs::read(&path).unwrap(), b"replacement");
    }

    struct Feed(Vec<u8>);
    impl Network for Feed {
        fn get(&self, request: Request) -> Answer<'_> {
            let bytes = if request.url.as_str() == super::super::RELEASES {
                br#"[{"tag_name":"rift-v999.0.0","draft":false,"prerelease":false}]"#.to_vec()
            } else {
                assert_eq!(
                    request.url.as_str(),
                    format!(
                        "https://github.com/arthur-devv/rift/releases/download/rift-v999.0.0/rift-999.0.0-{PLATFORM}.update"
                    )
                );
                self.0.clone()
            };
            Box::pin(async move {
                let (tx, body) = tokio::sync::mpsc::channel(2);
                tx.try_send(Ok(bytes)).unwrap();
                Ok(Reply {
                    status: 200,
                    wait: None,
                    spent: false,
                    body,
                })
            })
        }
    }

    #[tokio::test]
    async fn checks_stages_and_switches_only_verified_updates() {
        for valid in [false, true] {
            let (key, mut asset) = signed();
            if !valid {
                asset.truncate(65);
            }
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("rift.exe");
            fs::write(&path, b"original").unwrap();
            let settings = dir.path().join("emulators.json");
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let mut releases = super::super::Releases::new(
                Arc::new(Feed(asset)),
                settings.clone(),
                Box::new(|_| ()),
                Box::new(move |text| tx.send(text).unwrap()),
            );
            Arc::get_mut(&mut releases).unwrap().target = Some(Target {
                platform: PLATFORM,
                original: Handle::from_path(&path).unwrap(),
                path: path.clone(),
                key,
            });
            releases.set_automatic(true).unwrap();
            tokio::time::timeout(Duration::from_secs(5), rx.recv())
                .await
                .unwrap()
                .unwrap();
            let view = releases.view();
            assert_eq!(view.ready, valid);
            assert_eq!(view.problem.is_empty(), valid);
            assert!(!view.checking && !view.downloading);
            if valid {
                assert_eq!(fs::read(&path).unwrap(), b"next build");
                let stale = stage(&path, b"stale build").unwrap();
                assert!(releases.target.as_ref().unwrap().install(stale).is_err());
                assert_eq!(fs::read(&path).unwrap(), b"next build");
            } else {
                assert_eq!(fs::read(&path).unwrap(), b"original");
            }
            releases.set_automatic(false).unwrap();
            assert_eq!(
                crate::state_file::read(&settings).unwrap()["automaticRift"],
                false
            );
        }
    }
}

//! Running a step of a project before it is the game you play: with
//! bubblewrap, so it sees your copy but can change nothing except its own
//! folders, and has no network when you forbid that.

use std::path::{Path, PathBuf};

use tokio::process::Command;

use crate::emulators::host::Host;

pub struct Box<'a> {
    pub host: &'a Host,
    pub writable: Vec<PathBuf>,
    pub readable: Vec<PathBuf>,
    /// A file of its own to see, where one of yours is.
    pub instead: Vec<(PathBuf, PathBuf)>,
    pub network: bool,
    pub folder: PathBuf,
}

pub const MISSING: &str =
    "Install bubblewrap (bwrap). Rift uses it to keep this project's setup away from your files.";

impl Box<'_> {
    pub fn command(&self, program: &Path, arguments: &[String]) -> Result<Command, String> {
        let bwrap = self.host.find("bwrap").ok_or(MISSING)?;
        let mut command = Command::new(bwrap);
        command.args([
            "--die-with-parent",
            "--new-session",
            "--unshare-all",
            "--ro-bind",
            "/usr",
            "/usr",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--tmpfs",
            "/tmp",
            "--perms",
            "0700",
            "--tmpfs",
            "/run",
        ]);
        if self.network {
            command.arg("--share-net");
            for path in ["/etc/resolv.conf", "/run/systemd/resolve"] {
                command.args(["--ro-bind-try", path, path]);
            }
        }
        // Only what programs need to start, nothing about you.
        for path in [
            "/etc/ld.so.cache",
            "/etc/ssl",
            "/etc/ca-certificates",
            "/etc/fonts",
            "/etc/alternatives",
            "/opt",
            "/nix",
            "/sys/devices/system/cpu",
        ] {
            command.args(["--ro-bind-try", path, path]);
        }
        for path in ["/bin", "/sbin", "/lib", "/lib64"] {
            match std::fs::read_link(path) {
                Ok(target) => command.arg("--symlink").arg(target).arg(path),
                Err(_) => command.args(["--ro-bind-try", path, path]),
            };
        }
        // Compilers and Proton want the graphics card, if there is one.
        command.args(["--dev-bind-try", "/dev/dri", "/dev/dri"]);
        command.arg("--dir").arg(&self.host.home);
        for path in &self.readable {
            command.arg("--ro-bind").arg(path).arg(path);
        }
        for (own, place) in &self.instead {
            command.arg("--bind").arg(own).arg(place);
        }
        for path in &self.writable {
            command.arg("--bind").arg(path).arg(path);
        }
        command.arg("--chdir").arg(&self.folder);
        command.arg("--").arg(program).args(arguments);
        command.env_clear();
        command.env("PATH", "/usr/bin:/bin");
        command.env("HOME", &self.host.home);
        command.env("LANG", "C.UTF-8");
        command
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);
        Ok(command)
    }
}

//! One running game.

use std::collections::HashMap;
use std::fs;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rustix::process::{Pid, Signal, kill_process};

use crate::appimage::Outside;
use crate::launch::Command;
use crate::output::Output;

const MARKER: &str = "RIFT_SESSION";

/// What Wine runs next to a game. None of it is the game.
const WINE_HELPERS: [&str; 8] = [
    "winedevice.exe",
    "services.exe",
    "explorer.exe",
    "plugplay.exe",
    "svchost.exe",
    "rpcss.exe",
    "tabtip.exe",
    "xalia.exe",
];

/// Enough to find every process a game is made of.
#[derive(Debug, Clone)]
pub struct Handle {
    root: u32,
    marker: String,
    stopped: Arc<AtomicBool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Exit {
    /// `None` when a signal ended it.
    pub code: Option<i32>,
    pub seconds: u32,
    /// The end of what it wrote.
    pub output: String,
}

/// Start a game. The future resolves when it has closed.
///
/// With `follow`, a program that hands over to another one and exits is
/// followed until that one has closed too.
pub fn start(
    command: &Command,
    follow: bool,
) -> std::io::Result<(Handle, impl Future<Output = Exit> + Send + 'static + use<>)> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let marker = format!("{MARKER}={}-{stamp}", std::process::id());
    let mut process = tokio::process::Command::new(&command.program);
    process
        .outside()
        .args(&command.arguments)
        .current_dir(&command.directory)
        .envs(command.environment.iter().map(|(k, v)| (k, v)))
        .env(MARKER, &marker[MARKER.len() + 1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Should Rift end first, a game that still writes must go on.
    // `signal` is safe between fork and exec.
    unsafe {
        process.pre_exec(|| {
            libc::signal(libc::SIGPIPE, libc::SIG_IGN);
            Ok(())
        });
    }
    let mut child = process.spawn()?;
    let output = Output::of(&mut child);
    let handle = Handle {
        root: child.id().unwrap_or(0),
        marker,
        stopped: Arc::default(),
    };
    let started = Instant::now();
    let watched = handle.clone();
    let done = async move {
        let status = child.wait().await;
        let code = status.ok().and_then(|s| s.code());
        while follow && code == Some(0) {
            if !watched.game_runs() {
                // A program that is just starting has no environment to read
                // for a moment, so look again before calling it closed.
                tokio::time::sleep(Duration::from_millis(200)).await;
                if !watched.game_runs() {
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        if watched.stopped.load(Relaxed) && !watched.wine_helpers().is_empty() {
            // Wine can leave a helper behind that never notices its end.
            tokio::time::sleep(Duration::from_secs(1)).await;
            signal(watched.wine_helpers(), Signal::KILL);
        }
        let played = started.elapsed();
        Exit {
            code,
            seconds: played.as_secs().min(i32::MAX as u64) as u32,
            output: output.end().await,
        }
    };
    Ok((handle, done))
}

fn processes() -> impl Iterator<Item = u32> {
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
}

/// Empty when it has ended.
fn name_of(pid: u32) -> String {
    let name = fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
    name.trim_end().into()
}

impl Handle {
    /// Processes that inherited this session's mark, wherever they are now.
    fn marked(&self) -> Vec<u32> {
        let marker = self.marker.as_bytes();
        processes()
            .filter(|pid| {
                fs::read(format!("/proc/{pid}/environ"))
                    .is_ok_and(|e| e.split(|b| *b == 0).any(|v| v == marker))
            })
            .collect()
    }

    fn game_runs(&self) -> bool {
        self.marked().into_iter().any(|pid| {
            let name = name_of(pid);
            !name.is_empty() && name != "wineserver" && !WINE_HELPERS.contains(&name.as_str())
        })
    }

    /// Without its server, which may still be writing the registry.
    fn wine_helpers(&self) -> Vec<u32> {
        let mut left = self.marked();
        left.retain(|pid| WINE_HELPERS.contains(&name_of(*pid).as_str()));
        left
    }

    /// Everything the root started. An emulator behind Flatpak has an
    /// environment of its own, but is still a descendant.
    fn descendants(&self) -> Vec<u32> {
        let mut children = HashMap::<u32, Vec<u32>>::new();
        for pid in processes() {
            // "pid (name) state parent …", and the name can hold anything.
            let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
            let parent = stat
                .rsplit_once(") ")
                .and_then(|(_, rest)| rest.split(' ').nth(1)?.parse().ok());
            if let Some(parent) = parent {
                children.entry(parent).or_default().push(pid);
            }
        }
        let mut tree = vec![self.root];
        let mut next = 0;
        while let Some(pid) = tree.get(next) {
            tree.extend(children.remove(pid).unwrap_or_default());
            next += 1;
        }
        tree
    }

    /// Every process the game is made of now.
    pub fn processes(&self) -> Vec<u32> {
        let mut all = self.descendants();
        all.extend(self.marked());
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Ask the game to close, or with `force` end it on the spot.
    pub fn stop(&self, force: bool) {
        if self.root == 0 {
            return;
        }
        let all = self.processes();
        self.stopped.store(true, Relaxed);
        signal(all, if force { Signal::KILL } else { Signal::TERM });
    }
}

fn signal(pids: Vec<u32>, signal: Signal) {
    for pid in pids.into_iter().filter_map(|pid| Pid::from_raw(pid as i32)) {
        let _ = kill_process(pid, signal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(script: &str) -> Command {
        Command {
            program: "/bin/sh".into(),
            arguments: vec!["-c".into(), script.into()],
            directory: "/".into(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn reports_how_a_game_ended() {
        let (_, done) = start(&shell("exit 3"), false).unwrap();
        assert_eq!(done.await.code, Some(3));
        let (_, done) = start(&shell("kill -SEGV $$"), false).unwrap();
        assert_eq!(done.await.code, None);
        assert!(
            start(
                &Command {
                    program: "/no/such".into(),
                    directory: "/".into(),
                    ..Default::default()
                },
                false
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn keeps_what_a_game_wrote() {
        let (_, done) = start(&shell("echo one; echo two >&2; exit 1"), false).unwrap();
        let output = done.await.output;
        assert!(output.contains("one") && output.contains("two"), "{output}");

        // What is left behind holds on to the output, but not to Rift.
        let (handle, done) = start(&shell("echo start; sleep 60 & exit 1"), false).unwrap();
        let exit = tokio::time::timeout(Duration::from_secs(5), done)
            .await
            .expect("closed");
        assert_eq!(exit.output, "start");
        handle.stop(true);
    }

    #[tokio::test]
    async fn stops_the_whole_tree() {
        // The shell ignores TERM, as wrappers can; its child does not.
        let (handle, done) = start(
            &shell("trap '' TERM; (trap - TERM; exec sleep 60); exit 0"),
            false,
        )
        .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        handle.stop(false);
        let exit = tokio::time::timeout(Duration::from_secs(5), done)
            .await
            .expect("closed");
        assert!(exit.seconds < 5);
    }

    #[tokio::test]
    async fn follows_a_program_that_hands_over() {
        let (handle, done) = start(&shell("setsid sleep 60 & exit 0"), true).unwrap();
        let done = tokio::spawn(done);
        tokio::time::sleep(Duration::from_millis(800)).await;
        assert!(!done.is_finished());
        handle.stop(true);
        tokio::time::timeout(Duration::from_secs(5), done)
            .await
            .expect("closed")
            .unwrap();
    }

    #[tokio::test]
    async fn clears_what_wine_leaves_behind() {
        let dir = tempfile::tempdir().unwrap();
        let helper = dir.path().join("winedevice.exe");
        std::fs::copy("/usr/bin/sleep", &helper).unwrap();
        let script = format!(
            "(trap '' TERM; exec setsid '{}' 60) & exec sleep 60",
            helper.display()
        );
        let (handle, done) = start(&shell(&script), true).unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(handle.marked().len(), 2, "sleep and the helper");
        handle.stop(false);
        tokio::time::timeout(Duration::from_secs(8), done)
            .await
            .expect("closed");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(handle.marked().is_empty());
    }
}

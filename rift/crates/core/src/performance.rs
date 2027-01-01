//! How hard the running game works the computer.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use ts_rs::TS;

use crate::appimage::Outside;
use crate::emulators::host::Host;
use crate::session::Handle;

const PAUSE: Duration = Duration::from_secs(2);
/// Counting memory stops a large game for a moment, so only every 10 s.
const MEMORY_EVERY: u32 = 5;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, TS)]
pub struct Performance {
    /// Percent of the whole processor, by the game alone.
    pub processor: f32,
    /// Bytes, by the game alone.
    #[ts(type = "number")]
    pub memory: u64,
    /// Percent, by everything on the screen.
    pub graphics: Option<f32>,
    /// Of the graphics card, in degrees Celsius.
    pub temperature: Option<f32>,
}

/// The average over a session, but the most memory it had.
#[derive(Debug, Default)]
pub struct Summary {
    count: u32,
    processor: f32,
    memory: u64,
    graphics: (u32, f32),
}

impl Summary {
    fn add(&mut self, p: &Performance) {
        self.count += 1;
        self.processor += p.processor;
        self.memory = self.memory.max(p.memory);
        if let Some(load) = p.graphics {
            self.graphics.0 += 1;
            self.graphics.1 += load;
        }
    }

    pub fn finish(&self) -> Option<Performance> {
        (self.count > 0).then(|| Performance {
            processor: self.processor / self.count as f32,
            memory: self.memory,
            graphics: (self.graphics.0 > 0).then(|| self.graphics.1 / self.graphics.0 as f32),
            temperature: None,
        })
    }
}

/// Clock ticks a process has used.
#[cfg(windows)]
fn ticks(_: &Path, pid: u32) -> Option<u64> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{Foundation::FILETIME, System::Threading::GetProcessTimes};
    let process = crate::session::process(pid)?;
    let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    let ok = unsafe {
        GetProcessTimes(
            process.as_raw_handle(),
            &mut start,
            &mut end,
            &mut kernel,
            &mut user,
        )
    };
    let time = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    (ok != 0).then(|| time(kernel) + time(user))
}

#[cfg(windows)]
fn memory(_: &Path, pid: u32) -> u64 {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    let Some(process) = crate::session::process(pid) else {
        return 0;
    };
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    unsafe {
        K32GetProcessMemoryInfo(process.as_raw_handle(), &mut counters, size);
    }
    counters.WorkingSetSize as u64
}

#[cfg(unix)]
fn ticks(proc: &Path, pid: u32) -> Option<u64> {
    let stat = fs::read_to_string(proc.join(format!("{pid}/stat"))).ok()?;
    // "pid (name) state …", and the name can hold anything.
    let fields: Vec<&str> = stat.rsplit_once(") ")?.1.split(' ').collect();
    Some(fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?)
}

/// Bytes, where memory it shares is divided among all its users.
#[cfg(unix)]
fn memory(proc: &Path, pid: u32) -> u64 {
    let text = fs::read_to_string(proc.join(format!("{pid}/smaps_rollup"))).unwrap_or_default();
    let share = text.lines().find_map(|l| l.strip_prefix("Pss:"));
    let share = share.and_then(|m| m.trim().trim_end_matches(" kB").parse::<u64>().ok());
    share.unwrap_or(0) * 1024
}

struct Processor {
    proc: PathBuf,
    capacity: f64,
    at: Instant,
    ticks: HashMap<u32, u64>,
    memory: u64,
    looks: u32,
}

impl Processor {
    fn new(proc: &Path) -> Self {
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        Self {
            proc: proc.to_owned(),
            #[cfg(windows)]
            capacity: 10_000_000.0 * threads as f64,
            #[cfg(unix)]
            capacity: rustix::param::clock_ticks_per_second() as f64 * threads as f64,
            at: Instant::now(),
            ticks: HashMap::new(),
            memory: 0,
            looks: 0,
        }
    }

    fn measure(&mut self, pids: &[u32]) -> Performance {
        let (mut now, mut spent) = (HashMap::new(), 0);
        for pid in pids {
            let Some(ticks) = ticks(&self.proc, *pid) else {
                continue;
            };
            // One that is new began with nothing since the last look.
            spent += ticks.saturating_sub(self.ticks.get(pid).copied().unwrap_or(0));
            now.insert(*pid, ticks);
        }
        if self.looks.is_multiple_of(MEMORY_EVERY) {
            self.memory = pids.iter().map(|pid| memory(&self.proc, *pid)).sum();
        }
        self.looks += 1;
        let elapsed = self.at.elapsed().as_secs_f64().max(0.001);
        (self.ticks, self.at) = (now, Instant::now());
        Performance {
            processor: (100.0 * spent as f64 / (self.capacity * elapsed)).min(100.0) as f32,
            memory: self.memory,
            ..Default::default()
        }
    }
}

type Reading = Arc<Mutex<(Option<f32>, Option<f32>)>>;

/// The first graphics card that is awake. A sleeping one is left alone.
enum Card {
    /// amdgpu writes both into files.
    Files(PathBuf),
    /// Only NVIDIA's own tool knows. It runs along and is ended with this.
    Tool(Reading, tokio::task::JoinHandle<()>),
    None,
}

impl Drop for Card {
    fn drop(&mut self) {
        if let Self::Tool(_, task) = self {
            task.abort();
        }
    }
}

fn number(path: &Path) -> Option<f32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

impl Card {
    fn find(host: &Host) -> Self {
        if host.os == "windows" {
            return Self::None;
        }
        let cards = fs::read_dir(host.sys.join("class/drm")).into_iter();
        let mut cards: Vec<_> = cards
            .flatten()
            .flatten()
            .map(|e| e.path().join("device"))
            .filter(|c| c.join("vendor").exists())
            .collect();
        cards.sort();
        for card in cards {
            let state = fs::read_to_string(card.join("power/runtime_status"));
            if state.is_ok_and(|s| s.trim() == "suspended") {
                continue;
            }
            if card.join("gpu_busy_percent").exists() {
                return Self::Files(card);
            }
            let vendor = fs::read_to_string(card.join("vendor")).unwrap_or_default();
            if vendor.trim() == "0x10de"
                && let Some(tool) = host.find("nvidia-smi")
            {
                return Self::tool(&tool);
            }
        }
        Self::None
    }

    fn tool(program: &Path) -> Self {
        let mut command = tokio::process::Command::new(program);
        command
            .outside()
            .args([
                "--query-gpu=utilization.gpu,temperature.gpu",
                "--format=csv,noheader,nounits",
                "--loop=2",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let reading = Reading::default();
        let writer = reading.clone();
        let task = tokio::spawn(async move {
            let Ok(mut child) = command.spawn() else {
                return;
            };
            let Some(output) = child.stdout.take() else {
                return;
            };
            let mut lines = BufReader::new(output).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let mut values = line.split(',').map(|v| v.trim().parse().ok());
                let now = (values.next().flatten(), values.next().flatten());
                *writer.lock().unwrap_or_else(|e| e.into_inner()) = now;
            }
        });
        Self::Tool(reading, task)
    }

    fn read(&self) -> (Option<f32>, Option<f32>) {
        match self {
            Self::None => (None, None),
            Self::Tool(reading, _) => *reading.lock().unwrap_or_else(|e| e.into_inner()),
            Self::Files(card) => {
                let sensors = fs::read_dir(card.join("hwmon")).into_iter();
                let heat = sensors
                    .flatten()
                    .flatten()
                    .find_map(|s| number(&s.path().join("temp1_input")));
                (
                    number(&card.join("gpu_busy_percent")),
                    heat.map(|t| t / 1000.0),
                )
            }
        }
    }
}

/// Watch a game until this is dropped or aborted. Every look is told to
/// `tell` and added to the summary.
pub async fn watch(
    handle: Handle,
    host: Host,
    summary: Arc<Mutex<Summary>>,
    tell: impl Fn(Performance) + Send,
) {
    // The first look waits, so that it finds a game that has loaded.
    let mut processor = Processor::new(&host.proc);
    let card = Card::find(&host);
    loop {
        tokio::time::sleep(PAUSE).await;
        let mut now = processor.measure(&handle.processes());
        (now.graphics, now.temperature) = card.read();
        summary.lock().unwrap_or_else(|e| e.into_inner()).add(&now);
        tell(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_only_the_processes_it_is_given() {
        let mut mine = Processor::new(Path::new("/proc"));
        let me = [std::process::id()];
        mine.measure(&me);
        let until = Instant::now() + Duration::from_millis(300);
        while Instant::now() < until {
            std::hint::black_box(0);
        }
        let now = mine.measure(&me);
        assert!(now.processor > 0.0 && now.processor <= 100.0, "{now:?}");
        assert!(now.memory > 100_000);
        let mut nobody = Processor::new(Path::new("/proc"));
        assert_eq!(nobody.measure(&[u32::MAX]).memory, 0);
    }

    #[test]
    fn reads_an_amd_card() {
        let dir = tempfile::tempdir().unwrap();
        let card = dir.path().join("class/drm/card0/device");
        fs::create_dir_all(card.join("hwmon/hwmon3")).unwrap();
        fs::write(card.join("vendor"), "0x1002\n").unwrap();
        fs::write(card.join("gpu_busy_percent"), "42\n").unwrap();
        fs::write(card.join("hwmon/hwmon3/temp1_input"), "61000\n").unwrap();
        let host = Host {
            sys: dir.path().into(),
            ..Default::default()
        };
        assert_eq!(Card::find(&host).read(), (Some(42.0), Some(61.0)));
        fs::create_dir(card.join("power")).unwrap();
        fs::write(card.join("power/runtime_status"), "suspended\n").unwrap();
        assert!(matches!(Card::find(&host), Card::None));
    }

    #[test]
    fn sums_up_a_session() {
        let mut summary = Summary::default();
        assert_eq!(summary.finish(), None);
        for (processor, memory, graphics) in [(10.0, 5, None), (30.0, 3, Some(50.0))] {
            summary.add(&Performance {
                processor,
                memory,
                graphics,
                temperature: Some(60.0),
            });
        }
        let all = summary.finish().unwrap();
        assert_eq!(
            (all.processor, all.memory, all.graphics),
            (20.0, 5, Some(50.0))
        );
    }
}

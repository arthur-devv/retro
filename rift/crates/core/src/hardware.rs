//! What this computer is made of, as far as games care. Read from files the
//! system keeps, so no driver is loaded to ask it.

#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::path::PathBuf;

use serde::Serialize;
#[cfg(unix)]
use serde_json::Value;
use ts_rs::TS;

use crate::emulators::host::Host;
use crate::emulators::version;
#[cfg(unix)]
use crate::native;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Graphics {
    pub name: String,
    pub driver: String,
    /// The newest version its driver offers, or empty.
    pub vulkan: String,
}

/// Something Rift uses when it is there.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Helper {
    pub name: String,
    pub present: bool,
    pub about: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Hardware {
    pub system: String,
    pub kernel: String,
    pub processor: String,
    pub threads: u32,
    /// The newest vector instructions it has.
    pub vectors: String,
    #[ts(type = "number")]
    pub memory: u64,
    pub graphics: Vec<Graphics>,
    pub helpers: Vec<Helper>,
}

/// One thing a game asks of the computer.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Need {
    pub name: String,
    /// Unknown when the computer does not say.
    pub met: Option<bool>,
    pub detail: String,
}

#[cfg(unix)]
fn text(path: PathBuf) -> String {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.trim().to_owned()
}

#[cfg(unix)]
fn field<'a>(text: &'a str, name: &str) -> &'a str {
    let line = text.lines().find_map(|l| l.strip_prefix(name));
    line.and_then(|l| l.split_once(':'))
        .map_or("", |(_, v)| v.trim())
}

pub fn detect(host: &Host) -> Hardware {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        unsafe {
            GlobalMemoryStatusEx(&mut status);
        }
        return Hardware {
            system: windows_name(),
            kernel: host.arch.clone(),
            processor: registry(
                r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
                "ProcessorNameString",
            ),
            threads: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
            vectors: if is_x86_feature_detected!("avx2") {
                "AVX2"
            } else if is_x86_feature_detected!("avx") {
                "AVX"
            } else {
                ""
            }
            .into(),
            memory: status.ullTotalPhys,
            graphics: windows_graphics(),
            helpers: vec![],
        };
    }
    #[cfg(unix)]
    detect_linux(host)
}

/// A text from the registry of the whole computer, or empty.
#[cfg(windows)]
fn registry(key: &str, name: &str) -> String {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(key), wide(name));
    let mut text = [0u16; 512];
    let mut size = size_of_val(&text) as u32;
    let answer = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if answer != 0 {
        return String::new();
    }
    let end = text.iter().position(|c| *c == 0).unwrap_or(0);
    String::from_utf16_lossy(&text[..end]).trim().into()
}

#[cfg(windows)]
fn windows_name() -> String {
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    // Windows 11 still calls itself 10 there.
    let build = registry(key, "CurrentBuildNumber").parse().unwrap_or(0);
    let name = if build >= 22_000 {
        "Windows 11"
    } else {
        "Windows 10"
    };
    format!("{name} {}", registry(key, "DisplayVersion"))
        .trim()
        .into()
}

#[cfg(windows)]
fn windows_graphics() -> Vec<Graphics> {
    let class = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut found = Vec::<Graphics>::new();
    for number in 0..8 {
        let key = format!(r"{class}\{number:04}");
        let name = registry(&key, "DriverDesc");
        // What Windows shows without a driver says nothing of the card.
        let stands_in = name.starts_with("Microsoft ");
        if !name.is_empty() && !stands_in && found.iter().all(|g| g.name != name) {
            found.push(Graphics {
                name,
                driver: registry(&key, "DriverVersion"),
                vulkan: String::new(),
            });
        }
    }
    found
}

#[cfg(unix)]
fn detect_linux(host: &Host) -> Hardware {
    let release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let named = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="));
    let processor = text(host.proc.join("cpuinfo"));
    let flags = field(&processor, "flags");
    let has = |flag: &str| flags.split(' ').any(|f| f == flag);
    let memory = text(host.proc.join("meminfo"));
    let memory = field(&memory, "MemTotal").trim_end_matches(" kB");
    let helper = |program: &str, name: &str, about: &str| Helper {
        name: name.into(),
        present: host.find(program).is_some(),
        about: about.into(),
    };
    let proton = native::windows_runners(host)
        .into_iter()
        .find(|r| r.runner == native::Runner::Proton);
    Hardware {
        system: named.unwrap_or("Linux").trim_matches('"').into(),
        kernel: text(host.proc.join("sys/kernel/osrelease")),
        processor: field(&processor, "model name").into(),
        threads: processor
            .lines()
            .filter(|l| l.starts_with("processor"))
            .count() as u32,
        vectors: [("avx512f", "AVX-512"), ("avx2", "AVX2"), ("avx", "AVX")]
            .into_iter()
            .find(|(flag, _)| has(flag))
            .map_or("", |(_, name)| name)
            .into(),
        memory: memory.parse::<u64>().unwrap_or(0) * 1024,
        graphics: graphics(host),
        helpers: vec![
            Helper {
                name: "Proton".into(),
                present: proton.is_some(),
                about: proton.map_or("Runs Windows versions".into(), |p| p.name),
            },
            helper("wine", "Wine", "Runs Windows versions without Proton"),
            helper("umu-run", "umu", "Runs Proton in the Steam runtime"),
            helper(
                "mangohud",
                "MangoHud",
                "Shows frame rate and load over a game",
            ),
        ],
    }
}

#[cfg(unix)]
fn graphics(host: &Host) -> Vec<Graphics> {
    let names = fs::read(host.share.join("hwdata/pci.ids")).unwrap_or_default();
    let names = String::from_utf8_lossy(&names);
    let cards = fs::read_dir(host.sys.join("class/drm"));
    let mut cards: Vec<_> = cards
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            // Not "card1-DP-1", which is a connector.
            let name = e.file_name();
            let number = name.to_str().and_then(|n| n.strip_prefix("card"));
            number.is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(|e| e.path().join("device"))
        .collect();
    cards.sort();
    let cards = cards.iter().filter_map(|card| {
        let uevent = text(card.join("uevent"));
        let driver = uevent.lines().find_map(|l| l.strip_prefix("DRIVER="))?;
        let id = |name: &str| text(card.join(name)).trim_start_matches("0x").to_owned();
        let (vendor, device) = (id("vendor"), id("device"));
        Some(Graphics {
            name: device_name(&names, &vendor, &device),
            driver: driver.into(),
            vulkan: vulkan(host, driver),
        })
    });
    cards.collect()
}

/// From the list every distribution has: vendors at the start of a line,
/// their devices below them after a tab.
#[cfg(unix)]
fn device_name(names: &str, vendor: &str, device: &str) -> String {
    let maker = match vendor {
        "10de" => "NVIDIA",
        "1002" => "AMD",
        "8086" => "Intel",
        _ => "",
    };
    let known = names
        .lines()
        .skip_while(|l| !l.starts_with(vendor) || vendor.is_empty())
        .skip(1)
        .take_while(|l| l.starts_with(['\t', '#']))
        .find_map(|l| l.strip_prefix('\t')?.strip_prefix(device));
    let name = known.map(str::trim).filter(|n| !n.is_empty());
    let name = match name {
        // "AD106 [GeForce RTX 4060 Ti]": the second is what the box says.
        Some(name) => name
            .rsplit_once('[')
            .map_or(name, |(_, n)| n.trim_end_matches(']')),
        None => "graphics",
    };
    format!("{maker} {name}").trim().into()
}

/// What the driver says in the file the Vulkan loader finds it by.
#[cfg(unix)]
fn vulkan(host: &Host, driver: &str) -> String {
    let prefixes: &[&str] = match driver {
        "nvidia" => &["nvidia"],
        "nouveau" => &["nouveau"],
        "amdgpu" | "radeon" => &["radeon", "amd"],
        "i915" | "xe" => &["intel"],
        _ => return String::new(),
    };
    let folders = [host.share.join("vulkan/icd.d"), "/etc/vulkan/icd.d".into()];
    let mut versions: Vec<String> = folders
        .iter()
        .filter_map(|f| fs::read_dir(f).ok())
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            prefixes.iter().any(|p| name.starts_with(p))
        })
        .filter_map(|e| serde_json::from_slice::<Value>(&fs::read(e.path()).ok()?).ok())
        .filter_map(|v| Some(v["ICD"]["api_version"].as_str()?.to_owned()))
        .collect();
    versions.sort_by(|a, b| version::compare(a, b));
    let newest = versions.pop().unwrap_or_default();
    newest.splitn(3, '.').take(2).collect::<Vec<_>>().join(".")
}

impl Hardware {
    /// Is there a graphics card with this version of Vulkan?
    pub fn vulkan(&self, needed: &str) -> Need {
        let best = self
            .graphics
            .iter()
            .filter(|g| !g.vulkan.is_empty())
            .max_by(|a, b| version::compare(&a.vulkan, &b.vulkan));
        Need {
            name: format!("Vulkan {needed}"),
            met: best.map(|g| version::compare(&g.vulkan, needed).is_ge()),
            detail: match best {
                Some(g) => format!("{} has {}", g.name, g.vulkan),
                None => "Rift found no Vulkan driver it knows".into(),
            },
        }
    }
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_a_computer() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |name: &str, text: &str| {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write(
            "proc/cpuinfo",
            "processor\t: 0\nmodel name\t: Ryzen\nflags\t\t: sse avx avx2\n\nprocessor\t: 1\n",
        );
        write("proc/meminfo", "MemTotal:       16384 kB\n");
        write("sys/class/drm/card1/device/uevent", "DRIVER=amdgpu\n");
        write("sys/class/drm/card1/device/vendor", "0x1002\n");
        write("sys/class/drm/card1/device/device", "0x73bf\n");
        write("sys/class/drm/card1-DP-1/status", "");
        write(
            "share/hwdata/pci.ids",
            "1001  Other\n\t73bf  Wrong\n1002  Advanced Micro\n\t73bf  Navi 21 [Radeon RX 6800]\n\t\t1002 x  Sub\n",
        );
        write(
            "share/vulkan/icd.d/radeon_icd.x86_64.json",
            r#"{"ICD": {"api_version": "1.4.309"}}"#,
        );
        write(
            "share/vulkan/icd.d/lvp_icd.json",
            r#"{"ICD": {"api_version": "1.5.0"}}"#,
        );
        let host = Host {
            proc: root.join("proc"),
            sys: root.join("sys"),
            share: root.join("share"),
            ..Default::default()
        };
        let found = detect(&host);
        assert_eq!((found.processor.as_str(), found.threads), ("Ryzen", 2));
        assert_eq!((found.vectors.as_str(), found.memory), ("AVX2", 16 << 20));
        assert_eq!(
            found.graphics,
            [Graphics {
                name: "AMD Radeon RX 6800".into(),
                driver: "amdgpu".into(),
                vulkan: "1.4".into()
            }]
        );
        assert_eq!(found.vulkan("1.2").met, Some(true));
        assert_eq!(found.vulkan("1.10").met, Some(false));
        let bare = detect(&Host::default());
        assert_eq!(bare.vulkan("1.2").met, None);
    }
}

//! PKG and CIA files: games that come as an installer.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::host::Host;
use super::installation::{Installation, resolve};
use super::registry::{Base, Emulator, Location};
use crate::artwork::suffix;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format {
    Ps3,
    Vita,
    Ctr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    pub format: Format,
    pub title: String,
    pub content_id: String,
    /// A bought game, which needs a licence from the console.
    pub licensed: bool,
    pub encrypted: bool,
    program: u32,
}

fn bytes<const N: usize>(data: &[u8], at: usize) -> [u8; N] {
    data.get(at..at + N)
        .and_then(|b| b.try_into().ok())
        .unwrap_or([0; N])
}
fn be32(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes(data, at))
}
fn le32(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes(data, at))
}
fn be16(data: &[u8], at: usize) -> u16 {
    u16::from_be_bytes(bytes(data, at))
}

fn read_at(file: &mut File, offset: u64, size: u64) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut data = Vec::new();
    file.take(size).read_to_end(&mut data).ok()?;
    Some(data)
}

pub fn read(path: &Path) -> Option<Package> {
    match suffix(path).as_str() {
        "pkg" => read_pkg(&mut File::open(path).ok()?),
        "cia" => read_cia(&mut File::open(path).ok()?),
        _ => None,
    }
}

fn read_pkg(file: &mut File) -> Option<Package> {
    // "EP0102-NPEB00037_00-INTIRM9P00000000"
    static ID: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[A-Z]{2}[0-9]{4}-([A-Z]{4}[0-9]{5})_[0-9]{2}-[A-Z0-9]{16}$").unwrap()
    });
    let header = read_at(file, 0, 0x80)?;
    if !header.starts_with(b"\x7FPKG") {
        return None;
    }
    let format = match be16(&header, 6) {
        1 => Format::Ps3,
        2 => Format::Vita,
        _ => return None,
    };
    let content_id = std::str::from_utf8(header.get(0x30..0x54)?)
        .ok()?
        .to_owned();
    let title = ID.captures(&content_id)?[1].to_owned();

    // Numbered values. The first says which licence it takes: 1 and 2 are
    // bought games, 3 is free.
    let list = read_at(file, be32(&header, 8).into(), 0x1000)?;
    let mut licensed = false;
    let mut at = 0;
    for _ in 0..be32(&header, 12).min(64) {
        let size = be32(&list, at + 4) as usize;
        if be32(&list, at) == 1 {
            licensed = matches!(be32(&list, at + 8), 1 | 2);
            break;
        }
        if size > 0x1000 {
            break;
        }
        at += 8 + size;
    }
    Some(Package {
        format,
        title,
        content_id,
        licensed,
        encrypted: false,
        program: 0,
    })
}

fn read_cia(file: &mut File) -> Option<Package> {
    let aligned = |size: u32| (u64::from(size) + 63) & !63;
    let header = read_at(file, 0, 0x20)?;
    if le32(&header, 0) != 0x2020 {
        return None;
    }
    let offset = aligned(0x2020) + aligned(le32(&header, 8)) + aligned(le32(&header, 12));
    // The title metadata; the first content is the game.
    let meta = read_at(file, offset, 0xB34)?;
    if be32(&meta, 0) != 0x10004 || meta.len() < 0xB34 {
        return None;
    }
    Some(Package {
        format: Format::Ctr,
        title: format!("{:016x}", u64::from_be_bytes(bytes(&meta, 0x18C))),
        content_id: String::new(),
        licensed: false,
        encrypted: be16(&meta, 0xB0A) & 1 == 1,
        program: be32(&meta, 0xB04),
    })
}

impl Package {
    /// The program this package was installed as, if it has been.
    pub fn installed(
        &self,
        emulator: &Emulator,
        installation: &Installation,
        host: &Host,
    ) -> Option<PathBuf> {
        let root = resolve(&emulator.titles, installation, host)?;
        let path = match self.format {
            Format::Ps3 => root.join(&self.title).join("USRDIR/EBOOT.BIN"),
            Format::Vita => root.join(&self.title).join("eboot.bin"),
            Format::Ctr => root
                .join(&self.title[..8])
                .join(&self.title[8..])
                .join(format!("content/{:08x}.app", self.program)),
        };
        path.is_file().then_some(path)
    }

    pub fn missing_licence(&self, installation: &Installation, host: &Host) -> bool {
        if self.format != Format::Ps3 || !self.licensed {
            return false;
        }
        let homes = Location {
            base: Base::Config,
            paths: vec!["rpcs3/dev_hdd0/home".into()],
        };
        let names = [
            format!("{}.rap", self.content_id),
            format!("{}.edat", self.content_id),
        ];
        !resolve(&homes, installation, host).is_some_and(|folder| {
            walkdir::WalkDir::new(folder)
                .into_iter()
                .flatten()
                .any(|f| {
                    f.file_type().is_file() && names.iter().any(|n| f.file_name() == n.as_str())
                })
        })
    }
}

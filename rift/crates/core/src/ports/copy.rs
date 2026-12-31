//! Your copy of a game: is it one a project accepts, and handing it over.
//!
//! Your file is only ever read. A project that wants the game in its own
//! folder gets a copy: some of them write to it, so never a link.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use ts_rs::TS;

use super::Guide;
use crate::emulators::host::Host;
use crate::state_file::{read_limited, write_atomic};

/// The largest cartridge has 64 MB.
const CARTRIDGE: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Rule {
    /// Its exact contents are known. `place` is what the project calls it.
    Cartridge {
        accepted: Vec<Accepted>,
        place: String,
    },
    /// Only the ID at the start of the disc is compared.
    Disc { ids: Vec<String> },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Accepted {
    pub name: String,
    pub sha1: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Accepted,
    Refused,
    /// The project finds out when it is started.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct CopyCheck {
    pub verdict: Verdict,
    pub text: String,
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A Nintendo 64 cartridge in the byte order of the console, whichever of the
/// three common ones the file has.
pub fn cartridge(file: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = read_limited(file, CARTRIDGE).map_err(|_| "It could not be read.")?;
    let swap = match bytes.get(..4) {
        Some([0x80, 0x37, 0x12, 0x40]) => 1,
        Some([0x37, 0x80, 0x40, 0x12]) => 2,
        Some([0x40, 0x12, 0x37, 0x80]) => 4,
        _ => {
            return Err(
                "It is not a plain Nintendo 64 game. Unpack it if it is in an archive.".into(),
            );
        }
    };
    bytes.chunks_exact_mut(swap).for_each(<[u8]>::reverse);
    Ok(bytes)
}

/// The ID at the start of a GameCube or Wii disc, also inside RVZ and WIA.
fn disc_id(file: &Path) -> Option<String> {
    let mut file = File::open(file).ok()?;
    let mut start = [0; 6];
    file.read_exact(&mut start).ok()?;
    if matches!(&start[..4], b"RVZ\x01" | b"WIA\x01") {
        // After both headers comes a copy of the start of the disc.
        file.seek(SeekFrom::Start(0x58)).ok()?;
        file.read_exact(&mut start).ok()?;
    }
    let plain = start.iter().all(u8::is_ascii_alphanumeric);
    plain.then(|| String::from_utf8_lossy(&start).into_owned())
}

fn check_with(rule: &Rule, file: &Path) -> CopyCheck {
    let answer = |verdict, text: String| CopyCheck { verdict, text };
    match rule {
        Rule::Cartridge { accepted, .. } => match cartridge(file) {
            Err(why) => answer(Verdict::Refused, format!("Your copy will not work. {why}")),
            Ok(bytes) => {
                let sha1 = hex(&Sha1::digest(&bytes));
                match accepted.iter().find(|a| a.sha1 == sha1) {
                    Some(a) => answer(
                        Verdict::Accepted,
                        format!("Your copy is the one it needs: {}.", a.name),
                    ),
                    None => {
                        let mut names: Vec<_> = accepted.iter().map(|a| a.name.as_str()).collect();
                        names.dedup();
                        let names = names.join(", ");
                        answer(
                            Verdict::Refused,
                            format!(
                                "Your copy is another version, or was changed. It accepts {names}."
                            ),
                        )
                    }
                }
            }
        },
        Rule::Disc { ids } => match disc_id(file) {
            Some(id) if ids.contains(&id) => answer(
                Verdict::Accepted,
                format!(
                    "Your disc has an ID it supports ({id}). The rest of the disc was not checked."
                ),
            ),
            Some(id) => answer(
                Verdict::Refused,
                format!("Your disc is {id}. It accepts {}.", ids.join(", ")),
            ),
            None => answer(
                Verdict::Unknown,
                "Rift cannot read this kind of disc image. The project checks it when it starts."
                    .into(),
            ),
        },
    }
}

impl Guide {
    pub fn check(&self, file: &Path) -> CopyCheck {
        check_with(&self.copy, file)
    }

    /// Give the project its own copy, if it wants one and has none. Only a
    /// copy it accepts, and never over a file that is there.
    pub fn hand_over(&self, file: &Path, host: &Host) -> Result<(), String> {
        let Rule::Cartridge { accepted, place } = &self.copy else {
            return Ok(());
        };
        let folder = self.folder(host);
        let target = folder.join(place);
        let has = |name: &String| folder.join(name).exists();
        if target.symlink_metadata().is_ok() || self.prepared.iter().any(has) {
            return Ok(());
        }
        let bytes = cartridge(file)?;
        let sha1 = hex(&Sha1::digest(&bytes));
        if !accepted.iter().any(|a| a.sha1 == sha1) {
            return Err("Your copy is not one it accepts.".into());
        }
        fs::create_dir_all(&folder)
            .and_then(|()| write_atomic(&target, &bytes, 0o600))
            .map_err(|e| format!("Could not copy the game to {}: {e}", folder.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: [u8; 8] = [0x80, 0x37, 0x12, 0x40, 1, 2, 3, 4];

    #[test]
    fn knows_a_cartridge_in_any_byte_order() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("game");
        let rule = Rule::Cartridge {
            accepted: vec![Accepted {
                name: "US".into(),
                sha1: hex(&Sha1::digest(PLAIN)),
            }],
            place: "x".into(),
        };
        for swapped in [
            PLAIN,
            [0x37, 0x80, 0x40, 0x12, 2, 1, 4, 3],
            [0x40, 0x12, 0x37, 0x80, 4, 3, 2, 1],
        ] {
            fs::write(&file, swapped).unwrap();
            assert_eq!(cartridge(&file).unwrap(), PLAIN);
            assert_eq!(check_with(&rule, &file).verdict, Verdict::Accepted);
        }
        fs::write(&file, [&PLAIN[..], b"hack"].concat()).unwrap();
        assert_eq!(check_with(&rule, &file).verdict, Verdict::Refused);
        fs::write(&file, "PK\x03\x04").unwrap();
        assert!(check_with(&rule, &file).text.contains("archive"));
        assert_eq!(
            check_with(&rule, &dir.path().join("gone")).verdict,
            Verdict::Refused
        );
    }

    #[test]
    fn reads_the_id_of_a_disc() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("disc");
        let rule = Rule::Disc {
            ids: vec!["GZ2E01".into()],
        };
        let verdict = |bytes: &[u8]| {
            fs::write(&file, bytes).unwrap();
            check_with(&rule, &file).verdict
        };
        assert_eq!(verdict(b"GZ2E01\0\0"), Verdict::Accepted);
        assert_eq!(verdict(b"GMSE01\0\0"), Verdict::Refused);
        assert_eq!(verdict(b"CISO\0\0\0\0"), Verdict::Unknown);
        let mut rvz = b"RVZ\x01".to_vec();
        rvz.resize(0x58, 0);
        rvz.extend(b"GZ2E01");
        assert_eq!(verdict(&rvz), Verdict::Accepted);
    }
}

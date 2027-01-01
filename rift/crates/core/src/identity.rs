//! Recognises a game file that got another name or folder.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

use crate::library::hex;

const PART: u64 = 256 * 1024;

/// The size of a file and when it changed, to see whether it is the same.
pub fn stamp(file: &Path) -> Option<(u64, i64)> {
    let meta = file.metadata().ok().filter(|m| m.is_file())?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((meta.len(), modified.as_secs() as i64))
}

/// What is in a file: its size, and its start, middle and end. Reading all of
/// a disc would take minutes.
pub fn fingerprint(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut hash = Sha256::new();
    hash.update(size.to_le_bytes());
    let mut part = Vec::new();
    let starts = if size <= 3 * PART {
        vec![0]
    } else {
        vec![0, size / 2 - PART / 2, size - PART]
    };
    let length = if starts.len() == 1 { size } else { PART };
    for start in starts {
        part.clear();
        file.seek(SeekFrom::Start(start))?;
        (&mut file).take(length).read_to_end(&mut part)?;
        hash.update(&part);
    }
    Ok(hex(&hash.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_follows_the_contents() {
        let dir = tempfile::tempdir().unwrap();
        let of = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            fingerprint(&path).unwrap()
        };
        assert_eq!(of("a", b"same"), of("b", b"same"));
        assert_ne!(of("a", b"same"), of("b", b"some"));
        assert_ne!(of("empty", b""), of("a", b"same"));
        let mut large = vec![1u8; 4 * PART as usize];
        let first = of("large", &large);
        for at in [0, large.len() / 2, large.len() - 1] {
            large[at] = 2;
            assert_ne!(of("large", &large), first, "{at}");
            large[at] = 1;
        }
        large.push(1);
        assert_ne!(of("large", &large), first, "another size");
    }
}

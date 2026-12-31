//! Which files count as artwork.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const MAX_INPUT_BYTES: u64 = 32 * 1024 * 1024;
pub const POSTER_RATIO: f64 = 2.0 / 3.0;

pub fn suffix(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

fn header(path: &Path) -> Option<Vec<u8>> {
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_INPUT_BYTES {
        return None;
    }
    let mut bytes = Vec::with_capacity(16);
    File::open(path)
        .ok()?
        .take(16)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// A readable image whose contents are what its name says.
pub fn is_raster(path: &Path) -> bool {
    let Some(head) = header(path) else {
        return false;
    };
    match suffix(path).as_str() {
        "png" => head.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => head.starts_with(b"\xff\xd8\xff"),
        "webp" => head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP"),
        "gif" => head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a"),
        "bmp" => head.starts_with(b"BM"),
        _ => false,
    }
}

/// Some scrapers saved JPEG scans under a .png name.
pub fn is_misnamed_jpeg(path: &Path) -> bool {
    suffix(path) == "png" && header(path).is_some_and(|h| h.starts_with(b"\xff\xd8\xff"))
}

pub fn raster(path: PathBuf) -> Option<PathBuf> {
    is_raster(&path).then_some(path)
}

/// Close enough to 2:3 to be trimmed to it.
pub fn fits_poster(width: u32, height: u32) -> bool {
    let ratio = f64::from(width) / f64::from(height.max(1));
    width > 0 && (POSTER_RATIO * 0.85..=POSTER_RATIO / 0.85).contains(&ratio)
}

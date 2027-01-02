//! Finds the art for a game and draws it at the size it is shown.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::metadata::Orientation;
use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, ImageResult, Rgb, RgbImage, RgbaImage,
};
use sha2::{Digest, Sha256};

use crate::artwork::{MAX_INPUT_BYTES, fits_poster, is_misnamed_jpeg, is_raster, suffix};
use crate::library::{Game, hex};
use crate::state_file::write_atomic;

const SURFACE: Rgb<u8> = Rgb([0x1c, 0x1f, 0x24]);
/// Part of the cache key: raise it when drawing changes.
const REVISION: u32 = 2;
/// Of a cover from elsewhere.
const MAX_PIXELS: u64 = 16 * 1024 * 1024;
const MAX_SIDE: u32 = 8192;

#[derive(Clone)]
pub struct Picture {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Poster {
        width: u32,
    },
    /// The cover's own colours, for behind a game page.
    Backdrop,
    /// A small picture of the game, for the same place.
    Scene,
}

pub struct Covers {
    /// Covers chosen in the application, by the hash of the game's ID.
    chosen: PathBuf,
    cache: PathBuf,
}

fn modified(path: &Path) -> u128 {
    let time = path.metadata().and_then(|m| m.modified()).ok();
    time.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

impl Covers {
    pub fn new(chosen: PathBuf, cache: PathBuf) -> Self {
        Self { chosen, cache }
    }

    fn own_path(&self, id: &str) -> PathBuf {
        self.chosen
            .join(format!("{}.png", hex(&Sha256::digest(id))))
    }
    fn portrait_path(&self, id: &str) -> PathBuf {
        let name = hex(&Sha256::digest(id));
        self.chosen.join(format!("portraits/{name}.jpg"))
    }

    fn fetched(&self, folder: &str, id: &str, kind: &str) -> PathBuf {
        let name = hex(&Sha256::digest(id));
        self.chosen.join(format!("{folder}/{name}.{kind}"))
    }
    /// A cover of another shape, for a game that had none at all.
    fn box_path(&self, id: &str) -> PathBuf {
        self.fetched("boxes", id, "jpg")
    }
    fn hero_path(&self, id: &str) -> PathBuf {
        self.fetched("heroes", id, "jpg")
    }
    fn scene_path(&self, id: &str) -> PathBuf {
        self.fetched("scenes", id, "png")
    }
    fn logo_path(&self, id: &str) -> PathBuf {
        self.fetched("logos", id, "png")
    }

    /// Yours, then a fetched portrait, then what the library found, then
    /// whatever else was fetched.
    pub fn poster_file(&self, game: &Game) -> Option<PathBuf> {
        let a = &game.assets;
        [self.own_path(&game.id), self.portrait_path(&game.id)]
            .into_iter()
            .find(|p| is_ours(p))
            .or_else(|| {
                [&a.box_art, &a.legacy_scan, &a.box_front, &a.auto_cover]
                    .into_iter()
                    .find_map(Clone::clone)
            })
            .or_else(|| Some(self.box_path(&game.id)).filter(|p| is_ours(p)))
    }

    /// The wide picture that was fetched for behind its page.
    pub fn hero(&self, id: &str) -> Option<PathBuf> {
        Some(self.hero_path(id)).filter(|p| is_ours(p))
    }

    /// A picture of the game being played, for when there is no such picture.
    pub fn scene(&self, id: &str) -> Option<PathBuf> {
        Some(self.scene_path(id)).filter(|p| is_ours(p))
    }

    /// The library's logo, or the one that was fetched.
    pub fn logo(&self, game: &Game) -> Option<PathBuf> {
        let own = game.assets.logo.clone();
        own.or_else(|| Some(self.logo_path(&game.id)).filter(|p| is_ours(p)))
    }

    /// Is there a cover you chose yourself?
    pub fn has_own(&self, id: &str) -> bool {
        is_ours(&self.own_path(id))
    }

    /// Nothing portrait to show: no cover of your own, no fetched one, and art
    /// of another shape.
    pub fn needs_portrait(&self, game: &Game) -> bool {
        if game.id.is_empty() || self.has_own(&game.id) || self.portrait_path(&game.id).exists() {
            return false;
        }
        let size = self.poster_file(game).and_then(|file| dimensions(&file));
        !size.is_some_and(|(width, height)| fits_poster(width, height))
    }

    // ── changing them ────────────────────────────────────────────────

    /// Where a game's cover goes. A link there could lead anywhere.
    fn place(&self, file: PathBuf) -> Option<PathBuf> {
        let is_link = |p: &Path| fs::symlink_metadata(p).is_ok_and(|m| m.is_symlink());
        let blocked = is_link(&self.chosen)
            || file.parent().is_some_and(is_link)
            || fs::symlink_metadata(&file).is_ok_and(|m| !m.is_file());
        (!blocked).then_some(file)
    }

    /// Make this picture the game's cover. Only its pixels are kept.
    pub fn write_own(&self, id: &str, bytes: &[u8]) -> Result<(), String> {
        let file = self
            .place(self.own_path(id))
            .filter(|_| !id.is_empty())
            .ok_or("Rift's cover location is unavailable")?;
        if bytes.is_empty() || bytes.len() as u64 > MAX_INPUT_BYTES {
            return Err("Cover images must be between 1 byte and 32 MiB".into());
        }
        let art = decode_outside(bytes)
            .ok_or("The cover is corrupt, too large, or in an unsupported image format")?;
        let art = if art.color().has_alpha() {
            DynamicImage::from(art.into_rgba8())
        } else {
            art.into_rgb8().into()
        };
        let mut png = Cursor::new(Vec::new());
        let saved = art
            .write_to(&mut png, ImageFormat::Png)
            .map_err(std::io::Error::other)
            .and_then(|()| fs::create_dir_all(&self.chosen))
            .and_then(|()| write_atomic(&file, png.get_ref(), 0o600));
        saved.map_err(|e| {
            log::error!("{}: {e}", file.display());
            "Could not save the cover in Rift's configuration directory".into()
        })
    }

    /// Back to the cover the library found.
    /// Give the cover you chose, and the portrait that was found, to another
    /// game. One that has its own keeps it.
    pub fn hand_over(&self, from: &str, to: &str) -> std::io::Result<()> {
        for path in [
            Self::own_path,
            Self::portrait_path,
            Self::box_path,
            Self::hero_path,
            Self::scene_path,
            Self::logo_path,
        ] {
            let (from, to) = (path(self, from), path(self, to));
            if from.exists() && !to.exists() {
                fs::rename(from, to)?;
            }
        }
        Ok(())
    }

    pub fn remove_own(&self, id: &str) -> Result<(), String> {
        let gone = self
            .place(self.own_path(id))
            .is_some_and(|file| !file.exists() || fs::remove_file(file).is_ok());
        gone.then_some(())
            .ok_or("Could not remove Rift's custom cover".into())
    }

    /// Keep a fetched portrait. Never replaces or removes other artwork.
    pub fn write_portrait(&self, id: &str, bytes: &[u8]) -> bool {
        self.write_portrait_at(id, bytes, 92)
    }

    /// The same, for thousands of covers where every one should be small.
    pub fn write_portrait_at(&self, id: &str, bytes: &[u8], quality: u8) -> bool {
        let Some(file) = self.place(self.portrait_path(id)) else {
            return false;
        };
        let Some(mut art) = decode_outside(bytes) else {
            return false;
        };
        if !fits_poster(art.width(), art.height()) {
            return false;
        }
        if art.width().max(art.height()) > 1200 {
            art = art.resize(1200, 1200, FilterType::CatmullRom);
        }
        let Some(jpeg) = jpeg(&flatten(&art), quality) else {
            return false;
        };
        let folder = file.parent().expect("inside the covers");
        fs::create_dir_all(folder)
            .and_then(|()| write_atomic(&file, &jpeg, 0o644))
            .inspect_err(|e| log::error!("{}: {e}", file.display()))
            .is_ok()
    }

    /// Keep a fetched cover that is not 2:3, for a game without any.
    pub fn write_box(&self, id: &str, bytes: &[u8]) -> bool {
        let like_a_box = |w: f64, h: f64| (0.45..=2.0).contains(&(w / h)) && w.min(h) >= 120.0;
        self.write_fetched(self.box_path(id), bytes, like_a_box, (1200, 1200), false)
    }

    /// Keep a fetched picture for behind the page of a game.
    pub fn write_hero(&self, id: &str, bytes: &[u8]) -> bool {
        let wide = |w: f64, h: f64| w >= h * 1.7 && w >= 900.0;
        self.write_fetched(self.hero_path(id), bytes, wide, (1920, 1240), false)
    }

    pub fn write_scene(&self, id: &str, bytes: &[u8]) -> bool {
        let any = |w: f64, h: f64| w >= 128.0 && h >= 96.0;
        self.write_fetched(self.scene_path(id), bytes, any, (1280, 960), true)
    }

    /// Keep a fetched logo, with what is transparent in it.
    pub fn write_logo(&self, id: &str, bytes: &[u8]) -> bool {
        let any = |w: f64, h: f64| w >= 40.0 && h >= 16.0;
        self.write_fetched(self.logo_path(id), bytes, any, (900, 420), true)
    }

    fn write_fetched(
        &self,
        file: PathBuf,
        bytes: &[u8],
        fits: impl Fn(f64, f64) -> bool,
        (width, height): (u32, u32),
        lossless: bool,
    ) -> bool {
        let clear = file.parent().is_some_and(|p| p.ends_with("logos"));
        let Some(file) = self.place(file) else {
            return false;
        };
        let Some(mut art) = decode_outside(bytes) else {
            return false;
        };
        if !fits(art.width().into(), art.height().into()) || (clear && !art.color().has_alpha()) {
            return false;
        }
        if art.width() > width || art.height() > height {
            art = art.resize(width, height, FilterType::CatmullRom);
        }
        let drawn = if lossless {
            let mut png = Cursor::new(Vec::new());
            let drawn = DynamicImage::from(art.into_rgba8()).write_to(&mut png, ImageFormat::Png);
            drawn.ok().map(|()| png.into_inner())
        } else {
            jpeg(&flatten(&art), 90)
        };
        let Some(drawn) = drawn else { return false };
        fs::create_dir_all(file.parent().expect("inside the covers"))
            .and_then(|()| write_atomic(&file, &drawn, 0o644))
            .inspect_err(|e| log::error!("{}: {e}", file.display()))
            .is_ok()
    }

    /// The cover that was fetched for this, if one was.
    pub fn portrait(&self, id: &str) -> Option<PathBuf> {
        let all = [self.portrait_path(id), self.box_path(id)];
        all.into_iter().find(|p| is_ours(p))
    }

    /// Changes whenever its art does; empty when it has no cover.
    pub fn version(&self, game: &Game) -> String {
        let Some(file) = self.poster_file(game) else {
            return String::new();
        };
        let more = [Self::hero_path, Self::scene_path, Self::logo_path];
        let more = more.map(|path| path(self, &game.id));
        let more = more.iter().filter(|p| p.exists()).map(|p| version(p));
        std::iter::once(version(&file)).chain(more).collect()
    }

    /// The scan of the box, when that is not already the cover.
    pub fn box_file(&self, game: &Game) -> Option<PathBuf> {
        let scan = game
            .assets
            .box_art
            .clone()
            .or_else(|| game.assets.legacy_scan.clone())?;
        (self.poster_file(game).as_ref() != Some(&scan)).then_some(scan)
    }

    pub fn draw(&self, file: &Path, kind: Kind) -> Option<Picture> {
        let kind = match kind {
            // A few steps, so that resizing the window reuses what is there.
            Kind::Poster { width } => Kind::Poster {
                width: width.clamp(64, 1024).next_multiple_of(64),
            },
            other => other,
        };
        let key = format!(
            "{REVISION}\0{}\0{}\0{kind:?}",
            file.display(),
            modified(file)
        );
        let cached = self
            .cache
            .join(format!("{}.jpg", hex(&Sha256::digest(key)[..16])));
        if let Ok(bytes) = fs::read(&cached) {
            return Some(Picture {
                bytes,
                mime: "image/jpeg",
            });
        }
        let art = decode(file)?;
        let drawn = match kind {
            Kind::Poster { width } => poster(&art, width),
            // It was made for a small screen, so large it is a little soft.
            Kind::Scene => imageops::fast_blur(&fill(&flatten(&art), 1280, 480), 2.5),
            Kind::Backdrop => imageops::fast_blur(&fill(&flatten(&art), 192, 80), 12.0),
        };
        let bytes = jpeg(&drawn, 90)?;
        let saved =
            fs::create_dir_all(&self.cache).and_then(|()| write_atomic(&cached, &bytes, 0o644));
        if let Err(e) = saved {
            log::warn!("could not cache a cover: {e}");
        }
        Some(Picture {
            bytes,
            mime: "image/jpeg",
        })
    }

    /// Delete the oldest cached drawings until they fit in `limit` bytes.
    pub fn trim(&self, limit: u64) {
        let mut files: Vec<_> = fs::read_dir(&self.cache)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some((e.metadata().ok()?, e.path())))
            .filter(|(m, _)| m.is_file())
            .collect();
        let mut total: u64 = files.iter().map(|(m, _)| m.len()).sum();
        files.sort_by_key(|(m, _)| m.modified().ok());
        for (meta, path) in files {
            if total <= limit {
                break;
            }
            total -= meta.len();
            let _ = fs::remove_file(&path);
        }
    }
}

/// Changes with what is at this path.
pub fn version(file: &Path) -> String {
    hex(&Sha256::digest(format!("{}\0{}", file.display(), modified(file)))[..6])
}

/// A picture as it is on disk.
pub fn original(file: &Path) -> Option<Picture> {
    let mime = match suffix(file).as_str() {
        _ if is_misnamed_jpeg(file) => "image/jpeg",
        _ if !is_raster(file) => return None,
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => "image/jpeg",
    };
    Some(Picture {
        bytes: fs::read(file).ok()?,
        mime,
    })
}

/// A readable file of our own, and not a link to another.
fn is_ours(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) && is_raster(path)
}

/// The picture SteamGridDB serves for a cover it had to remove: a line of
/// pink text on black.
pub fn is_takedown(bytes: &[u8]) -> bool {
    let Some(art) = decode_outside(bytes) else {
        return false;
    };
    let art = art.to_rgb8();
    let (mut dark, mut pink, mut other) = (0, 0, 0);
    for [r, g, b] in art.pixels().step_by(3).map(|p| p.0) {
        if r.max(g).max(b) < 40 {
            dark += 1;
        } else if g < 60 && r > b && b > r / 3 {
            pink += 1;
        } else {
            other += 1;
        }
    }
    dark > 20 * (pink + other) && pink > 0 && other * 20 <= pink
}

fn jpeg(art: &RgbImage, quality: u8) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, quality)
        .encode_image(art)
        .ok()?;
    Some(bytes)
}

fn dimensions(file: &Path) -> Option<(u32, u32)> {
    let mut reader = ImageReader::open(file).ok()?;
    if is_misnamed_jpeg(file) {
        reader.set_format(ImageFormat::Jpeg);
    }
    reader.into_dimensions().ok()
}

/// Decode the right way up, unless there are more than `pixels`.
fn decode_bytes(
    bytes: &[u8],
    format: Option<ImageFormat>,
    pixels: u64,
) -> ImageResult<DynamicImage> {
    let mut reader = match format {
        Some(format) => ImageReader::with_format(Cursor::new(bytes), format),
        None => ImageReader::new(Cursor::new(bytes)).with_guessed_format()?,
    };
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    if width.max(height) > MAX_SIDE || u64::from(width) * u64::from(height) > pixels {
        let kind = image::error::LimitErrorKind::DimensionError;
        let error = image::error::LimitError::from_kind(kind);
        return Err(image::ImageError::Limits(error));
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut art = DynamicImage::from_decoder(decoder)?;
    art.apply_orientation(orientation);
    Ok(art)
}

fn decode(file: &Path) -> Option<DynamicImage> {
    let bytes = original(file)?.bytes;
    let format = is_misnamed_jpeg(file).then_some(ImageFormat::Jpeg);
    decode_bytes(&bytes, format, u64::MAX)
        .inspect_err(|e| log::warn!("{}: {e}", file.display()))
        .ok()
}

/// Decode something that is not from the library.
fn decode_outside(bytes: &[u8]) -> Option<DynamicImage> {
    decode_bytes(bytes, None, MAX_PIXELS).ok()
}

/// A small copy, to choose by.
pub fn preview(bytes: &[u8]) -> Option<Picture> {
    let mut art = decode_outside(bytes)?;
    if art.width().max(art.height()) > 320 {
        art = art.thumbnail(320, 320);
    }
    Some(Picture {
        bytes: jpeg(&flatten(&art), 88)?,
        mime: "image/jpeg",
    })
}

/// The middle of a picture as a square, for a profile. It is drawn again, so
/// nothing of the file is left, such as where a photo was taken.
pub(crate) fn square(bytes: &[u8], side: u32) -> Option<Vec<u8>> {
    jpeg(&fill(&flatten(&decode_outside(bytes)?), side, side), 88)
}

/// Art with transparency gets the surface colour behind it.
fn flatten(art: &DynamicImage) -> RgbImage {
    if !art.color().has_alpha() {
        return art.to_rgb8();
    }
    let art: RgbaImage = art.to_rgba8();
    RgbImage::from_fn(art.width(), art.height(), |x, y| {
        let p = art.get_pixel(x, y).0;
        let alpha = u32::from(p[3]);
        Rgb(std::array::from_fn(|i| {
            ((u32::from(p[i]) * alpha + u32::from(SURFACE.0[i]) * (255 - alpha)) / 255) as u8
        }))
    })
}

/// Cover the whole size, trimming what is over.
fn fill(art: &RgbImage, width: u32, height: u32) -> RgbImage {
    let scale = f64::max(
        f64::from(width) / f64::from(art.width()),
        f64::from(height) / f64::from(art.height()),
    );
    let (w, h) = (f64::from(width) / scale, f64::from(height) / scale);
    let (w, h) = (
        (w.round() as u32).clamp(1, art.width()),
        (h.round() as u32).clamp(1, art.height()),
    );
    let part = imageops::crop_imm(art, (art.width() - w) / 2, (art.height() - h) / 2, w, h);
    imageops::resize(&*part, width, height, FilterType::CatmullRom)
}

/// Art close to 2:3 is trimmed to it. Anything else would lose too much, and
/// is placed whole over a blurred copy of itself.
fn poster(art: &DynamicImage, width: u32) -> RgbImage {
    let height = width * 3 / 2;
    let art = flatten(art);
    if fits_poster(art.width(), art.height()) {
        return fill(&art, width, height);
    }
    let backdrop = imageops::fast_blur(&fill(&art, 60, 90), 5.0);
    let mut out = imageops::resize(&backdrop, width, height, FilterType::Triangle);
    for (_, y, pixel) in out.enumerate_pixels_mut() {
        let shade = 70.0 + 80.0 * y as f32 / height as f32;
        for (channel, dark) in pixel.0.iter_mut().zip([10.0, 11.0, 13.0]) {
            *channel = ((f32::from(*channel) * (255.0 - shade) + dark * shade) / 255.0) as u8;
        }
    }
    let margin = width * 6 / 100;
    let (space_w, space_h) = (width - 2 * margin, height - 2 * margin);
    let scale = f64::min(
        f64::from(space_w) / f64::from(art.width()),
        f64::from(space_h) / f64::from(art.height()),
    );
    let size = |side: u32| ((f64::from(side) * scale) as u32).max(1);
    let art = imageops::resize(
        &art,
        size(art.width()),
        size(art.height()),
        FilterType::CatmullRom,
    );
    let at = |outer: u32, inner: u32| i64::from((outer - inner) / 2);
    imageops::replace(
        &mut out,
        &art,
        at(width, art.width()),
        at(height, art.height()),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Assets;

    #[test]
    fn draws_every_shape_as_a_poster_and_caches_it() {
        let dir = tempfile::tempdir().unwrap();
        let covers = Covers::new(dir.path().join("covers"), dir.path().join("cache"));
        for (name, w, h) in [("portrait", 200, 300), ("wide", 400, 200), ("tiny", 1, 1)] {
            let file = dir.path().join(format!("{name}.png"));
            RgbImage::from_pixel(w, h, Rgb([200, 10, 10]))
                .save(&file)
                .unwrap();
            let picture = covers.draw(&file, Kind::Poster { width: 140 }).unwrap();
            let drawn = image::load_from_memory(&picture.bytes).unwrap();
            assert_eq!((drawn.width(), drawn.height()), (192, 288), "{name}");
            assert!(covers.draw(&file, Kind::Backdrop).is_some());
        }
        assert_eq!(fs::read_dir(dir.path().join("cache")).unwrap().count(), 6);
        covers.trim(0);
        assert_eq!(fs::read_dir(dir.path().join("cache")).unwrap().count(), 0);
    }

    #[test]
    fn prefers_your_cover_and_reads_misnamed_scans() {
        let dir = tempfile::tempdir().unwrap();
        let covers = Covers::new(dir.path().join("covers"), dir.path().join("cache"));
        let scan = dir.path().join("scan.png");
        let pixels = RgbImage::from_pixel(20, 30, SURFACE);
        pixels.save_with_format(&scan, ImageFormat::Jpeg).unwrap();
        let game = Game {
            id: "snes/x".into(),
            assets: Assets {
                legacy_scan: Some(scan.clone()),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(covers.poster_file(&game), Some(scan.clone()));
        assert!(covers.draw(&scan, Kind::Poster { width: 64 }).is_some());
        assert_eq!(covers.box_file(&game), None, "already the cover");

        fs::create_dir_all(dir.path().join("covers")).unwrap();
        let own = dir
            .path()
            .join("covers")
            .join(format!("{}.png", hex(&Sha256::digest("snes/x"))));
        let before = covers.version(&game);
        pixels.save(&own).unwrap();
        assert_eq!(covers.poster_file(&game), Some(own));
        assert_ne!(covers.version(&game), before);
        assert_eq!(covers.box_file(&game), Some(scan));
    }

    #[test]
    fn your_cover_never_touches_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let covers = Covers::new(dir.path().join("config/covers"), dir.path().join("cache"));
        let mut png = Cursor::new(Vec::new());
        let pixels = RgbImage::from_pixel(16, 24, Rgb([1, 2, 3]));
        pixels.write_to(&mut png, ImageFormat::Png).unwrap();
        let png = png.into_inner();
        let id = "../../../sample";
        let game = Game {
            id: id.into(),
            ..Default::default()
        };
        assert!(covers.needs_portrait(&game));
        covers.write_own(id, &png).unwrap();
        assert!(covers.has_own(id) && !covers.needs_portrait(&game));
        let own = covers.own_path(id);
        assert_eq!(own.parent(), Some(&*dir.path().join("config/covers")));
        assert_eq!(image::open(&own).unwrap().to_rgb8(), pixels);
        // Two in a row can get the same time on Windows.
        let file = fs::File::options().write(true).open(&own).unwrap();
        file.set_modified(UNIX_EPOCH).unwrap();
        drop(file);
        let before = covers.version(&game);
        covers.write_own(id, &png).unwrap();
        assert_ne!(covers.version(&game), before);

        // What cannot be used changes nothing.
        for bad in [&b""[..], b"invalid image", b"<svg/>"] {
            assert!(covers.write_own(id, bad).is_err());
        }
        assert!(covers.has_own(id));
        covers.remove_own(id).unwrap();
        covers.remove_own(id).unwrap();
        assert!(!own.exists());

        #[cfg(unix)]
        {
            // Nor is a link followed.
            let source = dir.path().join("mine.png");
            fs::write(&source, &png).unwrap();
            std::os::unix::fs::symlink(&source, &own).unwrap();
            assert!(!covers.has_own(id));
            assert!(covers.write_own(id, &png).is_err() && covers.remove_own(id).is_err());
            assert_eq!(fs::read(&source).unwrap(), png);
        }
    }

    #[test]
    fn keeps_only_portraits() {
        let dir = tempfile::tempdir().unwrap();
        let covers = Covers::new(dir.path().join("covers"), dir.path().join("cache"));
        let png = |width, height| {
            let mut png = Cursor::new(Vec::new());
            let pixels = RgbImage::from_pixel(width, height, SURFACE);
            pixels.write_to(&mut png, ImageFormat::Png).unwrap();
            png.into_inner()
        };
        let wide = dir.path().join("wide.png");
        fs::write(&wide, png(30, 30)).unwrap();
        let mut game = Game {
            id: "a".into(),
            ..Default::default()
        };
        game.assets.box_front = Some(wide.clone());
        assert!(covers.needs_portrait(&game));
        assert!(!covers.write_portrait("a", &png(30, 30)));
        assert!(covers.write_portrait("a", &png(1300, 1950)));
        let kept = covers.poster_file(&game).unwrap();
        assert_eq!(image::image_dimensions(&kept).unwrap(), (800, 1200));
        assert!(!covers.needs_portrait(&game));
        assert_eq!(image::image_dimensions(&wide).unwrap(), (30, 30));
        let mut note = RgbImage::new(60, 90);
        for x in 10..50 {
            note.put_pixel(x, 45, image::Rgb([222, 22, 120]));
        }
        let png_of = |art: &RgbImage| {
            let mut out = std::io::Cursor::new(Vec::new());
            art.write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        assert!(is_takedown(&png_of(&note)));
        for x in 10..50 {
            note.put_pixel(x, 46, image::Rgb([230, 170, 40]));
        }
        assert!(!is_takedown(&png_of(&note)), "gold letters on black");
        assert!(!is_takedown(&png(60, 90)));
        assert!(preview(&png(3000, 1000)).is_some());
        assert!(preview(&png(5000, 4000)).is_none(), "too many pixels");
    }
}

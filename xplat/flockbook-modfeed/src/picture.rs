//! `picture`: one picture of a conversation as a file the mod can draw (`image(path)`) or open. The bytes are read
//! back from the log on demand (`log_image::read` checks the fingerprint) or from the file agy keeps beside its log;
//! nothing is kept in memory. A thumbnail is the picture scaled down to fit a box (never up) as PNG; `--full` copies
//! the picture as it is, for the default app. Both go to the mod's cache folder (mode 700, files 600), named by the
//! picture's fingerprint, written whole (a temp file, then rename) so the mod never draws half a file. Old files are
//! removed (`KEEP`, `MAX_BYTES`). Nothing leaves the machine; a web URL is never fetched.

use herdr_core::log_image::{self, Format, Ref};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Thumbnails not used for this long are removed.
pub const KEEP: Duration = Duration::from_secs(7 * 24 * 3600);
/// The full-size copy the default app opened.
pub const KEEP_FULL: Duration = Duration::from_secs(3600);
/// The cache folder's largest size; the oldest files go first.
pub const MAX_BYTES: u64 = 200 * 1024 * 1024;
/// Pictures larger than these are not decoded (as `serve` offers them).
pub const MAX_SIDE: i64 = 12_000;
pub const MAX_PIXELS: i64 = 50_000_000;
/// The largest thumbnail box side the mod may ask for.
pub const MAX_BOX: u32 = 4096;
/// `--view`: the in-app viewer's size, the longest side at most this (never larger than the picture).
pub const VIEW_SIDE: u32 = 2048;
/// A view as PNG larger than this is written as JPEG instead (the app draws large files late or not at all).
pub const VIEW_PNG_MAX: usize = 6 * 1024 * 1024;
/// JPEG quality of a view.
pub const VIEW_JPEG_QUALITY: u8 = 85;

/// What `picture` made: the file's path and its size in pixels.
#[derive(Debug, PartialEq, Eq)]
pub struct Made {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
}

/// The log ref a row's `pics` entry names (`rows::FeedPic`): a line offset, or a file.
pub fn pic_ref(p: &Value) -> Option<Ref> {
    let format = match p["format"].as_str()? {
        "png" => Format::Png,
        "jpeg" => Format::Jpeg,
        "webp" => Format::Webp,
        "gif" => Format::Gif,
        _ => return None,
    };
    let digest = u64::from_str_radix(p["digest"].as_str()?, 16).ok()?;
    let offset = p["offset"].as_u64();
    let file = p["file"].as_str().map(String::from);
    if offset.is_none() && file.is_none() {
        return None;
    }
    Some(Ref { format, width: p["width"].as_i64()?, height: p["height"].as_i64()?, offset, index: p["index"].as_u64()? as usize, digest, file })
}

/// The picture's bytes: from the log line, or from its file, which must sit in the log's own folder (agy keeps
/// `media/` beside `transcript_full.jsonl`). Nil when it is gone or changed.
pub fn load(r: &Ref, log: &Path) -> Option<Vec<u8>> {
    match &r.file {
        None => log_image::read(r, log),
        Some(f) => {
            let dir = std::fs::canonicalize(log).ok()?.parent()?.to_path_buf();
            let real = std::fs::canonicalize(f).ok()?;
            if !real.starts_with(&dir) {
                return None;
            }
            log_image::read_file(&Ref { file: Some(real.to_string_lossy().into_owned()), ..r.clone() })
        }
    }
}

/// The size of a `w`×`h` picture fitted in a `bw`×`bh` box, never larger than the picture; at least 1×1.
pub fn fit(w: i64, h: i64, bw: u32, bh: u32) -> (u32, u32) {
    let (w, h) = (w.max(1) as f64, h.max(1) as f64);
    let s = (bw as f64 / w).min(bh as f64 / h).min(1.0);
    (((w * s).round() as u32).max(1), ((h * s).round() as u32).max(1))
}

fn ext(f: Format) -> &'static str {
    match f {
        Format::Png => "png",
        Format::Jpeg => "jpg",
        Format::Webp => "webp",
        Format::Gif => "gif",
    }
}

/// A name this module writes (only these are ever removed): `<16 hex>-<w>x<h>.png`, `v-<16 hex>-<w>x<h>.<png|jpg>`
/// or `full-<16 hex>.<ext>`.
pub fn is_ours(name: &str) -> bool {
    let hex = |s: &str| s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit());
    if let Some(rest) = name.strip_prefix("full-") {
        return rest.split_once('.').is_some_and(|(d, e)| hex(d) && ["png", "jpg", "webp", "gif"].contains(&e));
    }
    let (name, ok_ext): (&str, &[&str]) = match name.strip_prefix("v-") { Some(rest) => (rest, &[".png", ".jpg"]), None => (name, &[".png"]) };
    let Some(stem) = ok_ext.iter().find_map(|e| name.strip_suffix(e)) else { return false };
    let Some((d, size)) = stem.split_once('-') else { return false };
    let Some((w, h)) = size.split_once('x') else { return false };
    let num = |s: &str| !s.is_empty() && s.len() <= 5 && s.bytes().all(|c| c.is_ascii_digit());
    hex(d) && num(w) && num(h)
}

/// Makes the cache folder (mode 700).
/// A link (to a shared folder, say) is refused: the cleanup deletes by file name there.
fn folder(dir: &Path) -> std::io::Result<()> {
    let plain = |d: &Path| std::fs::symlink_metadata(d).map(|m| m.is_dir() && !m.file_type().is_symlink());
    // Without a trailing slash: with one, the link's target is what gets looked at.
    let bare: std::path::PathBuf = dir.components().collect();
    if bare.exists() && !plain(&bare)? {
        return Err(std::io::Error::other("not a plain folder"));
    }
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Writes `bytes` as `path` whole: a private temp file (mode 600), then rename.
fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".picture-{}-{}.tmp", std::process::id(), SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0)));
    {
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o.open(&tmp)?;
        std::io::Write::write_all(&mut f, bytes)?;
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// A file already made: marked used now (the cleanup removes the least recently used first).
fn reuse(path: &Path) -> bool {
    let Ok(f) = std::fs::OpenOptions::new().append(true).open(path) else { return false };
    let _ = f.set_modified(SystemTime::now());
    true
}

/// Removes our files not used for `KEEP` (a full-size copy: `KEEP_FULL`), then the oldest while the folder holds more
/// than `MAX_BYTES`. `keep` is never removed.
pub fn clean(dir: &Path, now: SystemTime, keep: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() || !is_ours(&name) || e.path() == keep {
            continue;
        }
        let at = m.modified().unwrap_or(now);
        let age = now.duration_since(at).unwrap_or_default();
        if age > if name.starts_with("full-") { KEEP_FULL } else { KEEP } {
            let _ = std::fs::remove_file(e.path());
            continue;
        }
        files.push((at, m.len(), e.path()));
    }
    let keep_len = std::fs::metadata(keep).map(|m| m.len()).unwrap_or(0);
    let mut total: u64 = files.iter().map(|f| f.1).sum::<u64>() + keep_len;
    files.sort();
    for (_, len, p) in files {
        if total <= MAX_BYTES {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total -= len;
        }
    }
}

/// Why a picture could not be made, in words for the person.
pub type Why = &'static str;

/// The picture `r` of the log at `log` as a thumbnail that fits `bw`×`bh` pixels, or (`full`) as it is, in `dir`.
pub fn make(r: &Ref, log: &Path, bw: u32, bh: u32, full: bool, dir: &Path) -> Result<Made, Why> {
    if r.width > MAX_SIDE || r.height > MAX_SIDE || r.width.saturating_mul(r.height) > MAX_PIXELS {
        return Err("The picture is too large to show.");
    }
    folder(dir).map_err(|_| "The picture folder cannot be written.")?;
    let digest = format!("{:016x}", r.digest);
    if full {
        let path = dir.join(format!("full-{digest}.{}", ext(r.format)));
        if !reuse(&path) {
            let bytes = load(r, log).ok_or("The picture is no longer in the log.")?;
            put(&path, &bytes).map_err(|_| "The picture cannot be saved.")?;
        }
        // One full-size copy at a time.
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with("full-") && is_ours(&n) && e.path() != path {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        clean(dir, SystemTime::now(), &path);
        return Ok(Made { path, width: r.width as u32, height: r.height as u32 });
    }
    let (bw, bh) = (bw.clamp(1, MAX_BOX), bh.clamp(1, MAX_BOX));
    let (tw, th) = fit(r.width, r.height, bw, bh);
    let path = dir.join(format!("{digest}-{tw}x{th}.png"));
    if reuse(&path) {
        return Ok(Made { path, width: tw, height: th });
    }
    let bytes = load(r, log).ok_or("The picture is no longer in the log.")?;
    let png = thumbnail(&bytes, r.format, tw, th).ok_or("The picture could not be read.")?;
    put(&path, &png).map_err(|_| "The picture cannot be saved.")?;
    clean(dir, SystemTime::now(), &path);
    Ok(Made { path, width: tw, height: th })
}

/// The picture `r` for the in-app viewer (`--view`): fitted in `VIEW_SIDE`×`VIEW_SIDE`, never larger than it is, in
/// `dir` as `v-<digest>-<w>x<h>.<png|jpg>`. A JPEG stays JPEG; another picture is PNG unless that is over
/// `VIEW_PNG_MAX`, then JPEG. Kept and cleaned up like a thumbnail.
pub fn make_view(r: &Ref, log: &Path, dir: &Path) -> Result<Made, Why> {
    if r.width > MAX_SIDE || r.height > MAX_SIDE || r.width.saturating_mul(r.height) > MAX_PIXELS {
        return Err("The picture is too large to show.");
    }
    folder(dir).map_err(|_| "The picture folder cannot be written.")?;
    let digest = format!("{:016x}", r.digest);
    let (tw, th) = fit(r.width, r.height, VIEW_SIDE, VIEW_SIDE);
    let name = |e: &str| dir.join(format!("v-{digest}-{tw}x{th}.{e}"));
    for e in ["png", "jpg"] {
        if reuse(&name(e)) {
            return Ok(Made {
                path: name(e),
                width: tw,
                height: th,
            });
        }
    }
    let bytes = load(r, log).ok_or("The picture is no longer in the log.")?;
    let img = scaled(&bytes, r.format, tw, th).ok_or("The picture could not be read.")?;
    let (out, e) = view_bytes(&img, r.format).ok_or("The picture could not be read.")?;
    let path = name(e);
    put(&path, &out).map_err(|_| "The picture cannot be saved.")?;
    clean(dir, SystemTime::now(), &path);
    Ok(Made {
        path,
        width: tw,
        height: th,
    })
}

/// A view's file bytes and extension (see `make_view`).
fn view_bytes(img: &image::DynamicImage, f: Format) -> Option<(Vec<u8>, &'static str)> {
    if !matches!(f, Format::Jpeg) {
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).ok()?;
        let png = out.into_inner();
        if png.len() <= VIEW_PNG_MAX {
            return Some((png, "png"));
        }
    }
    let mut out = Vec::new();
    let rgb = image::DynamicImage::ImageRgb8(img.to_rgb8());
    rgb.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
        &mut out,
        VIEW_JPEG_QUALITY,
    ))
    .ok()?;
    Some((out, "jpg"))
}

/// `bytes` decoded (a GIF: its first frame) and scaled to exactly `tw`×`th`, as PNG.
pub fn thumbnail(bytes: &[u8], f: Format, tw: u32, th: u32) -> Option<Vec<u8>> {
    let small = scaled(bytes, f, tw, th)?;
    let mut out = std::io::Cursor::new(Vec::new());
    small.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// `bytes` decoded (a GIF: its first frame), within the size limits, and scaled to exactly `tw`×`th`.
fn scaled(bytes: &[u8], f: Format, tw: u32, th: u32) -> Option<image::DynamicImage> {
    use image::ImageFormat as F;
    let fmt = match f {
        Format::Png => F::Png,
        Format::Jpeg => F::Jpeg,
        Format::Webp => F::WebP,
        Format::Gif => F::Gif,
    };
    let mut rd = image::ImageReader::with_format(std::io::Cursor::new(bytes), fmt);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE as u32);
    limits.max_image_height = Some(MAX_SIDE as u32);
    limits.max_alloc = Some(MAX_PIXELS as u64 * 4 + (64 << 20));
    rd.limits(limits);
    let img = rd.decode().ok()?;
    Some(if (img.width(), img.height()) == (tw, th) { img } else { img.resize_exact(tw, th, image::imageops::FilterType::Triangle) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([10, 200, 30, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).expect("encode");
        out.into_inner()
    }

    fn b64(b: &[u8]) -> String {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(b)
    }

    /// A Claude log whose second line holds the picture; its ref.
    fn log_with(dir: &Path, pic: &[u8]) -> (PathBuf, Ref) {
        let head = r#"{"type":"user","uuid":"h","message":{"content":"hi"}}"#;
        let s = b64(pic);
        let line = json!({"type": "user", "uuid": "u", "message": {"role": "user", "content": [
            {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": s}}]}});
        let path = dir.join("s.jsonl");
        std::fs::write(&path, format!("{head}\n{line}\n")).expect("write");
        let (f, w, h) = log_image::header(pic).expect("header");
        (path, Ref { format: f, width: w, height: h, offset: Some(head.len() as u64 + 1), index: 0, digest: log_image::fingerprint(&s), file: None })
    }

    #[test]
    fn fits_without_growing() {
        assert_eq!(fit(1440, 900, 960, 240), (384, 240));
        assert_eq!(fit(100, 50, 960, 240), (100, 50), "never larger than the picture");
        assert_eq!(fit(4000, 10, 960, 240), (960, 2));
        assert_eq!(fit(10_000, 1, 100, 100), (100, 1), "at least one pixel");
    }

    #[test]
    fn names_we_remove() {
        assert!(is_ours("00ff00ff00ff00ff-384x240.png"));
        assert!(is_ours("full-00ff00ff00ff00ff.jpg"));
        assert!(!is_ours("00ff00ff00ff00f-384x240.png"));
        assert!(!is_ours("notes.png"));
        assert!(!is_ours("full-00ff00ff00ff00ff.txt"));
        assert!(!is_ours("00ff00ff00ff00ff-384x.png"));
        assert!(
            is_ours("v-00ff00ff00ff00ff-2048x1280.png")
                && is_ours("v-00ff00ff00ff00ff-2048x1280.jpg")
        );
        assert!(
            !is_ours("00ff00ff00ff00ff-384x240.jpg"),
            "a thumbnail is PNG only"
        );
        assert!(!is_ours("v-00ff00ff00ff00ff-2048x1280.gif") && !is_ours("v-notes.png"));
    }

    #[test]
    fn view_size_fits_2048_never_grows_and_is_cached() {
        let t = tempfile::tempdir().expect("tmp");
        let dir = t.path().join("pictures");
        let (log, r) = log_with(t.path(), &png(4096, 1024));
        let m = make_view(&r, &log, &dir).expect("view");
        assert_eq!((m.width, m.height), (2048, 512));
        assert!(
            m.path
                .file_name()
                .expect("name")
                .to_string_lossy()
                .starts_with("v-")
                && m.path.extension().is_some_and(|e| e == "png")
        );
        let got = std::fs::read(&m.path).expect("read");
        assert_eq!(
            log_image::header(&got).map(|h| (h.1, h.2)),
            Some((2048, 512))
        );
        assert!(got.len() <= VIEW_PNG_MAX);
        // Made once: the log is not read again.
        std::fs::remove_file(&log).expect("rm");
        assert_eq!(make_view(&r, &log, &dir).expect("cached"), m);
        // A small picture stays its size.
        let (log2, r2) = log_with(t.path(), &png(300, 200));
        assert_eq!(
            make_view(&r2, &log2, &dir).map(|m| (m.width, m.height)),
            Ok((300, 200))
        );
    }

    #[test]
    fn a_view_too_large_as_png_is_jpeg() {
        // Noise does not compress: 2048×2048 RGBA as PNG is far over VIEW_PNG_MAX.
        let mut s: u32 = 1;
        let img = image::RgbaImage::from_fn(2048, 2048, |_, _| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            image::Rgba([s as u8, (s >> 8) as u8, (s >> 16) as u8, 255])
        });
        let (out, e) =
            view_bytes(&image::DynamicImage::ImageRgba8(img), Format::Png).expect("bytes");
        assert_eq!(e, "jpg");
        assert_eq!(
            log_image::header(&out).map(|h| (h.1, h.2)),
            Some((2048, 2048))
        );
        let small = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            10,
            10,
            image::Rgba([1, 2, 3, 255]),
        ));
        assert_eq!(view_bytes(&small, Format::Png).map(|b| b.1), Some("png"));
        assert_eq!(
            view_bytes(&small, Format::Jpeg).map(|b| b.1),
            Some("jpg"),
            "a JPEG stays JPEG"
        );
    }

    #[test]
    fn row_pictures_read_back() {
        let r = pic_ref(&json!({"format": "png", "width": 3, "height": 4, "offset": 9, "index": 2, "digest": "00ff00ff00ff00ff"})).expect("ref");
        assert_eq!((r.offset, r.index, r.digest, r.file.as_deref()), (Some(9), 2, 0x00ff00ff00ff00ff, None));
        let f = pic_ref(&json!({"format": "jpeg", "width": 3, "height": 4, "index": 0, "digest": "01", "file": "/x/media/a.jpg"})).expect("file ref");
        assert_eq!((f.offset, f.file.as_deref()), (None, Some("/x/media/a.jpg")));
        assert!(pic_ref(&json!({"format": "png", "width": 3, "height": 4, "index": 0, "digest": "01"})).is_none(), "neither offset nor file");
    }

    #[test]
    fn thumbnail_from_the_log() {
        let t = tempfile::tempdir().expect("tmp");
        let (log, r) = log_with(t.path(), &png(400, 100));
        let dir = t.path().join("pictures");
        let m = make(&r, &log, 240, 240, false, &dir).expect("made");
        assert_eq!((m.width, m.height), (240, 60));
        let got = std::fs::read(&m.path).expect("read");
        assert_eq!(log_image::header(&got).map(|h| (h.1, h.2)), Some((240, 60)));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&dir).expect("dir").permissions().mode() & 0o777, 0o700);
            assert_eq!(std::fs::metadata(&m.path).expect("file").permissions().mode() & 0o777, 0o600);
        }
        // Made once: a second ask reads no log (the log is gone now) and gives the same file.
        std::fs::remove_file(&log).expect("rm");
        assert_eq!(make(&r, &log, 240, 240, false, &dir).expect("cached"), m);
        // Another box is another file, which needs the log.
        assert_eq!(make(&r, &log, 120, 120, false, &dir), Err("The picture is no longer in the log."));
        assert!(std::fs::read_dir(&dir).expect("ls").flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));
    }

    #[test]
    fn a_rewritten_log_shows_nothing() {
        let t = tempfile::tempdir().expect("tmp");
        let (log, r) = log_with(t.path(), &png(40, 10));
        let (_, other) = log_with(t.path(), &png(41, 10));
        let dir = t.path().join("pictures");
        assert!(make(&r, &log, 100, 100, false, &dir).is_err(), "the line now holds another picture");
        assert!(make(&other, &log, 100, 100, false, &dir).is_ok());
    }

    #[test]
    fn too_large_is_not_decoded() {
        let t = tempfile::tempdir().expect("tmp");
        let (log, mut r) = log_with(t.path(), &png(4, 4));
        r.width = 20_000;
        assert_eq!(make(&r, &log, 100, 100, false, &t.path().join("p")), Err("The picture is too large to show."));
    }

    #[test]
    fn full_size_one_at_a_time() {
        let t = tempfile::tempdir().expect("tmp");
        let dir = t.path().join("pictures");
        let a = png(30, 20);
        let (log, r) = log_with(t.path(), &a);
        let m = make(&r, &log, 0, 0, true, &dir).expect("full");
        assert_eq!(std::fs::read(&m.path).expect("read"), a, "as it is in the log");
        let (log2, r2) = log_with(t.path(), &png(31, 20));
        let m2 = make(&r2, &log2, 0, 0, true, &dir).expect("full 2");
        assert!(m2.path.exists() && !m.path.exists());
    }

    // file:// paths are read as Unix paths only (agy on Windows shows no file pictures yet).
    #[cfg(unix)]
    #[test]
    fn file_pictures_only_beside_the_log() {
        let t = tempfile::tempdir().expect("tmp");
        let logs = t.path().join("logs");
        std::fs::create_dir_all(logs.join("media")).expect("mk");
        let log = logs.join("transcript_full.jsonl");
        std::fs::write(&log, "{}\n").expect("log");
        let inside = logs.join("media/step_3_media_0.png");
        std::fs::write(&inside, png(50, 20)).expect("pic");
        let outside = t.path().join("elsewhere.png");
        std::fs::write(&outside, png(50, 20)).expect("pic");
        let uri = |p: &Path| format!("file://{}", p.display());
        let r = log_image::file_ref(&uri(&inside), 0).expect("file ref");
        assert_eq!((r.width, r.height, r.offset), (50, 20, None));
        let dir = t.path().join("pictures");
        assert_eq!(make(&r, &log, 25, 25, false, &dir).map(|m| (m.width, m.height)), Ok((25, 10)));
        let o = log_image::file_ref(&uri(&outside), 0).expect("ref");
        assert!(make(&o, &log, 25, 25, false, &dir).is_err(), "a file outside the log's folder is not read");
        let dotted = log_image::file_ref(&format!("file://{}/media/../../elsewhere.png", logs.display()), 0);
        assert!(dotted.is_none(), "no .. in a picture path");
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_folder_is_refused() {
        let t = tempfile::tempdir().expect("tmp");
        let shared = t.path().join("shared");
        std::fs::create_dir_all(&shared).expect("mk");
        let link = t.path().join("pictures");
        std::os::unix::fs::symlink(&shared, &link).expect("link");
        let (log, r) = log_with(t.path(), &png(4, 4));
        assert_eq!(make(&r, &log, 10, 10, false, &link).map(|_| ()), Err("The picture folder cannot be written."));
        let slash = std::path::PathBuf::from(format!("{}/", link.display()));
        assert_eq!(make(&r, &log, 10, 10, false, &slash).map(|_| ()), Err("The picture folder cannot be written."), "also with a trailing slash");
        assert_eq!(std::fs::read_dir(&shared).expect("rd").count(), 0, "nothing written there");
    }

    #[cfg(unix)]
    #[test]
    fn file_pictures_plain_files_only_and_a_new_file_new_digest() {
        let t = tempfile::tempdir().expect("tmp");
        let fifo = t.path().join("pipe.png");
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().expect("mkfifo").success());
        let uri = |p: &Path| format!("file://{}", p.display());
        assert!(log_image::file_ref(&uri(&fifo), 0).is_none(), "a FIFO is not opened (it would block)");
        let p = t.path().join("shot.png");
        std::fs::write(&p, png(5, 5)).expect("w");
        let a = log_image::file_ref(&uri(&p), 0).expect("a");
        std::fs::write(&p, png(5, 5)).expect("w");
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::OpenOptions::new().append(true).open(&p).expect("o").set_modified(later).expect("mtime");
        let b = log_image::file_ref(&uri(&p), 0).expect("b");
        assert_ne!(a.digest, b.digest, "same path, new picture: a new digest");
    }

    #[test]
    fn cleanup_keeps_only_ours_and_recent() {
        let t = tempfile::tempdir().expect("tmp");
        let d = t.path();
        let old = d.join("00ff00ff00ff00ff-10x10.png");
        let new = d.join("00ff00ff00ff00f0-10x10.png");
        let foreign = d.join("notes.png");
        for p in [&old, &new, &foreign] {
            std::fs::write(p, b"x").expect("w");
        }
        let past = SystemTime::now() - KEEP - Duration::from_secs(60);
        std::fs::OpenOptions::new().append(true).open(&old).expect("o").set_modified(past).expect("mtime");
        std::fs::OpenOptions::new().append(true).open(&foreign).expect("o").set_modified(past).expect("mtime");
        clean(d, SystemTime::now(), Path::new("/nonexistent"));
        assert!(!old.exists() && new.exists() && foreign.exists());
    }
}

//! The `media` URI scheme: photos and voice notes of tours, so the page can show
//! them without being allowed to read files.
//!
//! ```text
//! media://localhost/<id>          the original file with its MIME type (HEIC as JPEG)
//! media://localhost/<id>?thumb    a JPEG of at most 240 px on the longest side
//! media://localhost/message/<id>  the same for the file of a message, or of a
//!                                 part of one, of the open account; also ?thumb
//! ```
//!
//! The file is found by the core from the ID alone, never from the URL. What
//! came with a message was chosen by somebody else: its type is told from its
//! content, and it is served only if that is a picture or sound.
//! Conversions (thumbnails, HEIC) come from `ffmpeg` and are kept in
//! `<data>/media-cache/` to be made only once. HEIC pictures made of tiles are
//! put together first (see [`heif`]); one that cannot be is an error, never a
//! tile.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use core_app::{App, AppError};
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::pictures::{Failed, Format, brands, head, run, upright};

pub const SCHEME: &str = "media";
const CACHE_DIR: &str = "media-cache";
const THUMB_SIZE: &str = "scale=240:240:force_original_aspect_ratio=decrease";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Thumb,
    /// A picture the page cannot show itself (HEIC), as JPEG.
    View,
}

impl Kind {
    /// Version 1, without a number, could be one tile of a picture.
    fn suffix(self) -> &'static str {
        match self {
            Kind::Thumb => "thumb-v2",
            Kind::View => "view-v2",
        }
    }
}

/// The programs that convert pictures.
#[derive(Clone, Copy)]
pub(crate) struct Tools<'a> {
    pub ffmpeg: &'a str,
    pub ffprobe: &'a str,
    /// How long one of them may work at a picture.
    pub limit: Duration,
}

pub(crate) const TOOLS: Tools<'static> = Tools {
    ffmpeg: "ffmpeg",
    ffprobe: "ffprobe",
    limit: Duration::from_secs(60),
};

/// How many pictures are converted at the same time: each takes a program of
/// its own, and a page may ask for many at once.
static CONVERSIONS: Slots = Slots::new(4);

/// Lets a limited number of threads work at the same time; the others wait.
struct Slots {
    free: Mutex<usize>,
    freed: Condvar,
}

/// One place, given back when dropped.
struct Slot<'a>(&'a Slots);

impl Slots {
    const fn new(count: usize) -> Slots {
        Slots {
            free: Mutex::new(count),
            freed: Condvar::new(),
        }
    }

    fn take(&self) -> Slot<'_> {
        let free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        let free = self.freed.wait_while(free, |free| *free == 0);
        *free.unwrap_or_else(PoisonError::into_inner) -= 1;
        Slot(self)
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        let mut free = self.0.free.lock().unwrap_or_else(PoisonError::into_inner);
        *free += 1;
        drop(free);
        self.0.freed.notify_one();
    }
}

fn response(status: StatusCode, mime: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let headers = response.headers_mut();
    // The page lives on another origin (tauri://localhost).
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        header::HeaderValue::from_static("*"),
    );
    if let Ok(value) = header::HeaderValue::from_str(mime) {
        headers.insert(header::CONTENT_TYPE, value);
    }
    response
}

fn failure(status: StatusCode, text: &str) -> Response<Vec<u8>> {
    response(
        status,
        "text/plain; charset=utf-8",
        text.as_bytes().to_vec(),
    )
}

/// The type of what is neither a picture nor sound.
const OTHER: &str = "application/octet-stream";

/// MIME type of a served file by its extension; `None` for HEIC/HEIF (to be converted).
fn mime_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        "m4a" | "mp4" => Some("audio/mp4"),
        "heic" | "heif" => None,
        _ => Some(OTHER),
    }
}

/// Like [`mime_of`], by the content of the file: those of messages have no
/// extension, and what their sender says about them may be wrong.
fn mime_of_content(path: &Path) -> Option<&'static str> {
    let head = head(path).unwrap_or_default();
    match Format::from_head(&head) {
        Some(Format::Jpeg) => Some("image/jpeg"),
        Some(Format::Png) => Some("image/png"),
        Some(Format::Webp) => Some("image/webp"),
        Some(Format::Heif) => None,
        None if brands(&head).is_some() => Some("audio/mp4"),
        None => Some(OTHER),
    }
}

/// What a request asks for.
#[derive(Clone, Copy, PartialEq)]
enum Item {
    /// A photo or voice note of a tour.
    Medium(Uuid),
    /// The file of a message or of a part of one.
    Message(Uuid),
}

/// Before the ID of a message, in the names of the pictures converted from it.
const MESSAGE_PREFIX: &str = "message-";

impl Item {
    /// Only a bare ID is a request, or one behind `message/`; anything else,
    /// a path included, is not.
    fn of_path(path: &str) -> Option<Item> {
        let path = path.strip_prefix('/')?;
        match path.strip_prefix("message/") {
            Some(id) => id.parse().ok().map(Item::Message),
            None => path.parse().ok().map(Item::Medium),
        }
    }

    /// From the name of a converted picture, with what follows the ID and its
    /// `-`; one still being written is `<unique>.tmp.jpg`.
    fn of_conversion(name: &str) -> Option<(Item, &str)> {
        let (message, name) = match name.strip_prefix(MESSAGE_PREFIX) {
            Some(name) => (true, name),
            None => (false, name),
        };
        let (id, rest) = name.split_at_checked(36)?;
        let (id, rest) = (id.parse().ok()?, rest.strip_prefix('-')?);
        Some(match message {
            true => (Item::Message(id), rest),
            false => (Item::Medium(id), rest),
        })
    }

    /// The name of the picture converted from its file `source`:
    /// `<id>-<kind>.jpg`, or `message-<id>-<SHA>-<kind>.jpg`. Two accounts on
    /// this device can have different messages with the same ID, so there the
    /// content is named too, by the name the file has.
    fn conversion(self, source: &Path, kind: Kind) -> String {
        let kind = kind.suffix();
        match self {
            Item::Medium(id) => format!("{id}-{kind}.jpg"),
            Item::Message(id) => {
                let sha256 = source.file_name().unwrap_or_default().display();
                format!("{MESSAGE_PREFIX}{id}-{sha256}-{kind}.jpg")
            }
        }
    }

    /// Its file, while it may be shown.
    fn source(self, app: &App) -> Option<PathBuf> {
        match self {
            Item::Medium(id) => app.media_path(id),
            Item::Message(id) => app.message_file(id),
        }
    }

    fn mime(self, source: &Path) -> Option<&'static str> {
        match self {
            Item::Medium(_) => mime_of(source),
            Item::Message(_) => mime_of_content(source),
        }
    }
}

/// The folder of the converted pictures.
fn cache_dir(app: &App) -> PathBuf {
    app.media_dir()
        .parent()
        .map_or_else(|| PathBuf::from(CACHE_DIR), |dir| dir.join(CACHE_DIR))
}

/// Answers one request to the scheme. Blocking: reads from disk and may run ffmpeg.
pub fn respond(handle: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let app = handle.state::<App>();
    let cache = cache_dir(&app);
    let range = request
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok());
    answer(&app, &cache, &request.uri().to_string(), range)
}

/// The answer to `uri`; `cache` is the folder of converted pictures, `range` the
/// value of the request's `Range` header (players ask for audio in pieces).
fn answer(app: &App, cache: &Path, uri: &str, range: Option<&str>) -> Response<Vec<u8>> {
    answer_with(app, cache, uri, range, TOOLS)
}

fn answer_with(
    app: &App,
    cache: &Path,
    uri: &str,
    range: Option<&str>,
    tools: Tools<'_>,
) -> Response<Vec<u8>> {
    let Ok(parsed) = uri.parse::<tauri::http::Uri>() else {
        return failure(StatusCode::NOT_FOUND, "not found");
    };
    let Some(item) = Item::of_path(parsed.path()) else {
        return failure(StatusCode::NOT_FOUND, "not found");
    };
    let Some(source) = item.source(app) else {
        return failure(StatusCode::NOT_FOUND, "not found");
    };
    let thumb = parsed.query() == Some("thumb");
    let mime = item.mime(&source);
    if matches!(item, Item::Message(_)) && mime == Some(OTHER) {
        return failure(StatusCode::NOT_FOUND, "neither a picture nor sound");
    }
    if thumb {
        if mime.is_some_and(|m| !m.starts_with("image/")) {
            return failure(StatusCode::NOT_FOUND, "not a picture");
        }
        return convert_with(app, cache, item, &source, Kind::Thumb, range, tools);
    }
    match mime {
        None => convert_with(app, cache, item, &source, Kind::View, range, tools),
        Some(mime) => serve(&source, mime, range),
    }
}

/// The converted picture of `item`, whose file is `source`, from the cache or made now with `tools`.
fn convert_with(
    app: &App,
    cache: &Path,
    item: Item,
    source: &Path,
    kind: Kind,
    range: Option<&str>,
    tools: Tools<'_>,
) -> Response<Vec<u8>> {
    let target = cache.join(item.conversion(source, kind));
    if !target.is_file() {
        let _slot = CONVERSIONS.take();
        // Another request may have made it meanwhile.
        if !target.is_file()
            && let Err(text) = run_ffmpeg(tools, source, &target, kind)
        {
            eprintln!("error: {}: {text}", source.display());
            return failure(StatusCode::INTERNAL_SERVER_ERROR, &text.to_string());
        }
    }
    if item.source(app).as_deref() != Some(source) {
        // Deleted, or another account opened, while it was converted; nothing
        // would remove this any more.
        let _ = std::fs::remove_file(&target);
        return failure(StatusCode::NOT_FOUND, "not found");
    }
    serve(&target, "image/jpeg", range)
}

/// What a `Range` header asks for, of a file of `len` bytes.
#[derive(Debug, PartialEq)]
enum Wanted {
    /// The whole file: no header, or one not understood.
    All,
    /// Bytes `start..=end`.
    Part(u64, u64),
    Unsatisfiable,
}

/// Understands `bytes=a-b`, `bytes=a-` and `bytes=-n`; anything else (several
/// ranges, other units, garbage) is answered with the whole file.
fn parse_range(header: Option<&str>, len: u64) -> Wanted {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return Wanted::All;
    };
    let Some((first, last)) = spec.split_once('-') else {
        return Wanted::All;
    };
    let number = |text: &str| text.trim().parse::<u64>().ok();
    let (start, end) = match (first.trim(), last.trim()) {
        ("", "") => return Wanted::All,
        ("", n) => {
            let Some(n) = number(n) else {
                return Wanted::All;
            };
            if n == 0 || len == 0 {
                return Wanted::Unsatisfiable;
            }
            (len.saturating_sub(n), len - 1)
        }
        (a, "") => {
            let Some(a) = number(a) else {
                return Wanted::All;
            };
            (a, len.saturating_sub(1))
        }
        (a, b) => {
            let (Some(a), Some(b)) = (number(a), number(b)) else {
                return Wanted::All;
            };
            if b < a {
                return Wanted::All;
            }
            (a, b.min(len.saturating_sub(1)))
        }
    };
    if start >= len {
        Wanted::Unsatisfiable
    } else {
        Wanted::Part(start, end)
    }
}

/// Sends `path`, or the part of it `range` asks for: 206, or 416 past the end.
/// Only the requested bytes are read.
fn serve(path: &Path, mime: &str, range: Option<&str>) -> Response<Vec<u8>> {
    let read = || -> std::io::Result<Response<Vec<u8>>> {
        let mut file = std::fs::File::open(path)?;
        let len = file.metadata()?.len();
        let (status, start, end) = match parse_range(range, len) {
            Wanted::All => (StatusCode::OK, 0, len.saturating_sub(1)),
            Wanted::Part(a, b) => (StatusCode::PARTIAL_CONTENT, a, b),
            Wanted::Unsatisfiable => {
                let mut r = failure(StatusCode::RANGE_NOT_SATISFIABLE, "range not satisfiable");
                r.headers_mut().insert(
                    header::CONTENT_RANGE,
                    header::HeaderValue::from_str(&format!("bytes */{len}"))
                        .map_err(std::io::Error::other)?,
                );
                return Ok(r);
            }
        };
        let size = if len == 0 { 0 } else { end - start + 1 };
        let mut body = vec![0; usize::try_from(size).map_err(std::io::Error::other)?];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut body)?;
        let mut r = response(status, mime, body);
        let headers = r.headers_mut();
        headers.insert(
            header::ACCEPT_RANGES,
            header::HeaderValue::from_static("bytes"),
        );
        headers.insert(header::CONTENT_LENGTH, header::HeaderValue::from(size));
        if status == StatusCode::PARTIAL_CONTENT {
            let value = header::HeaderValue::from_str(&format!("bytes {start}-{end}/{len}"))
                .map_err(std::io::Error::other)?;
            headers.insert(header::CONTENT_RANGE, value);
        }
        Ok(r)
    };
    read().unwrap_or_else(|e| {
        eprintln!("error: {}: {e}", path.display());
        failure(StatusCode::NOT_FOUND, "file is gone")
    })
}

/// Converts `source` into `target`. Written under another name first, so that a
/// half-written file is never taken for a finished one.
fn run_ffmpeg(tools: Tools<'_>, source: &Path, target: &Path, kind: Kind) -> Result<(), Failed> {
    let format = Format::of(source).ok_or("not a picture")?;
    let (size, quality) = match kind {
        Kind::Thumb => (Some(THUMB_SIZE), "5"),
        Kind::View => (None, "2"),
    };
    let mut command = upright(source, format, size, true, tools)?;
    let cache = target.parent().ok_or("no cache folder")?;
    std::fs::create_dir_all(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let partial = cache.join(format!("{}.tmp.jpg", Uuid::now_v7()));
    command.args(["-q:v", quality, "-y"]).arg(&partial);
    if let Err(e) = run(&mut command, tools.limit) {
        let _ = std::fs::remove_file(&partial);
        return Err(e);
    }
    std::fs::rename(&partial, target).map_err(|e| format!("{}: {e}", target.display()).into())
}

/// Deletes a photo or note with the pictures converted from it.
pub fn delete_photo(app: &App, id: Uuid) -> Result<(), AppError> {
    app.delete_media(id)?;
    remove_conversions(app, |of, _| of == Item::Medium(id));
    Ok(())
}

/// Deletes a track with its media and the pictures converted from them.
pub fn delete_tour(app: &App, id: Uuid) -> Result<(), AppError> {
    app.delete_track(id)?;
    remove_conversions(app, |of, _| {
        matches!(of, Item::Medium(_)) && of.source(app).is_none()
    });
    Ok(())
}

/// Removes the pictures converted from files of messages the open account
/// does not have (any more), those of other accounts too: they are made
/// again when needed. Called when messages were deleted here, and at the
/// start and after each change of messages by the synchronisation, as another
/// device may have deleted some.
pub fn forget_messages(app: &App) {
    remove_conversions(app, |of, rest| {
        if !matches!(of, Item::Message(_)) {
            return false;
        }
        let source = of.source(app);
        let sha256 = source.as_deref().and_then(Path::file_name);
        let sha256 = sha256.and_then(|name| name.to_str());
        !sha256.is_some_and(|sha256| rest.starts_with(sha256))
    });
}

/// Removes the pictures converted from what `gone` holds for, old
/// versions too. They can be made again, so a failure is no error.
fn remove_conversions(app: &App, gone: impl Fn(Item, &str) -> bool) {
    for entry in std::fs::read_dir(cache_dir(app)).into_iter().flatten() {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        let of = name.to_str().and_then(Item::of_conversion);
        if of.is_some_and(|(of, rest)| gone(of, rest)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
pub(crate) fn ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use core_app::{App, AppListener, RecordingStatus};
    use core_location::{Fix, SourceStatus};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use uuid::Uuid;

    struct Quiet;

    impl AppListener for Quiet {
        fn on_position(&self, _: &Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"><trk><trkseg>
        <trkpt lat="47.0" lon="11.0"><time>2027-01-15T08:00:00Z</time></trkpt>
        <trkpt lat="47.001" lon="11.0"><time>2027-01-15T08:01:00Z</time></trkpt>
        </trkseg></trk></gpx>"#;

    pub(crate) fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../fixtures/tours/src")
            .join(name)
    }

    /// An app on a fresh temp folder with one track and one photo.
    fn app_with_photo(name: &str) -> (App, PathBuf, Uuid) {
        let dir = std::env::temp_dir().join(format!("base-media-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let app = App::open(&dir.join("outdoor.sqlite"), Arc::new(Quiet)).unwrap();
        let track = app
            .import_gpx(GPX, Some(core_track::Activity::Hike))
            .unwrap()[0]
            .id;
        let photo = app.add_photo_file(track, &fixture("a.jpg"), 0).unwrap();
        (app, dir.join("media-cache"), photo.record.id)
    }

    fn uri(id: Uuid, query: &str) -> String {
        format!("media://localhost/{id}{query}")
    }

    fn content_type(r: &Response<Vec<u8>>) -> &str {
        r.headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    }

    #[test]
    fn serves_original_with_mime() {
        let (app, cache, id) = app_with_photo("original");
        let response = answer(&app, &cache, &uri(id, ""), None);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(content_type(&response), "image/jpeg");
        assert_eq!(response.body(), &std::fs::read(fixture("a.jpg")).unwrap());
    }

    /// Width and height from the start-of-frame marker of a JPEG.
    pub(crate) fn jpeg_size(bytes: &[u8]) -> (u16, u16) {
        let mut at = 2;
        while at + 9 < bytes.len() {
            let marker = bytes[at + 1];
            if (0xC0..=0xC2).contains(&marker) {
                let word = |i: usize| u16::from_be_bytes([bytes[at + i], bytes[at + i + 1]]);
                return (word(7), word(5));
            }
            at += 2 + usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        }
        panic!("no frame header");
    }

    #[test]
    fn thumb_is_a_jpeg_of_at_most_240_px() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let (app, cache, small) = app_with_photo("thumb");
        // The brief's filter fits the picture into 240 x 240, so a smaller one grows too.
        let response = answer(&app, &cache, &uri(small, "?thumb"), None);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(content_type(&response), "image/jpeg");
        assert_eq!(jpeg_size(response.body()), (240, 180));
        // A large picture shrinks, keeping its proportions (4:3 here).
        let big = cache.with_file_name("big.jpg");
        let made = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=800x600",
                "-frames:v",
                "1",
            ])
            .arg(&big)
            .status()
            .unwrap();
        assert!(made.success());
        let track = app.list_tracks().unwrap()[0].id;
        let big = app.add_photo_file(track, &big, 0).unwrap().record.id;
        let response = answer(&app, &cache, &uri(big, "?thumb"), None);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(jpeg_size(response.body()), (240, 180));
    }

    #[test]
    fn thumb_is_cached_after_first_request() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let (app, cache, id) = app_with_photo("cached");
        let first = answer(&app, &cache, &uri(id, "?thumb"), None);
        assert_eq!(first.status(), StatusCode::OK);
        let file = cache.join(format!("{id}-thumb-v2.jpg"));
        let made = std::fs::metadata(&file).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        let second = answer(&app, &cache, &uri(id, "?thumb"), None);
        assert_eq!(second.body(), first.body());
        assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), made);
    }

    fn header_of(r: &Response<Vec<u8>>, name: header::HeaderName) -> &str {
        r.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    }

    #[test]
    fn full_answer_announces_ranges_and_length() {
        let (app, cache, id) = app_with_photo("full");
        let whole = std::fs::read(fixture("a.jpg")).unwrap();
        let r = answer(&app, &cache, &uri(id, ""), None);
        assert_eq!(header_of(&r, header::ACCEPT_RANGES), "bytes");
        assert_eq!(
            header_of(&r, header::CONTENT_LENGTH),
            whole.len().to_string()
        );
        // A header that is not understood gets the whole file.
        for bad in [
            "bytes=0-1,5-6",
            "items=0-1",
            "bytes=x-y",
            "bytes=5-2",
            "bytes=-",
        ] {
            let r = answer(&app, &cache, &uri(id, ""), Some(bad));
            assert_eq!(r.status(), StatusCode::OK, "{bad}");
            assert_eq!(r.body(), &whole, "{bad}");
        }
    }

    #[test]
    fn ranged_request_answers_206_with_the_slice() {
        let (app, cache, id) = app_with_photo("ranged");
        let whole = std::fs::read(fixture("a.jpg")).unwrap();
        let len = whole.len();
        let r = answer(&app, &cache, &uri(id, ""), Some("bytes=0-1"));
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.body(), &whole[..2]);
        assert_eq!(
            header_of(&r, header::CONTENT_RANGE),
            format!("bytes 0-1/{len}")
        );
        assert_eq!(header_of(&r, header::CONTENT_LENGTH), "2");
        assert_eq!(header_of(&r, header::ACCEPT_RANGES), "bytes");
        let r = answer(&app, &cache, &uri(id, ""), Some("bytes=-4"));
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.body(), &whole[len - 4..]);
        let r = answer(&app, &cache, &uri(id, ""), Some("bytes=10-"));
        assert_eq!(r.body(), &whole[10..]);
        // An end past the file is cut at its end.
        let r = answer(&app, &cache, &uri(id, ""), Some("bytes=10-99999"));
        assert_eq!(r.body(), &whole[10..]);
    }

    #[test]
    fn range_past_the_end_is_416() {
        let (app, cache, id) = app_with_photo("past");
        let len = std::fs::metadata(fixture("a.jpg")).unwrap().len();
        for past in [
            format!("bytes={len}-"),
            format!("bytes={}-{}", len + 5, len + 9),
        ] {
            let r = answer(&app, &cache, &uri(id, ""), Some(&past));
            assert_eq!(r.status(), StatusCode::RANGE_NOT_SATISFIABLE, "{past}");
            assert_eq!(
                header_of(&r, header::CONTENT_RANGE),
                format!("bytes */{len}")
            );
        }
    }

    #[test]
    fn unknown_id_is_404() {
        let (app, cache, _) = app_with_photo("unknown");
        assert_eq!(
            answer(&app, &cache, &uri(Uuid::now_v7(), ""), None).status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            answer(&app, &cache, &uri(Uuid::now_v7(), "?thumb"), None).status(),
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn path_in_url_is_never_used() {
        let (app, cache, _) = app_with_photo("path");
        for uri in [
            "media://localhost/../outdoor.sqlite",
            "media://localhost/media/a.jpg",
            "media://localhost/%2e%2e/outdoor.sqlite",
            "media://localhost/",
        ] {
            assert_eq!(
                answer(&app, &cache, uri, None).status(),
                StatusCode::NOT_FOUND,
                "{uri}"
            );
        }
    }

    /// An app with the HEIC file `name` from `fixtures/heic/` as its photo, see
    /// `fixtures/heic/make.py` for what the pictures show.
    fn app_with_heic(name: &str) -> (App, PathBuf, Uuid) {
        let (app, cache, _) = app_with_photo(&format!("{name}-{}", Uuid::now_v7()));
        let track = app.list_tracks().unwrap()[0].id;
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../fixtures/heic")
            .join(name)
            .with_extension("heic");
        let photo = app.add_photo_file(track, &file, 0).unwrap();
        (app, cache, photo.record.id)
    }

    /// Names the colours near the corners of a JPEG: top left, top right,
    /// bottom left, bottom right.
    pub(crate) fn corners(jpeg: &[u8], cache: &Path) -> [&'static str; 4] {
        let (width, height) = jpeg_size(jpeg);
        let (width, height) = (usize::from(width), usize::from(height));
        let file = cache.join(format!("{}.check.jpg", Uuid::now_v7()));
        std::fs::write(&file, jpeg).unwrap();
        let output = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&file)
            .args(["-vf", "format=rgb24", "-f", "rawvideo", "-"])
            .output()
            .unwrap();
        assert_eq!(output.stdout.len(), width * height * 3);
        let name = |x: usize, y: usize| {
            let at = (y * width + x) * 3;
            let is =
                |colour: [u8; 3]| (0..3).all(|i| output.stdout[at + i].abs_diff(colour[i]) < 40);
            match () {
                () if is([255, 0, 0]) => "red",
                () if is([0, 0, 255]) => "blue",
                () if is([0, 128, 0]) => "green",
                () if is([255, 255, 0]) => "yellow",
                () if is([255, 255, 255]) => "white",
                () => "another colour",
            }
        };
        let (right, bottom) = (width - 7, height - 7);
        [
            name(6, 6),
            name(right, 6),
            name(6, bottom),
            name(right, bottom),
        ]
    }

    /// What libheif 1.21.2 makes of the files: size and corners.
    const HEIC: [(&str, (u16, u16), [&str; 4]); 8] = [
        ("tiled", (144, 100), ["red", "blue", "green", "yellow"]),
        (
            "tiled-rotated",
            (100, 144),
            ["green", "red", "yellow", "blue"],
        ),
        (
            "tiled-rotated-mirrored",
            (100, 144),
            ["yellow", "blue", "green", "red"],
        ),
        (
            "tiled-mirrored-rotated",
            (100, 144),
            ["red", "green", "blue", "yellow"],
        ),
        (
            "tiled-odd-size",
            (143, 99),
            ["green", "yellow", "red", "blue"],
        ),
        (
            "tiled-other-first",
            (100, 144),
            ["green", "red", "yellow", "blue"],
        ),
        (
            "tiled-backwards",
            (100, 144),
            ["green", "red", "yellow", "blue"],
        ),
        (
            "single-rotated",
            (100, 144),
            ["green", "red", "yellow", "blue"],
        ),
    ];

    #[test]
    fn heic_is_shown_whole_and_upright() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let mut wrong = Vec::new();
        for (name, size, colours) in HEIC {
            let (app, cache, id) = app_with_heic(name);
            let view = answer(&app, &cache, &uri(id, ""), None);
            let thumb = answer(&app, &cache, &uri(id, "?thumb"), None);
            let status = (view.status(), thumb.status());
            if status != (StatusCode::OK, StatusCode::OK) {
                wrong.push(format!("{name}: {status:?}"));
                continue;
            }
            assert_eq!(content_type(&view), "image/jpeg");
            let got = (jpeg_size(view.body()), corners(view.body(), &cache));
            if got != (size, colours) {
                wrong.push(format!("{name} view: {got:?}"));
            }
            let (width, height) = jpeg_size(thumb.body());
            let portrait = size.0 < size.1;
            let fits = (height == 240, width == 240) == (portrait, !portrait);
            let got = corners(thumb.body(), &cache);
            if !fits || got != colours {
                wrong.push(format!("{name} thumb: {width} x {height} {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn heic_grid_that_cannot_be_put_together_is_an_error() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        for name in ["broken-tile-missing", "broken-too-large"] {
            let (app, cache, id) = app_with_heic(name);
            for query in ["", "?thumb"] {
                let r = answer(&app, &cache, &uri(id, query), None);
                assert_eq!(
                    r.status(),
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "{name}{query}"
                );
            }
            let left = std::fs::read_dir(&cache).map_or(0, Iterator::count);
            assert_eq!(left, 0, "{name}");
        }
    }

    /// Fragments from before tiled pictures were put together stay unused.
    #[test]
    fn old_conversions_are_not_reused() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let (app, cache, id) = app_with_heic("tiled");
        std::fs::create_dir_all(&cache).unwrap();
        for old in ["thumb", "view"] {
            std::fs::write(cache.join(format!("{id}-{old}.jpg")), b"a fragment").unwrap();
        }
        for query in ["", "?thumb"] {
            let r = answer(&app, &cache, &uri(id, query), None);
            assert_ne!(r.body(), b"a fragment", "{query}");
        }
    }

    #[test]
    fn conversions_go_with_their_photo_and_tour() {
        let (app, cache, id) = app_with_photo("forget");
        let track = app.list_tracks().unwrap()[0].id;
        let other = app.import_gpx(GPX, Some(core_track::Activity::Hike));
        let other = other.unwrap()[0].id;
        let add = |track| app.add_photo_file(track, &fixture("b.jpg"), 0).unwrap();
        let (second, kept) = (add(track).record.id, add(other).record.id);
        std::fs::create_dir_all(&cache).unwrap();
        let names = |id: Uuid| {
            ["thumb", "view", "thumb-v2", "view-v2"].map(|kind| format!("{id}-{kind}.jpg"))
        };
        // One still being written has another name.
        let running = format!("{}.tmp.jpg", Uuid::now_v7());
        let mut expected = vec![running.clone()];
        for name in names(id).iter().chain(&names(second)).chain(&names(kept)) {
            std::fs::write(cache.join(name), b"picture").unwrap();
        }
        std::fs::write(cache.join(&running), b"half a pict").unwrap();
        let left = || {
            let files = std::fs::read_dir(&cache).unwrap();
            let mut names: Vec<String> = files
                .map(|f| f.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };

        delete_photo(&app, id).unwrap();
        expected.extend(names(kept));
        let mut both = expected.clone();
        both.extend(names(second));
        both.sort();
        assert_eq!(left(), both);
        delete_tour(&app, track).unwrap();
        expected.sort();
        assert_eq!(left(), expected);
        // Nothing is removed for what could not be deleted.
        assert!(delete_photo(&app, Uuid::now_v7()).is_err());
        assert!(delete_tour(&app, track).is_err());
        assert_eq!(left(), expected);
    }

    #[test]
    fn conversion_of_a_photo_deleted_meanwhile_is_not_kept() {
        let (app, cache, id) = app_with_photo("deleted-meanwhile");
        let tools = Tools {
            ffmpeg: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/held-ffmpeg.sh"),
            ..TOOLS
        };
        std::thread::scope(|scope| {
            let answer = scope.spawn(|| answer_with(&app, &cache, &uri(id, "?thumb"), None, tools));
            while !cache.join("started").exists() && !answer.is_finished() {
                std::thread::yield_now();
            }
            delete_photo(&app, id).unwrap();
            std::fs::write(cache.join("go"), b"").unwrap();
            assert_eq!(answer.join().unwrap().status(), StatusCode::NOT_FOUND);
        });
        let left: Vec<_> = std::fs::read_dir(&cache)
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".jpg"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn missing_ffmpeg_is_a_500_with_text() {
        let (app, cache, id) = app_with_photo("noffmpeg");
        let response = answer_with(
            &app,
            &cache,
            &uri(id, "?thumb"),
            None,
            Tools {
                ffmpeg: "no-such-ffmpeg-binary",
                ..TOOLS
            },
        );
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(!response.body().is_empty());
    }

    pub(crate) const PEER: Uuid = Uuid::from_u128(0xb2);

    /// Like `app_with_photo`, with the account of `account::tests` open and
    /// a contact to write to.
    pub(crate) fn app_with_account(name: &str) -> (App, PathBuf) {
        use crate::account::tests::{ALEX, with_account};
        let (app, dir) = with_account(&format!("media-{name}"), "correct horse battery");
        core_app::testing::set_sync_manual(&app, true);
        app.unlock(ALEX, "correct horse battery").unwrap();
        let mut storage = core_storage::Storage::open(&dir.join("outdoor.sqlite")).unwrap();
        storage.set_scope(core_storage::Scope::Owner(ALEX));
        storage.set_contacts(&[(PEER, "Kim".into())]).unwrap();
        (app, dir.join("media-cache"))
    }

    fn message_uri(id: Uuid, query: &str) -> String {
        format!("media://localhost/message/{id}{query}")
    }

    /// The name of the small picture of a message.
    fn converted(app: &App, id: Uuid) -> String {
        let file = app.message_file(id).unwrap();
        let sha256 = file.file_name().unwrap().to_str().unwrap();
        assert_eq!(sha256.len(), 64);
        format!("message-{id}-{sha256}-thumb-v2.jpg")
    }

    #[test]
    fn serves_message_pictures() {
        let (app, cache) = app_with_account("serves");
        let send = |file: &Path| app.send_picture(PEER, file, 4, 3, "").unwrap();
        let id = send(&fixture("a.jpg"));
        let whole = std::fs::read(fixture("a.jpg")).unwrap();
        let r = answer(&app, &cache, &message_uri(id, ""), None);
        assert_eq!(
            (r.status(), content_type(&r)),
            (StatusCode::OK, "image/jpeg")
        );
        assert_eq!(r.body(), &whole);
        let r = answer(&app, &cache, &message_uri(id, ""), Some("bytes=2-5"));
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.body(), &whole[2..6]);
        // Each ID has its own way only.
        for wrong in [
            uri(id, ""),
            message_uri(Uuid::now_v7(), ""),
            format!("media://localhost/message/../{id}"),
            format!("media://localhost/message/{id}/x"),
            "media://localhost/message/".to_owned(),
        ] {
            let r = answer(&app, &cache, &wrong, None);
            assert_eq!(r.status(), StatusCode::NOT_FOUND, "{wrong}");
        }
        // Sound, as a voice note of a tour in a message.
        let voice = send(&fixture("voice.m4a"));
        let r = answer(&app, &cache, &message_uri(voice, ""), None);
        assert_eq!(
            (r.status(), content_type(&r)),
            (StatusCode::OK, "audio/mp4")
        );
        let r = answer(&app, &cache, &message_uri(voice, "?thumb"), None);
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let r = answer(&app, &cache, &message_uri(id, "?thumb"), None);
        assert_eq!(
            (r.status(), content_type(&r)),
            (StatusCode::OK, "image/jpeg")
        );
        assert_eq!(jpeg_size(r.body()), (240, 180));
        assert!(cache.join(converted(&app, id)).is_file());
        let heic =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/heic/tiled-rotated.heic");
        let heic = send(&heic);
        let r = answer(&app, &cache, &message_uri(heic, ""), None);
        assert_eq!(
            (r.status(), content_type(&r)),
            (StatusCode::OK, "image/jpeg")
        );
        assert_eq!(jpeg_size(r.body()), (100, 144));
    }

    /// A message of another may have the id of one the first account has.
    #[test]
    fn accounts_with_the_same_id_see_their_own_picture() {
        use crate::account::tests::ALEX;
        use core_storage::{MessageFile, NewMessage, Scope, Storage};
        const SAM: Uuid = Uuid::from_u128(0xc3);
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let (app, cache) = app_with_account("same-id");
        let mut storage = Storage::open(&cache.with_file_name("outdoor.sqlite")).unwrap();
        let mut sam = storage.account(ALEX).unwrap().unwrap();
        (sam.user_id, sam.login) = (SAM, "sam".into());
        storage.save_account(&sam).unwrap();
        storage.set_scope(Scope::Owner(SAM));
        storage.set_contacts(&[(PEER, "Kim".into())]).unwrap();

        let heic = |name: &str| {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/heic");
            dir.join(name)
        };
        let id = app
            .send_picture(PEER, &heic("tiled.heic"), 144, 100, "")
            .unwrap();
        let shown = |query: &str| {
            let r = answer(&app, &cache, &message_uri(id, query), None);
            assert_eq!(r.status(), StatusCode::OK);
            corners(r.body(), &cache)
        };
        let of_alex = ["red", "blue", "green", "yellow"];
        assert_eq!((shown(""), shown("?thumb")), (of_alex, of_alex));

        app.lock().unwrap();
        app.unlock(SAM, "correct horse battery").unwrap();
        let other = app
            .send_picture(PEER, &heic("single-rotated.heic"), 100, 144, "")
            .unwrap();
        let file = storage.message_file(other, "file").unwrap().unwrap();
        let message = NewMessage {
            id,
            chat: core_sync::chat::chat_id(SAM, PEER),
            peer: PEER,
            sent_at_ms: 1,
            text: String::new(),
            attachment_json: Some(
                r#"{"type":"image","width":100,"height":144,"ext":"heic"}"#.into(),
            ),
        };
        let file = MessageFile { item: id, ..file };
        storage.add_message_with(&message, &[file], &[]).unwrap();
        let of_sam = ["green", "red", "yellow", "blue"];
        assert_eq!((shown(""), shown("?thumb")), (of_sam, of_sam));
        // What is not of the open account is made again when needed.
        forget_messages(&app);
        assert_eq!(shown("?thumb"), of_sam);
        assert!(std::fs::read_dir(&cache).unwrap().count() >= 2);
    }

    /// As what is made smaller before it is sent.
    #[test]
    fn thumbs_are_upright_and_on_white() {
        use crate::pictures::tests::{Folder, clear, turned_webp};
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let (app, cache) = app_with_account("thumbs");
        let folder = Folder::new("thumbs");
        let white = ["red", "white", "white", "white"];
        for (file, size, colours) in [
            (
                turned_webp(&folder),
                (180, 240),
                ["green", "red", "yellow", "blue"],
            ),
            (clear(&folder, "clear.png"), (240, 180), white),
            (clear(&folder, "clear.webp"), (240, 180), white),
        ] {
            let id = app.send_picture(PEER, &file, 4, 3, "").unwrap();
            let r = answer(&app, &cache, &message_uri(id, "?thumb"), None);
            assert_eq!(r.status(), StatusCode::OK);
            let got = (jpeg_size(r.body()), corners(r.body(), &cache));
            assert_eq!(got, (size, colours), "{}", file.display());
        }
    }

    #[test]
    fn only_so_many_work_at_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let slots = Slots::new(3);
        let (working, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for _ in 0..12 {
                scope.spawn(|| {
                    let _slot = slots.take();
                    let now = working.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(20));
                    working.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        assert_eq!(most.load(Ordering::SeqCst), 3);
        assert_eq!(*slots.free.lock().unwrap(), 3);
    }

    #[test]
    fn a_conversion_that_never_ends_is_stopped() {
        let (app, cache, id) = app_with_photo("stuck");
        let tools = Tools {
            ffmpeg: crate::pictures::tests::STUCK,
            limit: Duration::from_millis(300),
            ..TOOLS
        };
        let began = std::time::Instant::now();
        let r = answer_with(&app, &cache, &uri(id, "?thumb"), None, tools);
        assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(began.elapsed() < Duration::from_secs(10));
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 0);
    }

    /// Whatever its sender calls it.
    #[test]
    fn serves_no_active_content_from_messages() {
        let (app, cache) = app_with_account("active");
        let file = cache.with_file_name("picture.jpg");
        for bytes in [
            &b"<!doctype html><script>alert(1)</script>"[..],
            b"<svg xmlns='http://www.w3.org/2000/svg'><script/></svg>",
            b"#EXTM3U\nhttp://example.invalid/a.ts",
            b"",
        ] {
            std::fs::write(&file, bytes).unwrap();
            let id = app.send_picture(PEER, &file, 4, 3, "").unwrap();
            for query in ["", "?thumb"] {
                let r = answer(&app, &cache, &message_uri(id, query), None);
                assert_eq!(r.status(), StatusCode::NOT_FOUND);
                assert_eq!(content_type(&r), "text/plain; charset=utf-8");
            }
        }
    }

    #[test]
    fn not_after_signing_out() {
        let (app, cache) = app_with_account("signed-out");
        let id = app.send_picture(PEER, &fixture("a.jpg"), 4, 3, "").unwrap();
        let other = app.send_picture(PEER, &fixture("b.jpg"), 4, 3, "").unwrap();
        // Converted already; no ffmpeg is needed to serve these.
        std::fs::create_dir_all(&cache).unwrap();
        let (made, made_other) = (converted(&app, id), converted(&app, other));
        let (made, made_other) = (cache.join(made), cache.join(made_other));
        std::fs::write(&made, b"converted").unwrap();
        std::fs::write(&made_other, b"converted").unwrap();
        let status =
            |id: Uuid, query: &str| answer(&app, &cache, &message_uri(id, query), None).status();
        assert_eq!(status(id, "?thumb"), StatusCode::OK);

        // A deleted message takes its converted picture along, only its own.
        app.delete_message(other).unwrap();
        assert_eq!(status(other, "?thumb"), StatusCode::NOT_FOUND);
        forget_messages(&app);
        assert!(!made_other.exists());
        assert!(made.exists());

        app.lock().unwrap();
        assert!(made.exists());
        assert_eq!(status(id, ""), StatusCode::NOT_FOUND);
        assert_eq!(status(id, "?thumb"), StatusCode::NOT_FOUND);
    }
}

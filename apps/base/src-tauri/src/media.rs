//! The `media` URI scheme: photos and voice notes of tours, so the page can show
//! them without being allowed to read files.
//!
//! ```text
//! media://localhost/<id>          the original file with its MIME type (HEIC as JPEG)
//! media://localhost/<id>?thumb    a JPEG of at most 240 px on the longest side
//! ```
//!
//! The file is found by the core from the ID alone, never from the URL.
//! Conversions (thumbnails, HEIC) come from `ffmpeg` and are kept in
//! `<data>/media-cache/` to be made only once.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use core_app::App;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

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
    fn suffix(self) -> &'static str {
        match self {
            Kind::Thumb => "thumb",
            Kind::View => "view",
        }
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

/// MIME type of a served file by its extension; `None` for HEIC/HEIF (to be converted).
fn mime_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        "m4a" | "mp4" => Some("audio/mp4"),
        "heic" | "heif" => None,
        _ => Some("application/octet-stream"),
    }
}

/// Answers one request to the scheme. Blocking: reads from disk and may run ffmpeg.
pub fn respond(handle: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let app = handle.state::<App>();
    let cache = app
        .media_dir()
        .parent()
        .map_or_else(|| PathBuf::from(CACHE_DIR), |dir| dir.join(CACHE_DIR));
    answer(&app, &cache, &request.uri().to_string())
}

/// The answer to `uri`; `cache` is the folder of converted pictures.
fn answer(app: &App, cache: &Path, uri: &str) -> Response<Vec<u8>> {
    answer_with(app, cache, uri, "ffmpeg")
}

fn answer_with(app: &App, cache: &Path, uri: &str, ffmpeg: &str) -> Response<Vec<u8>> {
    let Ok(parsed) = uri.parse::<tauri::http::Uri>() else {
        return failure(StatusCode::NOT_FOUND, "not found");
    };
    // Only a bare ID is a request; anything else, a path included, is not.
    let Some(id) = parsed
        .path()
        .strip_prefix('/')
        .and_then(|id| id.parse::<Uuid>().ok())
    else {
        return failure(StatusCode::NOT_FOUND, "not found");
    };
    let Some(source) = app.media_path(id) else {
        return failure(StatusCode::NOT_FOUND, "not found");
    };
    let thumb = parsed.query() == Some("thumb");
    let mime = mime_of(&source);
    if thumb {
        if mime.is_some_and(|m| !m.starts_with("image/")) {
            return failure(StatusCode::NOT_FOUND, "not a picture");
        }
        return convert_with(app, cache, id, Kind::Thumb, ffmpeg);
    }
    match mime {
        None => convert_with(app, cache, id, Kind::View, ffmpeg),
        Some(mime) => match std::fs::read(&source) {
            Ok(bytes) => response(StatusCode::OK, mime, bytes),
            Err(e) => {
                eprintln!("error: {}: {e}", source.display());
                failure(StatusCode::NOT_FOUND, "file is gone")
            }
        },
    }
}

/// The converted picture of medium `id`, from the cache or made now with `ffmpeg`.
fn convert_with(app: &App, cache: &Path, id: Uuid, kind: Kind, ffmpeg: &str) -> Response<Vec<u8>> {
    let Some(source) = app.media_path(id) else {
        return failure(StatusCode::NOT_FOUND, "not found");
    };
    let target = cache.join(format!("{id}-{}.jpg", kind.suffix()));
    if !target.is_file()
        && let Err(text) = run_ffmpeg(ffmpeg, &source, &target, kind)
    {
        eprintln!("error: {}: {text}", source.display());
        return failure(StatusCode::INTERNAL_SERVER_ERROR, &text);
    }
    match std::fs::read(&target) {
        Ok(bytes) => response(StatusCode::OK, "image/jpeg", bytes),
        Err(e) => failure(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

/// Converts `source` into `target`. Written under another name first, so that a
/// half-written file is never taken for a finished one.
fn run_ffmpeg(ffmpeg: &str, source: &Path, target: &Path, kind: Kind) -> Result<(), String> {
    let cache = target.parent().ok_or("no cache folder")?;
    std::fs::create_dir_all(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let partial = cache.join(format!("{}.tmp.jpg", Uuid::now_v7()));
    let mut command = Command::new(ffmpeg);
    command.args(["-v", "error", "-y", "-i"]).arg(source);
    match kind {
        Kind::Thumb => command.args(["-vf", THUMB_SIZE, "-frames:v", "1", "-q:v", "5"]),
        Kind::View => command.args(["-frames:v", "1", "-q:v", "2"]),
    };
    let output = command
        .arg(&partial)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("ffmpeg could not be started ({e}); is it installed?"))?;
    if !output.status.success() {
        let _ = std::fs::remove_file(&partial);
        let tail = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffmpeg failed: {}", tail.trim()));
    }
    std::fs::rename(&partial, target).map_err(|e| format!("{}: {e}", target.display()))
}

#[cfg(test)]
fn ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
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

    fn fixture(name: &str) -> PathBuf {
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
        let response = answer(&app, &cache, &uri(id, ""));
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(content_type(&response), "image/jpeg");
        assert_eq!(response.body(), &std::fs::read(fixture("a.jpg")).unwrap());
    }

    /// Width and height from the start-of-frame marker of a JPEG.
    fn jpeg_size(bytes: &[u8]) -> (u16, u16) {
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
        let response = answer(&app, &cache, &uri(small, "?thumb"));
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
        let response = answer(&app, &cache, &uri(big, "?thumb"));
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
        let first = answer(&app, &cache, &uri(id, "?thumb"));
        assert_eq!(first.status(), StatusCode::OK);
        let file = cache.join(format!("{id}-thumb.jpg"));
        let made = std::fs::metadata(&file).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        let second = answer(&app, &cache, &uri(id, "?thumb"));
        assert_eq!(second.body(), first.body());
        assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), made);
    }

    #[test]
    fn unknown_id_is_404() {
        let (app, cache, _) = app_with_photo("unknown");
        assert_eq!(
            answer(&app, &cache, &uri(Uuid::now_v7(), "")).status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            answer(&app, &cache, &uri(Uuid::now_v7(), "?thumb")).status(),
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
                answer(&app, &cache, uri).status(),
                StatusCode::NOT_FOUND,
                "{uri}"
            );
        }
    }

    #[test]
    fn missing_ffmpeg_is_a_500_with_text() {
        let (app, cache, id) = app_with_photo("noffmpeg");
        let response = answer_with(&app, &cache, &uri(id, "?thumb"), "no-such-ffmpeg-binary");
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(!response.body().is_empty());
    }
}

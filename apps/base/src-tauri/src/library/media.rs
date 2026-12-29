//! The `library` URI scheme: pictures of the photo folders, so the page can show
//! them without being allowed to read files. Those of tours come from `media`.
//!
//! ```text
//! library://localhost/<id>          the file as it is (HEIC as JPEG)
//! library://localhost/<id>?thumb    a JPEG of at most 400 px on the longest side
//! library://localhost/<face>?face   a face, as a JPEG of at most 160 px
//! ```
//!
//! Only photos and faces of the open account are served, and only files that are as they
//! were read; the database says where they are, never the URL. The small picture
//! is there without the file, too. Nothing is written, and no path is logged.

#[cfg(test)]
mod tests;

use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;

use core_app::App;
use photo_library::{Content, Library, Owner};
use picture_tools::{Failed, Format, TOOLS, Tools, run, upright};
use tauri::http::{Request, Response, StatusCode, Uri, header};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use super::Photos;
use crate::books::owner_of;
use crate::error::CommandResult;
use crate::media::{CONVERSIONS, Slots, failure, response, send};

pub const SCHEME: &str = "library";

/// How many whole photos are read at the same time: one can have 100 MB, and
/// whoever leafs through them asks for one after the other.
static WHOLE: Slots = Slots::new(2);

/// `None`: there is nothing to show.
type Made = CommandResult<Option<Response<Vec<u8>>>>;

/// Answers one request to the scheme through `reply`. Blocking: reads from disk and
/// may run ffmpeg.
pub fn respond(
    handle: &AppHandle,
    request: &Request<Vec<u8>>,
    reply: impl FnOnce(Response<Vec<u8>>),
) {
    // Until the photo is handed over; how long the page keeps it is not known here.
    let is_small = is_thumb(request.uri()) || is_face(request.uri());
    let _slot = (!is_small).then(|| WHOLE.take());
    let range = request.headers().get(header::RANGE);
    let range = range.and_then(|value| value.to_str().ok());
    let (app, photos) = (handle.state::<App>(), handle.state::<Photos>());
    reply(answer(&app, &photos, request.uri(), range, TOOLS));
}

fn is_thumb(uri: &Uri) -> bool {
    uri.query() == Some("thumb")
}

fn is_face(uri: &Uri) -> bool {
    uri.query() == Some("face")
}

fn answer_of(made: Made) -> Response<Vec<u8>> {
    match made {
        Ok(Some(response)) => response,
        Ok(None) => failure(StatusCode::NOT_FOUND, "not found"),
        Err(e) => {
            if e.code != "not_signed_in" {
                eprintln!("error: a photo of a folder is not shown: {}", e.code);
            }
            failure(StatusCode::NOT_FOUND, "not found")
        }
    }
}

/// The small picture of a face of the open account.
fn face(app: &App, photos: &Photos, id: Uuid, range: Option<&str>) -> Made {
    let (scope, _) = app.photo_changes();
    let picture = photos.library()?.face_picture(owner_of(scope)?, id)?;
    let seen = picture.and_then(|picture| small(&picture, range));
    let seen = seen.map(not_kept);
    // By now another account may be open.
    Ok(seen.filter(|_| app.photo_changes().0 == scope))
}

/// The page would keep it, up to 100 MB of a photo, also for the next account.
fn not_kept(mut view: Response<Vec<u8>>) -> Response<Vec<u8>> {
    let keep_none = header::HeaderValue::from_static("no-store");
    view.headers_mut().insert(header::CACHE_CONTROL, keep_none);
    view
}

/// What `make` makes of a photo of the open account, if that is still the open
/// one when it is done, and has the photo.
fn serve_own(
    app: &App,
    photos: &Photos,
    id: Uuid,
    make: impl FnOnce(&Library, Owner, &Content) -> Made,
) -> Response<Vec<u8>> {
    let own = || {
        let (scope, _) = app.photo_changes();
        let content = photos.library()?.content(owner_of(scope)?, id)?;
        CommandResult::Ok(content.map(|content| (scope, content)))
    };
    let made = || -> Made {
        let Some((scope, content)) = own()? else {
            return Ok(None);
        };
        let made = make(photos.library()?, owner_of(scope)?, &content)?;
        // Reading may take long: by now another account may be open.
        let still = own()?.is_some_and(|(now, _)| now == scope);
        Ok(made.filter(|_| still))
    };
    answer_of(made())
}

fn answer(
    app: &App,
    photos: &Photos,
    uri: &Uri,
    range: Option<&str>,
    tools: Tools<'_>,
) -> Response<Vec<u8>> {
    let id = uri.path().strip_prefix('/').map(str::parse::<Uuid>);
    let Some(Ok(id)) = id else {
        return failure(StatusCode::NOT_FOUND, "not found");
    };
    if is_face(uri) {
        return answer_of(face(app, photos, id, range));
    }
    serve_own(app, photos, id, |library, owner, content| {
        if is_thumb(uri) {
            return Ok(small(&library.preview(&content.print), range));
        }
        let Some((path, file)) = library.open_file(owner, id)? else {
            return Ok(None);
        };
        let Some(view) = whole(&path, file, range, tools) else {
            return Ok(None);
        };
        // The tool opened it by its path: it must still be the same.
        Ok(library.open_file(owner, id)?.map(|_| not_kept(view)))
    })
}

fn small(preview: &Path, range: Option<&str>) -> Option<Response<Vec<u8>>> {
    let file = File::open(preview).ok()?;
    // A full disk or a power cut may have left an empty one.
    let is_picture = file.metadata().is_ok_and(|meta| meta.len() > 0);
    is_picture.then(|| send(file, "image/jpeg", range).ok())?
}

/// `None`: it cannot be read, or is no picture.
fn whole(
    path: &Path,
    mut file: File,
    range: Option<&str>,
    tools: Tools<'_>,
) -> Option<Response<Vec<u8>>> {
    let mut head = Vec::with_capacity(64);
    (&file).take(64).read_to_end(&mut head).ok()?;
    file.rewind().ok()?;
    let mime = match Format::from_head(&head)? {
        Format::Jpeg => "image/jpeg",
        Format::Png => "image/png",
        Format::Webp => "image/webp",
        // The page cannot show it.
        Format::Heif => {
            let _slot = CONVERSIONS.take();
            return Some(match jpeg_of(path, tools) {
                Ok(picture) => response(StatusCode::OK, "image/jpeg", picture),
                Err(_) => {
                    // What the tool says can name the file.
                    eprintln!("error: a photo of a folder cannot be converted");
                    failure(StatusCode::INTERNAL_SERVER_ERROR, "it cannot be converted")
                }
            });
        }
    };
    send(file, mime, range).ok()
}

/// As `media` makes it, but not kept: it would have to go with the photo.
fn jpeg_of(heic: &Path, tools: Tools<'_>) -> Result<Vec<u8>, Failed> {
    let mut command = upright(heic, Format::Heif, None, true, tools)?;
    command.args(["-q:v", "2", "-c:v", "mjpeg", "-f", "image2pipe", "-"]);
    run(&mut command, tools.limit)
}

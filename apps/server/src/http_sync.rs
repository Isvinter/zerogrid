//! The synchronisation interface: a user's items and files, each request
//! with a device token (see `http_accounts::require_device`). Database work
//! and checksums run on the blocking threads. A file of another user is
//! `404`, never `403`: a SHA that is not the caller's does not exist.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use core_sync::items::{BeginFile, PushItems, PushResult, sha_from_hex};
use core_sync::wire::code;
use serde::Deserialize;
use serde_json::json;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::accounts::Caller;
use crate::files::{Files, FilesError};
use crate::http::{
    App, Offset, PutError, append, blocking, content_length, error, io_error, reply, send_file,
};
use crate::http_accounts::{
    Refused, accounts_of, authenticate, json_body, json_body_up_to, no_content, now_ms, ok_json,
};
use crate::items::{Items, ItemsError};
use crate::waiters::Waiters;

/// Largest body of `POST /api/v1/sync/items`.
const MAX_PUSH_BYTES: usize = 8 << 20;

/// The routes behind `require_device`.
pub(crate) fn routes() -> Router<App> {
    Router::new()
        .route("/api/v1/sync/changes", get(changes))
        .route("/api/v1/sync/items", post(push))
        .route("/api/v1/files", post(begin))
        .route("/api/v1/files/{sha256}", get(download).put(put_file))
        .route("/api/v1/files/{sha256}/commit", post(commit))
}

/// Why a sync request is not answered with its result.
enum Failed {
    Refused(Refused),
    Items(ItemsError),
    Files(FilesError),
}

impl From<Refused> for Failed {
    fn from(e: Refused) -> Self {
        Failed::Refused(e)
    }
}

impl From<ItemsError> for Failed {
    fn from(e: ItemsError) -> Self {
        Failed::Items(e)
    }
}

impl From<FilesError> for Failed {
    fn from(e: FilesError) -> Self {
        Failed::Files(e)
    }
}

impl From<io::Error> for Failed {
    fn from(e: io::Error) -> Self {
        Failed::Files(FilesError::Io(e))
    }
}

impl IntoResponse for Failed {
    fn into_response(self) -> Response {
        match self {
            Failed::Refused(refused) => refused.into_response(),
            Failed::Items(ItemsError::Forbidden) => not_found(),
            Failed::Items(ItemsError::TooMany) => bad_request(),
            Failed::Items(e @ ItemsError::Db(_)) => internal(&e),
            Failed::Files(e) => files_error(e),
        }
    }
}

fn files_error(e: FilesError) -> Response {
    match e {
        FilesError::Forbidden | FilesError::NotFound => not_found(),
        FilesError::TooLarge => error(StatusCode::PAYLOAD_TOO_LARGE, code::TOO_LARGE),
        FilesError::WrongOffset { received } => reply(
            StatusCode::CONFLICT,
            json!({"error": code::WRONG_OFFSET, "received": received}),
        ),
        FilesError::Incomplete { received } => reply(
            StatusCode::CONFLICT,
            json!({"error": code::INCOMPLETE, "received": received}),
        ),
        FilesError::Checksum => error(StatusCode::UNPROCESSABLE_ENTITY, code::CHECKSUM),
        FilesError::NoSpace => error(StatusCode::INSUFFICIENT_STORAGE, code::NO_SPACE),
        FilesError::Io(e) => io_error(e),
        e @ FilesError::Db(_) => internal(&e),
    }
}

/// Logged; the answer has no details.
fn internal(e: &dyn std::error::Error) -> Response {
    eprintln!("zerogrid-server: sync: {e}");
    error(StatusCode::INTERNAL_SERVER_ERROR, "internal")
}

fn not_found() -> Response {
    error(StatusCode::NOT_FOUND, code::NOT_FOUND)
}

fn bad_request() -> Response {
    error(StatusCode::BAD_REQUEST, code::BAD_REQUEST)
}

type Answer = Result<Response, Failed>;

fn items_of(app: &App) -> Result<Arc<Items>, Failed> {
    accounts_of(app)?;
    app.items
        .clone()
        .ok_or(Refused::Error(StatusCode::NOT_FOUND, code::ACCOUNTS_OFF).into())
}

fn files_of(app: &App) -> Result<Arc<Files>, Failed> {
    accounts_of(app)?;
    app.files
        .clone()
        .ok_or(Refused::Error(StatusCode::NOT_FOUND, code::ACCOUNTS_OFF).into())
}

/// The SHA-256 of the path; any other text names no file.
fn sha_of(path: Result<Path<String>, PathRejection>) -> Result<[u8; 32], Failed> {
    path.ok()
        .and_then(|Path(text)| sha_from_hex(&text))
        .ok_or(Failed::Files(FilesError::NotFound))
}

#[derive(Deserialize)]
struct Since {
    since: i64,
    #[serde(default)]
    limit: usize,
    /// Seconds to wait for something new if there is nothing; 0 answers at once.
    #[serde(default)]
    wait: u64,
}

/// The longest `wait`; more is taken as this.
const MAX_WAIT_SECS: u64 = 30;

/// With `wait`, an empty answer waits until a push or commit wakes the
/// caller's account, the time is up or the server stops, then checks the
/// caller again and looks once more. While it waits it holds neither the
/// database nor a blocking thread.
async fn changes(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    headers: HeaderMap,
    query: Result<Query<Since>, QueryRejection>,
) -> Answer {
    let items = items_of(&app)?;
    let Ok(Query(Since { since, limit, wait })) = query else {
        return Ok(bad_request());
    };
    // Registered before looking, so nothing that arrives meanwhile is missed.
    let changed = (wait > 0).then(|| app.waiters.changed(caller.user.id));
    let read = move |caller: Caller| {
        let items = items.clone();
        blocking(move || items.changes(&caller, since, limit).map_err(Failed::from))
    };
    let mut changes = read(caller).await?;
    if let Some(changed) = changed
        && changes.items.is_empty()
    {
        let wait = Duration::from_secs(wait.min(MAX_WAIT_SECS));
        let _ = tokio::time::timeout(wait, changed).await;
        // Removed or disabled meanwhile: refused like a new request.
        let caller = authenticate(&app, &headers).await?;
        changes = read(caller).await?;
    }
    Ok(ok_json(&changes)?)
}

/// Delivers what `user` owes others and wakes them. What fails is logged and
/// stays owed (see `http::run`); the request it follows is done all the same.
fn deliver(files: &Files, waiters: &Waiters, user: Uuid) {
    match files.deliver(user, now_ms()) {
        Ok(touched) => waiters.wake(touched),
        Err(e) => eprintln!("zerogrid-server: delivery failed: {e}"),
    }
}

async fn push(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    let items = items_of(&app)?;
    let files = files_of(&app)?;
    let request: PushItems = json_body_up_to(&app, &headers, body, MAX_PUSH_BYTES).await?;
    let waiters = app.waiters.clone();
    let wakes = app.wakes.clone();
    // Woken on the blocking thread: a client gone meanwhile drops this
    // handler, but not the push it began.
    let results = blocking(move || {
        let pushed = items.push(&caller, &request.items, now_ms())?;
        waiters.wake(pushed.touched);
        // Only queued: Apple is asked by a task of its own.
        if let Some(wakes) = wakes {
            wakes.notify(pushed.messages);
        }
        deliver(&files, &waiters, caller.user.id);
        Ok::<_, Failed>(pushed.outcomes)
    })
    .await?;
    Ok(ok_json(&PushResult { results })?)
}

async fn begin(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    let files = files_of(&app)?;
    let request: BeginFile = json_body(&app, &headers, body).await?;
    let Some(sha) = sha_from_hex(&request.sha256) else {
        return Ok(bad_request());
    };
    let state = blocking(move || files.begin(&caller, sha, request.size, now_ms())).await?;
    Ok(ok_json(&state)?)
}

/// Appends like the map upload: the bytes that came stay, whatever ended
/// the request, and `POST /api/v1/files` reports them.
async fn put_file(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    path: Result<Path<String>, PathRejection>,
    offset: Result<Query<Offset>, QueryRejection>,
    headers: HeaderMap,
    body: Body,
) -> Answer {
    let files = files_of(&app)?;
    let sha = sha_of(path)?;
    let Ok(Query(Offset { offset })) = offset else {
        return Ok(bad_request());
    };
    // Held until this request ends in any way, a dropped connection included.
    let target = blocking(move || files.claim_append(&caller, sha, offset)).await?;
    if content_length(&headers).is_some_and(|len| len > target.remaining) {
        return Ok(error(StatusCode::PAYLOAD_TOO_LARGE, code::TOO_LARGE));
    }
    let opened = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&target.path)
        .await;
    let mut file = match opened {
        Ok(file) => file,
        Err(e) => return Ok(io_error(e)),
    };
    let appended = append(&app.library, &mut file, body, target.remaining).await;
    let flushed = file.flush().await;
    drop(target);
    Ok(match (appended, flushed) {
        (Ok(written), Ok(())) => reply(StatusCode::OK, json!({"received": offset + written})),
        (Err(PutError::TooLarge), _) => error(StatusCode::PAYLOAD_TOO_LARGE, code::TOO_LARGE),
        (Err(PutError::Idle), _) => error(StatusCode::REQUEST_TIMEOUT, "timeout"),
        (Err(PutError::Body), _) => bad_request(),
        (Err(PutError::Io(e)), _) | (Ok(_), Err(e)) => io_error(e),
    })
}

async fn commit(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    path: Result<Path<String>, PathRejection>,
) -> Answer {
    let files = files_of(&app)?;
    let sha = sha_of(path)?;
    let waiters = app.waiters.clone();
    // Woken on the blocking thread, like in `push`.
    blocking(move || {
        if files.commit(&caller, sha, now_ms())? {
            waiters.wake([caller.user.id]);
        }
        deliver(&files, &waiters, caller.user.id);
        Ok::<_, Failed>(())
    })
    .await?;
    Ok(no_content()?)
}

async fn download(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
) -> Answer {
    let files = files_of(&app)?;
    let sha = sha_of(path)?;
    let (file, len) = blocking(move || files.open(&caller, sha)).await?;
    let file = tokio::fs::File::from_std(file);
    Ok(send_file(file, len, &headers, "application/octet-stream").await)
}

//! The HTTP interface: packages are read without a key, uploaded and removed
//! with it. One accept loop limits the connections; every request is logged
//! as one line.

use std::future::Future;
use std::io::{self, SeekFrom, Write};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use axum::Json;
use axum::Router;
use axum::body::{Body, HttpBody};
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use http_body_util::{BodyExt, LengthLimitError, Limited};
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, watch};
use tokio_util::io::ReaderStream;

use crate::config::Config;
use crate::library::{Library, LibraryError};

const MAX_CONNECTIONS: usize = 64;
/// Time a client has to send a request head, also while a connection idles.
const HEAD_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_HEAD_LEN: usize = 16 << 10;
/// A `PUT` that brings no byte for this long is ended.
const PUT_IDLE: Duration = Duration::from_secs(60);
const MAX_MANIFEST_LEN: usize = 1 << 20;
const STREAM_CHUNK: usize = 64 << 10;
const CLEANUP_EVERY: Duration = Duration::from_secs(3600);
/// How long running requests may finish after the shutdown signal.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(10);

/// Serves the library of `config` on `listener` until `shutdown` completes.
pub async fn serve(
    config: Config,
    listener: TcpListener,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let key = key_hash(&config.upload_key);
    let library = tokio::task::spawn_blocking(move || open_library(&config))
        .await
        .map_err(io::Error::other)??;
    run(Arc::new(library), key, Log::Stdout, listener, shutdown).await
}

pub(crate) fn open_library(config: &Config) -> io::Result<Library> {
    let keep_old = Duration::from_secs(config.keep_old_hours.saturating_mul(3600));
    let min_free_bytes = config.min_free_mb.saturating_mul(1 << 20);
    Library::open(&config.library, keep_old, min_free_bytes, SystemTime::now()).map_err(|e| match e
    {
        LibraryError::Io(e) => e,
        other => io::Error::other(other),
    })
}

/// Only the hash of the key is kept, so no server state holds the key itself.
pub(crate) fn key_hash(key: &str) -> [u8; 32] {
    Sha256::digest(key.as_bytes()).into()
}

/// Where the request lines go.
#[derive(Clone)]
pub(crate) enum Log {
    Stdout,
    /// Kept for tests to look at.
    Memory(Arc<Mutex<Vec<String>>>),
}

impl Log {
    fn write(&self, line: String) {
        match self {
            // A closed stdout must not stop the server.
            Log::Stdout => drop(writeln!(io::stdout().lock(), "{line}")),
            Log::Memory(lines) => lines
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line),
        }
    }
}

#[derive(Clone)]
struct App {
    library: Arc<Library>,
    key_hash: [u8; 32],
    log: Log,
}

pub(crate) async fn run(
    library: Arc<Library>,
    key_hash: [u8; 32],
    log: Log,
    listener: TcpListener,
    shutdown: impl Future<Output = ()>,
) -> io::Result<()> {
    let app = App {
        library: library.clone(),
        key_hash,
        log,
    };
    let service = TowerToHyperService::new(router(app));
    let mut http = http1::Builder::new();
    http.timer(TokioTimer::new())
        .header_read_timeout(HEAD_TIMEOUT)
        .max_header_size(MAX_HEAD_LEN);
    let permits = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let (stop, stopping) = watch::channel(false);
    let first_cleanup = tokio::time::Instant::now() + CLEANUP_EVERY;
    let mut cleanup = tokio::time::interval_at(first_cleanup, CLEANUP_EVERY);
    let mut shutdown = std::pin::pin!(shutdown);

    loop {
        // At the limit no connection is accepted until one ends.
        let next = async {
            let permit = permits.clone().acquire_owned().await;
            (permit, listener.accept().await)
        };
        tokio::select! {
            () = &mut shutdown => break,
            _ = cleanup.tick() => {
                let library = library.clone();
                tokio::task::spawn_blocking(move || {
                    if let Err(e) = library.cleanup(SystemTime::now()) {
                        eprintln!("zerogrid-server: cleanup failed: {e}");
                    }
                });
            }
            (permit, accepted) = next => {
                let Ok(permit) = permit else { break };
                let stream = match accepted {
                    Ok((stream, _)) => stream,
                    Err(e) => {
                        // Out of file handles, for example: wait a moment.
                        eprintln!("zerogrid-server: accept failed: {e}");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    }
                };
                let conn = http.serve_connection(TokioIo::new(stream), service.clone());
                let mut stopping = stopping.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let mut conn = std::pin::pin!(conn);
                    let stopped = async move {
                        // An error means the server is gone: stop as well.
                        let _ = stopping.wait_for(|stop| *stop).await;
                    };
                    tokio::select! {
                        _ = conn.as_mut() => {}
                        () = stopped => {
                            conn.as_mut().graceful_shutdown();
                            let _ = conn.await;
                        }
                    }
                });
            }
        }
    }

    drop(listener);
    let _ = stop.send(true);
    let all = u32::try_from(MAX_CONNECTIONS).unwrap_or(u32::MAX);
    let _ = tokio::time::timeout(SHUTDOWN_GRACE, permits.acquire_many(all)).await;
    Ok(())
}

fn router(app: App) -> Router {
    Router::new()
        .route("/catalog.json", get(catalog))
        .route("/packages/{id}/{version}/{file}", get(package_file))
        .route("/api/v1/status", get(status))
        .route("/api/v1/uploads", post(begin_upload))
        .route("/api/v1/uploads/{id}/{version}", delete(abort_upload))
        .route("/api/v1/uploads/{id}/{version}/commit", post(commit))
        .route("/api/v1/uploads/{id}/{version}/{file}", put(put_file))
        .route("/api/v1/packages/{id}", delete(remove_package))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(middleware::from_fn_with_state(app.clone(), require_key))
        .layer(middleware::from_fn_with_state(app.clone(), log_request))
        .with_state(app)
}

/// `<RFC3339> <method> <path> <status> <bytes> <ms>`; headers never.
async fn log_request(State(app): State<App>, request: Request, next: Next) -> Response {
    let start = Instant::now();
    let method = request.method().clone();
    let target = request
        .uri()
        .path_and_query()
        .map_or_else(|| request.uri().path().to_string(), |p| p.to_string());
    let response = next.run(request).await;
    let bytes = response
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|len| len.to_str().ok()?.parse::<u64>().ok())
        .or_else(|| response.body().size_hint().exact())
        .unwrap_or(0);
    let now = time::OffsetDateTime::now_utc();
    let now = now.replace_nanosecond(0).unwrap_or(now);
    let time = now
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| "-".into());
    app.log.write(format!(
        "{time} {method} {target} {} {bytes} {}",
        response.status().as_u16(),
        start.elapsed().as_millis()
    ));
    response
}

/// Everything under `/api/v1` but the status needs the upload key.
async fn require_key(State(app): State<App>, request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let protected = (path == "/api/v1" || path.starts_with("/api/v1/")) && path != "/api/v1/status";
    if protected && !authorized(request.headers(), &app.key_hash) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    next.run(request).await
}

/// Compares hashes, which takes the same time wherever the keys differ.
fn authorized(headers: &HeaderMap, key_hash: &[u8; 32]) -> bool {
    let Some(token) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.as_bytes().strip_prefix(b"Bearer "))
    else {
        return false;
    };
    let given: [u8; 32] = Sha256::digest(token).into();
    given
        .iter()
        .zip(key_hash)
        .fold(0u8, |diff, (a, b)| diff | (a ^ b))
        == 0
}

async fn catalog(State(app): State<App>) -> Response {
    match blocking(move || app.library.catalog_json()).await {
        Ok(json) => ([(header::CONTENT_TYPE, "application/json")], json).into_response(),
        Err(e) => library_error(e),
    }
}

async fn status(State(app): State<App>) -> Response {
    match blocking(move || app.library.free_bytes()).await {
        Ok(free_bytes) => reply(
            StatusCode::OK,
            json!({"api": 1, "server": env!("CARGO_PKG_VERSION"), "free_bytes": free_bytes}),
        ),
        Err(e) => library_error(e),
    }
}

async fn package_file(
    State(app): State<App>,
    path: Result<Path<(String, String, String)>, PathRejection>,
    headers: HeaderMap,
) -> Response {
    let Ok(Path((id, version, name))) = path else {
        return error(StatusCode::NOT_FOUND, "not_found");
    };
    let library = app.library.clone();
    let is_manifest = name == "manifest.json";
    let found = tokio::task::spawn_blocking(move || library.package_file(&id, &version, &name));
    let path = match found.await {
        Ok(Some((path, _))) => path,
        Ok(None) => return error(StatusCode::NOT_FOUND, "not_found"),
        Err(e) => return io_error(io::Error::other(e)),
    };
    // Cleanup may delete a retired version in between: that is a 404 too.
    let mut file = match tokio::fs::File::open(&path).await {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return error(StatusCode::NOT_FOUND, "not_found");
        }
        Err(e) => return io_error(e),
    };
    let len = match file.metadata().await {
        Ok(meta) => meta.len(),
        Err(e) => return io_error(e),
    };
    let start = range_start(&headers);
    let response = Response::builder()
        .header(header::ACCEPT_RANGES, "bytes")
        .header(
            header::CONTENT_TYPE,
            if is_manifest {
                "application/json"
            } else {
                "application/octet-stream"
            },
        );
    let (response, from) = match start {
        None => (response.status(StatusCode::OK), 0),
        // Also `from == len`: an empty range cannot be described.
        Some(from) if from >= len => {
            return Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"error":"range_not_satisfiable"}"#))
                .unwrap_or_else(|e| io_error(io::Error::other(e)));
        }
        Some(from) => {
            if let Err(e) = file.seek(SeekFrom::Start(from)).await {
                return io_error(e);
            }
            let range = format!("bytes {from}-{}/{len}", len - 1);
            let response = response
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_RANGE, range);
            (response, from)
        }
    };
    let body = ReaderStream::with_capacity(file.take(len - from), STREAM_CHUNK);
    response
        .header(header::CONTENT_LENGTH, len - from)
        .body(Body::from_stream(body))
        .unwrap_or_else(|e| io_error(io::Error::other(e)))
}

/// `n` of `Range: bytes=<n>-`; other forms are answered with the whole file.
fn range_start(headers: &HeaderMap) -> Option<u64> {
    let value = headers.get(header::RANGE)?.to_str().ok()?;
    let start = value.strip_prefix("bytes=")?.strip_suffix('-')?;
    if start.is_empty() || !start.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    start.parse().ok()
}

async fn begin_upload(State(app): State<App>, headers: HeaderMap, body: Body) -> Response {
    if content_length(&headers).is_some_and(|len| len > MAX_MANIFEST_LEN as u64) {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "too_large");
    }
    let manifest = match Limited::new(body, MAX_MANIFEST_LEN).collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(e) if e.downcast_ref::<LengthLimitError>().is_some() => {
            return error(StatusCode::PAYLOAD_TOO_LARGE, "too_large");
        }
        Err(_) => return error(StatusCode::BAD_REQUEST, "incomplete_body"),
    };
    let begun = blocking(move || app.library.begin_upload(&manifest, SystemTime::now())).await;
    match begun {
        Ok((manifest, received)) => {
            let files: Vec<Value> = received
                .iter()
                .map(|file| json!({"name": file.name, "received": file.received}))
                .collect();
            reply(
                StatusCode::OK,
                json!({"id": manifest.id, "version": manifest.version, "files": files}),
            )
        }
        Err(e) => library_error(e),
    }
}

#[derive(Deserialize)]
struct Offset {
    offset: u64,
}

async fn put_file(
    State(app): State<App>,
    path: Result<Path<(String, String, String)>, PathRejection>,
    offset: Result<Query<Offset>, QueryRejection>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let Ok(Path((id, version, name))) = path else {
        return error(StatusCode::NOT_FOUND, "unknown_upload");
    };
    let Ok(Query(Offset { offset })) = offset else {
        return error(StatusCode::BAD_REQUEST, "invalid_offset");
    };
    // Held until this request ends in any way, a dropped connection included.
    let _writing = match app.library.claim_upload_file(&id, &version, &name) {
        Ok(guard) => guard,
        Err(e) => return library_error(e),
    };
    let library = app.library.clone();
    let target = blocking(move || library.upload_target(&id, &version, &name, offset)).await;
    let (path, remaining) = match target {
        Ok(target) => target,
        Err(e) => return library_error(e),
    };
    if content_length(&headers).is_some_and(|len| len > remaining) {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "too_large");
    }
    let opened = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await;
    let mut file = match opened {
        Ok(file) => file,
        // Aborted or committed in between.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return error(StatusCode::NOT_FOUND, "unknown_upload");
        }
        Err(e) => return io_error(e),
    };
    let appended = append(&app.library, &mut file, body, remaining).await;
    // The bytes written so far stay, whatever ended the request: they are
    // what a resumed upload continues from.
    let flushed = file.flush().await;
    match (appended, flushed) {
        (Ok(written), Ok(())) => reply(StatusCode::OK, json!({"received": offset + written})),
        (Err(PutError::TooLarge), _) => error(StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
        (Err(PutError::Idle), _) => error(StatusCode::REQUEST_TIMEOUT, "timeout"),
        (Err(PutError::Body), _) => error(StatusCode::BAD_REQUEST, "incomplete_body"),
        (Err(PutError::Io(e)), _) | (Ok(_), Err(e)) => io_error(e),
    }
}

enum PutError {
    TooLarge,
    Idle,
    Body,
    Io(io::Error),
}

/// Appends the body to `file`, never more than `remaining` bytes; returns
/// how many bytes were written.
async fn append(
    library: &Library,
    file: &mut tokio::fs::File,
    mut body: Body,
    remaining: u64,
) -> Result<u64, PutError> {
    let mut written: u64 = 0;
    loop {
        let frame = match tokio::time::timeout(PUT_IDLE, body.frame()).await {
            Err(_) => return Err(PutError::Idle),
            Ok(None) => return Ok(written),
            Ok(Some(Err(_))) => return Err(PutError::Body),
            Ok(Some(Ok(frame))) => frame,
        };
        let Ok(data) = frame.into_data() else {
            continue;
        };
        if data.len() as u64 > remaining - written {
            return Err(PutError::TooLarge);
        }
        let allowed = library.allowed_write(data.len());
        file.write_all(&data[..allowed])
            .await
            .map_err(PutError::Io)?;
        written += allowed as u64;
        if allowed < data.len() {
            return Err(PutError::Io(io::ErrorKind::StorageFull.into()));
        }
    }
}

async fn commit(
    State(app): State<App>,
    path: Result<Path<(String, String)>, PathRejection>,
) -> Response {
    let Ok(Path((id, version))) = path else {
        return error(StatusCode::NOT_FOUND, "unknown_upload");
    };
    match blocking(move || app.library.commit(&id, &version, SystemTime::now())).await {
        Ok(()) => reply(StatusCode::OK, json!({"published": true})),
        Err(e) => library_error(e),
    }
}

async fn abort_upload(
    State(app): State<App>,
    path: Result<Path<(String, String)>, PathRejection>,
) -> Response {
    let Ok(Path((id, version))) = path else {
        return error(StatusCode::NOT_FOUND, "unknown_upload");
    };
    match blocking(move || app.library.abort_upload(&id, &version)).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => library_error(e),
    }
}

async fn remove_package(
    State(app): State<App>,
    path: Result<Path<String>, PathRejection>,
) -> Response {
    let Ok(Path(id)) = path else {
        return error(StatusCode::NOT_FOUND, "unknown_package");
    };
    match blocking(move || app.library.remove_package(&id, SystemTime::now())).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => library_error(e),
    }
}

async fn not_found() -> Response {
    error(StatusCode::NOT_FOUND, "not_found")
}

async fn method_not_allowed() -> Response {
    error(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed")
}

fn content_length(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

/// Runs a library call on the blocking threads.
async fn blocking<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, LibraryError> + Send + 'static,
) -> Result<T, LibraryError> {
    tokio::task::spawn_blocking(call)
        .await
        .map_err(|e| LibraryError::Io(io::Error::other(e)))?
}

fn library_error(e: LibraryError) -> Response {
    match e {
        LibraryError::InvalidManifest(reason) => reply(
            StatusCode::BAD_REQUEST,
            json!({"error": "invalid_manifest", "reason": reason}),
        ),
        LibraryError::AlreadyPublished { same_manifest } => reply(
            StatusCode::CONFLICT,
            json!({"error": "already_published", "same_manifest": same_manifest}),
        ),
        LibraryError::NoSpace {
            needed_bytes,
            free_bytes,
        } => reply(
            StatusCode::INSUFFICIENT_STORAGE,
            json!({"error": "no_space", "needed_bytes": needed_bytes, "free_bytes": free_bytes}),
        ),
        LibraryError::UnknownUpload => error(StatusCode::NOT_FOUND, "unknown_upload"),
        LibraryError::UnknownFile => error(StatusCode::NOT_FOUND, "unknown_file"),
        LibraryError::WrongOffset { received } => reply(
            StatusCode::CONFLICT,
            json!({"error": "wrong_offset", "received": received}),
        ),
        LibraryError::TooLarge => error(StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
        LibraryError::UploadBusy => error(StatusCode::CONFLICT, "upload_busy"),
        LibraryError::FilesRejected(files) => reply(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"error": "files_rejected", "files": files}),
        ),
        LibraryError::UnknownPackage => error(StatusCode::NOT_FOUND, "unknown_package"),
        LibraryError::Io(e) => io_error(e),
    }
}

/// A full disk is 507; anything else is logged and answered without details.
fn io_error(e: io::Error) -> Response {
    match e.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            error(StatusCode::INSUFFICIENT_STORAGE, "no_space")
        }
        _ => {
            eprintln!("zerogrid-server: {e}");
            error(StatusCode::INTERNAL_SERVER_ERROR, "internal")
        }
    }
}

fn error(status: StatusCode, code: &str) -> Response {
    reply(status, json!({"error": code}))
}

fn reply(status: StatusCode, body: Value) -> Response {
    (status, Json(body)).into_response()
}

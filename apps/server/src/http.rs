//! The HTTP interface: packages are read without a key, uploaded and removed
//! with it; accounts (see `http_accounts`) and synchronisation (see
//! `http_sync`) need a device token. One accept loop limits the connections;
//! every request is logged as one line.

use std::future::Future;
use std::io::{self, SeekFrom, Write};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant, SystemTime};

use axum::Json;
use axum::Router;
use axum::body::{Body, Bytes, HttpBody};
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use http_body_util::BodyExt;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, watch};
use tokio_util::io::ReaderStream;

use crate::accounts::{Accounts, AccountsError};
use crate::call_file::CallFile;
use crate::call_hub::{CallHub, Services};
use crate::config::Config;
use crate::db::Db;
use crate::files::Files;
use crate::items::Items;
use crate::library::{Library, LibraryError};
use crate::limiter::Limiter;
use crate::live::Live;
use crate::turn::Turn;
use crate::waiters::Waiters;
use crate::wake::Wakes;
use crate::wake::apns::Apns;
use crate::wake::store::WakeStore;
use crate::{http_accounts, http_calls, http_live, http_sync, http_wake};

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

/// How long the server waits for a client that stops sending or reading.
pub struct Timeouts {
    /// A request body (manifest, account requests) that brings no byte for
    /// this long is answered with `408`.
    pub body_idle: Duration,
    /// A connection whose response is not read for this long is closed.
    pub write_idle: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Timeouts {
            body_idle: Duration::from_secs(30),
            write_idle: Duration::from_secs(30),
        }
    }
}

/// Serves the library of `config`, and its accounts if `config.data` is
/// set, on `listener` until `shutdown` completes.
pub async fn serve(
    config: Config,
    listener: TcpListener,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let key = key_hash(&config.upload_key);
    // The key for Apple and the secret of the relay are loaded before the
    // first connection, so that a broken `[apple]` or `[calls]` stops the
    // start.
    let (library, stores, apns, turn) = tokio::task::spawn_blocking(move || {
        let apns = crate::wake::open(&config)?;
        let turn = open_turn(&config)?;
        Ok::<_, io::Error>((open_library(&config)?, open_data(&config)?, apns, turn))
    })
    .await
    .map_err(io::Error::other)??;
    let app = App::new(Arc::new(library), stores, apns, turn, key, Log::Stdout);
    run(app, Timeouts::default(), listener, shutdown).await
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

/// Access to the relay if `[calls]` is set.
pub(crate) fn open_turn(config: &Config) -> io::Result<Option<Turn>> {
    config.calls.as_ref().map(Turn::load).transpose()
}

/// Accounts, items, files and wake-ups in `config.data`, on one database.
#[derive(Clone)]
pub(crate) struct Stores {
    pub(crate) accounts: Arc<Accounts>,
    pub(crate) items: Arc<Items>,
    pub(crate) files: Arc<Files>,
    pub(crate) wakes: Arc<WakeStore>,
    pub(crate) calls: Arc<CallFile>,
}

/// The stores in `config.data`, if that is set.
pub(crate) fn open_data(config: &Config) -> io::Result<Option<Stores>> {
    let Some(data) = &config.data else {
        return Ok(None);
    };
    let db = Db::open(data).map_err(|e| match AccountsError::from(e) {
        AccountsError::Io(e) => e,
        other => io::Error::other(other),
    })?;
    Ok(Some(Stores {
        accounts: Arc::new(Accounts::new(db.clone())),
        items: Arc::new(Items::new(db.clone())),
        wakes: Arc::new(WakeStore::new(db.clone())),
        files: Arc::new(Files::new(db, data)),
        calls: Arc::new(CallFile::new(data)),
    }))
}

/// Only the hash of the key is kept, so no server state holds the key itself.
pub(crate) fn key_hash(key: &str) -> [u8; 32] {
    Sha256::digest(key.as_bytes()).into()
}

/// Where the request lines go.
#[derive(Clone)]
pub(crate) enum Log {
    Stdout,
    /// For problems, such as those of waking and calls.
    Stderr,
    /// Kept for tests to look at.
    Memory(Arc<Mutex<Vec<String>>>),
}

impl Log {
    pub(crate) fn write(&self, line: String) {
        match self {
            // A closed stdout must not stop the server.
            Log::Stdout => drop(writeln!(io::stdout().lock(), "{line}")),
            Log::Stderr => drop(writeln!(io::stderr().lock(), "{line}")),
            Log::Memory(lines) => lines
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line),
        }
    }

    /// Where problems go: stderr beside stdout, the same memory in tests.
    fn problems(&self) -> Log {
        match self {
            Log::Stdout | Log::Stderr => Log::Stderr,
            Log::Memory(lines) => Log::Memory(lines.clone()),
        }
    }
}

#[derive(Clone)]
pub(crate) struct App {
    pub(crate) library: Arc<Library>,
    /// `None` without `data`: every account route is `404 accounts_off`.
    pub(crate) accounts: Option<Arc<Accounts>>,
    /// Set together with `accounts`.
    pub(crate) items: Option<Arc<Items>>,
    pub(crate) files: Option<Arc<Files>>,
    pub(crate) limiter: Arc<Limiter>,
    /// Requests for changes that wait for something new.
    pub(crate) waiters: Waiters,
    /// The live positions, in memory only.
    pub(crate) live: Arc<Live>,
    /// Registrations and wake-ups, set together with `accounts`.
    pub(crate) wake_store: Option<Arc<WakeStore>>,
    /// Waking phones through Apple: with `[apple]` and `data` only.
    pub(crate) wakes: Option<Arc<Wakes>>,
    /// Voice calls: with `[calls]` and `data` only.
    pub(crate) calls: Option<Arc<CallHub>>,
    key_hash: [u8; 32],
    log: Log,
    pub(crate) body_idle: Duration,
}

impl App {
    pub(crate) fn new(
        library: Arc<Library>,
        stores: Option<Stores>,
        apns: Option<Apns>,
        turn: Option<Turn>,
        key_hash: [u8; 32],
        log: Log,
    ) -> App {
        let wake_store = stores.as_ref().map(|s| s.wakes.clone());
        let wakes = match (apns, &wake_store) {
            (Some(apns), Some(store)) => {
                Some(Arc::new(Wakes::new(apns, store.clone(), log.problems())))
            }
            _ => None,
        };
        let waiters = Waiters::default();
        let calls = match (turn, &stores) {
            (Some(turn), Some(stores)) => {
                let services = Services {
                    accounts: stores.accounts.clone(),
                    items: stores.items.clone(),
                    waiters: waiters.clone(),
                    wakes: wakes.clone(),
                    file: stores.calls.clone(),
                    log: log.problems(),
                };
                Some(Arc::new(CallHub::new(turn, services)))
            }
            _ => None,
        };
        App {
            library,
            accounts: stores.as_ref().map(|s| s.accounts.clone()),
            items: stores.as_ref().map(|s| s.items.clone()),
            files: stores.map(|s| s.files),
            limiter: Arc::new(Limiter::new()),
            waiters,
            live: Arc::new(Live::default()),
            wake_store,
            wakes,
            calls,
            key_hash,
            log,
            body_idle: Timeouts::default().body_idle,
        }
    }
}

/// The address a request came from, as a request extension.
#[derive(Clone, Copy)]
pub(crate) struct Peer(pub(crate) SocketAddr);

pub(crate) async fn run(
    mut app: App,
    timeouts: Timeouts,
    listener: TcpListener,
    shutdown: impl Future<Output = ()>,
) -> io::Result<()> {
    app.body_idle = timeouts.body_idle;
    let library = app.library.clone();
    let files = app.files.clone();
    let waiters = app.waiters.clone();
    let live = app.live.clone();
    let wake_store = app.wake_store.clone();
    let wakes = app.wakes.clone();
    if let Some(wakes) = &wakes {
        wakes.start();
    }
    let calls = app.calls.clone();
    let call_lines = calls.as_ref().and_then(CallHub::start);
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
                let files = files.clone();
                let waiters = waiters.clone();
                let live = live.clone();
                let wake_store = wake_store.clone();
                tokio::task::spawn_blocking(move || {
                    live.prune(Instant::now());
                    if let Some(store) = wake_store
                        && let Err(e) = store.cleanup(http_accounts::now_ms())
                    {
                        eprintln!("zerogrid-server: cleanup of wake-ups failed: {e}");
                    }
                    if let Err(e) = library.cleanup(SystemTime::now()) {
                        eprintln!("zerogrid-server: cleanup failed: {e}");
                    }
                    let Some(files) = files else { return };
                    // Before the cleanup: a file that was delivered need not be kept.
                    match files.deliver_all(http_accounts::now_ms()) {
                        Ok(touched) => waiters.wake(touched),
                        Err(e) => eprintln!("zerogrid-server: delivery failed: {e}"),
                    }
                    if let Err(e) = files.cleanup(http_accounts::now_ms()) {
                        eprintln!("zerogrid-server: cleanup of files failed: {e}");
                    }
                });
            }
            (permit, accepted) = next => {
                let Ok(permit) = permit else { break };
                let (stream, peer) = match accepted {
                    Ok(accepted) => accepted,
                    Err(e) => {
                        // Out of file handles, for example: wait a moment.
                        eprintln!("zerogrid-server: accept failed: {e}");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    }
                };
                let service = service.clone();
                let service = hyper::service::service_fn(move |mut request| {
                    request.extensions_mut().insert(Peer(peer));
                    hyper::service::Service::call(&service, request)
                });
                let stream = WriteTimeout::new(stream, timeouts.write_idle);
                // A connection that becomes a WebSocket ends here, and so
                // gives its permit back; `call_hub` has a limit of its own.
                let conn = http
                    .serve_connection(TokioIo::new(stream), service)
                    .with_upgrades();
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
    // Waiting requests answer now instead of holding up the stop, wake-ups
    // that wait for their next try are given up, and calls wait for the next
    // server.
    waiters.close();
    if let Some(wakes) = &wakes {
        wakes.close();
    }
    if let Some(calls) = &calls {
        calls.close();
    }
    let _ = stop.send(true);
    let all = u32::try_from(MAX_CONNECTIONS).unwrap_or(u32::MAX);
    let requests = permits.acquire_many(all);
    let sockets = async {
        if let Some(calls) = &calls {
            calls.closed().await;
        }
    };
    // The lines of calls that ended just before.
    let lines = async {
        if let Some(lines) = call_lines {
            let _ = lines.await;
        }
    };
    let done = async { tokio::join!(requests, sockets, lines) };
    let _ = tokio::time::timeout(SHUTDOWN_GRACE, done).await;
    Ok(())
}

/// Three groups, each with its own check: open, upload key, device token.
fn router(app: App) -> Router {
    let open = Router::new()
        .route("/catalog.json", get(catalog))
        .route("/packages/{id}/{version}/{file}", get(package_file))
        .route("/api/v1/status", get(status))
        .merge(http_accounts::open_routes())
        .merge(http_wake::open_routes());
    let keyed = Router::new()
        .route("/api/v1/uploads", post(begin_upload))
        .route("/api/v1/uploads/{id}/{version}", delete(abort_upload))
        .route("/api/v1/uploads/{id}/{version}/commit", post(commit))
        .route("/api/v1/uploads/{id}/{version}/{file}", put(put_file))
        .route("/api/v1/packages/{id}", delete(remove_package))
        .route_layer(middleware::from_fn_with_state(app.clone(), require_key));
    let device = http_accounts::device_routes()
        .merge(http_sync::routes())
        .merge(http_live::routes())
        .merge(http_wake::device_routes())
        .merge(http_calls::routes())
        .route_layer(middleware::from_fn_with_state(
            app.clone(),
            http_accounts::require_device,
        ));
    open.merge(keyed)
        .merge(device)
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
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

/// Lets a request through only with the upload key.
async fn require_key(State(app): State<App>, request: Request, next: Next) -> Response {
    if !authorized(request.headers(), &app.key_hash) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    next.run(request).await
}

/// An unknown path under `/api/v1` is `401` without the upload key, as it
/// was before there were accounts, so clients learn nothing about routes.
fn unknown_api_path(app: &App, request: &Request) -> bool {
    let path = request.uri().path();
    (path == "/api/v1" || path.starts_with("/api/v1/"))
        && path != "/api/v1/status"
        && !authorized(request.headers(), &app.key_hash)
}

/// The token of `Authorization: Bearer <token>`.
pub(crate) fn bearer(headers: &HeaderMap) -> Option<&[u8]> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.as_bytes().strip_prefix(b"Bearer "))
}

/// Compares hashes, which takes the same time wherever the keys differ.
fn authorized(headers: &HeaderMap, key_hash: &[u8; 32]) -> bool {
    let Some(token) = bearer(headers) else {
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
            json!({
                "api": 1,
                "server": env!("CARGO_PKG_VERSION"),
                "free_bytes": free_bytes,
                "accounts": app.accounts.is_some(),
                "sync": app.files.is_some(),
                "messages": app.files.is_some(),
                "attachments": app.files.is_some(),
                "live": app.files.is_some(),
                "wake": app.wakes.is_some(),
                "wake_topic": app.wakes.as_ref().map(|wakes| wakes.topic()),
                "calls": app.calls.is_some(),
            }),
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
    let file = match tokio::fs::File::open(&path).await {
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
    let content_type = if is_manifest {
        "application/json"
    } else {
        "application/octet-stream"
    };
    send_file(file, len, &headers, content_type).await
}

/// Streams `len` bytes of `file`, from `n` with `Range: bytes=<n>-`.
pub(crate) async fn send_file(
    mut file: tokio::fs::File,
    len: u64,
    headers: &HeaderMap,
    content_type: &'static str,
) -> Response {
    let start = range_start(headers);
    let response = Response::builder()
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_TYPE, content_type);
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
    let manifest = match read_body(body, MAX_MANIFEST_LEN, app.body_idle).await {
        Ok(manifest) => manifest,
        Err(BodyError::TooLarge) => return error(StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
        Err(BodyError::Idle) => return error(StatusCode::REQUEST_TIMEOUT, "timeout"),
        Err(BodyError::Broken) => return error(StatusCode::BAD_REQUEST, "incomplete_body"),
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
pub(crate) struct Offset {
    pub(crate) offset: u64,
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

pub(crate) enum PutError {
    TooLarge,
    Idle,
    Body,
    Io(io::Error),
}

/// Appends the body to `file`, never more than `remaining` bytes; returns
/// how many bytes were written.
pub(crate) async fn append(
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

pub(crate) enum BodyError {
    TooLarge,
    /// No byte for the idle time.
    Idle,
    Broken,
}

/// The whole body, at most `limit` bytes; each piece must come within `idle`.
pub(crate) async fn read_body(
    mut body: Body,
    limit: usize,
    idle: Duration,
) -> Result<Bytes, BodyError> {
    let mut bytes = Vec::new();
    loop {
        let frame = match tokio::time::timeout(idle, body.frame()).await {
            Err(_) => return Err(BodyError::Idle),
            Ok(None) => return Ok(bytes.into()),
            Ok(Some(Err(_))) => return Err(BodyError::Broken),
            Ok(Some(Ok(frame))) => frame,
        };
        let Ok(data) = frame.into_data() else {
            continue;
        };
        if data.len() > limit - bytes.len() {
            return Err(BodyError::TooLarge);
        }
        bytes.extend_from_slice(&data);
    }
}

async fn not_found(State(app): State<App>, request: Request) -> Response {
    if unknown_api_path(&app, &request) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    error(StatusCode::NOT_FOUND, "not_found")
}

async fn method_not_allowed(State(app): State<App>, request: Request) -> Response {
    if unknown_api_path(&app, &request) {
        return error(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    error(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed")
}

pub(crate) fn content_length(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

/// Runs a library or account call on the blocking threads.
pub(crate) async fn blocking<T: Send + 'static, E: From<io::Error> + Send + 'static>(
    call: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> Result<T, E> {
    tokio::task::spawn_blocking(call)
        .await
        .map_err(|e| E::from(io::Error::other(e)))?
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
pub(crate) fn io_error(e: io::Error) -> Response {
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

pub(crate) fn error(status: StatusCode, code: &str) -> Response {
    reply(status, json!({"error": code}))
}

pub(crate) fn reply(status: StatusCode, body: Value) -> Response {
    (status, Json(body)).into_response()
}

/// A stream whose writes fail once they make no progress for `limit`, so a
/// client that stops reading a response loses its connection.
struct WriteTimeout<S> {
    inner: S,
    limit: Duration,
    stalled: Pin<Box<tokio::time::Sleep>>,
    armed: bool,
}

impl<S> WriteTimeout<S> {
    fn new(inner: S, limit: Duration) -> Self {
        WriteTimeout {
            inner,
            limit,
            stalled: Box::pin(tokio::time::sleep(limit)),
            armed: false,
        }
    }

    /// Passes `poll` on; a write pending for `limit` becomes `TimedOut`.
    fn watch<T>(&mut self, cx: &mut Context<'_>, poll: Poll<io::Result<T>>) -> Poll<io::Result<T>> {
        if poll.is_ready() {
            self.armed = false;
            return poll;
        }
        if !self.armed {
            let deadline = tokio::time::Instant::now() + self.limit;
            self.stalled.as_mut().reset(deadline);
            self.armed = true;
        }
        match self.stalled.as_mut().poll(cx) {
            Poll::Ready(()) => Poll::Ready(Err(io::ErrorKind::TimedOut.into())),
            Poll::Pending => Poll::Pending,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for WriteTimeout<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for WriteTimeout<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let poll = Pin::new(&mut this.inner).poll_write(cx, buf);
        this.watch(cx, poll)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let poll = Pin::new(&mut this.inner).poll_write_vectored(cx, bufs);
        this.watch(cx, poll)
    }

    fn is_write_vectored(&self) -> bool {
        self.inner.is_write_vectored()
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let poll = Pin::new(&mut this.inner).poll_flush(cx);
        this.watch(cx, poll)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let poll = Pin::new(&mut this.inner).poll_shutdown(cx);
        this.watch(cx, poll)
    }
}

//! Publishing installed regions to a ZeroGrid server (`apps/server`): its
//! address and key, what it has, uploads and removal.
//!
//! The key lives in the settings and in the headers of requests, nowhere
//! else: no returned value, error or log line holds it.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use core_maps::{Catalog, MapsError, RegionFile, RegionManifest, RegionStore, is_plain_name};
use serde::Serialize;
use serde_json::Value;
use ureq::{Agent, SendBody, http};

use crate::AppError;
use crate::app::{App, now_ms};
use crate::regions::PROGRESS_INTERVAL;

/// Settings key holding the address of the server.
const SERVER_SETTING: &str = "publish.server";
/// Settings key holding the upload key of the server.
const KEY_SETTING: &str = "publish.key";
const MANIFEST: &str = "manifest.json";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// For an answer to come, once the request is sent; also between the parts
/// of an answer.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(60);
/// The same for requests without a body, which the server answers at once.
const QUICK_ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
/// For the answer to `commit`: the server checks every file first.
const COMMIT_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const MAX_ANSWER: u64 = 4 << 20;
/// Pauses before the uploads that follow a broken one. More breaks in a row,
/// without the server getting any further, end the upload.
const RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];
/// Pause when another request still writes a file of the upload.
const BUSY_PAUSE: Duration = Duration::from_secs(2);
/// After this long busy, give up: the server ends an idle `PUT` after 60 s.
const BUSY_LIMIT: Duration = Duration::from_secs(64);
/// How soon a pause or a waiting `commit` notices `cancel`.
const POLL: Duration = Duration::from_millis(50);

/// Where Base publishes to. The key itself never leaves the core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishTarget {
    /// Normalised (`http://host:port/`); empty if none is set.
    pub address: String,
    pub key_set: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishState {
    NotPublished,
    /// The server lists the installed version.
    Current,
    ServerOlder,
    ServerNewer,
}

/// An installed region and what the server has of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishedRegion {
    pub id: String,
    pub state: PublishState,
    /// The version the server lists, if any.
    pub server_version: Option<String>,
}

/// A region the server lists that is not installed here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServerOnlyRegion {
    pub id: String,
    pub name: String,
    pub version: String,
    pub size: u64,
}

/// Why nothing (or not everything) can be done with the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerProblem {
    /// No connection, or no answer.
    Unreachable,
    /// Something answers, but not as a ZeroGrid server.
    NotAServer,
    /// The server does not take the key (or none is set).
    WrongKey,
}

/// Everything the "Server" part of the region list needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishOverview {
    /// Empty if no server is set; then everything else is empty too.
    pub address: String,
    pub key_set: bool,
    pub problem: Option<ServerProblem>,
    /// Free space the server reports.
    pub free_bytes: Option<u64>,
    /// All installed regions, if the catalog of the server could be read.
    pub regions: Vec<PublishedRegion>,
    pub server_only: Vec<ServerOnlyRegion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishPhase {
    Uploading,
    /// The server checks the files.
    Verifying,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishProgress {
    pub region: String,
    pub phase: PublishPhase,
    /// Bytes the server has (or is being sent).
    pub done: u64,
    pub total: u64,
}

impl From<ServerProblem> for AppError {
    fn from(problem: ServerProblem) -> Self {
        match problem {
            ServerProblem::Unreachable => AppError::PublishUnreachable,
            ServerProblem::NotAServer => AppError::PublishNotAServer,
            ServerProblem::WrongKey => AppError::PublishWrongKey,
        }
    }
}

impl App {
    pub fn publish_target(&self) -> Result<PublishTarget, AppError> {
        let (address, key) = self.publish_settings()?;
        Ok(PublishTarget {
            address,
            key_set: !key.is_empty(),
        })
    }

    /// Stores both; an empty key keeps the stored one. Returns the normalised address.
    pub fn set_publish_target(&self, address: &str, key: &str) -> Result<PublishTarget, AppError> {
        let address = normalise_address(address);
        let key = key.trim();
        {
            let now = now_ms();
            let storage = &mut self.shared.inner().storage;
            storage.set_setting(SERVER_SETTING, &address, now)?;
            if !key.is_empty() {
                storage.set_setting(KEY_SETTING, key, now)?;
            }
        }
        self.publish_target()
    }

    /// What the server has of the installed regions. Asks the server, which
    /// takes at most about 5 s when it cannot be reached; never fails
    /// because of the server: that is told in `problem`.
    pub fn publish_overview(&self) -> Result<PublishOverview, AppError> {
        let (address, key) = self.publish_settings()?;
        let mut overview = PublishOverview {
            address: address.clone(),
            key_set: !key.is_empty(),
            problem: None,
            free_bytes: None,
            regions: Vec::new(),
            server_only: Vec::new(),
        };
        if address.is_empty() {
            return Ok(overview);
        }
        let server = Server::new(address, key);
        match server.status() {
            Ok(free_bytes) => overview.free_bytes = free_bytes,
            Err(problem) => {
                overview.problem = Some(problem);
                return Ok(overview);
            }
        }
        overview.problem = server.check_key().err();
        // The catalog needs no key: the states are told with a wrong one too.
        let catalog = match server.catalog() {
            Ok(catalog) => catalog,
            Err(problem) => {
                overview.problem = Some(problem);
                return Ok(overview);
            }
        };
        let installed = self.shared.maps.store().installed();
        overview.regions = installed
            .iter()
            .map(|region| {
                let local = &region.manifest;
                let entry = catalog.regions.iter().find(|entry| entry.id == local.id);
                // Versions are build times, compared as text like everywhere.
                let state = match entry {
                    None => PublishState::NotPublished,
                    Some(entry) if entry.version == local.version => PublishState::Current,
                    Some(entry) if entry.version < local.version => PublishState::ServerOlder,
                    Some(_) => PublishState::ServerNewer,
                };
                PublishedRegion {
                    id: local.id.clone(),
                    state,
                    server_version: entry.map(|entry| entry.version.clone()),
                }
            })
            .collect();
        overview.server_only = catalog
            .regions
            .into_iter()
            .filter(|entry| !installed.iter().any(|r| r.manifest.id == entry.id))
            .map(|entry| ServerOnlyRegion {
                id: entry.id,
                name: entry.name,
                version: entry.version,
                size: entry.size,
            })
            .collect();
        Ok(overview)
    }

    /// Uploads installed region `id` and publishes it. Blocks until done;
    /// `progress` is called at most every 150 ms. Setting `cancel` stops with
    /// `publish_cancelled`; what the server has so far stays there, and the
    /// next call continues from it. While this runs, the region cannot be
    /// installed, deleted, shown or hidden.
    pub fn publish_region(
        &self,
        id: &str,
        replace_newer: bool,
        progress: &mut dyn FnMut(PublishProgress),
        cancel: &AtomicBool,
    ) -> Result<(), AppError> {
        let server = self.publish_server()?;
        let store = self.shared.maps.store();
        let _lock = store.lock_region(id)?;
        let region = Local::read(store, id)?;
        let manifest = &region.manifest;
        if manifest.files.is_empty() || manifest.size == 0 {
            return Err(AppError::PublishEmptyRegion);
        }
        let catalog = server.catalog()?;
        let newer = catalog
            .regions
            .iter()
            .any(|entry| entry.id == id && entry.version > manifest.version);
        if newer && !replace_newer {
            return Err(AppError::PublishServerNewer);
        }
        Upload {
            server: &server,
            report: Reporter {
                region: id.to_string(),
                total: manifest.files.iter().map(|file| file.size).sum(),
                last: None,
                sink: progress,
            },
            region: &region,
            cancel,
            failures: 0,
            best: 0,
            busy_since: None,
            rejected: false,
        }
        .run()
    }

    /// Takes region `id` out of the catalog of the server; the region in
    /// Base stays as it is. A region the server does not list is no error.
    pub fn unpublish_region(&self, id: &str) -> Result<(), AppError> {
        let server = self.publish_server()?;
        if !is_plain_name(id) {
            return Err(MapsError::UnknownRegion(id.to_string()).into());
        }
        let answer = server
            .send("DELETE", &format!("api/v1/packages/{id}"), Payload::None)
            .map_err(|NoAnswer| AppError::PublishUnreachable)?;
        match (answer.status, answer.code()) {
            (204, _) | (404, Some("unknown_package")) => Ok(()),
            (401, _) => Err(AppError::PublishWrongKey),
            (500..=599, _) => Err(AppError::PublishUnreachable),
            _ => Err(AppError::PublishNotAServer),
        }
    }

    /// Address and key; both empty if not set.
    fn publish_settings(&self) -> Result<(String, String), AppError> {
        let inner = self.shared.inner();
        let address = inner.storage.setting(SERVER_SETTING)?.unwrap_or_default();
        let key = inner.storage.setting(KEY_SETTING)?.unwrap_or_default();
        Ok((address, key))
    }

    fn publish_server(&self) -> Result<Server, AppError> {
        let (address, key) = self.publish_settings()?;
        if address.is_empty() {
            return Err(AppError::PublishNoServer);
        }
        Ok(Server::new(address, key))
    }
}

/// `host:port` becomes `http://host:port/`; no white space, exactly one `/`
/// at the end. Blank means no server.
fn normalise_address(address: &str) -> String {
    let address: String = address.chars().filter(|c| !c.is_whitespace()).collect();
    let address = address.trim_end_matches('/');
    if address.is_empty() {
        return String::new();
    }
    if address.contains("://") {
        format!("{address}/")
    } else {
        format!("http://{address}/")
    }
}

// --- the server -----------------------------------------------------------------

/// The server to publish to. Holds the key: deliberately neither `Debug` nor
/// anything else that could show it.
struct Server {
    /// Ends with `/`.
    address: String,
    key: String,
    /// For uploads.
    agent: Agent,
    /// For requests without a body.
    quick: Agent,
}

/// What the server answered.
struct Answer {
    status: u16,
    bytes: Vec<u8>,
    /// `Null` unless the answer is JSON.
    json: Value,
}

impl Answer {
    /// The `error` of an error answer.
    fn code(&self) -> Option<&str> {
        self.json.get("error")?.as_str()
    }

    fn number(&self, field: &str) -> Option<u64> {
        self.json.get(field)?.as_u64()
    }
}

/// No connection, or it broke off before the whole answer came.
struct NoAnswer;

/// The body of a request.
enum Payload<'a> {
    None,
    Bytes(&'a [u8]),
    /// A reader and how many bytes it gives.
    Reader(&'a mut dyn Read, u64),
}

fn agent(answer_timeout: Duration) -> Agent {
    Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        // Not even one from the environment: the server is in the private network.
        .proxy(None)
        .timeout_resolve(Some(CONNECT_TIMEOUT))
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(answer_timeout))
        .timeout_recv_body(Some(answer_timeout.min(ANSWER_TIMEOUT)))
        .max_idle_connections(0)
        .build()
        .into()
}

/// Sends `request` and reads the answer. Why it failed is of no use to the
/// user and is dropped.
fn exchange(
    agent: &Agent,
    request: http::Request<impl ureq::AsSendBody>,
) -> Result<Answer, NoAnswer> {
    let mut response = agent.run(request).map_err(|_| NoAnswer)?;
    let status = response.status().as_u16();
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER)
        .read_to_vec()
        .map_err(|_| NoAnswer)?;
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Ok(Answer {
        status,
        bytes,
        json,
    })
}

impl Server {
    fn new(address: String, key: String) -> Server {
        Server {
            address,
            key,
            agent: agent(ANSWER_TIMEOUT),
            quick: agent(QUICK_ANSWER_TIMEOUT),
        }
    }

    /// A request to `path` (relative to the address), with the key.
    fn request(&self, method: &str, path: &str) -> http::request::Builder {
        let request = http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.address));
        // A key that cannot be a header is sent as none: the server says 401.
        match http::HeaderValue::from_str(&format!("Bearer {}", self.key)) {
            Ok(mut value) if !self.key.is_empty() => {
                value.set_sensitive(true);
                request.header(http::header::AUTHORIZATION, value)
            }
            _ => request,
        }
    }

    fn send(&self, method: &str, path: &str, payload: Payload<'_>) -> Result<Answer, NoAnswer> {
        let request = self.request(method, path);
        let request = match payload {
            Payload::None => request.body(()),
            Payload::Bytes(mut bytes) => {
                let request = request
                    .header(http::header::CONTENT_LENGTH, bytes.len())
                    .body(SendBody::from_reader(&mut bytes));
                return exchange(&self.agent, request.map_err(|_| NoAnswer)?);
            }
            Payload::Reader(reader, len) => {
                // The server answers `upload_busy`, `wrong_offset` and the
                // like before it reads the body. Sent anyway, a large body
                // would make that answer a broken connection.
                let request = request
                    .header(http::header::EXPECT, "100-continue")
                    .header(http::header::CONTENT_LENGTH, len)
                    .body(SendBody::from_reader(reader));
                return exchange(&self.agent, request.map_err(|_| NoAnswer)?);
            }
        };
        exchange(&self.quick, request.map_err(|_| NoAnswer)?)
    }

    /// Like [`Server::send`] without a body, waiting up to `timeout` for the
    /// answer, but only until `cancel` is set. Then the request is left to
    /// finish on its own.
    fn send_waiting(
        &self,
        method: &str,
        path: &str,
        timeout: Duration,
        cancel: &AtomicBool,
    ) -> Result<Result<Answer, NoAnswer>, AppError> {
        let Ok(request) = self.request(method, path).body(()) else {
            return Ok(Err(NoAnswer));
        };
        let agent = agent(timeout);
        let (answer, answered) = mpsc::channel();
        std::thread::Builder::new()
            .name("publish".to_owned())
            .spawn(move || {
                // Nobody listens if publishing was cancelled.
                let _ = answer.send(exchange(&agent, request));
            })
            .map_err(|_| AppError::PublishUnreachable)?;
        loop {
            match answered.recv_timeout(POLL) {
                Ok(answer) => return Ok(answer),
                Err(RecvTimeoutError::Disconnected) => return Ok(Err(NoAnswer)),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if cancel.load(Ordering::SeqCst) {
                return Err(AppError::PublishCancelled);
            }
        }
    }

    /// The free bytes the server reports, if it is a ZeroGrid server.
    fn status(&self) -> Result<Option<u64>, ServerProblem> {
        let answer = self
            .send("GET", "api/v1/status", Payload::None)
            .map_err(|NoAnswer| ServerProblem::Unreachable)?;
        if answer.status != 200 || answer.number("api") != Some(1) {
            return Err(ServerProblem::NotAServer);
        }
        Ok(answer.number("free_bytes"))
    }

    /// Asks to delete an upload that cannot exist: with the right key that
    /// is a 404, with a wrong one a 401.
    fn check_key(&self) -> Result<(), ServerProblem> {
        let answer = self
            .send("DELETE", "api/v1/uploads/-/-", Payload::None)
            .map_err(|NoAnswer| ServerProblem::Unreachable)?;
        match answer.status {
            404 => Ok(()),
            401 => Err(ServerProblem::WrongKey),
            _ => Err(ServerProblem::NotAServer),
        }
    }

    fn catalog(&self) -> Result<Catalog, ServerProblem> {
        let answer = self
            .send("GET", "catalog.json", Payload::None)
            .map_err(|NoAnswer| ServerProblem::Unreachable)?;
        let text = std::str::from_utf8(&answer.bytes).map_err(|_| ServerProblem::NotAServer)?;
        if answer.status != 200 {
            return Err(ServerProblem::NotAServer);
        }
        Catalog::parse(text, "catalog.json").map_err(|_| ServerProblem::NotAServer)
    }
}

// --- the upload -----------------------------------------------------------------

/// The installed region as it is on the disk.
struct Local {
    dir: PathBuf,
    /// Sent byte for byte: the server keeps it as it is.
    manifest_json: Vec<u8>,
    manifest: RegionManifest,
}

impl Local {
    fn read(store: &RegionStore, id: &str) -> Result<Local, AppError> {
        let not_installed = || AppError::from(MapsError::NotInstalled(id.to_string()));
        let installed = store
            .installed()
            .into_iter()
            .find(|region| region.manifest.id == id)
            .ok_or_else(not_installed)?;
        let (path, _) = store.package_file(id, MANIFEST).ok_or_else(not_installed)?;
        let changed = || AppError::PublishRegionChanged(MANIFEST.to_string());
        let manifest_json = std::fs::read(&path).map_err(|_| changed())?;
        let text = std::str::from_utf8(&manifest_json).map_err(|_| changed())?;
        let manifest = RegionManifest::parse(text, MANIFEST).map_err(|_| changed())?;
        if manifest != installed.manifest {
            return Err(changed());
        }
        let dir = path.parent().map(Path::to_path_buf).ok_or_else(changed)?;
        Ok(Local {
            dir,
            manifest_json,
            manifest,
        })
    }
}

/// Passes progress on, at most every [`PROGRESS_INTERVAL`].
struct Reporter<'a> {
    region: String,
    total: u64,
    last: Option<Instant>,
    sink: &'a mut dyn FnMut(PublishProgress),
}

impl Reporter<'_> {
    fn report(&mut self, phase: PublishPhase, done: u64) {
        if self.last.is_some_and(|at| at.elapsed() < PROGRESS_INTERVAL) {
            return;
        }
        self.last = Some(Instant::now());
        (self.sink)(PublishProgress {
            region: self.region.clone(),
            phase,
            done: done.min(self.total),
            total: self.total,
        });
    }
}

/// The body of a `PUT`: a file from where the server stands. Stops the
/// request once `cancel` is set and counts what is sent.
struct Sending<'a, 'b> {
    file: io::Take<File>,
    cancel: &'a AtomicBool,
    done: &'a mut u64,
    report: &'a mut Reporter<'b>,
}

impl Read for Sending<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(io::Error::other("cancelled"));
        }
        let n = self.file.read(buf)?;
        *self.done += n as u64;
        self.report.report(PublishPhase::Uploading, *self.done);
        Ok(n)
    }
}

/// Why an attempt ended without publishing; the next attempt begins with a
/// new `POST uploads`, which tells where the server stands.
enum Again {
    /// No answer, or one that a new attempt may get past. `no_space` if
    /// the server said its disk is full.
    Broken { no_space: bool },
    /// Another request still writes a file of the upload.
    Busy,
    /// The server checked these files and deleted them.
    Rejected(Vec<String>),
}

const BROKEN: Again = Again::Broken { no_space: false };

enum Begun {
    /// Bytes the server has of each file.
    Files(HashMap<String, u64>),
    /// The server lists this version (again).
    Published,
    Again(Again),
}

enum Put {
    Done,
    /// The server has this many bytes of the file.
    WrongOffset(u64),
    Again(Again),
}

struct Upload<'a, 'b> {
    server: &'a Server,
    region: &'a Local,
    report: Reporter<'b>,
    cancel: &'a AtomicBool,
    /// Broken attempts since the server last got further.
    failures: usize,
    /// The most bytes the server has had so far.
    best: u64,
    busy_since: Option<Instant>,
    /// The server rejected files before.
    rejected: bool,
}

impl Upload<'_, '_> {
    fn run(mut self) -> Result<(), AppError> {
        loop {
            self.check_cancel()?;
            let Some(again) = self.attempt()? else {
                return Ok(());
            };
            match again {
                Again::Busy => {
                    let since = *self.busy_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= BUSY_LIMIT {
                        return Err(AppError::PublishUnreachable);
                    }
                    self.pause(BUSY_PAUSE)?;
                }
                // Sent once more; the server still says no.
                Again::Rejected(files) if self.rejected => {
                    return Err(AppError::PublishRejected(files));
                }
                Again::Rejected(_) => self.rejected = true,
                Again::Broken { no_space } => {
                    let Some(delay) = RETRY_DELAYS.get(self.failures) else {
                        return Err(if no_space {
                            self.no_space()
                        } else {
                            AppError::PublishUnreachable
                        });
                    };
                    self.failures += 1;
                    self.pause(*delay)?;
                }
            }
        }
    }

    /// Begins or resumes the upload, sends what the server is missing and
    /// commits. `None` once the server lists the version.
    fn attempt(&mut self) -> Result<Option<Again>, AppError> {
        let received = match self.begin()? {
            Begun::Files(received) => received,
            Begun::Published => return Ok(None),
            Begun::Again(again) => return Ok(Some(again)),
        };
        let files = &self.region.manifest.files;
        let has = |file: &RegionFile| received.get(&file.name).map_or(0, |&n| n.min(file.size));
        let mut done: u64 = files.iter().map(has).sum();
        if done > self.best {
            self.best = done;
            self.failures = 0;
            self.busy_since = None;
        }
        self.report.report(PublishPhase::Uploading, done);
        for file in files {
            let mut offset = has(file);
            // Bytes of the other files the server has.
            let others = done - offset;
            self.check_len(file)?;
            if offset == file.size {
                continue;
            }
            let mut corrected = false;
            loop {
                match self.put(file, offset, &mut done)? {
                    Put::Done => break,
                    Put::WrongOffset(received) if !corrected && received <= file.size => {
                        corrected = true;
                        offset = received;
                        done = others + received;
                    }
                    Put::WrongOffset(_) => return Ok(Some(BROKEN)),
                    Put::Again(again) => return Ok(Some(again)),
                }
            }
            done = others + file.size;
        }
        self.commit()
    }

    fn begin(&mut self) -> Result<Begun, AppError> {
        let manifest = Payload::Bytes(&self.region.manifest_json);
        let Ok(answer) = self.server.send("POST", "api/v1/uploads", manifest) else {
            return Ok(Begun::Again(BROKEN));
        };
        match (answer.status, answer.code()) {
            (200, _) => {
                let files = answer
                    .json
                    .get("files")
                    .and_then(Value::as_array)
                    .ok_or(AppError::PublishNotAServer)?;
                let mut received = HashMap::new();
                for file in files {
                    let name = file.get("name").and_then(Value::as_str);
                    let bytes = file.get("received").and_then(Value::as_u64);
                    let (Some(name), Some(bytes)) = (name, bytes) else {
                        return Err(AppError::PublishNotAServer);
                    };
                    received.insert(name.to_string(), bytes);
                }
                Ok(Begun::Files(received))
            }
            (409, Some("already_published")) => {
                already_published(&answer).map(|()| Begun::Published)
            }
            (507, _) => Err(AppError::PublishNoSpace {
                needed_bytes: answer.number("needed_bytes").unwrap_or(0),
                free_bytes: answer.number("free_bytes").unwrap_or(0),
            }),
            (401, _) => Err(AppError::PublishWrongKey),
            (400, Some("invalid_manifest")) | (413, _) => {
                Err(AppError::PublishRejected(vec![MANIFEST.to_string()]))
            }
            (500..=599, _) => Ok(Begun::Again(BROKEN)),
            _ => Err(AppError::PublishNotAServer),
        }
    }

    /// The file must still be what the manifest says, at least in length.
    fn check_len(&self, file: &RegionFile) -> Result<(), AppError> {
        let len = std::fs::metadata(self.region.dir.join(&file.name)).map(|meta| meta.len());
        if len.ok() != Some(file.size) {
            return Err(AppError::PublishRegionChanged(file.name.clone()));
        }
        Ok(())
    }

    /// Sends `file` from `offset` on.
    fn put(&mut self, file: &RegionFile, offset: u64, done: &mut u64) -> Result<Put, AppError> {
        let changed = || AppError::PublishRegionChanged(file.name.clone());
        let mut opened = File::open(self.region.dir.join(&file.name)).map_err(|_| changed())?;
        opened
            .seek(SeekFrom::Start(offset))
            .map_err(|_| changed())?;
        let len = file.size - offset;
        let mut body = Sending {
            file: opened.take(len),
            cancel: self.cancel,
            done,
            report: &mut self.report,
        };
        let manifest = &self.region.manifest;
        let path = format!(
            "api/v1/uploads/{}/{}/{}?offset={offset}",
            manifest.id, manifest.version, file.name
        );
        let answer = self
            .server
            .send("PUT", &path, Payload::Reader(&mut body, len));
        self.check_cancel()?;
        let Ok(answer) = answer else {
            return Ok(Put::Again(BROKEN));
        };
        Ok(match (answer.status, answer.code()) {
            (200, _) if answer.number("received") == Some(file.size) => Put::Done,
            (409, Some("wrong_offset")) => match answer.number("received") {
                Some(received) => Put::WrongOffset(received),
                None => Put::Again(BROKEN),
            },
            (409, Some("upload_busy")) => Put::Again(Again::Busy),
            (401, _) => return Err(AppError::PublishWrongKey),
            (507, _) => Put::Again(Again::Broken { no_space: true }),
            // Fewer bytes arrived than were sent, the upload is gone, or the
            // server stopped the request: the next attempt finds out.
            (200 | 400 | 404 | 408 | 413 | 500..=599, _) => Put::Again(BROKEN),
            _ => return Err(AppError::PublishNotAServer),
        })
    }

    fn commit(&mut self) -> Result<Option<Again>, AppError> {
        self.report.last = None;
        self.report
            .report(PublishPhase::Verifying, self.report.total);
        let manifest = &self.region.manifest;
        let path = format!("api/v1/uploads/{}/{}/commit", manifest.id, manifest.version);
        let Ok(answer) = self
            .server
            .send_waiting("POST", &path, COMMIT_TIMEOUT, self.cancel)?
        else {
            // It may have been published nevertheless: the next `begin` tells.
            return Ok(Some(BROKEN));
        };
        match (answer.status, answer.code()) {
            (200, _) => Ok(None),
            (422, Some("files_rejected")) => {
                let files = answer
                    .json
                    .get("files")
                    .and_then(Value::as_array)
                    .map(|files| {
                        files
                            .iter()
                            .filter_map(|name| Some(name.as_str()?.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(Some(Again::Rejected(files)))
            }
            (409, Some("already_published")) => already_published(&answer).map(|()| None),
            (401, _) => Err(AppError::PublishWrongKey),
            (507, _) => Ok(Some(Again::Broken { no_space: true })),
            (404 | 500..=599, _) => Ok(Some(BROKEN)),
            _ => Err(AppError::PublishNotAServer),
        }
    }

    /// The server took the manifest, but could not store the files.
    fn no_space(&self) -> AppError {
        AppError::PublishNoSpace {
            needed_bytes: self.report.total.saturating_sub(self.best),
            free_bytes: self.server.status().ok().flatten().unwrap_or(0),
        }
    }

    fn check_cancel(&self) -> Result<(), AppError> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(AppError::PublishCancelled);
        }
        Ok(())
    }

    fn pause(&self, time: Duration) -> Result<(), AppError> {
        let end = Instant::now() + time;
        loop {
            self.check_cancel()?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            std::thread::sleep(left.min(POLL));
        }
    }
}

/// The server has this version: listed (again) if it is the same package,
/// else blocked until the server deleted the other one.
fn already_published(answer: &Answer) -> Result<(), AppError> {
    match answer.json.get("same_manifest").and_then(Value::as_bool) {
        Some(true) => Ok(()),
        _ => Err(AppError::PublishVersionBlocked),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_normalised() {
        for (given, expected) in [
            ("", ""),
            ("  ", ""),
            ("10.8.0.1:8770", "http://10.8.0.1:8770/"),
            (" 10.8.0.1 :8770\n", "http://10.8.0.1:8770/"),
            (
                "https://maps.example/zerogrid//",
                "https://maps.example/zerogrid/",
            ),
        ] {
            assert_eq!(normalise_address(given), expected, "{given:?}");
        }
    }

    #[test]
    fn the_body_stops_once_cancelled() {
        let dir =
            std::env::temp_dir().join(format!("core-app-publish-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("file");
        std::fs::write(&path, vec![7u8; 1000]).unwrap();
        let file = File::open(&path).unwrap();
        let cancel = AtomicBool::new(false);
        let mut done = 0;
        let mut seen = Vec::new();
        let mut sink = |progress: PublishProgress| seen.push(progress.done);
        let mut report = Reporter {
            region: "r".into(),
            total: 1000,
            last: None,
            sink: &mut sink,
        };
        let mut body = Sending {
            file: file.take(1000),
            cancel: &cancel,
            done: &mut done,
            report: &mut report,
        };
        let mut buf = [0u8; 100];
        assert_eq!(body.read(&mut buf).unwrap(), 100);
        cancel.store(true, Ordering::SeqCst);
        assert!(body.read(&mut buf).is_err());
        assert_eq!(done, 100);
        assert_eq!(seen, vec![100]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

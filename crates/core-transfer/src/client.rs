//! The connection of Trail to Base: single HTTP requests that can be ended at
//! once, and on top of them sessions, signatures and retries.
//!
//! Until Base has proved that it knows the key, nothing but `hello` is sent.
//! After that only answers it signed count. Anything else can only lead to
//! another attempt, a new session or an error.
//!
//! Every request has its own connection, and the address may belong to
//! another device by then. So a proof only lasts until a request gets no
//! answer signed by Base, whatever the reason, and for [`PROOF_AGE`] after the
//! last one. Then Base has to prove itself again before anything else is
//! sent. What remains: a device that takes over the address right after Base
//! answered can get the content of one request, but never of a second one:
//! nothing but `hello` follows until Base itself has proved itself again.

use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use serde::de::DeserializeOwned;
use ureq::config::Config;
use ureq::{Agent, SendBody, http};
use uuid::Uuid;

use crate::TransferError;
use crate::log::note;
use crate::wire::{
    self, ErrorReply, Handshake, Hello, HelloReply, RequestParts, ResponseParts, Secret,
};

/// The pauses before the retries of a request.
pub const DEFAULT_RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];
/// How often to ask Base how far it is with an upload.
pub const DEFAULT_POLL: Duration = Duration::from_secs(1);

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// For a whole request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
/// How old the last answer that Base signed may be when a request begins.
pub const PROOF_AGE: Duration = Duration::from_secs(5);
const MAX_ANSWER: u64 = 1 << 20;
/// How soon a running request notices that it is to end.
const POLL: Duration = Duration::from_millis(20);

// --- stopping -----------------------------------------------------------------

/// Stops a running `App::send_tours` of the application from another thread or from its
/// progress. Use a new one for each call.
#[derive(Debug, Default)]
pub struct SendControl {
    asked: Mutex<Asked>,
    changed: Condvar,
}

#[derive(Debug, Clone, Copy, Default)]
struct Asked {
    pause: bool,
    cancel: bool,
}

impl SendControl {
    pub fn new() -> SendControl {
        SendControl::default()
    }

    /// Stops and keeps what is needed to go on later.
    pub fn pause(&self) {
        self.asked().pause = true;
        self.changed.notify_all();
    }

    /// Stops and deletes the upload and its package, also after
    /// [`SendControl::pause`]. A tour that Base is importing already cannot be
    /// cancelled: its result is waited for, unless paused.
    pub fn cancel(&self) {
        self.asked().cancel = true;
        self.changed.notify_all();
    }

    fn asked(&self) -> MutexGuard<'_, Asked> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Why something ended early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Paused,
    Cancelled,
    /// The [`Patience`] had a limit.
    TimedOut,
}

/// How long to wait for something.
#[derive(Clone, Copy)]
pub struct Patience<'a> {
    control: &'a SendControl,
    heeds_pause: bool,
    heeds_cancel: bool,
    deadline: Option<Instant>,
    /// Heeded like `control`, but noticed only every [`POLL`] while sleeping.
    also: Option<&'a SendControl>,
}

impl<'a> Patience<'a> {
    /// Until paused or cancelled.
    pub fn new(control: &'a SendControl) -> Self {
        Patience {
            control,
            heeds_pause: true,
            heeds_cancel: true,
            deadline: None,
            also: None,
        }
    }

    /// Until paused.
    pub fn despite_cancel(control: &'a SendControl) -> Self {
        Patience {
            heeds_cancel: false,
            ..Patience::new(control)
        }
    }

    /// For `limit`, whatever is asked.
    pub fn limited(control: &'a SendControl, limit: Duration) -> Self {
        Patience {
            control,
            heeds_pause: false,
            heeds_cancel: false,
            deadline: Some(Instant::now() + limit),
            also: None,
        }
    }

    /// Also until `other` is paused or cancelled, as far as this heeds that.
    pub(crate) fn also(self, other: &'a SendControl) -> Self {
        Patience {
            also: Some(other),
            ..self
        }
    }

    fn stop(&self, mut asked: Asked) -> Result<(), Stop> {
        // `control` may be locked already.
        let other = self.also.filter(|o| !std::ptr::eq(*o, self.control));
        if let Some(other) = other {
            let other = *other.asked();
            asked.pause |= other.pause;
            asked.cancel |= other.cancel;
        }
        if self.heeds_cancel && asked.cancel {
            Err(Stop::Cancelled)
        } else if self.heeds_pause && asked.pause {
            Err(Stop::Paused)
        } else if self.deadline.is_some_and(|end| end <= Instant::now()) {
            Err(Stop::TimedOut)
        } else {
            Ok(())
        }
    }

    pub fn check(&self) -> Result<(), Stop> {
        let asked = *self.control.asked();
        self.stop(asked)
    }

    /// Waits, but no longer than this allows.
    pub fn sleep(&self, time: Duration) -> Result<(), Stop> {
        let end = Instant::now() + time;
        let mut asked = self.control.asked();
        loop {
            self.stop(*asked)?;
            let now = Instant::now();
            if now >= end {
                return Ok(());
            }
            let mut until = self.deadline.map_or(end, |deadline| deadline.min(end));
            if self.also.is_some() {
                until = until.min(now + POLL);
            }
            let left = until.saturating_duration_since(now);
            let woken = self.control.changed.wait_timeout(asked, left);
            asked = woken.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

// --- single requests ----------------------------------------------------------

struct Request {
    method: &'static str,
    url: String,
    headers: Vec<(&'static str, String)>,
    body: Arc<Vec<u8>>,
}

struct Response {
    status: u16,
    /// [`wire::MAC_HEADER`], if it is there exactly once.
    mac: Option<String>,
    body: Vec<u8>,
}

/// Why there is no answer.
enum Unanswered {
    Stopped(Stop),
    /// No connection, or it ended early, or what came was no HTTP or too long.
    Broken,
}

fn config() -> Config {
    Agent::config_builder()
        // A redirect is an answer like any other.
        .max_redirects(0)
        .http_status_as_error(false)
        // Not even one from the environment.
        .proxy(None)
        .timeout_resolve(Some(CONNECT_TIMEOUT))
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(REQUEST_TIMEOUT))
        // Normally a body is sent after a second even if Base did not ask for
        // it yet, and then its refusal would be lost.
        .timeout_await_100(None)
        .max_idle_connections(0)
        .build()
}

/// A body that ends with an error once `ended`.
struct Upload {
    body: Arc<Vec<u8>>,
    position: usize,
    ended: Arc<AtomicBool>,
}

impl Read for Upload {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.ended.load(Ordering::SeqCst) {
            return Err(io::Error::other("the request was ended"));
        }
        let n = (&self.body[self.position..]).read(buf)?;
        self.position += n;
        Ok(n)
    }
}

/// Makes one request, as long as `patience` lasts.
///
/// Nothing can interrupt a thread while it looks up a name or connects, so
/// that is done by one of its own. It only passes on the answer. When the
/// request is ended early, its agent is shut down: that ends the connection
/// there is, and refuses one that comes about later, so nothing more is sent.
fn exchange(request: Request, patience: &Patience) -> Result<Response, Unanswered> {
    patience.check().map_err(Unanswered::Stopped)?;
    let agent: Agent = config().into();
    let ended = Arc::new(AtomicBool::new(false));
    let (answer, answered) = mpsc::channel();
    let (worker, seen) = (agent.clone(), Arc::clone(&ended));
    std::thread::Builder::new()
        .name("tour-send".to_owned())
        .spawn(move || {
            // Nobody listens if the request was ended.
            let _ = answer.send(run(&worker, request, seen));
        })
        .map_err(|_| Unanswered::Broken)?;
    loop {
        match answered.recv_timeout(POLL) {
            Ok(response) => return response.ok_or(Unanswered::Broken),
            Err(RecvTimeoutError::Disconnected) => return Err(Unanswered::Broken),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if let Err(stop) = patience.check() {
            ended.store(true, Ordering::SeqCst);
            agent.shutdown();
            return Err(Unanswered::Stopped(stop));
        }
    }
}

/// Why it failed must not end up in a message, only in the log.
fn run(agent: &Agent, request: Request, ended: Arc<AtomicBool>) -> Option<Response> {
    let what = format!("{} {}", request.method, request.url);
    let failed = |why: &dyn std::fmt::Display| note(|| format!("{what}: {why}"));
    let mut head = http::Request::builder()
        .method(request.method)
        .uri(&request.url);
    for (name, value) in &request.headers {
        head = head.header(*name, value);
    }
    let mut response = if matches!(request.method, "POST" | "PUT") {
        let body = SendBody::from_owned_reader(Upload {
            body: Arc::clone(&request.body),
            position: 0,
            ended,
        });
        let head = head.header("Content-Length", request.body.len());
        agent.run(head.body(body).ok()?)
    } else {
        agent.run(head.body(()).ok()?)
    }
    .map_err(|error| failed(&error))
    .ok()?;

    let mut macs = response.headers().get_all(wire::MAC_HEADER).iter();
    let mac = match (macs.next(), macs.next()) {
        (Some(mac), None) => mac.to_str().ok().map(str::to_owned),
        _ => None,
    };
    let status = response.status().as_u16();
    let mut body = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_ANSWER + 1)
        .read_to_end(&mut body)
        .map_err(|error| failed(&format_args!("answer {status} broke off: {error}")))
        .ok()?;
    let fits = u64::try_from(body.len()).is_ok_and(|length| length <= MAX_ANSWER);
    if !fits {
        failed(&format_args!("answer {status} too long"));
    }
    fits.then_some(Response { status, mac, body })
}

// --- sessions -----------------------------------------------------------------

/// Where `target` is at `address`, which may have a path of its own. Base
/// still sees, and the signature covers, only `target`.
fn url(address: &str, target: &str) -> String {
    format!("{}{target}", address.trim_end_matches('/'))
}

/// Scheme, host and port of the address of a map source, if it is one that
/// Base could have.
pub fn origin(source: &str) -> Option<String> {
    let (scheme, rest) = source.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split(['/', '?', '#']).next()?;
    let origin = format!("{scheme}://{authority}/");
    wire::is_address(&origin).then_some(origin)
}

/// Why Base did not do what it was asked for.
#[derive(Debug)]
pub enum Failure {
    Stopped(Stop),
    /// Base signed an error with this code.
    Refused(String),
    Failed(TransferError),
}

impl Failure {
    pub fn is_refusal(&self, with: &str) -> bool {
        matches!(self, Failure::Refused(code) if code == with)
    }
}

/// The error for a code Base signed, also that of a failed import.
pub fn error_of(code: &str) -> TransferError {
    match code {
        "base_full" | "transfer_base_full" => TransferError::BaseFull,
        "bad_request" | "transfer_rejected" => TransferError::Rejected,
        "pair_used" => TransferError::PairUsed,
        "pair_expired" => TransferError::PairExpired,
        _ => TransferError::Internal,
    }
}

/// Why one attempt failed.
enum Problem {
    Stopped(Stop),
    /// There is no answer, or one that Base would not give. Trying again may
    /// help.
    Connection,
    /// Trying again helps.
    Busy,
    /// Base does not know the session (any more); with the error if it does
    /// not know the next one either.
    Session(TransferError),
    /// `hello` got a 403 without a code: not paired, unless it is tried again.
    Forbidden,
    Failed(TransferError),
}

impl From<Unanswered> for Problem {
    fn from(unanswered: Unanswered) -> Self {
        match unanswered {
            Unanswered::Stopped(stop) => Problem::Stopped(stop),
            Unanswered::Broken => Problem::Connection,
        }
    }
}

impl Problem {
    /// Of the problems at two addresses, the one with the higher rank is told.
    fn rank(&self) -> u8 {
        match self {
            Problem::Stopped(_) => 8,
            Problem::Busy => 7,
            Problem::Failed(TransferError::PairUsed | TransferError::PairExpired) => 6,
            Problem::Forbidden | Problem::Failed(TransferError::NotPaired) => 5,
            Problem::Failed(TransferError::Version) => 4,
            Problem::Failed(TransferError::WrongBase) => 3,
            Problem::Failed(_) | Problem::Session(_) => 2,
            Problem::Connection => 1,
        }
    }
}

/// When Base last proved itself, with its `hello` or a signed answer.
#[derive(Clone, Copy)]
struct Proof {
    /// Never goes back, but stands still on some systems, like iOS, while the
    /// device is asleep.
    steady: Instant,
    /// Goes on meanwhile, but may be set.
    clock: SystemTime,
}

impl Proof {
    fn now() -> Proof {
        Proof {
            steady: Instant::now(),
            clock: SystemTime::now(),
        }
    }

    /// Whether neither clock says that it is at least `age` old at `now`, or
    /// was set back.
    fn lasts(&self, now: Proof, age: Duration) -> bool {
        let steady = now.steady.saturating_duration_since(self.steady);
        let clock = now.clock.duration_since(self.clock);
        steady < age && clock.is_ok_and(|clock| clock < age)
    }
}

struct Session {
    id: Uuid,
    key: Secret,
    /// Of the last request.
    counter: u64,
    proof: Proof,
}

/// What a [`Client`] needs to know.
pub struct Peer {
    pub base_id: Uuid,
    pub device_id: Uuid,
    pub key: Secret,
    pub installation_id: Uuid,
    /// Tried in this order.
    pub addresses: Vec<String>,
}

/// Talks to one Base, one request after the other.
pub struct Client {
    peer: Peer,
    /// Only while the last request got an answer that Base signed.
    session: Option<Session>,
    proof_age: Duration,
    /// Whether Base has proved itself at the first address.
    answered: bool,
    /// What the running request ends with if trying again does not help: the
    /// error of the last refused `hello` since Base last proved itself.
    refusal: Option<TransferError>,
    /// How long to wait before each further attempt.
    delays: Vec<Duration>,
    /// How often a request is made again while Base has not answered yet.
    first_contact_retries: usize,
}

impl Client {
    /// `proof_age` is [`PROOF_AGE`] except in tests.
    pub fn new(peer: Peer, delays: Vec<Duration>, proof_age: Duration) -> Client {
        Client {
            peer,
            session: None,
            proof_age,
            answered: false,
            refusal: None,
            delays,
            first_contact_retries: 0,
        }
    }

    /// Makes a request up to `retries` times again, after the first delays,
    /// while nobody has answered at any address yet, instead of failing at once
    /// with [`TransferError::Unreachable`]. The first connection of an app does
    /// not always get through, as on iOS right after the start.
    pub fn retry_first_contact(&mut self, retries: usize) {
        self.first_contact_retries = retries;
    }

    /// Where Base last proved itself, if it did.
    pub fn proven_address(&self) -> Option<&str> {
        let first = self.peer.addresses.first();
        first.filter(|_| self.answered).map(String::as_str)
    }

    /// Sends JSON and reads the signed answer.
    pub fn post<T: DeserializeOwned>(
        &mut self,
        target: &str,
        message: &impl Serialize,
        patience: &Patience,
    ) -> Result<T, Failure> {
        let body =
            serde_json::to_vec(message).map_err(|_| Failure::Failed(TransferError::Internal))?;
        if u64::try_from(body.len()).map_or(true, |length| length > wire::MAX_JSON) {
            return Err(Failure::Failed(TransferError::Rejected));
        }
        self.request("POST", target, body, patience)
    }

    /// Makes a signed request and reads the signed answer.
    ///
    /// It is made again after each of the delays if there is no valid answer
    /// or Base is busy, and once without a delay if Base refuses the session.
    /// So Base may get it more than once, but each time only after a new
    /// `hello`, which counts as part of the attempt.
    ///
    /// While Base has not proved itself yet, no answer fails the request with
    /// [`TransferError::Unreachable`], at once or after the retries set with
    /// [`Client::retry_first_contact`].
    ///
    /// Once Base has proved itself, a refused `hello` is no more than a failed
    /// attempt, as another device may have answered. Only right after a
    /// refused session it ends the request, so that a removed device is told
    /// soon, unless the request was being made again after a delay already.
    pub fn request<T: DeserializeOwned>(
        &mut self,
        method: &'static str,
        target: &str,
        body: Vec<u8>,
        patience: &Patience,
    ) -> Result<T, Failure> {
        let body = Arc::new(body);
        let digest = wire::sha256(&body);
        let mut delays = self.delays.clone().into_iter();
        let mut renewed = false;
        let mut just_refused = false;
        let mut delayed = false;
        let mut unreached = 0;
        self.refusal = None;
        let (status, answer) = loop {
            let last = std::mem::take(&mut just_refused) && !delayed;
            match self.attempt(method, target, &body, &digest, last, patience) {
                Ok(answer) => break answer,
                Err(Problem::Stopped(stop)) => return Err(Failure::Stopped(stop)),
                Err(Problem::Failed(error)) => return Err(Failure::Failed(error)),
                Err(Problem::Forbidden) => {
                    return Err(Failure::Failed(TransferError::NotPaired));
                }
                Err(Problem::Session(error)) => {
                    if std::mem::replace(&mut renewed, true) {
                        return Err(Failure::Failed(error));
                    }
                    just_refused = true;
                    continue;
                }
                Err(Problem::Connection) if !self.answered => {
                    if unreached == self.first_contact_retries || delays.len() == 0 {
                        note(|| format!("{method} {target}: Base not reached"));
                        return Err(Failure::Failed(TransferError::Unreachable));
                    }
                    unreached += 1;
                    note(|| format!("{method} {target}: Base not reached yet, trying again"));
                }
                Err(Problem::Connection | Problem::Busy) => {}
            }
            let Some(delay) = delays.next() else {
                let refusal = self.refusal.take();
                return Err(Failure::Failed(
                    refusal.unwrap_or(TransferError::Interrupted),
                ));
            };
            patience.sleep(delay).map_err(Failure::Stopped)?;
            delayed = true;
        };

        // From here on it is certain that Base said this.
        let odd = || Failure::Failed(TransferError::Internal);
        if status == 200 {
            return serde_json::from_slice(&answer).map_err(|_| odd());
        }
        if let Ok(error) = serde_json::from_slice::<ErrorReply>(&answer) {
            return Err(Failure::Refused(error.code));
        }
        // A signed 409 without a code is the answer to a piece at the wrong
        // position, and to `finish` while Base lacks the end of the file:
        // both name the position Base is at. For any other request it is no
        // answer.
        let names_position = method == "PUT" || (method == "POST" && target.ends_with("/finish"));
        match status {
            409 if names_position => serde_json::from_slice(&answer).map_err(|_| odd()),
            409 => Err(Failure::Failed(TransferError::Interrupted)),
            _ => Err(odd()),
        }
    }

    /// Makes a request once. Returns only what Base signed. `last`: as for
    /// `connect`.
    fn attempt(
        &mut self,
        method: &'static str,
        target: &str,
        body: &Arc<Vec<u8>>,
        digest: &[u8; 32],
        last: bool,
        patience: &Patience,
    ) -> Result<(u16, Vec<u8>), Problem> {
        // It only comes back with an answer that Base signed.
        let proved = self.session.take();
        let mut session = match proved {
            Some(session) if session.proof.lasts(Proof::now(), self.proof_age) => session,
            _ => self.connect(last, patience)?,
        };
        let Some(address) = self.peer.addresses.first() else {
            return Err(Problem::Failed(TransferError::Internal));
        };
        session.counter += 1;
        let parts = RequestParts {
            method,
            target,
            counter: session.counter,
            content_length: body.len() as u64,
            digest,
        };
        let mut headers = vec![
            (wire::SESSION_HEADER, session.id.to_string()),
            (wire::COUNTER_HEADER, session.counter.to_string()),
            (wire::DIGEST_HEADER, wire::to_hex(digest)),
            (wire::MAC_HEADER, wire::to_hex(&parts.sign(&session.key))),
        ];
        if method == "PUT" {
            // Without it a refusal is lost while the piece is being sent.
            headers.push(("Expect", "100-continue".to_owned()));
        }
        let request = Request {
            method,
            url: url(address, target),
            headers,
            body: Arc::clone(body),
        };
        let response = exchange(request, patience)?;

        let signed = ResponseParts {
            counter: session.counter,
            status: response.status,
            body: &response.body,
        };
        let tag = response.mac.as_deref().and_then(wire::parse_hex);
        if tag.is_some_and(|tag| signed.verify(&session.key, &tag)) {
            session.proof = Proof::now();
            self.session = Some(session);
            return Ok((response.status, response.body));
        }
        note(|| {
            let status = response.status;
            format!("{method} {target}: answer {status} not signed by Base")
        });
        Err(match response.status {
            // 404 and 405: no device is paired any more.
            401 | 404 | 405 => Problem::Session(TransferError::NotPaired),
            409 => Problem::Session(TransferError::Interrupted),
            503 => Problem::Busy,
            _ => Problem::Connection,
        })
    }

    /// Begins a session with the first address where Base proves itself,
    /// which then becomes the first one. `last`: whether a refused `hello`
    /// ends the request even if Base has proved itself before.
    fn connect(&mut self, last: bool, patience: &Patience) -> Result<Session, Problem> {
        let mut problems = Vec::new();
        for index in 0..self.peer.addresses.len() {
            match self.hello(&self.peer.addresses[index], patience) {
                Ok(session) => {
                    self.peer.addresses.swap(0, index);
                    self.answered = true;
                    self.refusal = None;
                    return Ok(session);
                }
                Err(Problem::Stopped(stop)) => return Err(Problem::Stopped(stop)),
                Err(problem) => problems.push(problem),
            }
        }
        // If Base was at the first address a moment ago, it may be back soon.
        // Until then, whoever answers there says nothing certain about it, and
        // whoever answers at another one nothing at all.
        if self.answered && !last {
            match problems.first() {
                Some(Problem::Failed(
                    error @ (TransferError::NotPaired
                    | TransferError::PairUsed
                    | TransferError::PairExpired),
                )) => self.refusal = Some(*error),
                Some(Problem::Connection) | None => {}
                Some(_) => self.refusal = Some(TransferError::Interrupted),
            }
            return Err(Problem::Connection);
        }
        if self.answered && matches!(problems.first(), Some(Problem::Connection)) {
            return Err(Problem::Connection);
        }
        let worst = problems.into_iter().max_by_key(Problem::rank);
        Err(worst.unwrap_or(Problem::Connection))
    }

    fn hello(&self, address: &str, patience: &Patience) -> Result<Session, Problem> {
        let internal = |_| Problem::Failed(TransferError::Internal);
        let peer = &self.peer;
        let hello = Hello {
            version: wire::VERSION,
            device_id: peer.device_id,
            installation_id: peer.installation_id,
            client_nonce: wire::random_bytes().map_err(internal)?,
        };
        let body =
            serde_json::to_vec(&hello).map_err(|_| Problem::Failed(TransferError::Internal))?;
        let request = Request {
            method: "POST",
            url: url(address, wire::HELLO_TARGET),
            headers: Vec::new(),
            body: Arc::new(body),
        };
        let response = exchange(request, patience)?;
        let code = || {
            let error = serde_json::from_slice::<ErrorReply>(&response.body);
            error.map(|error| error.code).unwrap_or_default()
        };
        if response.status != 200 {
            let status = response.status;
            note(|| format!("hello at {address}: answer {status} {:?}", code()));
        }
        match response.status {
            200 => {}
            403 if code() == "pair_used" => return Err(Problem::Failed(TransferError::PairUsed)),
            403 if code() == "pair_expired" => {
                return Err(Problem::Failed(TransferError::PairExpired));
            }
            403 => return Err(Problem::Forbidden),
            401 | 404 | 405 => return Err(Problem::Failed(TransferError::NotPaired)),
            426 => return Err(Problem::Failed(TransferError::Version)),
            400 | 500 => return Err(Problem::Failed(TransferError::Internal)),
            503 => return Err(Problem::Busy),
            _ => return Err(Problem::Connection),
        }
        let wrong = || {
            note(|| format!("hello at {address}: no proof of the paired Base"));
            Problem::Failed(TransferError::WrongBase)
        };
        let reply: HelloReply = serde_json::from_slice(&response.body).map_err(|_| wrong())?;
        let handshake = Handshake {
            base_id: reply.base_id,
            device_id: peer.device_id,
            installation_id: peer.installation_id,
            session_id: reply.session_id,
            client_nonce: hello.client_nonce,
            server_nonce: reply.server_nonce,
        };
        if reply.base_id != peer.base_id || !handshake.verify_proof(&peer.key, &reply.proof) {
            return Err(wrong());
        }
        Ok(Session {
            id: reply.session_id,
            key: handshake.session_key(&peer.key),
            counter: 0,
            proof: Proof::now(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::{Shutdown, TcpListener};

    use super::*;

    fn piece(url: String) -> Request {
        Request {
            method: "PUT",
            url,
            headers: vec![("Expect", "100-continue".to_owned())],
            body: Arc::new(vec![7; 4 << 20]),
        }
    }

    /// Answers each connection with the parts, one after the other, as soon as
    /// the head arrived, and reads nothing more. Counts what came of the body.
    fn refuse(parts: &'static [&'static str]) -> (String, mpsc::Receiver<usize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x", listener.local_addr().unwrap());
        let (count, counted) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    head.push(byte[0]);
                }
                for part in parts {
                    stream.write_all(part.as_bytes()).unwrap();
                    std::thread::sleep(Duration::from_millis(5));
                }
                stream.shutdown(Shutdown::Write).unwrap();
                let mut rest = Vec::new();
                let _ = stream.read_to_end(&mut rest);
                if count.send(rest.len()).is_err() {
                    return;
                }
            }
        });
        (url, counted)
    }

    #[test]
    fn refusal_of_a_piece_arrives_and_no_body_is_sent() {
        let control = SendControl::new();
        let patience = Patience::new(&control);
        for (status, parts) in [
            (
                401,
                &["HTTP/1.1 401 Unauthorized\r\nContent-Length: 2\r\n\r\n{}"][..],
            ),
            (503, &["HTTP/1.1 503 Busy\r\nContent-Length: 0\r\n\r\n"]),
            // However it is cut.
            (
                401,
                &["HTTP/1.1 40", "1 X\r\nContent-Le", "ngth: 0\r\n\r", "\n"],
            ),
        ] {
            let (url, counted) = refuse(parts);
            for _ in 0..20 {
                let Ok(response) = exchange(piece(url.clone()), &patience) else {
                    panic!("the refusal was lost");
                };
                assert_eq!(response.status, status);
                assert_eq!(counted.recv().unwrap(), 0);
            }
        }
        // However long Base takes.
        assert_eq!(config().timeouts().await_100, None);
    }

    #[test]
    fn answers_are_limited_and_proxies_ignored() {
        assert!(config().proxy().is_none());
        let control = SendControl::new();
        let patience = Patience::new(&control);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for length in [MAX_ANSWER, MAX_ANSWER + 1] {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0; 1000]).unwrap();
                let head = format!("HTTP/1.1 200 X\r\nContent-Length: {length}\r\n\r\n");
                stream.write_all(head.as_bytes()).unwrap();
                let _ = stream.write_all(&vec![b'x'; usize::try_from(length).unwrap()]);
            }
        });
        for fits in [true, false] {
            let request = Request {
                method: "GET",
                headers: Vec::new(),
                ..piece(url.clone())
            };
            assert_eq!(exchange(request, &patience).is_ok(), fits);
        }
    }

    /// A request that was ended before it is connected sends nothing.
    #[test]
    fn ended_agent_makes_no_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x", listener.local_addr().unwrap());
        let agent: Agent = config().into();
        agent.clone().shutdown();
        assert!(run(&agent, piece(url), Arc::default()).is_none());
        listener.set_nonblocking(true).unwrap();
        assert!(listener.accept().is_err());
    }

    /// Not only does the call return: the connection ends, too.
    #[test]
    fn stopping_ends_the_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x", listener.local_addr().unwrap());
        let control = SendControl::new();
        std::thread::scope(|scope| {
            let request = Request {
                method: "GET",
                headers: Vec::new(),
                ..piece(url)
            };
            let patience = Patience::new(&control);
            let asking = scope.spawn(move || exchange(request, &patience));
            let (mut stream, _) = listener.accept().unwrap();
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                head.push(byte[0]);
            }
            // It waits for the answer, which never comes.
            control.pause();
            let stopped = asking.join().unwrap();
            assert!(matches!(stopped, Err(Unanswered::Stopped(Stop::Paused))));
            // Far less than the time limit of a request.
            let limit = Duration::from_secs(10);
            stream.set_read_timeout(Some(limit)).unwrap();
            let kind = stream.read(&mut [0]).map_err(|e| e.kind());
            assert!(matches!(
                kind,
                Ok(0) | Err(io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted)
            ));
        });
    }

    #[test]
    fn patience_ends_at_once() {
        let long = Duration::from_secs(60);
        let control = SendControl::new();
        let limited = Patience::limited(&control, Duration::from_millis(20));
        assert_eq!(Patience::new(&control).sleep(Duration::ZERO), Ok(()));
        assert_eq!(limited.sleep(long), Err(Stop::TimedOut));
        std::thread::scope(|scope| {
            let sleeping = scope.spawn(|| Patience::new(&control).sleep(long));
            control.pause();
            assert_eq!(sleeping.join().unwrap(), Err(Stop::Paused));
        });
        control.cancel();
        let both = Patience::new(&control).check();
        assert_eq!(both, Err(Stop::Cancelled));
        let pause = Patience::despite_cancel(&control).check();
        assert_eq!(pause, Err(Stop::Paused));
        assert_eq!(Patience::limited(&control, long).check(), Ok(()));
    }

    #[test]
    fn patience_heeds_a_second_control() {
        let long = Duration::from_secs(60);
        let (own, other) = (SendControl::new(), SendControl::new());
        let patience = Patience::new(&own).also(&other);
        assert_eq!(patience.check(), Ok(()));
        // The same control twice is no deadlock.
        assert_eq!(Patience::new(&own).also(&own).check(), Ok(()));
        std::thread::scope(|scope| {
            let sleeping = scope.spawn(|| patience.sleep(long));
            other.pause();
            assert_eq!(sleeping.join().unwrap(), Err(Stop::Paused));
        });
        other.cancel();
        assert_eq!(patience.check(), Err(Stop::Cancelled));
        let ignored = Patience::limited(&own, long).also(&other);
        assert_eq!(ignored.check(), Ok(()));
    }

    #[test]
    fn proof_ends_by_either_clock() {
        let age = PROOF_AGE;
        let before = Proof::now();
        let later = |steady: Duration, clock: Duration| Proof {
            steady: before.steady + steady,
            clock: before.clock + clock,
        };
        let almost = age - Duration::from_millis(1);
        assert!(before.lasts(before, age));
        assert!(before.lasts(later(almost, almost), age));
        assert!(!before.lasts(later(age, age), age));
        // Asleep, or the clock was set.
        assert!(!before.lasts(later(Duration::ZERO, age), age));
        assert!(!before.lasts(later(age, Duration::ZERO), age));
        let set_back = Proof {
            clock: before.clock - Duration::from_secs(1),
            ..before
        };
        assert!(!before.lasts(set_back, age));
        assert!(!before.lasts(before, Duration::ZERO));
    }

    #[test]
    fn addresses_are_joined() {
        for address in ["http://h:1", "http://h:1/", "http://h:1//"] {
            assert_eq!(url(address, "/a/b?c=1"), "http://h:1/a/b?c=1");
        }
        assert_eq!(url("https://h/x/", "/a"), "https://h/x/a");

        let some = |source, origin_of: &str| {
            assert_eq!(origin(source).as_deref(), Some(origin_of));
        };
        some("http://192.0.2.1:8080/", "http://192.0.2.1:8080/");
        some("HTTPS://h/some/catalog.json?x#y", "https://h/");
        some("http://h?x", "http://h/");
        some("http://[2001:db8::1]:80/x", "http://[2001:db8::1]:80/");
        for source in [
            "",
            "/maps",
            "ftp://h/",
            "http://",
            "http://u:p@h/",
            "file:///x",
        ] {
            assert_eq!(origin(source), None, "{source}");
        }
    }
}

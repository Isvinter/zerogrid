//! The requests to the server. Each runs on a worker thread of its own while
//! the caller watches `cancel` and, for a body, whether the server still
//! takes bytes; given up, its agent is shut down, which ends the request.

use std::fs::File;
use std::io::{self, Cursor, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use core_maps::Catalog;
use serde_json::Value;
use ureq::{Agent, SendBody, http};

use super::ServerProblem;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// For an answer to come once the request is sent, and between its parts.
pub(super) const ANSWER_TIMEOUT: Duration = Duration::from_secs(60);
/// The same for requests without a body, which the server answers at once.
pub(super) const QUICK_ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
/// For the answer to `commit`: the server checks every file first.
pub(super) const COMMIT_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// A body the server takes no byte of for this long counts as a broken
/// connection: the server ends an idle `PUT` after 60 s too.
const STALL_TIMEOUT: Duration = Duration::from_secs(60);
/// How long the server may think about `Expect: 100-continue` before the
/// body goes out anyway.
const AWAIT_100: Duration = Duration::from_secs(5);
const MAX_ANSWER: u64 = 4 << 20;
/// How often the caller looks at `cancel` and at the bytes sent.
pub(super) const POLL: Duration = Duration::from_millis(50);

/// The server to publish to. Holds the key: deliberately neither `Debug` nor
/// anything else that could show it.
pub(super) struct Server {
    /// Ends with `/`.
    address: String,
    key: String,
    stall: Duration,
}

/// What the server answered.
pub(super) struct Answer {
    pub(super) status: u16,
    pub(super) bytes: Vec<u8>,
    /// `Null` unless the answer is JSON.
    pub(super) json: Value,
}

impl Answer {
    /// The `error` of an error answer.
    pub(super) fn code(&self) -> Option<&str> {
        self.json.get("error")?.as_str()
    }

    pub(super) fn number(&self, field: &str) -> Option<u64> {
        self.json.get(field)?.as_u64()
    }
}

/// What `GET api/v1/status` tells.
pub(super) struct ServerStatus {
    pub(super) free_bytes: Option<u64>,
    /// The server has accounts.
    pub(super) accounts: bool,
}

/// Why there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Failed {
    /// No connection, it broke off, or the server took no bytes for too long.
    NoAnswer,
    Cancelled,
}

/// The body of a request. Owned: it is sent from the worker thread.
pub(super) enum Payload {
    None,
    Bytes(Vec<u8>),
    /// The rest of a file, from where it is positioned, `len` bytes.
    File {
        file: File,
        len: u64,
    },
}

/// The body of a `PUT`. Counts what ureq takes and ends with an error once
/// the request was given up.
struct FileBody {
    file: io::Take<File>,
    sent: Arc<AtomicU64>,
    ended: Arc<AtomicBool>,
}

impl Read for FileBody {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.ended.load(Ordering::SeqCst) {
            return Err(io::Error::other("given up"));
        }
        let n = self.file.read(buf)?;
        self.sent.fetch_add(n as u64, Ordering::SeqCst);
        Ok(n)
    }
}

fn agent(answer_timeout: Duration) -> Agent {
    Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        // Not even one from the environment: the server is in the private network.
        .proxy(None)
        .timeout_resolve(Some(CONNECT_TIMEOUT))
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_await_100(Some(AWAIT_100))
        .timeout_recv_response(Some(answer_timeout))
        .timeout_recv_body(Some(answer_timeout.min(ANSWER_TIMEOUT)))
        .max_idle_connections(0)
        .build()
        .into()
}

/// Sends `request` and reads the answer. Why it failed is of no use to the
/// user and is dropped.
fn exchange(agent: &Agent, request: http::Request<impl ureq::AsSendBody>) -> Option<Answer> {
    let mut response = agent.run(request).ok()?;
    let status = response.status().as_u16();
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER)
        .read_to_vec()
        .ok()?;
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Some(Answer {
        status,
        bytes,
        json,
    })
}

/// What the worker thread does.
fn run(
    agent: &Agent,
    request: http::request::Builder,
    payload: Payload,
    sent: Arc<AtomicU64>,
    ended: Arc<AtomicBool>,
) -> Option<Answer> {
    match payload {
        Payload::None => exchange(agent, request.body(()).ok()?),
        Payload::Bytes(bytes) => {
            let request = request
                .header(http::header::CONTENT_LENGTH, bytes.len())
                .body(SendBody::from_owned_reader(Cursor::new(bytes)));
            exchange(agent, request.ok()?)
        }
        Payload::File { file, len } => {
            let body = FileBody {
                file: file.take(len),
                sent,
                ended,
            };
            // The server answers `upload_busy`, `wrong_offset` and the like
            // before it reads the body. Sent anyway, a large body would
            // make that answer a broken connection.
            let request = request
                .header(http::header::EXPECT, "100-continue")
                .header(http::header::CONTENT_LENGTH, len)
                .body(SendBody::from_owned_reader(body));
            exchange(agent, request.ok()?)
        }
    }
}

/// Whether a request to `path` needs the key. The status probe and the
/// catalog are read without one, so the key never goes to an address that has
/// not yet shown itself as a ZeroGrid server.
fn needs_key(path: &str) -> bool {
    path.starts_with("api/v1/") && path != "api/v1/status"
}

impl Server {
    pub(super) fn new(address: String, key: String) -> Server {
        Server {
            address,
            key,
            stall: STALL_TIMEOUT,
        }
    }

    /// A request to `path` (relative to the address), with the key if the
    /// path needs it.
    fn request(&self, method: &str, path: &str) -> http::request::Builder {
        let request = http::Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.address));
        if !needs_key(path) {
            return request;
        }
        // A key that cannot be a header is sent as none: the server says 401.
        match http::HeaderValue::from_str(&format!("Bearer {}", self.key)) {
            Ok(mut value) if !self.key.is_empty() => {
                value.set_sensitive(true);
                request.header(http::header::AUTHORIZATION, value)
            }
            _ => request,
        }
    }

    /// Sends a request and waits for the answer, at most `timeout` for it
    /// once the request is out. Gives up at once when `cancel` is set, and
    /// when the server takes no byte of a file body for a while. `sent` is
    /// told how many bytes of a file body went out so far.
    pub(super) fn send(
        &self,
        method: &str,
        path: &str,
        payload: Payload,
        timeout: Duration,
        cancel: &AtomicBool,
        sent: &mut dyn FnMut(u64),
    ) -> Result<Answer, Failed> {
        let watch_body = matches!(payload, Payload::File { .. });
        let request = self.request(method, path);
        let agent = agent(timeout);
        let count = Arc::new(AtomicU64::new(0));
        let ended = Arc::new(AtomicBool::new(false));
        let (answer, answered) = mpsc::channel();
        let (worker, worker_count, worker_ended) = (agent.clone(), count.clone(), ended.clone());
        std::thread::Builder::new()
            .name("publish".to_owned())
            .spawn(move || {
                let reply = run(&worker, request, payload, worker_count, worker_ended);
                // Nobody listens if the request was given up.
                let _ = answer.send(reply);
            })
            .map_err(|_| Failed::NoAnswer)?;
        let give_up = |why: Failed| {
            ended.store(true, Ordering::SeqCst);
            agent.shutdown();
            Err(why)
        };
        let (mut last, mut last_change) = (0, Instant::now());
        loop {
            match answered.recv_timeout(POLL) {
                Ok(reply) => return reply.ok_or(Failed::NoAnswer),
                Err(RecvTimeoutError::Disconnected) => return Err(Failed::NoAnswer),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if cancel.load(Ordering::SeqCst) {
                return give_up(Failed::Cancelled);
            }
            if watch_body {
                let now = count.load(Ordering::SeqCst);
                if now != last {
                    (last, last_change) = (now, Instant::now());
                    sent(now);
                } else if last_change.elapsed() >= self.stall {
                    return give_up(Failed::NoAnswer);
                }
            }
        }
    }

    fn get(&self, method: &str, path: &str, cancel: &AtomicBool) -> Result<Answer, Failed> {
        let timeout = QUICK_ANSWER_TIMEOUT;
        self.send(method, path, Payload::None, timeout, cancel, &mut |_| {})
    }

    /// What the server reports of itself, if it is a ZeroGrid server.
    pub(super) fn status(&self, cancel: &AtomicBool) -> Result<ServerStatus, ServerProblem> {
        let answer = self
            .get("GET", "api/v1/status", cancel)
            .map_err(|_| ServerProblem::Unreachable)?;
        if answer.status != 200 || answer.number("api") != Some(1) {
            return Err(ServerProblem::NotAServer);
        }
        Ok(ServerStatus {
            free_bytes: answer.number("free_bytes"),
            // Older servers do not say: they have none.
            accounts: answer.json.get("accounts").and_then(Value::as_bool) == Some(true),
        })
    }

    /// Asks to delete an upload that cannot exist: with the right key that
    /// is a 404, with a wrong one a 401.
    pub(super) fn check_key(&self, cancel: &AtomicBool) -> Result<(), ServerProblem> {
        let answer = self
            .get("DELETE", "api/v1/uploads/-/-", cancel)
            .map_err(|_| ServerProblem::Unreachable)?;
        match answer.status {
            404 => Ok(()),
            401 => Err(ServerProblem::WrongKey),
            _ => Err(ServerProblem::NotAServer),
        }
    }

    pub(super) fn catalog(&self, cancel: &AtomicBool) -> Result<Catalog, ServerProblem> {
        let answer = self
            .get("GET", "catalog.json", cancel)
            .map_err(|_| ServerProblem::Unreachable)?;
        let text = std::str::from_utf8(&answer.bytes).map_err(|_| ServerProblem::NotAServer)?;
        if answer.status != 200 {
            return Err(ServerProblem::NotAServer);
        }
        Catalog::parse(text, "catalog.json").map_err(|_| ServerProblem::NotAServer)
    }

    pub(super) fn remove_package(&self, id: &str, cancel: &AtomicBool) -> Result<Answer, Failed> {
        self.get("DELETE", &format!("api/v1/packages/{id}"), cancel)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use std::io::Write;
    use std::net::TcpListener;

    use super::*;

    /// Takes one request, says `100 Continue` and then reads nothing more.
    fn stalling_peer() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    match stream.read(&mut byte) {
                        Ok(1) => head.push(byte[0]),
                        _ => break,
                    }
                }
                let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
                held.push(stream);
            }
        });
        address
    }

    fn big_file(name: &str) -> (File, u64) {
        let dir = std::env::temp_dir().join(format!(
            "core-app-publish-server-{}-{name}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("file");
        let len: u64 = 64 << 20;
        std::fs::File::create(&path).unwrap().set_len(len).unwrap();
        (File::open(&path).unwrap(), len)
    }

    #[test]
    fn a_body_the_server_stops_taking_counts_as_broken() {
        let mut server = Server::new(stalling_peer(), "key".into());
        server.stall = Duration::from_secs(1);
        let (file, len) = big_file("stall");
        let mut sent = 0;
        let start = Instant::now();
        let result = server.send(
            "PUT",
            "file",
            Payload::File { file, len },
            ANSWER_TIMEOUT,
            &AtomicBool::new(false),
            &mut |n| sent = n,
        );
        assert_eq!(result.err(), Some(Failed::NoAnswer));
        assert!(sent > 0 && sent < len, "{sent}");
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn a_stalled_body_is_cancelled_at_once() {
        let server = Server::new(stalling_peer(), "key".into());
        let (file, len) = big_file("cancel");
        let cancel = AtomicBool::new(false);
        let mut cancelled_at = None;
        let result = server.send(
            "PUT",
            "file",
            Payload::File { file, len },
            ANSWER_TIMEOUT,
            &cancel,
            &mut |_| {
                // Stalls soon after the first bytes; cancel then.
                if cancelled_at.is_none() {
                    std::thread::sleep(Duration::from_millis(500));
                    cancel.store(true, Ordering::SeqCst);
                    cancelled_at = Some(Instant::now());
                }
            },
        );
        assert_eq!(result.err(), Some(Failed::Cancelled));
        let waited = cancelled_at.unwrap().elapsed();
        assert!(waited < Duration::from_secs(1), "{waited:?}");
    }
}

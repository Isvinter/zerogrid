//! What stands between Trail and Base in the tests: a proxy that can lose,
//! forge or hold up whatever passes, and a Base that knows the protocol but
//! answers as the test wants. Both only listen on 127.0.0.1.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use core_app::wire::{
    self, Handshake, Hello, HelloReply, PairCode, RequestParts, ResponseParts, Secret,
};
use serde_json::{Value, json};
use uuid::Uuid;

const CONTINUE: &[u8] = b"HTTP/1.1 100 Continue\r\n\r\n";

/// Accepts connections on its own port until dropped.
struct Door {
    addr: SocketAddr,
    closed: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Door {
    fn open(handle: impl Fn(TcpStream) + Send + Sync + 'static) -> Door {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let closed = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&closed);
        let handle = Arc::new(handle);
        let thread = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if seen.load(Ordering::SeqCst) {
                    return;
                }
                let handle = Arc::clone(&handle);
                std::thread::spawn(move || handle(stream.unwrap()));
            }
        });
        Door {
            addr,
            closed,
            thread: Some(thread),
        }
    }

    fn url(&self) -> String {
        format!("http://{}/", self.addr)
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
        let _ = self.thread.take().unwrap().join();
    }
}

pub struct Head {
    pub method: String,
    pub target: String,
    lines: Vec<String>,
    /// What came of the body together with the head.
    rest: Vec<u8>,
}

impl Head {
    fn read(stream: &mut TcpStream) -> Option<Head> {
        let mut bytes = Vec::new();
        let mut buf = [0; 2048];
        let end = loop {
            if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                break end;
            }
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => return None,
                Ok(n) => bytes.extend_from_slice(&buf[..n]),
            }
        };
        let head = String::from_utf8(bytes[..end].to_vec()).unwrap();
        let mut lines = head.split("\r\n").map(str::to_owned);
        let first = lines.next().unwrap();
        let mut first = first.split(' ');
        Some(Head {
            method: first.next().unwrap().to_owned(),
            target: first.next().unwrap().to_owned(),
            lines: lines.collect(),
            rest: bytes[end + 4..].to_vec(),
        })
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        let mut fields = self.lines.iter().filter_map(|line| line.split_once(": "));
        fields.find_map(|(n, value)| n.eq_ignore_ascii_case(name).then_some(value))
    }

    fn length(&self) -> usize {
        self.header("Content-Length")
            .map_or(0, |length| length.parse().unwrap())
    }

    fn expects_continue(&self) -> bool {
        self.header("Expect") == Some("100-continue")
    }

    pub fn is(&self, method: &str, end: &str) -> bool {
        self.method == method && self.target.split('?').next().unwrap().ends_with(end)
    }
}

/// Closes a connection so that its answer arrives, whatever was not read.
fn close(mut stream: TcpStream) {
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut sink = [0; 4096];
    while stream.read(&mut sink).is_ok_and(|n| n > 0) {}
}

pub fn answer(status: u16, headers: &str, body: &str) -> Vec<u8> {
    let length = body.len();
    format!(
        "HTTP/1.1 {status} X\r\n{headers}Content-Length: {length}\r\n\
         Connection: close\r\n\r\n{body}"
    )
    .into_bytes()
}

// --- the proxy ----------------------------------------------------------------

pub enum Action {
    Pass,
    /// Base gets the request, but Trail no answer.
    Lose,
    /// Trail gets this, and Base nothing.
    Answer(Vec<u8>),
    /// Trail gets what this makes of the answer of Base.
    Change(fn(Vec<u8>) -> Vec<u8>),
    /// Takes nothing more from Trail and never answers. Tells the test.
    Hang(mpsc::Sender<()>),
    /// Base gets the request and answers. Then this is called, and Trail
    /// waits for the answer in vain.
    Withhold(Box<dyn FnOnce() + Send>),
    /// Like another device that asks for the whole body and answers this.
    Take(Vec<u8>),
    /// Passes a piece, but calls this after Base allowed it and before it gets
    /// the body.
    During(Box<dyn FnOnce() + Send>),
}

/// A request that came through a [`Proxy`].
#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    pub target: String,
    /// Bytes of its body that Trail sent.
    pub sent: usize,
    /// What Base answered; 0 if it was not asked (yet).
    pub status: u16,
}

type Rule = Box<dyn FnMut(&Head) -> Action + Send>;

struct Passing {
    base: Mutex<Option<SocketAddr>>,
    /// A part of the path that Base does not know of.
    prefix: Mutex<String>,
    rule: Mutex<Rule>,
    seen: Mutex<Vec<Seen>>,
    held: Mutex<Vec<TcpStream>>,
}

pub struct Proxy {
    door: Door,
    passing: Arc<Passing>,
}

impl Proxy {
    pub fn new() -> Proxy {
        let passing = Arc::new(Passing {
            base: Mutex::default(),
            prefix: Mutex::default(),
            rule: Mutex::new(Box::new(|_| Action::Pass)),
            seen: Mutex::default(),
            held: Mutex::default(),
        });
        let shared = Arc::clone(&passing);
        let door = Door::open(move |stream| {
            shared.pass(stream);
        });
        Proxy { door, passing }
    }

    pub fn url(&self) -> String {
        self.door.url()
    }

    /// Where Base is now; without it, connections are closed at once.
    pub fn connect_to(&self, base: Option<SocketAddr>) {
        *self.passing.base.lock().unwrap() = base;
    }

    pub fn set_prefix(&self, prefix: &str) {
        prefix.clone_into(&mut self.passing.prefix.lock().unwrap());
    }

    pub fn set_rule(&self, rule: impl FnMut(&Head) -> Action + Send + 'static) {
        *self.passing.rule.lock().unwrap() = Box::new(rule);
    }

    /// The requests since the last call.
    pub fn seen(&self) -> Vec<Seen> {
        std::mem::take(&mut *self.passing.seen.lock().unwrap())
    }
}

impl Passing {
    fn pass(&self, mut trail: TcpStream) -> Option<()> {
        let mut head = Head::read(&mut trail)?;
        let prefix = self.prefix.lock().unwrap().clone();
        head.target = head.target.strip_prefix(&prefix)?.to_owned();
        let index = {
            let mut seen = self.seen.lock().unwrap();
            seen.push(Seen {
                method: head.method.clone(),
                target: head.target.clone(),
                sent: head.rest.len(),
                status: 0,
            });
            seen.len() - 1
        };
        let note = |change: &dyn Fn(&mut Seen)| {
            if let Some(seen) = self.seen.lock().unwrap().get_mut(index) {
                change(seen);
            }
        };
        let mut action = (self.rule.lock().unwrap())(&head);
        match action {
            Action::Answer(bytes) => {
                trail.write_all(&bytes).ok()?;
                close(trail);
                return None;
            }
            Action::Hang(reached) => {
                if head.expects_continue() {
                    trail.write_all(CONTINUE).ok()?;
                }
                self.held.lock().unwrap().push(trail);
                let _ = reached.send(());
                return None;
            }
            Action::Take(bytes) => {
                if head.expects_continue() {
                    trail.write_all(CONTINUE).ok()?;
                }
                let mut left = head.length() - head.rest.len();
                let mut buf = vec![0; 1 << 16];
                while left > 0 {
                    let max = left.min(buf.len());
                    let n = trail.read(&mut buf[..max]).ok().filter(|n| *n > 0)?;
                    note(&|seen| seen.sent += n);
                    left -= n;
                }
                trail.write_all(&bytes).ok()?;
                close(trail);
                return None;
            }
            Action::Pass
            | Action::Lose
            | Action::Change(_)
            | Action::Withhold(_)
            | Action::During(_) => {}
        }

        let base = *self.base.lock().unwrap();
        let mut base = TcpStream::connect(base?).ok()?;
        let lines = head.lines.join("\r\n");
        let first = format!("{} {} HTTP/1.1", head.method, head.target);
        base.write_all(format!("{first}\r\n{lines}\r\n\r\n").as_bytes())
            .ok()?;
        let mut answer = Vec::new();
        let mut wanted = true;
        if head.expects_continue() && head.rest.is_empty() {
            let mut begin = vec![0; CONTINUE.len()];
            base.read_exact(&mut begin).ok()?;
            wanted = begin == CONTINUE;
            if wanted {
                trail.write_all(CONTINUE).ok()?;
            } else {
                answer = begin;
            }
        }
        if let Action::During(then) = action {
            then();
            action = Action::Pass;
        }
        if wanted {
            base.write_all(&head.rest).ok()?;
            let mut left = head.length() - head.rest.len();
            let mut buf = vec![0; 1 << 16];
            while left > 0 {
                let max = left.min(buf.len());
                let n = trail.read(&mut buf[..max]).ok().filter(|n| *n > 0)?;
                note(&|seen| seen.sent += n);
                base.write_all(&buf[..n]).ok()?;
                left -= n;
            }
        }
        base.read_to_end(&mut answer).ok()?;
        let status = std::str::from_utf8(answer.get(9..12)?).ok()?;
        let status = status.parse().ok()?;
        note(&|seen| seen.status = status);
        match action {
            Action::Lose => return None,
            Action::Change(change) => answer = change(answer),
            Action::Withhold(then) => {
                self.held.lock().unwrap().push(trail);
                then();
                return None;
            }
            _ => {}
        }
        trail.write_all(&answer).ok()?;
        close(trail);
        None
    }
}

// --- a Base that answers as the test wants ------------------------------------

type Script = Box<dyn FnMut(&str, &str, &[u8]) -> (u16, Value) + Send>;

struct Faking {
    script: Mutex<Script>,
    sessions: Mutex<HashMap<String, Secret>>,
    seen: Mutex<Vec<String>>,
}

pub struct FakeBase {
    _door: Door,
    pub code: PairCode,
    faking: Arc<Faking>,
}

impl FakeBase {
    /// `script` answers everything but `hello` and `pair`.
    pub fn new(script: impl FnMut(&str, &str, &[u8]) -> (u16, Value) + Send + 'static) -> Self {
        let faking = Arc::new(Faking {
            script: Mutex::new(Box::new(script)),
            sessions: Mutex::default(),
            seen: Mutex::default(),
        });
        let shared = Arc::clone(&faking);
        let (base_id, key) = (Uuid::now_v7(), Secret::random().unwrap());
        let known = key.clone();
        let door = Door::open(move |stream| {
            shared.serve(stream, base_id, &known);
        });
        let code = PairCode {
            address: door.url(),
            base_id,
            device_id: Uuid::now_v7(),
            key,
        };
        FakeBase {
            _door: door,
            code,
            faking,
        }
    }

    pub fn set(&self, script: impl FnMut(&str, &str, &[u8]) -> (u16, Value) + Send + 'static) {
        *self.faking.script.lock().unwrap() = Box::new(script);
    }

    /// The methods and targets since the last call.
    pub fn seen(&self) -> Vec<String> {
        std::mem::take(&mut *self.faking.seen.lock().unwrap())
    }
}

impl Faking {
    fn serve(&self, mut stream: TcpStream, base_id: Uuid, key: &Secret) -> Option<()> {
        let head = Head::read(&mut stream)?;
        if head.expects_continue() {
            stream.write_all(CONTINUE).ok()?;
        }
        let mut body = head.rest.clone();
        let mut rest = vec![0; head.length() - body.len()];
        stream.read_exact(&mut rest).ok()?;
        body.extend_from_slice(&rest);
        let (method, target) = (&head.method[..], &head.target[..]);
        self.seen.lock().unwrap().push(format!("{method} {target}"));
        if target == wire::HELLO_TARGET {
            let hello: Hello = serde_json::from_slice(&body).unwrap();
            let handshake = Handshake {
                base_id,
                device_id: hello.device_id,
                installation_id: hello.installation_id,
                session_id: Uuid::now_v7(),
                client_nonce: hello.client_nonce,
                server_nonce: wire::sha256(Uuid::now_v7().as_bytes()),
            };
            let session = handshake.session_id.to_string();
            let mut sessions = self.sessions.lock().unwrap();
            sessions.insert(session, handshake.session_key(key));
            drop(sessions);
            let reply = serde_json::to_string(&HelloReply {
                base_id,
                session_id: handshake.session_id,
                server_nonce: handshake.server_nonce,
                proof: handshake.proof(key),
            });
            stream.write_all(&answer(200, "", &reply.unwrap())).ok()?;
            close(stream);
            return None;
        }

        let session = head.header(wire::SESSION_HEADER).unwrap();
        let session = self.sessions.lock().unwrap()[session].clone();
        let counter = head.header(wire::COUNTER_HEADER).unwrap().parse().unwrap();
        let digest = wire::sha256(&body);
        assert_eq!(head.header("X-ZG-Digest"), Some(&wire::to_hex(&digest)[..]));
        let request = RequestParts {
            method,
            target,
            counter,
            content_length: body.len() as u64,
            digest: &digest,
        };
        let tag = wire::parse_hex(head.header(wire::MAC_HEADER).unwrap()).unwrap();
        assert!(request.verify(&session, &tag));
        let (status, reply) = match target {
            wire::PAIR_TARGET => (200, json!({})),
            _ => (self.script.lock().unwrap())(method, target, &body),
        };
        let reply = reply.to_string();
        let response = ResponseParts {
            counter,
            status,
            body: reply.as_bytes(),
        };
        let mac = wire::to_hex(&response.sign(&session));
        let headers = format!("{}: {mac}\r\n", wire::MAC_HEADER);
        stream.write_all(&answer(status, &headers, &reply)).ok()?;
        close(stream);
        None
    }
}

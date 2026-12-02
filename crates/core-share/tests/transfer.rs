//! Receiving tours over real connections. The device is the one of the tests
//! of `core-app`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../core-app/tests/common/phone.rs"]
mod phone;

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use core_app::wire::{BeginUpload, HELLO_TARGET, Hello, sha256};
use core_app::{App, AppListener, Receiver, ReceiverOptions, RecordingStatus, Reply, SignedHead};
use core_location::{Fix, SourceStatus};
use core_share::{ShareContent, ShareOptions, ShareServer, free_space};
use phone::{ADDRESS, Phone, Session, error, unsigned};
use serde_json::{Value, json};
use uuid::Uuid;

const MIB: usize = 1 << 20;
const UPLOADS: &str = "/transfer/v1/uploads";
const CONTINUE: &[u8] = b"HTTP/1.1 100 Continue\r\n\r\n";

struct Quiet;

impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

/// The time the server uses.
fn now() -> i64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    i64::try_from(since.unwrap().as_millis()).unwrap()
}

/// A Base with its own folder, removed at the end.
struct Base {
    dir: PathBuf,
    app: Arc<App>,
    receiver: Arc<Receiver>,
    /// Makes the question for the free space panic.
    panics: Arc<AtomicBool>,
}

impl Base {
    fn new(name: &str) -> Base {
        let dir =
            std::env::temp_dir().join(format!("core-share-transfer-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let app = Arc::new(App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap());
        let panics = Arc::new(AtomicBool::new(false));
        let panicking = Arc::clone(&panics);
        let options = ReceiverOptions {
            free_space: Arc::new(move |path| {
                assert!(!panicking.load(Ordering::SeqCst), "expected in this test");
                assert!(free_space(path)? > 0);
                Ok(1 << 40)
            }),
        };
        // These packages are no tours, and stay as they arrived.
        let receiver = app.receiver_without_imports(options).unwrap();
        Base {
            dir,
            app,
            receiver,
            panics,
        }
    }

    fn content(&self) -> Arc<dyn ShareContent> {
        Arc::clone(&self.app) as Arc<dyn ShareContent>
    }

    fn serve(&self) -> ShareServer {
        ShareServer::start_with_transfer(
            any_port(),
            self.content(),
            Arc::clone(&self.receiver),
            ShareOptions::default(),
        )
        .unwrap()
    }

    fn paired(&self) -> Phone {
        let code = self.receiver.start_pairing(ADDRESS, now()).unwrap().code;
        let phone = Phone::new(code);
        let mut session = phone.connect(&self.receiver, now()).unwrap();
        assert_eq!(session.pair(&self.receiver, now()), (200, json!({})));
        phone
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn any_port() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

// --- HTTP ---------------------------------------------------------------------

struct Answer {
    /// The head without its last line break.
    head: String,
    reply: Reply,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.head
            .lines()
            .filter_map(|line| line.split_once(": "))
            .find_map(|(n, value)| (n == name).then_some(value))
    }
}

fn open(addr: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
}

/// Reads until the server has nothing more to send. `None` if it sent nothing.
fn read_answer(stream: &mut TcpStream) -> Option<Answer> {
    let mut bytes = Vec::new();
    match stream.read_to_end(&mut bytes) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
        Err(e) => panic!("{e}"),
    }
    if bytes.is_empty() {
        return None;
    }
    let end = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8(bytes[..end].to_vec()).unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    let mut answer = Answer {
        head,
        reply: Reply {
            status,
            body: bytes[end + 4..].to_vec(),
            mac: None,
        },
    };
    let length = answer.reply.body.len().to_string();
    assert_eq!(answer.header("Content-Length"), Some(&length[..]));
    answer.reply.mac = answer.header("X-ZG-Mac").map(str::to_owned);
    Some(answer)
}

fn ask(addr: SocketAddr, request: &[u8]) -> Answer {
    let mut stream = open(addr);
    stream.write_all(request).unwrap();
    read_answer(&mut stream).expect("an answer")
}

/// The status of a request that ends with its head.
fn status(addr: SocketAddr, head: &str) -> u16 {
    ask(addr, format!("{head}\r\n\r\n").as_bytes()).reply.status
}

/// All of a signed head but its end and the length.
fn without_length(head: &SignedHead) -> String {
    format!(
        "{} {} HTTP/1.1\r\nHost: x\r\nX-ZG-Session: {}\r\nx-zg-counter: {}\r\n\
         X-ZG-Digest:{}\r\nX-ZG-MAC:  {} ",
        head.method, head.target, head.session, head.counter, head.digest, head.mac
    )
}

fn with_length(head: &SignedHead) -> String {
    let length = head.content_length;
    format!("{}\r\nContent-Length: {length}", without_length(head))
}

/// A whole signed request.
fn whole(head: &SignedHead, body: &[u8]) -> Vec<u8> {
    let mut request = format!("{}\r\n\r\n", with_length(head)).into_bytes();
    request.extend_from_slice(body);
    request
}

fn hello_request(hello: &Hello) -> Vec<u8> {
    let body = serde_json::to_vec(hello).unwrap();
    let head = format!(
        "POST {HELLO_TARGET} HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    [head.into_bytes(), body].concat()
}

/// Opens a session over HTTP.
fn connect(addr: SocketAddr, phone: &Phone) -> Session {
    let hello = phone.hello();
    let answer = ask(addr, &hello_request(&hello));
    assert_eq!(answer.reply.status, 200);
    assert_eq!(answer.header("Content-Type"), Some("application/json"));
    assert_eq!(answer.reply.mac, None);
    let reply = serde_json::from_slice(&answer.reply.body).unwrap();
    phone.check(&hello, &reply).expect("Base proves itself")
}

fn send(
    addr: SocketAddr,
    session: &mut Session,
    method: &str,
    target: &str,
    body: &[u8],
) -> (u16, Value) {
    let head = session.head(method, target, body);
    let answer = ask(addr, &whole(&head, body));
    session.signed(&answer.reply)
}

fn announce(package: &[u8]) -> Vec<u8> {
    serde_json::to_vec(&BeginUpload {
        kind: "tour".into(),
        item_id: Uuid::now_v7(),
        size: package.len() as u64,
        sha256: sha256(package),
        name: None,
    })
    .unwrap()
}

/// Begins an upload and returns its path.
fn begin(addr: SocketAddr, session: &mut Session, package: &[u8]) -> String {
    let (status, reply) = send(addr, session, "POST", UPLOADS, &announce(package));
    assert_eq!(status, 200, "{reply}");
    format!("{UPLOADS}/{}", reply["id"].as_str().unwrap())
}

fn state(addr: SocketAddr, session: &mut Session, upload: &str) -> Value {
    let (status, mut reply) = send(addr, session, "GET", upload, b"");
    assert_eq!(status, 200);
    reply["state"].take()
}

fn receiving(offset: usize) -> Value {
    json!({ "kind": "receiving", "offset": offset })
}

fn bytes(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 7 % 251) as u8).collect()
}

/// Sends only the head of a request and waits until the server wants its
/// body, so it holds one of the places from then on.
fn waiting_for_body(addr: SocketAddr, head: &str) -> TcpStream {
    let mut stream = open(addr);
    let head = format!("{head}\r\nExpect: 100-Continue\r\n\r\n");
    stream.write_all(head.as_bytes()).unwrap();
    let mut answer = vec![0; CONTINUE.len()];
    stream.read_exact(&mut answer).unwrap();
    assert_eq!(answer, CONTINUE);
    stream
}

/// Sends a request until there is a place for it.
fn ask_until_free(addr: SocketAddr, request: &[u8]) -> Answer {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let answer = ask(addr, request);
        if answer.reply.status != 503 {
            return answer;
        }
        assert!(Instant::now() < deadline, "no place became free");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// --- tests --------------------------------------------------------------------

#[test]
fn read_only_without_device() {
    let base = Base::new("read-only");
    let server = base.serve();
    let addr = server.local_addr();
    let hello = format!("POST {HELLO_TARGET} HTTP/1.1\r\nContent-Length: 0");
    let refused = |addr: SocketAddr| {
        let answer = ask(addr, format!("{hello}\r\n\r\n").as_bytes());
        assert_eq!(answer.header("Allow"), Some("GET"));
        assert_eq!(answer.reply.status, 405);
        assert_eq!(status(addr, &format!("GET {UPLOADS} HTTP/1.1")), 404);
        assert_eq!(status(addr, &format!("PUT {UPLOADS} HTTP/1.1")), 405);
    };
    refused(addr);

    base.receiver.start_pairing(ADDRESS, now()).unwrap();
    assert_eq!(status(addr, &hello), 400);
    assert_eq!(status(addr, "POST /catalog.json HTTP/1.1"), 405);
    assert_eq!(status(addr, "POST /transfer HTTP/1.1"), 405);
    assert_eq!(status(addr, "GET /catalog.json HTTP/1.1"), 200);
    base.receiver.close_pairing();
    refused(addr);

    let phone = base.paired();
    connect(addr, &phone);
    // The share without transfer knows nothing of it.
    let plain = ShareServer::start(any_port(), base.content(), ShareOptions::default()).unwrap();
    refused(plain.local_addr());
    base.receiver.remove_device(phone.code.device_id).unwrap();
    refused(addr);
}

#[test]
fn whole_upload_over_http() {
    let base = Base::new("whole");
    let server = base.serve();
    let addr = server.local_addr();
    let phone = Phone::new(base.receiver.start_pairing(ADDRESS, now()).unwrap().code);
    let mut session = connect(addr, &phone);
    let pair = br#"{"name":"Test"}"#;
    let target = "/transfer/v1/pair";
    assert_eq!(
        send(addr, &mut session, "POST", target, pair),
        (200, json!({}))
    );

    let package = bytes(4 * MIB + 5000);
    let upload = begin(addr, &mut session, &package);
    // The first piece is as large as possible.
    let target = format!("{upload}?offset=0");
    let piece = &package[..4 * MIB];
    let head = session.head("PUT", &target, piece);
    let mut stream = waiting_for_body(addr, &with_length(&head));
    stream.write_all(piece).unwrap();
    let answer = read_answer(&mut stream).unwrap();
    let (status, reply) = session.signed(&answer.reply);
    assert_eq!((status, &reply["state"]), (200, &receiving(4 * MIB)));

    // The second comes in parts, the first of them together with the head.
    // Nothing may be lost, and nothing after it belongs to it.
    let piece = &package[4 * MIB..];
    let target = format!("{upload}?offset={}", 4 * MIB);
    let head = session.head("PUT", &target, piece);
    let request = whole(&head, piece);
    let mut stream = open(addr);
    let first = request.len() - 4900;
    for part in [
        &request[..first],
        &request[first..first + 1],
        &request[first + 1..],
    ] {
        stream.write_all(part).unwrap();
        std::thread::sleep(Duration::from_millis(30));
    }
    let answer = read_answer(&mut stream).unwrap();
    assert_eq!(session.signed(&answer.reply).0, 200);
    let head = session.head("PUT", &target, piece);
    let answer = ask(addr, &[whole(&head, piece), b"more".to_vec()].concat());
    assert_eq!(session.signed(&answer.reply).0, 200);

    let finish = format!("{upload}/finish");
    let (status, reply) = send(addr, &mut session, "POST", &finish, b"");
    assert_eq!(
        (status, &reply["state"]["kind"]),
        (200, &json!("importing"))
    );
    // Errors are signed as well, and every status has its line.
    let (status, reply) = send(addr, &mut session, "DELETE", &upload, b"");
    assert_eq!((status, reply), error(409, "not_cancellable"));
    // Neither GET nor DELETE needs to say that there is no body.
    let head = session.head("GET", &upload, b"");
    let request = format!("{}\r\n\r\n", without_length(&head));
    let answer = ask(addr, request.as_bytes());
    assert!(answer.head.starts_with("HTTP/1.1 200 OK\r\n"));
    let (_, reply) = session.signed(&answer.reply);
    let id = reply["id"].as_str().unwrap();
    let zip = base.dir.join("incoming").join(format!("{id}.zip"));
    assert!(std::fs::read(zip).unwrap() == package);

    let changed = session.head("GET", &upload, b"");
    let answer = ask(addr, &whole(&changed, b""));
    assert_eq!(answer.reply.status, 200);
    let answer = ask(addr, &whole(&changed, b""));
    assert!(answer.head.starts_with("HTTP/1.1 409 Conflict\r\n"));
    assert_eq!(unsigned(&answer.reply), (409, json!({})));
}

#[test]
fn unsigned_body_is_never_read() {
    let base = Base::new("unsigned");
    let server = base.serve();
    let addr = server.local_addr();
    let phone = base.paired();
    let mut session = connect(addr, &phone);
    let package = bytes(4 * MIB);
    let upload = begin(addr, &mut session, &package);
    let target = format!("{upload}?offset=0");
    let refused = |request: &str| {
        let started = Instant::now();
        let answer = ask(addr, format!("{request}\r\n\r\n").as_bytes());
        let took = started.elapsed();
        assert!(took < Duration::from_secs(1), "{took:?}: {request}");
        assert_eq!(answer.reply.mac, None);
        answer.reply.status
    };

    let good = session.head("PUT", &target, &package);
    let mut forged = good.clone();
    forged.mac = "0".repeat(64);
    assert_eq!(refused(&with_length(&forged)), 401);
    // No more if the client waits for the server to ask for the body.
    for expect in ["100-continue", "100-Continue"] {
        let head = with_length(&forged);
        assert_eq!(refused(&format!("{head}\r\nExpect: {expect}")), 401);
    }
    let bare = format!("PUT {target} HTTP/1.1\r\nContent-Length: 4194304");
    assert_eq!(refused(&bare), 401);
    let bare = format!("POST {HELLO_TARGET}?x HTTP/1.1\r\nContent-Length: 10");
    assert_eq!(refused(&bare), 401);
    // Only a small `hello` is read at all.
    let hello = format!("POST {HELLO_TARGET} HTTP/1.1\r\nContent-Length");
    assert_eq!(refused(&format!("{hello}: 4097")), 413);
    assert_eq!(
        refused(&format!("GET {HELLO_TARGET} HTTP/1.1\r\nX: y")),
        401
    );

    // What is there twice, or cannot be read, could be understood in two ways.
    let head = with_length(&good);
    for line in [
        "Content-Length: 4194304",
        "content-length: 0",
        "X-ZG-Session: x",
        "x-zg-counter: 1",
        "X-ZG-Digest: x",
        "x-zg-mac: x",
        " folded",
        "no colon",
        ": no name",
        "Space : before the colon",
        "Content-Length : 0",
        "X: line\nContent-Length: 0",
        "X: line\rContent-Length: 0",
    ] {
        assert_eq!(refused(&format!("{head}\r\n{line}")), 400, "{line:?}");
    }
    let head = without_length(&good);
    for length in [
        "",
        "x",
        "+1",
        "-1",
        "1.0",
        "0x10",
        "1 1",
        "1, 1",
        "99999999999999999999999",
    ] {
        let request = format!("{head}\r\nContent-Length: {length}");
        assert_eq!(refused(&request), 400, "{length:?}");
        let request = format!("{hello}: {length}");
        assert_eq!(refused(&request), 400, "{length:?}");
    }
    for method in ["GET", "DELETE"] {
        let head = session.head(method, &upload, b"{}");
        assert_eq!(refused(&with_length(&head)), 400);
    }

    // None of this used up the counter or a place.
    let answer = ask(addr, &whole(&good, &package));
    // The later ones of the two heads above were never checked either.
    assert_eq!(answer.reply.status, 200);
    assert_eq!(state(addr, &mut session, &upload), receiving(4 * MIB));
}

#[test]
fn length_is_required() {
    let base = Base::new("length");
    let server = base.serve();
    let addr = server.local_addr();
    let mut session = connect(addr, &base.paired());
    let package = bytes(10);
    let upload = begin(addr, &mut session, &package);
    let target = format!("{upload}?offset=0");
    let finish = format!("{upload}/finish");
    let hello = format!("POST {HELLO_TARGET} HTTP/1.1\r\nHost: x");
    assert_eq!(status(addr, &hello), 411);
    let chunked = format!("{hello}\r\nContent-Length: 2\r\nTransfer-Encoding: chunked");
    assert_eq!(status(addr, &chunked), 411);
    for (method, target) in [("PUT", &target), ("POST", &finish)] {
        let head = session.head(method, target, b"");
        assert_eq!(status(addr, &without_length(&head)), 411);
    }
    for (method, target) in [
        ("PUT", &target),
        ("POST", &finish),
        ("GET", &upload),
        ("DELETE", &upload),
    ] {
        let head = session.head(method, target, b"");
        for coding in ["chunked", "identity", ""] {
            for head in [with_length(&head), without_length(&head)] {
                let head = format!("{head}\r\ntransfer-encoding: {coding}");
                assert_eq!(status(addr, &head), 411, "{head}");
            }
        }
    }

    let large = 4 * MIB as u64 + 1;
    let head = session.head_of_length("PUT", &target, b"", large);
    assert_eq!(status(addr, &with_length(&head)), 413);
    let head = session.head_of_length("POST", UPLOADS, b"", MIB as u64 + 1);
    assert_eq!(status(addr, &with_length(&head)), 413);
    assert_eq!(state(addr, &mut session, &upload), receiving(0));
}

#[test]
fn maps_stay_available() {
    let base = Base::new("maps");
    let server = base.serve();
    let addr = server.local_addr();
    let phone = base.paired();
    let mut session = connect(addr, &phone);
    let package = bytes(1000);
    let upload = begin(addr, &mut session, &package);
    let target = format!("{upload}?offset=0");
    let mut slow: Vec<TcpStream> = (0..2)
        .map(|_| {
            let head = session.head("PUT", &target, &package);
            let mut stream = waiting_for_body(addr, &with_length(&head));
            stream.write_all(&package[..10]).unwrap();
            stream
        })
        .collect();

    let head = session.head("PUT", &target, &package);
    let third = whole(&head, &package);
    let started = Instant::now();
    let answer = ask(addr, &third);
    assert_eq!(answer.reply.status, 503);
    assert_eq!(answer.header("Retry-After"), Some("1"));
    assert_eq!(answer.reply.mac, None);
    // Not even a `hello`, which anyone can send, gets a thread.
    let hello = hello_request(&phone.hello());
    assert_eq!(ask(addr, &hello).reply.status, 503);
    assert_eq!(status(addr, "GET /catalog.json HTTP/1.1"), 200);
    let took = started.elapsed();
    assert!(took < Duration::from_secs(1), "{took:?}");
    // Nor does a request without a body need a place. Its counter is higher
    // than that of `third`, so another session asks.
    let mut other = phone.connect(&base.receiver, now()).unwrap();
    assert_eq!(state(addr, &mut other, &upload), receiving(0));

    // The refused request can be sent again as it is. One slow upload is cut
    // off to make room for it, the other one goes on.
    drop(slow.remove(0));
    let answer = ask_until_free(addr, &third);
    let (status, reply) = session.signed(&answer.reply);
    assert_eq!((status, &reply["state"]), (200, &receiving(1000)));
    slow[0].write_all(&package[10..]).unwrap();
    let answer = read_answer(&mut slow[0]).unwrap();
    assert_eq!(answer.reply.status, 200);
}

#[test]
fn panic_frees_its_place() {
    let base = Base::new("panic");
    let server = base.serve();
    let addr = server.local_addr();
    let mut session = connect(addr, &base.paired());
    base.panics.store(true, Ordering::SeqCst);
    let body = announce(b"abc");
    for _ in 0..5 {
        let head = session.head("POST", UPLOADS, &body);
        let mut stream = open(addr);
        stream.write_all(&whole(&head, &body)).unwrap();
        assert!(read_answer(&mut stream).is_none());
    }
    base.panics.store(false, Ordering::SeqCst);
    begin(addr, &mut session, b"abc");
}

/// A slow piece has until the total deadline. The body of `hello` is not
/// authenticated, so it only has as long as a head: then its place is free.
#[test]
fn slow_body_hits_its_deadline() {
    let base = Base::new("slow");
    let (head_limit, total) = (Duration::from_millis(300), Duration::from_millis(1200));
    let server = ShareServer::start_with_transfer_limits(
        any_port(),
        base.content(),
        Arc::clone(&base.receiver),
        ShareOptions::default(),
        head_limit,
        total,
    )
    .unwrap();
    let addr = server.local_addr();
    let phone = base.paired();
    let mut session = connect(addr, &phone);
    let package = bytes(1000);
    let upload = begin(addr, &mut session, &package);
    let target = format!("{upload}?offset=0");
    let head = session.head("PUT", &target, &package);
    let hello = format!("POST {HELLO_TARGET} HTTP/1.1\r\nContent-Length: 1000");
    for (head, shortest, longest) in [(hello, 250, 900), (with_length(&head), 1150, 3000)] {
        let started = Instant::now();
        let mut stream = waiting_for_body(addr, &head);
        stream
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        // One byte every 50 ms: each read on its own would be in time.
        loop {
            assert!(started.elapsed() < Duration::from_secs(5), "still open");
            let _ = stream.write_all(b"x");
            match stream.read(&mut [0; 64]) {
                Ok(0) => break,
                Ok(_) => panic!("answered a request that never ended"),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => break,
            }
        }
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(shortest), "{took:?}");
        assert!(took < Duration::from_millis(longest), "{took:?}");
    }
    // Nothing of it counts, and both places are free.
    assert_eq!(state(addr, &mut session, &upload), receiving(0));
    let heads = [0, 1].map(|_| session.head("PUT", &target, &package));
    let streams = heads.map(|head| waiting_for_body(addr, &with_length(&head)));
    drop(streams);
}

#[test]
fn stop_cuts_running_upload() {
    let base = Base::new("stop");
    let server = base.serve();
    let addr = server.local_addr();
    let phone = base.paired();
    let mut session = connect(addr, &phone);
    let package = bytes(2000);
    let upload = begin(addr, &mut session, &package);
    let target = format!("{upload}?offset=0");
    let (status, _) = send(addr, &mut session, "PUT", &target, &package[..500]);
    assert_eq!(status, 200);

    let target = format!("{upload}?offset=500");
    let head = session.head("PUT", &target, &package[500..]);
    let mut stream = waiting_for_body(addr, &with_length(&head));
    stream.write_all(&package[500..1000]).unwrap();
    let started = Instant::now();
    server.stop();
    let took = started.elapsed();
    assert!(took < Duration::from_secs(1), "{took:?}");
    assert!(read_answer(&mut stream).is_none());
    let reply = session.request(&base.receiver, "GET", &upload, b"", now());
    assert_eq!(unsigned(&reply), (401, json!({})));

    let server = base.serve();
    let addr = server.local_addr();
    let mut session = connect(addr, &phone);
    assert_eq!(state(addr, &mut session, &upload), receiving(500));
    let (status, reply) = send(addr, &mut session, "PUT", &target, &package[500..]);
    assert_eq!((status, &reply["state"]), (200, &receiving(2000)));
    let finish = format!("{upload}/finish");
    assert_eq!(send(addr, &mut session, "POST", &finish, b"").0, 200);
}

#[test]
fn free_space_is_that_of_the_disk() {
    let base = Base::new("free");
    let free = free_space(&base.dir).unwrap();
    assert!(free > 0 && free < 1 << 60, "{free}");
    assert!(free_space(&base.dir.join("missing")).is_err());
}

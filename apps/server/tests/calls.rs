//! Voice calls: access to the relay and the WebSocket through which devices
//! call each other, with a stand-in for Apple.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::TcpStream;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use core_sync::call::{EndReason, Incoming, ToDevice, ToServer, TurnAccess, WAKE_AFTER};
use core_sync::chat::call_line_id;
use core_sync::wire::{AppKind, NewDevice, RedeemDeviceCode, RedeemInvite, Status};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;
use tungstenite::client::IntoClientRequest;
use tungstenite::{HandshakeError, Message, WebSocket};
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::config::{ApnsHosts, Apple, Calls};
use zerogrid_server::testing::{self, ApnsRequest, FakeAnswer, FakeApple, RunningServer};

const TOPIC: &str = "de.zeibig.zerogrid.trail";
const TURN_URL: &str = "turn:192.0.2.1:3478?transport=udp";
const TURN_SECRET: &str = "SECRET-TURN-0123456789abcdef0123456789";
/// Long enough for a wake-up that would come to have come.
const SETTLE: Duration = Duration::from_millis(500);
/// The silence and the pause between checks when a test does not care.
const LONG: Duration = Duration::from_secs(30);

/// Fields drop in this order: the server before the stand-in it calls.
struct Server {
    url: String,
    running: RunningServer,
    apple: FakeApple,
    dir: TempDir,
}

/// A device of an account.
#[derive(Clone)]
struct Device {
    user: Uuid,
    login: &'static str,
    id: Uuid,
    token: String,
}

fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(since.as_millis()).unwrap()
}

/// A fresh P-256 key in PKCS#8 PEM, as Apple hands one out.
fn key_file(dir: &TempDir) -> std::path::PathBuf {
    let pkcs8 =
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
            .unwrap();
    let pem = format!(
        "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
        STANDARD.encode(pkcs8.as_ref())
    );
    let path = dir.path().join("AuthKey_TEST.p8");
    std::fs::write(&path, pem).unwrap();
    path
}

fn start_with(with_calls: bool, with_apple: bool) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let apple = FakeApple::start().unwrap();
    let secret = dir.path().join("turn-secret");
    std::fs::write(&secret, format!("{TURN_SECRET}\n")).unwrap();
    let config = Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        library: dir.path().join("library"),
        upload_key: zerogrid_server::new_key().unwrap(),
        keep_old_hours: 24,
        min_free_mb: 0,
        data: Some(dir.path().join("data")),
        public_url: None,
        apple: with_apple.then(|| Apple {
            key_file: key_file(&dir),
            key_id: "KEYID12345".into(),
            team_id: "TEAMID6789".into(),
            topic: TOPIC.into(),
            hosts: ApnsHosts {
                production: apple.url.clone(),
                sandbox: apple.url.clone(),
            },
        }),
        calls: with_calls.then(|| Calls {
            turn_url: TURN_URL.into(),
            turn_secret_file: secret,
        }),
    };
    let running = testing::spawn(config).unwrap();
    Server {
        url: running.url.clone(),
        running,
        apple,
        dir,
    }
}

fn start() -> Server {
    start_with(true, true)
}

/// Waits until `check` holds, for at most ten seconds.
fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

impl Server {
    fn send(&self, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, Value) {
        request(&self.url, method, path, token, body)
    }

    /// A new account, whose display name is `NAME-<login>`.
    fn user(&self, login: &'static str) -> Device {
        let accounts = self.running.accounts().unwrap();
        let code = accounts
            .add_user(login, &format!("NAME-{login}"), now_ms())
            .unwrap();
        let session = accounts
            .redeem_invite(
                &RedeemInvite {
                    code,
                    password: "correct horse".into(),
                    device: NewDevice {
                        name: "Laptop".into(),
                        app: AppKind::Base,
                    },
                },
                now_ms(),
            )
            .unwrap();
        Device {
            user: session.user.id,
            login,
            id: session.device.id,
            token: session.token,
        }
    }

    /// Another device of the account of `of`. A code needs no password, so
    /// many of them are quick.
    fn another(&self, of: &Device) -> Device {
        let accounts = self.running.accounts().unwrap();
        let caller = accounts.authenticate(&of.token, now_ms()).unwrap();
        let code = accounts.device_code(&caller, now_ms()).unwrap().code;
        let device = NewDevice {
            name: "iPhone".into(),
            app: AppKind::Trail,
        };
        let session = accounts
            .redeem_device_code(&RedeemDeviceCode { code, device }, now_ms())
            .unwrap();
        Device {
            id: session.device.id,
            token: session.token,
            ..of.clone()
        }
    }

    /// Another device of the account, woken by Apple for messages.
    fn phone(&self, of: &Device) -> Device {
        let phone = self.another(of);
        let hex = phone.id.simple().to_string();
        let body = json!({
            "token": hex, "sandbox": true, "topic": TOPIC, "preview_key": format!("{hex}{hex}"),
        });
        let (status, _) = self.send("PUT", "/api/v1/push", Some(&phone.token), &body.to_string());
        assert_eq!(status, 204);
        phone
    }

    /// Another device of the account, woken by Apple for calls only.
    fn call_phone(&self, of: &Device) -> Device {
        let phone = self.another(of);
        let answer = self.register(&phone, &call_push(&call_token(&phone)));
        assert_eq!(answer, (204, Value::Null));
        phone
    }

    fn register(&self, device: &Device, body: &Value) -> (u16, Value) {
        let token = Some(device.token.as_str());
        self.send("PUT", "/api/v1/calls/push", token, &body.to_string())
    }

    /// The devices registered to be woken for calls.
    fn registered(&self) -> Vec<Uuid> {
        let path = self.dir.path().join("data").join("zerogrid.sqlite");
        let db = Connection::open(path).unwrap();
        let mut found = db.prepare("SELECT device_id FROM voip_devices").unwrap();
        let rows = found.query_map([], |r| r.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    /// The requests to wake `phone` for a call that reached Apple.
    fn rung(&self, phone: &Device) -> Vec<ApnsRequest> {
        let mut requests = self.apple.requests();
        requests.retain(|r| r.token() == call_token(phone));
        requests
    }

    fn wait_until_rung(&self, phone: &Device) {
        eventually("a wake-up for the call", || !self.rung(phone).is_empty());
    }

    fn try_open(&self, token: Option<&str>) -> Result<Socket, u16> {
        let stream = TcpStream::connect(self.url["http://".len()..].trim_end_matches('/')).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let address = format!("{}api/v1/calls/socket", self.url.replace("http", "ws"));
        let mut request = address.into_client_request().unwrap();
        if let Some(token) = token {
            let value = format!("Bearer {token}").parse().unwrap();
            request.headers_mut().insert("Authorization", value);
        }
        match tungstenite::client(request, stream) {
            Ok((ws, _)) => Ok(Socket { ws }),
            Err(HandshakeError::Failure(tungstenite::Error::Http(response))) => {
                Err(response.status().as_u16())
            }
            Err(e) => panic!("{e}"),
        }
    }

    /// Opens a socket at which nothing rings.
    fn open(&self, device: &Device) -> Socket {
        let mut socket = self.try_open(Some(&device.token)).unwrap();
        assert_eq!(socket.hear(), ToDevice::Welcome { ringing: None });
        socket
    }

    /// The lines of calls in the account of `device`, as `(id, attachment)`.
    fn lines(&self, device: &Device) -> Vec<(Uuid, Value)> {
        let (status, changes) = self.send(
            "GET",
            "/api/v1/sync/changes?since=0",
            Some(&device.token),
            "",
        );
        assert_eq!(status, 200);
        changes["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| {
                let item = entry.get("item").unwrap_or(entry);
                let id = item["id"].as_str().unwrap().parse().unwrap();
                (id, item["data"]["attachment"].clone())
            })
            .collect()
    }

    fn wait_for_line(&self, device: &Device) -> (Uuid, Value) {
        eventually("the line of the call", || !self.lines(device).is_empty());
        let mut lines = self.lines(device);
        assert_eq!(lines.len(), 1);
        lines.remove(0)
    }

    /// Disables an account as the command line does.
    fn disable(&self, device: &Device) {
        let accounts = self.running.accounts().unwrap();
        accounts.set_disabled(device.login, true).unwrap();
    }

    fn sockets(&self) -> usize {
        self.running.call_sockets()
    }
}

fn request(url: &str, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, Value) {
    let url = format!("{}{}", url, path.trim_start_matches('/'));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut request = ureq::http::Request::builder().method(method).uri(url);
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let response = match body {
        "" => agent.run(request.body(()).unwrap()),
        body => agent.run(request.body(body.to_string()).unwrap()),
    }
    .unwrap();
    let status = response.status().as_u16();
    let bytes = response.into_body().read_to_vec().unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// Apple's token of `phone` for calls.
fn call_token(phone: &Device) -> String {
    format!("ca11{}", phone.id.simple())
}

fn call_push(token: &str) -> Value {
    json!({ "token": token, "sandbox": true, "topic": TOPIC })
}

struct Socket {
    ws: WebSocket<TcpStream>,
}

impl Socket {
    fn say(&mut self, message: &ToServer) {
        let text = serde_json::to_string(message).unwrap();
        self.ws.send(Message::text(text)).unwrap();
    }

    fn hear(&mut self) -> ToDevice {
        match self.ws.read().unwrap() {
            Message::Text(text) => serde_json::from_str(&text).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    /// The server has taken everything said so far and has nothing to tell.
    fn quiet(&mut self) {
        self.say(&ToServer::Ping);
        assert_eq!(self.hear(), ToDevice::Pong);
    }

    /// Waits until the server closes, and drops what comes before.
    fn closed(&mut self) {
        let start = Instant::now();
        loop {
            match self.ws.read() {
                Ok(Message::Close(_)) => return,
                Ok(_) => assert!(start.elapsed() < Duration::from_secs(10), "still open"),
                Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    panic!("still open")
                }
                Err(_) => return,
            }
        }
    }

    fn ended(&mut self, call: Uuid, reason: EndReason) {
        assert_eq!(self.hear(), ToDevice::Ended { call, reason });
    }

    fn start(&mut self, to: &Device) -> Uuid {
        let call = random_id();
        self.say(&ToServer::Start { call, to: to.user });
        call
    }
}

fn random_id() -> Uuid {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).unwrap();
    Uuid::from_bytes(bytes)
}

fn signal(call: Uuid, n: u32) -> (ToServer, ToDevice) {
    let payload = json!({"type": "offer", "sdp": "SECRET-SDP\r\nä", "round": n, "x": [1.5, null]});
    (
        ToServer::Signal {
            call,
            payload: payload.clone(),
        },
        ToDevice::Signal { call, payload },
    )
}

/// `a` calls `b`, who accepts; sound flows.
fn talk(a: &mut Socket, b: &mut Socket, to: &Device) -> Uuid {
    let call = a.start(to);
    let ToDevice::Incoming(incoming) = b.hear() else {
        panic!("no call");
    };
    assert_eq!(incoming.call, call);
    b.say(&ToServer::Accept { call });
    for socket in [&mut *a, &mut *b] {
        let accepted = ToDevice::Accepted {
            call,
            replaces: None,
        };
        assert_eq!(socket.hear(), accepted);
    }
    a.say(&ToServer::Connected { call });
    a.quiet();
    call
}

/// The two still hear each other.
fn still_talking(a: &mut Socket, b: &mut Socket, call: Uuid) {
    let (said, heard) = signal(call, 9);
    a.say(&said);
    assert_eq!(b.hear(), heard);
    b.say(&said);
    assert_eq!(a.hear(), heard);
}

#[test]
fn two_devices_talk_through_the_server() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let status: Status =
        serde_json::from_value(server.send("GET", "/api/v1/status", None, "").1).unwrap();
    assert!(status.calls);

    let (mut a, mut b) = (server.open(&alex), server.open(&kim));
    let waiting = {
        let (url, token) = (server.url.clone(), kim.token.clone());
        std::thread::spawn(move || {
            let path = "/api/v1/sync/changes?since=0&wait=30";
            request(&url, "GET", path, Some(&token), "")
        })
    };
    eventually("a waiting request", || {
        server.running.accounts_waiting() == 1
    });

    let call = a.start(&kim);
    let incoming = Incoming {
        call,
        from: alex.user,
        name: "NAME-alex".into(),
    };
    assert_eq!(b.hear(), ToDevice::Incoming(incoming));
    b.say(&ToServer::Ringing { call });
    assert_eq!(a.hear(), ToDevice::Ringing { call });
    b.say(&ToServer::Accept { call });
    let accepted = ToDevice::Accepted {
        call,
        replaces: None,
    };
    assert_eq!(a.hear(), accepted);
    assert_eq!(b.hear(), accepted);
    // In the order they were sent, and as they were sent.
    for n in 0..50 {
        a.say(&signal(call, n).0);
        b.say(&signal(call, 100 + n).0);
    }
    for n in 0..50 {
        assert_eq!(b.hear(), signal(call, n).1);
        assert_eq!(a.hear(), signal(call, 100 + n).1);
    }
    a.say(&ToServer::Connected { call });
    b.say(&ToServer::Connected { call });
    b.quiet();
    a.say(&ToServer::Hangup { call });
    b.ended(call, EndReason::Hangup);
    a.quiet();

    let start = Instant::now();
    let (status, changes) = waiting.join().unwrap();
    assert_eq!(status, 200);
    assert_eq!(changes["items"].as_array().unwrap().len(), 1);
    assert!(start.elapsed() < Duration::from_secs(5));
    for device in [&alex, &kim] {
        let (id, attachment) = server.wait_for_line(device);
        assert_eq!(id, call_line_id(call));
        assert_eq!(attachment["outcome"], "answered");
        assert_eq!(attachment["call"], json!(call));
    }
}

#[test]
fn relay_access_is_for_devices() {
    let server = start();
    let alex = server.user("alex");
    let (status, access) = server.send("POST", "/api/v1/calls/turn", Some(&alex.token), "");
    assert_eq!(status, 200);
    let access: TurnAccess = serde_json::from_value(access).unwrap();
    assert_eq!(access.urls, [TURN_URL]);
    assert_eq!(access.ttl_s, 7200);
    let (end, _) = access.username.split_once(':').unwrap();
    let left = end.parse::<i64>().unwrap() - now_ms() / 1000;
    assert!((7190..=7200).contains(&left), "{left}");
    assert_eq!(STANDARD.decode(&access.credential).unwrap().len(), 20);
}

#[test]
fn a_missed_call_wakes_like_a_message() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let phone = server.phone(&kim);
    let mut a = server.open(&alex);
    let call = a.start(&kim);
    a.quiet();
    a.say(&ToServer::Hangup { call });
    let (id, attachment) = server.wait_for_line(&kim);
    assert_eq!(id, call_line_id(call));
    assert_eq!(attachment["outcome"], "cancelled");
    eventually("a wake-up", || !server.apple.requests().is_empty());
    std::thread::sleep(SETTLE);
    let requests = server.apple.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].token(), phone.id.simple().to_string());
}

#[test]
fn an_answered_call_wakes_nobody() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    server.phone(&kim);
    server.phone(&alex);
    let (mut a, mut b) = (server.open(&alex), server.open(&kim));
    let call = talk(&mut a, &mut b, &kim);
    b.say(&ToServer::Hangup { call });
    a.ended(call, EndReason::Hangup);
    server.wait_for_line(&kim);
    std::thread::sleep(SETTLE);
    assert!(server.apple.requests().is_empty());
}

#[test]
fn who_cannot_be_called_is_unavailable() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    server.disable(&kim);
    let nobody = Device {
        user: random_id(),
        ..kim.clone()
    };
    let mut a = server.open(&alex);
    for to in [&kim, &nobody, &alex] {
        let call = a.start(to);
        a.ended(call, EndReason::Unavailable);
    }
    a.quiet();
    assert!(server.lines(&alex).is_empty());
}

#[test]
fn without_calls_nothing_changes() {
    let server = start_with(false, true);
    let alex = server.user("alex");
    let (_, status) = server.send("GET", "/api/v1/status", None, "");
    assert_eq!(status["calls"], false);
    let not_found = (404, json!({"error": "not_found"}));
    let token = Some(alex.token.as_str());
    assert_eq!(
        server.send("POST", "/api/v1/calls/turn", token, ""),
        not_found
    );
    assert_eq!(
        server.send("GET", "/api/v1/calls/socket", token, ""),
        not_found
    );
    assert_eq!(server.try_open(token).err(), Some(404));
    assert_eq!(server.sockets(), 0);
}

#[test]
fn without_a_token_nothing() {
    let server = start();
    assert_eq!(server.try_open(None).err(), Some(401));
    assert_eq!(server.try_open(Some("wrong")).err(), Some(401));
    for token in [None, Some("wrong")] {
        let (status, _) = server.send("POST", "/api/v1/calls/turn", token, "");
        assert_eq!(status, 401);
    }
    assert_eq!(server.sockets(), 0);
}

#[test]
fn a_new_socket_replaces_the_old_one() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let (mut old, mut b) = (server.open(&alex), server.open(&kim));
    let call = talk(&mut old, &mut b, &kim);
    let mut new = server.open(&alex);
    old.closed();
    eventually("the old socket is gone", || server.sockets() == 2);
    // Its end did not count as that of the device.
    new.say(&ToServer::Resume { call });
    assert_eq!(new.hear(), ToDevice::Resumed { call });
    still_talking(&mut new, &mut b, call);
}

#[test]
fn removing_the_device_ends_its_call() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let phone = server.another(&alex);
    let (mut a, mut b) = (server.open(&phone), server.open(&kim));
    let call = talk(&mut a, &mut b, &kim);
    let path = format!("/api/v1/devices/{}", phone.id);
    assert_eq!(server.send("DELETE", &path, Some(&alex.token), "").0, 204);
    b.ended(call, EndReason::Hangup);
    a.closed();
    eventually("one socket left", || server.sockets() == 1);
    assert_eq!(server.try_open(Some(&phone.token)).err(), Some(401));
}

#[test]
fn disabling_an_account_ends_its_call() {
    let server = start();
    testing::set_call_limits(&server.running, Duration::from_millis(50), LONG);
    let (alex, kim, sam, eve) = (
        server.user("alex"),
        server.user("kim"),
        server.user("sam"),
        server.user("eve"),
    );
    let mut b = server.open(&kim);
    // Connected, in a call.
    let mut a = server.open(&alex);
    let call = talk(&mut a, &mut b, &kim);
    server.disable(&alex);
    b.ended(call, EndReason::Hangup);
    a.closed();
    // Called, without a connection.
    let call = b.start(&sam);
    b.quiet();
    server.disable(&sam);
    b.ended(call, EndReason::Unavailable);
    // In a call, but its connection is gone.
    let mut e = server.open(&eve);
    let call = talk(&mut b, &mut e, &eve);
    drop(e);
    eventually("the socket is gone", || server.sockets() == 1);
    server.disable(&eve);
    b.ended(call, EndReason::Hangup);
    b.quiet();
    // The lines are written after the devices are told.
    std::thread::sleep(SETTLE);
    assert!(server.lines(&kim).is_empty());
}

#[test]
fn garbage_closes_the_socket() {
    let server = start();
    let (alex, kim, sam) = (server.user("alex"), server.user("kim"), server.user("sam"));
    let (mut a, mut b) = (server.open(&alex), server.open(&kim));
    let call = talk(&mut a, &mut b, &kim);
    for garbage in [
        Message::text("nonsense"),
        Message::text(r#"{"type":"unheard_of"}"#),
        Message::text(r#"{"type":"start","call":"x"}"#),
        Message::binary(br#"{"type":"ping"}"#.to_vec()),
    ] {
        let mut s = server.open(&sam);
        s.ws.send(garbage).unwrap();
        s.closed();
    }
    eventually("only the two are left", || server.sockets() == 2);
    still_talking(&mut a, &mut b, call);
}

#[test]
fn too_long_closes_the_socket() {
    let server = start();
    let (alex, kim, sam) = (server.user("alex"), server.user("kim"), server.user("sam"));
    let (mut a, mut b) = (server.open(&alex), server.open(&kim));
    let call = talk(&mut a, &mut b, &kim);
    let ping = |len: usize| {
        let frame = r#"{"type":"ping","x":""}"#;
        let text = format!(
            r#"{{"type":"ping","x":"{}"}}"#,
            "x".repeat(len - frame.len())
        );
        assert_eq!(text.len(), len);
        Message::text(text)
    };
    let mut s = server.open(&sam);
    s.ws.send(ping(64 << 10)).unwrap();
    assert_eq!(s.hear(), ToDevice::Pong);
    // The server may close while this is still being written.
    let _ = s.ws.send(ping((64 << 10) + 1));
    s.closed();
    eventually("only the two are left", || server.sockets() == 2);
    still_talking(&mut a, &mut b, call);
}

#[test]
fn a_silent_socket_is_closed() {
    let server = start();
    testing::set_call_limits(&server.running, LONG, Duration::from_secs(2));
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let (mut a, mut b) = (server.open(&alex), server.open(&kim));
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(2500) {
        a.quiet();
        // A ping of the WebSocket itself is no message.
        let _ = b.ws.send(Message::Ping(Vec::new().into()));
        std::thread::sleep(Duration::from_millis(50));
    }
    b.closed();
    a.quiet();
    eventually("one socket left", || server.sockets() == 1);
}

/// Its messages no longer fit into the buffers of the connection, so the
/// server hangs in the middle of writing one.
#[test]
fn a_socket_that_does_not_read_is_closed() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let silence = Duration::from_secs(3);
    testing::set_call_limits(&server.running, LONG, silence);
    let (mut a, mut b) = (server.open(&alex), server.open(&kim));
    let begun = Instant::now();
    let call = talk(&mut a, &mut b, &kim);
    // Fewer than may wait for a device, so it is not closed because of that.
    for _ in 0..250 {
        let payload = json!("x".repeat(60 << 10));
        a.say(&ToServer::Signal { call, payload });
    }
    a.quiet();
    eventually("the socket is closed", || {
        a.quiet();
        server.sockets() == 1
    });
    // Not at once, but because of the silence. The other one goes on.
    assert!(begun.elapsed() >= silence, "{:?}", begun.elapsed());
    a.quiet();
    let mut back = server.open(&kim);
    assert_eq!(server.sockets(), 2);
    back.say(&ToServer::Resume { call });
    assert_eq!(back.hear(), ToDevice::Resumed { call });
    still_talking(&mut a, &mut back, call);
}

#[test]
fn many_sockets_leave_room_for_requests() {
    let server = start();
    let alex = server.user("alex");
    let mut open: Vec<Socket> = (0..70)
        .map(|_| server.open(&server.another(&alex)))
        .collect();
    assert_eq!(server.sockets(), 70);
    assert_eq!(server.send("GET", "/api/v1/status", None, "").0, 200);
    // Up to a limit of their own.
    while open.len() < 200 {
        open.push(server.open(&server.another(&alex)));
    }
    let one_more = server.another(&alex);
    assert_eq!(server.try_open(Some(&one_more.token)).err(), Some(503));
    assert_eq!(server.send("GET", "/api/v1/status", None, "").0, 200);
    open.pop();
    eventually("a free place", || server.sockets() == 199);
    server.open(&one_more);
    open.clear();
    eventually("all places are free", || server.sockets() == 0);
}

#[test]
fn stopping_does_not_wait_for_sockets() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let (mut a, mut b) = (server.open(&alex), server.open(&kim));
    talk(&mut a, &mut b, &kim);
    let start = Instant::now();
    server.running.stop();
    assert!(start.elapsed() < Duration::from_secs(2));
    a.closed();
    b.closed();
}

#[test]
fn the_log_names_nobody() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let (mut a, mut b) = (server.open(&alex), server.open(&kim));
    let (_, access) = server.send("POST", "/api/v1/calls/turn", Some(&alex.token), "");
    // The line cannot be written: calls go on, and the log says so.
    let db = Connection::open(server.dir.path().join("data").join("zerogrid.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER broken BEFORE INSERT ON chats BEGIN SELECT RAISE(ABORT, 'broken'); END",
    )
    .unwrap();
    let first = talk(&mut a, &mut b, &kim);
    still_talking(&mut a, &mut b, first);
    a.say(&ToServer::Hangup { call: first });
    b.ended(first, EndReason::Hangup);
    eventually("a problem in the log", || {
        server
            .running
            .log_lines()
            .iter()
            .any(|line| line.contains("broken"))
    });
    let second = talk(&mut a, &mut b, &kim);
    a.ws.send(Message::text("SECRET-GARBAGE")).unwrap();
    a.closed();
    drop(b);
    eventually("all sockets are gone", || server.sockets() == 0);

    let log = server.running.log_lines().join("\n");
    assert!(log.contains("GET /api/v1/calls/socket 101"), "{log}");
    assert!(log.contains("POST /api/v1/calls/turn 200"), "{log}");
    let mut private = vec!["SECRET".to_string(), "NAME-".into()];
    for device in [&alex, &kim] {
        private.extend([device.user.to_string(), device.id.to_string()]);
        private.push(device.token.clone());
    }
    private.extend([first.to_string(), second.to_string()]);
    for key in ["username", "credential"] {
        private.push(access[key].as_str().unwrap().to_string());
    }
    for text in private {
        assert!(!log.contains(&text), "{text} in {log}");
    }
}

#[test]
fn a_closed_app_is_woken() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let phone = server.call_phone(&kim);
    server.call_phone(&alex);
    let mut a = server.open(&alex);
    let call = a.start(&kim);
    server.wait_until_rung(&phone);
    std::thread::sleep(SETTLE);
    let requests = server.apple.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].token(), call_token(&phone));
    assert_eq!(requests[0].header("apns-push-type"), Some("voip"));
    assert_eq!(requests[0].body, br#"{"aps":{}}"#);

    // The app starts, hears what rings and answers.
    let mut b = server.try_open(Some(&phone.token)).unwrap();
    let ringing = Some(Incoming {
        call,
        from: alex.user,
        name: "NAME-alex".into(),
    });
    assert_eq!(b.hear(), ToDevice::Welcome { ringing });
    b.say(&ToServer::Accept { call });
    let accepted = ToDevice::Accepted {
        call,
        replaces: None,
    };
    assert_eq!(a.hear(), accepted);
    assert_eq!(b.hear(), accepted);
}

#[test]
fn an_open_app_is_not_woken() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let phone = server.call_phone(&kim);
    let (mut a, mut b) = (server.open(&alex), server.open(&phone));
    let call = a.start(&kim);
    assert!(matches!(b.hear(), ToDevice::Incoming(_)));
    b.say(&ToServer::Ringing { call });
    assert_eq!(a.hear(), ToDevice::Ringing { call });
    std::thread::sleep(WAKE_AFTER + SETTLE);
    assert!(server.apple.requests().is_empty());
}

#[test]
fn a_silent_socket_is_woken_too() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let phone = server.call_phone(&kim);
    let (mut a, mut b) = (server.open(&alex), server.open(&phone));
    let start = Instant::now();
    a.start(&kim);
    assert!(matches!(b.hear(), ToDevice::Incoming(_)));
    server.wait_until_rung(&phone);
    assert!(start.elapsed() >= WAKE_AFTER);
    std::thread::sleep(SETTLE);
    assert_eq!(server.apple.requests().len(), 1);
}

#[test]
fn all_phones_of_the_account_are_woken() {
    let server = start();
    let (alex, kim, sam) = (server.user("alex"), server.user("kim"), server.user("sam"));
    let phones: Vec<Device> = (0..3).map(|_| server.call_phone(&kim)).collect();
    server.call_phone(&sam);
    let mut a = server.open(&alex);
    a.start(&kim);
    for phone in &phones {
        server.wait_until_rung(phone);
    }
    std::thread::sleep(SETTLE);
    assert_eq!(server.apple.requests().len(), 3);
}

/// The second wake-up is only for phones the first one left out.
#[test]
fn no_phone_is_woken_twice() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let (closed, slow, silent) = (
        server.call_phone(&kim),
        server.call_phone(&kim),
        server.call_phone(&kim),
    );
    // Apple still thinks about this one when the second wake-up comes.
    let answer = FakeAnswer::Slow(Duration::from_millis(2500), FakeAnswer::Status(200).into());
    server.apple.answer_for(&call_token(&slow), answer);
    let (mut a, _b) = (server.open(&alex), server.open(&silent));
    a.start(&kim);
    server.wait_until_rung(&silent);
    std::thread::sleep(SETTLE);
    for phone in [&closed, &slow, &silent] {
        assert_eq!(server.rung(phone).len(), 1);
    }
}

#[test]
fn a_busy_apple_is_asked_again() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let phone = server.call_phone(&kim);
    server.apple.answer(FakeAnswer::Status(503));
    let mut a = server.open(&alex);
    a.start(&kim);
    server.wait_until_rung(&phone);
    let first = Instant::now();
    server.apple.answer(FakeAnswer::Status(200));
    eventually("the second try", || server.rung(&phone).len() == 2);
    let pause = first.elapsed();
    assert!(pause > Duration::from_millis(800) && pause < Duration::from_secs(3));
}

#[test]
fn nobody_is_woken_after_the_end() {
    let server = start();
    let (alex, kim, sam) = (server.user("alex"), server.user("kim"), server.user("sam"));
    let (hung_up, disabled) = (server.call_phone(&kim), server.call_phone(&sam));
    server.apple.answer(FakeAnswer::Status(503));
    let (mut a, mut k) = (server.open(&alex), server.open(&kim));
    let call = a.start(&kim);
    server.wait_until_rung(&hung_up);
    a.say(&ToServer::Hangup { call });
    a.quiet();
    // The call rings on, but the account may no longer be woken.
    k.start(&sam);
    server.wait_until_rung(&disabled);
    server.disable(&sam);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(server.rung(&hung_up).len(), 1);
    assert_eq!(server.rung(&disabled).len(), 1);
}

#[test]
fn slow_message_wakes_do_not_delay_a_call() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    for _ in 0..8 {
        let phone = server.phone(&kim);
        let token = phone.id.simple().to_string();
        server.apple.answer_for(&token, FakeAnswer::Hang);
    }
    let mut a = server.open(&alex);
    // A missed call is told like a message.
    let missed = a.start(&kim);
    a.say(&ToServer::Hangup { call: missed });
    eventually("eight wake-ups that hang", || {
        server.apple.requests().len() == 8
    });
    let phone = server.call_phone(&kim);
    let start = Instant::now();
    a.start(&kim);
    server.wait_until_rung(&phone);
    // Those that hang do so for 20 s.
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn the_caller_does_not_wait_for_apple() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let phone = server.call_phone(&kim);
    server.apple.answer(FakeAnswer::Hang);
    let mut a = server.open(&alex);
    let mut b = server.open(&kim);
    let start = Instant::now();
    let call = a.start(&kim);
    a.quiet();
    server.wait_until_rung(&phone);
    assert!(matches!(b.hear(), ToDevice::Incoming(_)));
    b.say(&ToServer::Ringing { call });
    assert_eq!(a.hear(), ToDevice::Ringing { call });
    a.say(&ToServer::Hangup { call });
    b.ended(call, EndReason::Cancelled);
    // Apple is waited for 8 s.
    assert!(start.elapsed() < Duration::from_secs(6));
}

/// Eight attempts take all places. They are given up with their call.
#[test]
fn a_call_that_is_over_makes_room_for_the_next() {
    let server = start();
    let (alex, kim, sam) = (server.user("alex"), server.user("kim"), server.user("sam"));
    for _ in 0..8 {
        let phone = server.call_phone(&kim);
        let token = call_token(&phone);
        server.apple.answer_for(&token, FakeAnswer::Hang);
    }
    let phone = server.call_phone(&sam);
    let mut a = server.open(&alex);
    let call = a.start(&kim);
    eventually("eight wake-ups that hang", || {
        server.apple.requests().len() == 8
    });
    let start = Instant::now();
    a.say(&ToServer::Hangup { call });
    a.start(&sam);
    server.wait_until_rung(&phone);
    // Far less than Apple is waited for.
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn signing_out_forgets_the_call_token() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let (removed, off) = (server.call_phone(&kim), server.call_phone(&kim));
    assert_eq!(server.registered().len(), 2);
    let path = format!("/api/v1/devices/{}", removed.id);
    assert_eq!(server.send("DELETE", &path, Some(&kim.token), "").0, 204);
    assert_eq!(server.registered(), [off.id]);
    // Also without a registration.
    for _ in 0..2 {
        let answer = server.send("DELETE", "/api/v1/calls/push", Some(&off.token), "");
        assert_eq!(answer.0, 204);
        assert!(server.registered().is_empty());
    }
    let mut a = server.open(&alex);
    a.start(&kim);
    a.quiet();
    std::thread::sleep(SETTLE);
    assert!(server.apple.requests().is_empty());
}

#[test]
fn an_unknown_token_is_forgotten() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let phone = server.call_phone(&kim);
    let gone = FakeAnswer::Reason(410, "Unregistered".into());
    server.apple.answer_for(&call_token(&phone), gone);
    let mut a = server.open(&alex);
    a.start(&kim);
    eventually("the registration is gone", || {
        server.registered().is_empty()
    });
    a.start(&kim);
    a.quiet();
    std::thread::sleep(SETTLE);
    assert_eq!(server.rung(&phone).len(), 1);
}

#[test]
fn a_refusal_by_apple_is_logged_without_the_token() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let phone = server.call_phone(&kim);
    let refused = FakeAnswer::Reason(403, "InvalidProviderToken".into());
    server.apple.answer(refused);
    let mut a = server.open(&alex);
    let call = a.start(&kim);
    let line = "refused a wake-up for a call: 403 InvalidProviderToken";
    eventually("the refusal in the log", || {
        server.running.log_lines().iter().any(|l| l.contains(line))
    });
    let log = server.running.log_lines().join("\n");
    for private in [
        call_token(&phone),
        call.to_string(),
        phone.id.to_string(),
        kim.user.to_string(),
    ] {
        assert!(!log.contains(&private), "{log}");
    }
}

#[test]
fn only_trail_with_the_right_app_registers_for_calls() {
    let server = start();
    let kim = server.user("kim");
    let phone = server.another(&kim);
    let good = "a1".repeat(32);
    let other_topic = |token: &str| {
        let topic = format!("{TOPIC}.voip");
        json!({ "token": token, "sandbox": true, "topic": topic })
    };
    let error = |status: u16, code: &str| (status, json!({ "error": code }));
    // The first thing that is wrong counts: app, then topic, then form.
    let forbidden = server.register(&kim, &other_topic("x"));
    assert_eq!(forbidden, error(403, "forbidden"));
    let wrong = server.register(&phone, &other_topic("x"));
    assert_eq!(wrong, error(409, "wrong_topic"));
    for token in ["a".repeat(31), "a".repeat(201), format!("../{good}")] {
        let answer = server.register(&phone, &call_push(&token));
        assert_eq!(answer, error(400, "bad_request"));
    }
    let answer = server.register(&phone, &json!({ "token": good }));
    assert_eq!(answer, error(400, "bad_request"));
    let body = call_push(&good).to_string();
    assert_eq!(server.send("PUT", "/api/v1/calls/push", None, &body).0, 401);
    assert!(server.registered().is_empty());

    assert_eq!(server.register(&phone, &call_push(&good)).0, 204);
    // Again, and from the same phone after it signed in anew.
    assert_eq!(server.register(&phone, &call_push(&good)).0, 204);
    assert_eq!(server.registered(), [phone.id]);
    let anew = server.another(&kim);
    let upper = call_push(&good.to_uppercase());
    assert_eq!(server.register(&anew, &upper).0, 204);
    assert_eq!(server.registered(), [anew.id]);
}

/// The phone got its app from Xcode instead, or the other way round: the way
/// it was registered by before is of no use any more.
#[test]
fn the_other_way_to_apple_replaces_the_former() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let phone = server.call_phone(&kim);
    server.apple.answer(FakeAnswer::Status(503));
    let mut a = server.open(&alex);
    a.start(&kim);
    server.wait_until_rung(&phone);
    let mut other = call_push(&call_token(&phone));
    other["sandbox"] = json!(false);
    assert_eq!(server.register(&phone, &other).0, 204);
    // The second try would come after a second.
    std::thread::sleep(Duration::from_secs(1) + SETTLE);
    assert_eq!(server.rung(&phone).len(), 1);
}

/// Apple no longer knows the phone by the way it was asked for. That says
/// nothing about the one registered meanwhile.
#[test]
fn a_registration_made_meanwhile_is_not_forgotten() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let phone = server.call_phone(&kim);
    let gone = FakeAnswer::Reason(400, "BadDeviceToken".into());
    let slowly = FakeAnswer::Slow(Duration::from_secs(1), gone.into());
    server.apple.answer(slowly);
    let mut a = server.open(&alex);
    a.start(&kim);
    server.wait_until_rung(&phone);
    let mut other = call_push(&call_token(&phone));
    other["sandbox"] = json!(false);
    assert_eq!(server.register(&phone, &other).0, 204);
    std::thread::sleep(Duration::from_secs(1) + SETTLE);
    assert_eq!(server.registered(), [phone.id]);
}

/// Somebody else signs in on the phone, while Apple is still being asked for
/// the former account.
#[test]
fn a_phone_of_another_account_rings_no_longer_for_the_former() {
    let server = start();
    let (alex, kim, sam) = (server.user("alex"), server.user("kim"), server.user("sam"));
    let phone = server.call_phone(&kim);
    server.apple.answer(FakeAnswer::Status(503));
    let mut a = server.open(&alex);
    let call = a.start(&kim);
    server.wait_until_rung(&phone);
    let anew = server.another(&sam);
    let token = call_push(&call_token(&phone));
    assert_eq!(server.register(&anew, &token).0, 204);
    assert_eq!(server.registered(), [anew.id]);
    server.apple.answer(FakeAnswer::Status(200));
    // The second try would come after a second.
    std::thread::sleep(Duration::from_secs(1) + SETTLE);
    assert_eq!(server.rung(&phone).len(), 1);
    // Nor does a new call for it.
    a.say(&ToServer::Hangup { call });
    let call = a.start(&kim);
    a.quiet();
    std::thread::sleep(SETTLE);
    assert_eq!(server.rung(&phone).len(), 1);
    a.say(&ToServer::Hangup { call });
    a.start(&sam);
    eventually("the phone rings for its account", || {
        server.rung(&phone).len() == 2
    });
}

#[test]
fn without_apple_or_calls_nobody_registers_for_calls() {
    for (with_calls, with_apple) in [(false, true), (true, false)] {
        let server = start_with(with_calls, with_apple);
        let (alex, kim) = (server.user("alex"), server.user("kim"));
        let phone = server.another(&kim);
        let answer = server.register(&phone, &call_push(&call_token(&phone)));
        assert_eq!(answer, (404, json!({ "error": "not_found" })));
        assert!(server.registered().is_empty());
        let answer = server.send("DELETE", "/api/v1/calls/push", Some(&phone.token), "");
        assert_eq!(answer.0, 204);
        if with_calls {
            // Connected devices ring all the same.
            let (mut a, mut b) = (server.open(&alex), server.open(&kim));
            talk(&mut a, &mut b, &kim);
        }
    }
}

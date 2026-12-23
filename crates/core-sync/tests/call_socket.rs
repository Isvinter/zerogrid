//! The connection for calls against the real test server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_sync::call::{CallSignal, EndReason, MAX_MESSAGE, ToDevice, ToServer};
use core_sync::call_socket::{CallReader, CallWriter, connect};
use core_sync::client::AccountClient;
use core_sync::error::SyncError;
use core_sync::sync_client::SyncClient;
use core_sync::wire::{AppKind, NewDevice, RedeemInvite, Session};
use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::config::Calls;
use zerogrid_server::testing::{self, RunningServer};

const LIMIT: Duration = Duration::from_secs(5);
const TURN_URL: &str = "turn:192.0.2.1:3478?transport=udp";

struct Server {
    running: RunningServer,
    _dir: TempDir,
}

fn start(with_calls: bool) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("turn-secret");
    std::fs::write(&secret, "SECRET-TURN-0123456789abcdef0123456789\n").unwrap();
    let config = Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        library: dir.path().join("library"),
        upload_key: zerogrid_server::new_key().unwrap(),
        keep_old_hours: 24,
        min_free_mb: 0,
        data: Some(dir.path().join("data")),
        public_url: None,
        apple: None,
        calls: with_calls.then(|| Calls {
            turn_url: TURN_URL.into(),
            turn_secret_file: secret,
        }),
    };
    Server {
        running: testing::spawn(config).unwrap(),
        _dir: dir,
    }
}

impl Server {
    fn user(&self, login: &str) -> Session {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let now = i64::try_from(now.as_millis()).unwrap();
        let accounts = self.running.accounts().unwrap();
        let code = accounts.add_user(login, login, now).unwrap();
        let device = NewDevice {
            name: "Laptop".into(),
            app: AppKind::Base,
        };
        let password = "correct horse".into();
        let client = AccountClient::new(&self.running.url).unwrap();
        let invite = RedeemInvite {
            code,
            password,
            device,
        };
        client.redeem_invite(&invite).unwrap()
    }

    fn open(&self, session: &Session) -> (CallReader, CallWriter) {
        let (mut reader, writer) = connect(&self.running.url, &session.token, LIMIT).unwrap();
        let welcome = ToDevice::Welcome { ringing: None };
        assert_eq!(reader.read(), Ok(welcome));
        (reader, writer)
    }
}

fn refused(address: &str, token: &str) -> SyncError {
    connect(address, token, LIMIT).err().unwrap()
}

#[test]
fn both_halves_work_at_once() {
    let server = start(true);
    let (anna, ben) = (server.user("anna"), server.user("ben"));
    let (mut anna_reads, mut anna_writes) = server.open(&anna);
    let (mut ben_reads, mut ben_writes) = server.open(&ben);
    let call = Uuid::now_v7();
    let to = ben.user.id;
    anna_writes.send(&ToServer::Start { call, to }).unwrap();
    let ToDevice::Incoming(incoming) = ben_reads.read().unwrap() else {
        panic!("nothing rings");
    };
    assert_eq!((incoming.call, incoming.from), (call, anna.user.id));
    ben_writes.send(&ToServer::Accept { call }).unwrap();
    let accepted = ToDevice::Accepted {
        call,
        replaces: None,
    };
    assert_eq!(anna_reads.read(), Ok(accepted.clone()));
    assert_eq!(ben_reads.read(), Ok(accepted));

    // Many messages both ways, while each half is busy.
    let signal = |n: u32| {
        let sdp = "x".repeat(20_000);
        serde_json::to_value(CallSignal::Offer { sdp, round: n }).unwrap()
    };
    let hears = move |mut reader: CallReader| {
        thread::spawn(move || {
            for n in 0..50 {
                let message = reader.read().unwrap();
                let payload = signal(n);
                assert_eq!(message, ToDevice::Signal { call, payload });
            }
            reader
        })
    };
    let (anna_hears, ben_hears) = (hears(anna_reads), hears(ben_reads));
    for n in 0..50 {
        let payload = signal(n);
        let message = ToServer::Signal { call, payload };
        anna_writes.send(&message).unwrap();
        ben_writes.send(&message).unwrap();
    }
    let mut anna_reads = anna_hears.join().unwrap();
    ben_hears.join().unwrap();

    // One that is too long is not sent, and nothing breaks.
    let payload = "x".repeat(MAX_MESSAGE).into();
    let long = ToServer::Signal { call, payload };
    assert_eq!(anna_writes.send(&long), Err(SyncError::TooLarge));
    anna_writes.send(&ToServer::Ping).unwrap();
    assert_eq!(anna_reads.read(), Ok(ToDevice::Pong));
    ben_writes.send(&ToServer::Hangup { call }).unwrap();
    let reason = EndReason::Hangup;
    assert_eq!(anna_reads.read(), Ok(ToDevice::Ended { call, reason }));
}

#[test]
fn closing_wakes_the_reader() {
    let server = start(true);
    let anna = server.user("anna");
    for by_drop in [false, true] {
        let (mut reader, writer) = server.open(&anna);
        let waits = thread::spawn(move || reader.read());
        thread::sleep(Duration::from_millis(100));
        let began = Instant::now();
        match by_drop {
            true => drop(writer),
            false => writer.close(),
        }
        assert_eq!(waits.join().unwrap(), Err(SyncError::Unreachable));
        assert!(began.elapsed() < Duration::from_secs(2));
    }
    // So does the end of the server.
    let (mut reader, _writer) = server.open(&anna);
    drop(server);
    assert_eq!(reader.read(), Err(SyncError::Unreachable));
}

#[test]
fn refusals_have_names() {
    let server = start(true);
    let url = server.running.url.clone();
    assert_eq!(refused(&url, "wrong"), SyncError::SignedOut);
    assert_eq!(refused(&url, "line\nbreak"), SyncError::SignedOut);
    let secure = url.replace("http://", "https://");
    assert_eq!(refused(&secure, "any"), SyncError::Unsupported);
    assert_eq!(refused("ftp://x", "any"), SyncError::BadAddress);
    let anna = server.user("anna");
    drop(server);
    assert_eq!(refused(&url, &anna.token), SyncError::Unreachable);

    let without = start(false);
    let ben = without.user("ben");
    let refusal = refused(&without.running.url, &ben.token);
    assert_eq!(refusal, SyncError::NotFound);
}

#[test]
fn connecting_has_a_limit() {
    // Takes the connection and says nothing, or a byte now and then.
    for drips in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        thread::spawn(move || {
            let (mut stream, _): (TcpStream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]);
            while !drips || stream.write_all(b"H").is_ok() {
                thread::sleep(Duration::from_millis(50));
            }
        });
        let began = Instant::now();
        let limit = Duration::from_millis(400);
        let refusal = connect(&address, "any", limit).err().unwrap();
        assert!(began.elapsed() < Duration::from_secs(2), "{refusal:?}");
        if !drips {
            assert_eq!(refusal, SyncError::Unreachable);
        }
    }
}

#[test]
fn an_unknown_message_is_passed_over() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!(
        "http://localhost:{}/",
        listener.local_addr().unwrap().port()
    );
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut socket = tungstenite::accept(stream).unwrap();
        for text in [
            r#"{"type":"news","call":1}"#,
            r#"{"type":"pong"}"#,
            "no message",
        ] {
            socket.send(tungstenite::Message::text(text)).unwrap();
        }
        let _ = socket.read();
    });
    let (mut reader, writer) = connect(&address, "any", LIMIT).unwrap();
    assert_eq!(reader.read(), Ok(ToDevice::Pong));
    assert_eq!(reader.read(), Err(SyncError::NotAServer));
    drop(writer);
    server.join().unwrap();
}

#[test]
fn the_relay_gives_access() {
    let server = start(true);
    let anna = server.user("anna");
    let client = SyncClient::new(&server.running.url, &anna.token).unwrap();
    let access = client.turn_access().unwrap();
    assert_eq!(access.urls, [TURN_URL]);
    assert_eq!(access.ttl_s, 7200);
    let client = SyncClient::new(&server.running.url, "wrong").unwrap();
    assert_eq!(client.turn_access(), Err(SyncError::SignedOut));

    let without = start(false);
    let ben = without.user("ben");
    let client = SyncClient::new(&without.running.url, &ben.token).unwrap();
    assert_eq!(client.turn_access(), Err(SyncError::NotFound));
}

/// Sends until the peer, which reads nothing, has blocked a message, and
/// returns how long that one took.
fn blocked(writer: &mut CallWriter) -> Duration {
    let signal = CallSignal::Candidate {
        sdp: "c".repeat(60_000),
        mid: None,
        index: 0,
    };
    let message = ToServer::Signal {
        call: Uuid::now_v7(),
        payload: serde_json::to_value(signal).unwrap(),
    };
    loop {
        let began = Instant::now();
        if let Err(error) = writer.send(&message) {
            assert_eq!(error, SyncError::Unreachable);
            return began.elapsed();
        }
    }
}

/// A connection to a peer that takes it and then reads no more.
fn to_a_deaf_peer() -> (CallReader, CallWriter, thread::JoinHandle<TcpStream>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let peer = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let kept = stream.try_clone().unwrap();
        tungstenite::accept(stream).unwrap();
        kept
    });
    let (reader, writer) = connect(&url, "token", LIMIT).unwrap();
    (reader, writer, peer)
}

#[test]
fn a_blocked_message_ends_in_time() {
    let (_reader, mut writer, peer) = to_a_deaf_peer();
    let _peer = peer.join().unwrap();
    let took = blocked(&mut writer);
    assert!(took > Duration::from_secs(4), "{took:?}");
    assert!(took < Duration::from_secs(7), "{took:?}");
}

#[test]
fn a_blocked_message_can_be_cut_off() {
    let (mut reader, mut writer, peer) = to_a_deaf_peer();
    let _peer = peer.join().unwrap();
    let cutter = writer.cutter();
    let cuts = thread::spawn(move || {
        thread::sleep(Duration::from_secs(1));
        cutter.cut();
    });
    let took = blocked(&mut writer);
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert_eq!(reader.read().unwrap_err(), SyncError::Unreachable);
    cuts.join().unwrap();
}

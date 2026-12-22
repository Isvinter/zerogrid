//! The sync client against the real test server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{Cursor, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use core_sync::client::AccountClient;
use core_sync::error::SyncError;
use core_sync::items::{Item, KIND_TRACK, PushOutcome, sha_hex};
use core_sync::sync_client::{SyncClient, UPLOAD_CHUNK};
use core_sync::wire::{AppKind, LiveReport, NewDevice, RedeemInvite, Session};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::testing::{self, RunningServer};

struct Server {
    running: RunningServer,
    dir: TempDir,
}

impl Server {
    fn start(data: bool) -> Server {
        let dir = tempfile::tempdir().unwrap();
        let config = Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: dir.path().join("library"),
            upload_key: zerogrid_server::new_key().unwrap(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: data.then(|| dir.path().join("data")),
            public_url: None,
            apple: None,
            calls: None,
        };
        Server {
            running: testing::spawn(config).unwrap(),
            dir,
        }
    }

    fn user(&self, login: &str) -> Session {
        let code = self
            .running
            .accounts()
            .unwrap()
            .add_user(login, login, now_ms())
            .unwrap();
        AccountClient::new(&self.running.url)
            .unwrap()
            .redeem_invite(&RedeemInvite {
                code,
                password: "correct horse".into(),
                device: NewDevice {
                    name: "first".into(),
                    app: AppKind::Base,
                },
            })
            .unwrap()
    }

    fn client(&self, session: &Session) -> SyncClient {
        SyncClient::new(&self.running.url, &session.token).unwrap()
    }

    fn stored(&self, session: &Session, sha: &[u8; 32]) -> PathBuf {
        let hex = sha_hex(sha);
        self.dir
            .path()
            .join("data/files")
            .join(session.user.id.to_string())
            .join(&hex[..2])
            .join(hex)
    }
}

fn now_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

fn item(n: u128, updated_at_ms: i64) -> Item {
    Item {
        kind: KIND_TRACK.into(),
        id: Uuid::from_u128(n),
        parent: None,
        updated_at_ms,
        deleted: false,
        format: 1,
        data: serde_json::json!({"name": format!("Round {n}")}),
        files: vec![],
    }
}

fn bytes(len: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * 7 + i / 251) % 256) as u8).collect()
}

fn sha(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn no_cancel() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn push_and_changes_round_trip() {
    let server = Server::start(true);
    let session = server.user("alex");
    let client = server.client(&session);
    assert!(client.status().unwrap().sync);

    let now = now_ms();
    let fine = item(1, now - 1000);
    let ahead = item(2, now + 3 * 24 * 3600 * 1000);
    let results = client.push(&[fine.clone(), ahead]).unwrap();
    assert_eq!(results.len(), 2);
    assert!(matches!(results[0], PushOutcome::Accepted { .. }));
    // A refused entry is an answer, not a failure of the call.
    assert!(matches!(&results[1], PushOutcome::Rejected { reason } if reason == "clock_ahead"));

    let older = item(1, now - 5000);
    let results = client.push(&[older]).unwrap();
    assert!(matches!(results[0], PushOutcome::Stale { .. }));

    let changes = client.changes(0).unwrap();
    assert!(!changes.more);
    assert_eq!(changes.items.len(), 1);
    assert_eq!(changes.items[0].item, fine);
    assert_eq!(client.changes(changes.next).unwrap().items.len(), 0);
}

#[test]
fn changes_follow_pages() {
    let server = Server::start(true);
    let session = server.user("alex");
    let client = server.client(&session);
    let now = now_ms() - 1000;
    for batch in 0..5u128 {
        let items: Vec<Item> = (0..90).map(|i| item(batch * 90 + i + 1, now)).collect();
        client.push(&items).unwrap();
    }
    let mut since = 0;
    let mut calls = 0;
    let mut total = 0;
    loop {
        let page = client.changes(since).unwrap();
        calls += 1;
        total += page.items.len();
        since = page.next;
        if !page.more {
            break;
        }
    }
    assert_eq!((calls, total), (3, 450));
}

#[test]
fn upload_resumes_after_cancel() {
    let server = Server::start(true);
    let session = server.user("alex");
    let client = server.client(&session);
    let data = bytes(10 << 20);
    let sha = sha(&data);

    let cancel = no_cancel();
    let mut first = Vec::new();
    let result = client.upload(
        &sha,
        data.len() as u64,
        &mut Cursor::new(&data),
        &cancel,
        &mut |done, total| {
            first.push((done, total));
            cancel.store(true, Ordering::Relaxed);
        },
    );
    assert_eq!(result.unwrap_err(), SyncError::Cancelled);
    assert_eq!(first, vec![(UPLOAD_CHUNK as u64, data.len() as u64)]);

    let cancel = no_cancel();
    let mut second = Vec::new();
    client
        .upload(
            &sha,
            data.len() as u64,
            &mut Cursor::new(&data),
            &cancel,
            &mut |done, total| second.push((done, total)),
        )
        .unwrap();
    assert!(second[0].0 >= 4 << 20, "{second:?}");
    assert_eq!(second.last(), Some(&(data.len() as u64, data.len() as u64)));

    let part = server.dir.path().join("got.part");
    client
        .download(&sha, data.len() as u64, &part, &no_cancel(), &mut |_, _| {})
        .unwrap();
    assert_eq!(fs::read(&part).unwrap(), data);
}

#[test]
fn upload_of_a_known_file_sends_nothing() {
    let server = Server::start(true);
    let session = server.user("alex");
    let client = server.client(&session);
    let data = bytes(100_000);
    let sha = sha(&data);
    let upload = |progress: &mut Vec<(u64, u64)>| {
        client.upload(
            &sha,
            data.len() as u64,
            &mut Cursor::new(&data),
            &no_cancel(),
            &mut |done, total| progress.push((done, total)),
        )
    };
    let mut progress = Vec::new();
    upload(&mut progress).unwrap();
    assert!(!progress.is_empty());

    let puts_before = put_lines(&server);
    let mut progress = Vec::new();
    upload(&mut progress).unwrap();
    assert!(progress.is_empty());
    assert_eq!(put_lines(&server), puts_before);
}

fn put_lines(server: &Server) -> usize {
    server
        .running
        .log_lines()
        .iter()
        .filter(|line| line.contains(" PUT "))
        .count()
}

#[test]
fn download_resumes_from_the_part() {
    let server = Server::start(true);
    let session = server.user("alex");
    let client = server.client(&session);
    let data = bytes(300_000);
    let sha = sha(&data);
    client
        .upload(
            &sha,
            data.len() as u64,
            &mut Cursor::new(&data),
            &no_cancel(),
            &mut |_, _| {},
        )
        .unwrap();

    let part = server.dir.path().join("half.part");
    fs::write(&part, &data[..150_000]).unwrap();
    let mut first = None;
    client
        .download(
            &sha,
            data.len() as u64,
            &part,
            &no_cancel(),
            &mut |done, _| {
                first.get_or_insert(done);
            },
        )
        .unwrap();
    assert_eq!(fs::read(&part).unwrap(), data);
    assert!(first.unwrap() > 150_000);
    assert!(
        server
            .running
            .log_lines()
            .iter()
            .any(|line| line.contains(" GET /api/v1/files/") && line.contains(" 206 ")),
        "{:?}",
        server.running.log_lines()
    );

    // A part longer than the file is dropped and fetched anew.
    fs::write(&part, bytes(400_000)).unwrap();
    client
        .download(&sha, data.len() as u64, &part, &no_cancel(), &mut |_, _| {})
        .unwrap();
    assert_eq!(fs::read(&part).unwrap(), data);

    // A complete part needs no request.
    let gets = server
        .running
        .log_lines()
        .iter()
        .filter(|line| line.contains(" GET /api/v1/files/"))
        .count();
    client
        .download(&sha, data.len() as u64, &part, &no_cancel(), &mut |_, _| {})
        .unwrap();
    let after = server
        .running
        .log_lines()
        .iter()
        .filter(|line| line.contains(" GET /api/v1/files/"))
        .count();
    assert_eq!(gets, after);
}

#[test]
fn download_stops_on_cancel_and_keeps_the_part() {
    let server = Server::start(true);
    let session = server.user("alex");
    let client = server.client(&session);
    let data = bytes(500_000);
    let sha = sha(&data);
    client
        .upload(
            &sha,
            data.len() as u64,
            &mut Cursor::new(&data),
            &no_cancel(),
            &mut |_, _| {},
        )
        .unwrap();
    let part = server.dir.path().join("c.part");
    let cancel = no_cancel();
    let err = client
        .download(&sha, data.len() as u64, &part, &cancel, &mut |_, _| {
            cancel.store(true, Ordering::Relaxed);
        })
        .unwrap_err();
    assert_eq!(err, SyncError::Cancelled);
    let kept = fs::read(&part).unwrap();
    assert!(!kept.is_empty() && kept.len() < data.len());
    assert_eq!(kept, data[..kept.len()]);
}

#[test]
fn damaged_download_is_refused() {
    let server = Server::start(true);
    let session = server.user("alex");
    let client = server.client(&session);
    let data = bytes(70_000);
    let sha = sha(&data);
    client
        .upload(
            &sha,
            data.len() as u64,
            &mut Cursor::new(&data),
            &no_cancel(),
            &mut |_, _| {},
        )
        .unwrap();
    let mut damaged = data.clone();
    damaged[1234] ^= 0xff;
    fs::write(server.stored(&session, &sha), damaged).unwrap();

    let part = server.dir.path().join("bad.part");
    let err = client
        .download(&sha, data.len() as u64, &part, &no_cancel(), &mut |_, _| {})
        .unwrap_err();
    assert_eq!(err, SyncError::ChecksumMismatch);
    assert!(!part.exists());
}

#[test]
fn wrong_local_bytes_are_refused() {
    let server = Server::start(true);
    let session = server.user("alex");
    let client = server.client(&session);
    let data = bytes(50_000);
    let sha = sha(&data);
    let mut other = data.clone();
    other[10] ^= 1;
    let err = client
        .upload(
            &sha,
            other.len() as u64,
            &mut Cursor::new(&other),
            &no_cancel(),
            &mut |_, _| {},
        )
        .unwrap_err();
    assert_eq!(err, SyncError::ChecksumMismatch);

    // A source shorter than announced is a local problem.
    let err = client
        .upload(
            &sha,
            data.len() as u64,
            &mut Cursor::new(&data[..100]),
            &no_cancel(),
            &mut |_, _| {},
        )
        .unwrap_err();
    assert_eq!(err, SyncError::LocalFile);
}

#[test]
fn signed_out_token() {
    let server = Server::start(true);
    let client = SyncClient::new(&server.running.url, "not-a-token").unwrap();
    assert_eq!(client.changes(0).unwrap_err(), SyncError::SignedOut);
    assert_eq!(client.push(&[]).unwrap_err(), SyncError::SignedOut);
}

#[test]
fn another_user_cannot_fetch_a_file() {
    let server = Server::start(true);
    let alex = server.user("alex");
    let kim = server.user("kim");
    let data = bytes(1000);
    let sha = sha(&data);
    server
        .client(&alex)
        .upload(
            &sha,
            1000,
            &mut Cursor::new(&data),
            &no_cancel(),
            &mut |_, _| {},
        )
        .unwrap();
    let part = server.dir.path().join("kim.part");
    let err = server
        .client(&kim)
        .download(&sha, 1000, &part, &no_cancel(), &mut |_, _| {})
        .unwrap_err();
    assert_eq!(err, SyncError::NotFound);
    assert!(!part.exists());
}

#[test]
fn server_without_data() {
    let server = Server::start(false);
    let client = SyncClient::new(&server.running.url, "any").unwrap();
    assert_eq!(client.changes(0).unwrap_err(), SyncError::AccountsOff);
    assert_eq!(client.push(&[]).unwrap_err(), SyncError::AccountsOff);
    assert_eq!(
        client
            .upload(
                &[0; 32],
                1,
                &mut Cursor::new(vec![0u8]),
                &no_cancel(),
                &mut |_, _| {}
            )
            .unwrap_err(),
        SyncError::AccountsOff
    );
}

#[test]
fn stopped_server_is_unreachable() {
    let server = Server::start(true);
    let session = server.user("alex");
    let client = server.client(&session);
    server.running.stop();
    assert_eq!(client.changes(0).unwrap_err(), SyncError::Unreachable);
}

#[test]
fn debug_hides_the_token() {
    let server = Server::start(true);
    let client = SyncClient::new(&server.running.url, "secret-token-value").unwrap();
    let text = format!("{client:?}");
    assert!(!text.contains("secret-token-value"));
    assert!(!text.contains("127.0.0.1"));
    assert_eq!(SyncClient::new("", "x").unwrap_err(), SyncError::BadAddress);
}

/// A server that answers every request by `answer(method, path)`: (status, body).
fn fake(answer: fn(&str, &str) -> (u16, &'static str)) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                if stream.read(&mut byte).unwrap_or(0) == 0 {
                    break;
                }
                head.push(byte[0]);
            }
            let head = String::from_utf8_lossy(&head).to_string();
            let length = head
                .lines()
                .find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(str::to_owned)
                })
                .and_then(|v| v.trim().parse::<usize>().ok())
                .unwrap_or(0);
            let mut body = vec![0u8; length];
            let _ = stream.read_exact(&mut body);
            let mut words = head.split_whitespace();
            let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
            let (status, text) = answer(method, path);
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    url
}

#[test]
fn server_without_sync_is_told_apart() {
    let url = fake(|_, _| (404, r#"{"error":"not_found"}"#));
    let client = SyncClient::new(&url, "t").unwrap();
    assert_eq!(client.changes(0).unwrap_err(), SyncError::NoSync);
    assert_eq!(client.push(&[]).unwrap_err(), SyncError::NoSync);
    // Only a file route may say that a file is not there.
    let part = tempfile::tempdir().unwrap().path().join("x.part");
    assert_eq!(
        client
            .download(&[1; 32], 5, &part, &no_cancel(), &mut |_, _| {})
            .unwrap_err(),
        SyncError::NotFound
    );
}

#[test]
fn status_codes_map() {
    let url = fake(|_, path| match path {
        "/api/v1/files" => (507, r#"{"error":"no_space"}"#),
        "/api/v1/sync/changes?since=0" => (413, r#"{"error":"too_large"}"#),
        _ => (403, r#"{"error":"disabled"}"#),
    });
    let client = SyncClient::new(&url, "t").unwrap();
    let source = &mut Cursor::new(vec![0u8; 5]);
    let upload = client.upload(&[1; 32], 5, source, &no_cancel(), &mut |_, _| {});
    assert_eq!(upload.unwrap_err(), SyncError::ServerFull);
    assert_eq!(client.changes(0).unwrap_err(), SyncError::TooLarge);
    assert_eq!(client.changes(1).unwrap_err(), SyncError::Disabled);
}

#[test]
fn wrong_offset_is_followed_only_three_times() {
    let url = fake(|method, _| match method {
        "PUT" => (409, r#"{"error":"wrong_offset","received":0}"#),
        _ => (200, r#"{"received":0,"complete":false}"#),
    });
    let client = SyncClient::new(&url, "t").unwrap();
    let source = &mut Cursor::new(vec![0u8; 5]);
    let result = client.upload(&[1; 32], 5, source, &no_cancel(), &mut |_, _| {});
    assert_eq!(result.unwrap_err(), SyncError::Server(409));
}

#[test]
fn empty_file_downloads_to_an_empty_part() {
    let server = Server::start(true);
    let session = server.user("alex");
    let client = server.client(&session);
    let empty = sha(&[]);
    client
        .upload(
            &empty,
            0,
            &mut Cursor::new(Vec::new()),
            &no_cancel(),
            &mut |_, _| {},
        )
        .unwrap();
    let part = server.dir.path().join("empty.part");
    client
        .download(&empty, 0, &part, &no_cancel(), &mut |_, _| {})
        .unwrap();
    assert_eq!(fs::read(&part).unwrap(), Vec::<u8>::new());
}

#[test]
fn unsatisfiable_resume_starts_the_file_over() {
    // The server's file is shorter than the part: no range can follow it.
    let url = fake(|method, _| match method {
        "GET" => (416, r#"{"error":"range_not_satisfiable"}"#),
        _ => (404, r#"{"error":"not_found"}"#),
    });
    let client = SyncClient::new(&url, "t").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let part = dir.path().join("long.part");
    fs::write(&part, bytes(10)).unwrap();
    let err = client
        .download(&[1; 32], 20, &part, &no_cancel(), &mut |_, _| {})
        .unwrap_err();
    assert_eq!(err, SyncError::ChecksumMismatch);
    assert!(!part.exists());
}

/// A server that answers each request with `answer` as it is and closes the connection.
fn raw(answer: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) > 0 {
                head.push(byte[0]);
            }
            let _ = stream.write_all(answer);
        }
    });
    url
}

#[test]
fn a_file_of_another_size_than_named_is_damaged() {
    let server = Server::start(true);
    let session = server.user("alex");
    let client = server.client(&session);
    let data = bytes(13);
    let sha = sha(&data);
    client
        .upload(
            &sha,
            13,
            &mut Cursor::new(&data),
            &no_cancel(),
            &mut |_, _| {},
        )
        .unwrap();
    let part = server.dir.path().join("named.part");
    for size in [0, 5, 5000] {
        // From the start, and going on after a part of it.
        for have in [0, 4, 13] {
            fs::write(&part, &data[..have]).unwrap();
            let err = client
                .download(&sha, size, &part, &no_cancel(), &mut |_, _| {})
                .unwrap_err();
            assert_eq!(err, SyncError::ChecksumMismatch, "{size} {have}");
            assert!(!part.exists(), "{size} {have}");
        }
    }
}

#[test]
fn only_a_whole_answer_tells_that_a_file_is_too_short() {
    let cases: [(&[u8], SyncError); 5] = [
        (
            b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nabcd",
            SyncError::ChecksumMismatch,
        ),
        (
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nabcd\r\n0\r\n\r\n",
            SyncError::ChecksumMismatch,
        ),
        // Broken off.
        (
            b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\n\r\nabcd",
            SyncError::Unreachable,
        ),
        (
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nabcd\r\n",
            SyncError::Unreachable,
        ),
        // Nobody can tell.
        (b"HTTP/1.1 200 OK\r\n\r\nabcd", SyncError::Unreachable),
    ];
    let dir = tempfile::tempdir().unwrap();
    for (n, (answer, expected)) in cases.into_iter().enumerate() {
        let client = SyncClient::new(&raw(answer), "t").unwrap();
        let part = dir.path().join(format!("{n}.part"));
        let err = client
            .download(&[1; 32], 20, &part, &no_cancel(), &mut |_, _| {})
            .unwrap_err();
        assert_eq!(err, expected, "{n}");
        // What came before the connection broke is kept.
        assert_eq!(part.exists(), expected == SyncError::Unreachable, "{n}");
    }
}

fn live_report(share: Uuid, to: Uuid) -> LiveReport {
    LiveReport {
        share,
        recipients: vec![to],
        lat: 51.5,
        lon: 13.25,
        accuracy_m: Some(4.0),
        course_deg: None,
        age_ms: 1000,
        ends_in_s: None,
    }
}

#[test]
fn a_live_position_goes_to_the_recipient_and_ends() {
    let server = Server::start(true);
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let (from, to) = (server.client(&alex), server.client(&kim));
    let share = Uuid::now_v7();
    from.live_report(&live_report(share, kim.user.id)).unwrap();
    let seen = to.live_seen().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!((seen[0].user, seen[0].lat), (alex.user.id, 51.5));
    assert!(from.live_seen().unwrap().is_empty());
    from.live_end(share).unwrap();
    assert!(to.live_seen().unwrap().is_empty());
    // A late report is refused, with its own error.
    assert_eq!(
        from.live_report(&live_report(share, kim.user.id)),
        Err(SyncError::LiveEnded)
    );
}

#[test]
fn a_live_position_without_a_recipient_is_refused() {
    let server = Server::start(true);
    let alex = server.user("alex");
    let report = live_report(Uuid::now_v7(), Uuid::now_v7());
    assert_eq!(
        server.client(&alex).live_report(&report),
        Err(SyncError::NoRecipient)
    );
}

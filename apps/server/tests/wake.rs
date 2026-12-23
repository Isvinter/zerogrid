//! Waking the iPhone of a recipient through a stand-in for Apple, and the
//! preview the woken phone fetches.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use core_sync::chat::chat_id;
use core_sync::error::SyncError;
use core_sync::items::{FileRef, Item, KIND_CHAT_STATE, KIND_MESSAGE, KIND_MESSAGE_PART, sha_hex};
use core_sync::sync_client::SyncClient;
use core_sync::wire::{AppKind, Login, NewDevice, PushDevice, RedeemInvite, WakePreview};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::config::{ApnsHosts, Apple};
use zerogrid_server::testing::{self, ApnsRequest, FakeAnswer, FakeApple, RunningServer};

const TOPIC: &str = "de.zeibig.zerogrid.trail";
const PASSWORD: &str = "correct horse";
const DAY_MS: i64 = 24 * 3600 * 1000;
/// Long enough for a wake-up that would come to have come.
const SETTLE: Duration = Duration::from_millis(500);

/// Fields drop in this order: the server before the stand-in it calls.
struct Server {
    url: String,
    running: RunningServer,
    apple: Option<FakeApple>,
    dir: TempDir,
}

/// An account with a Base device, from which it writes.
struct User {
    id: Uuid,
    login: String,
    token: String,
}

/// A Trail device of an account, registered to be woken.
struct Phone {
    token: String,
    device: Uuid,
    apns: String,
    key: String,
}

struct Answer {
    status: u16,
    bytes: Vec<u8>,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes).unwrap_or(Value::Null)
    }
}

fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(since.as_millis()).unwrap()
}

/// `n` random bytes as lower-case hex.
fn random_hex(n: usize) -> String {
    let mut bytes = vec![0u8; n];
    getrandom::fill(&mut bytes).unwrap();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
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

fn start_with(with_apple: bool) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let apple = with_apple.then(|| FakeApple::start().unwrap());
    let config = Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        library: dir.path().join("library"),
        upload_key: zerogrid_server::new_key().unwrap(),
        keep_old_hours: 24,
        min_free_mb: 0,
        data: Some(dir.path().join("data")),
        public_url: None,
        apple: apple.as_ref().map(|fake| Apple {
            key_file: key_file(&dir),
            key_id: "KEYID12345".into(),
            team_id: "TEAMID6789".into(),
            topic: TOPIC.into(),
            hosts: ApnsHosts {
                production: fake.url.clone(),
                sandbox: fake.url.clone(),
            },
        }),
        calls: None,
    };
    let running = testing::spawn(config).unwrap();
    // Short pauses, so that tests of retries are quick.
    testing::set_wake_retries(&running, [Duration::from_millis(50); 3]);
    Server {
        url: running.url.clone(),
        running,
        apple,
        dir,
    }
}

fn start() -> Server {
    start_with(true)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into()
}

impl Server {
    fn fake(&self) -> &FakeApple {
        self.apple.as_ref().unwrap()
    }

    fn send(&self, method: &str, path: &str, token: Option<&str>, body: &[u8]) -> Answer {
        let url = format!("{}{}", self.url, path.trim_start_matches('/'));
        let auth = token.map(|token| format!("Bearer {token}"));
        let agent = agent();
        let response = match method {
            "GET" | "DELETE" => {
                let mut req = if method == "GET" {
                    agent.get(&url)
                } else {
                    agent.delete(&url)
                };
                if let Some(auth) = &auth {
                    req = req.header("Authorization", auth);
                }
                req.call()
            }
            _ => {
                let mut req = if method == "POST" {
                    agent.post(&url)
                } else {
                    agent.put(&url)
                };
                if let Some(auth) = &auth {
                    req = req.header("Authorization", auth);
                }
                req.send(body)
            }
        }
        .unwrap();
        let status = response.status().as_u16();
        Answer {
            status,
            bytes: response.into_body().read_to_vec().unwrap(),
        }
    }

    fn user(&self, login: &str, display: &str) -> User {
        let accounts = self.running.accounts().unwrap();
        let code = accounts.add_user(login, display, now_ms()).unwrap();
        let session = accounts
            .redeem_invite(
                &RedeemInvite {
                    code,
                    password: PASSWORD.into(),
                    device: NewDevice {
                        name: "Laptop".into(),
                        app: AppKind::Base,
                    },
                },
                now_ms(),
            )
            .unwrap();
        User {
            id: session.user.id,
            login: login.into(),
            token: session.token,
        }
    }

    /// A new Trail device of `user`, not registered yet.
    fn trail(&self, user: &User) -> Phone {
        let session = self
            .running
            .accounts()
            .unwrap()
            .login(
                &Login {
                    login: user.login.clone(),
                    password: PASSWORD.into(),
                    device: NewDevice {
                        name: "iPhone".into(),
                        app: AppKind::Trail,
                    },
                },
                now_ms(),
            )
            .unwrap();
        Phone {
            token: session.token,
            device: session.device.id,
            apns: random_hex(32),
            key: random_hex(32),
        }
    }

    /// A new Trail device of `user`, registered to be woken.
    fn phone(&self, user: &User) -> Phone {
        let phone = self.trail(user);
        let answer = self.register(&phone.token, &device_body(&phone.apns, &phone.key));
        assert_eq!(answer.status, 204, "{:?}", answer.json());
        phone
    }

    fn register(&self, token: &str, body: &Value) -> Answer {
        self.send(
            "PUT",
            "/api/v1/push",
            Some(token),
            body.to_string().as_bytes(),
        )
    }

    fn push(&self, token: &str, item: &Item) -> Value {
        let body = json!({ "items": [item] }).to_string();
        let answer = self.send("POST", "/api/v1/sync/items", Some(token), body.as_bytes());
        assert_eq!(answer.status, 200);
        answer.json()["results"][0].clone()
    }

    /// Sends a new message and checks it was taken.
    fn write(&self, item: &Item, from: &User) {
        let result = self.push(&from.token, item);
        assert_eq!(result["status"], "accepted", "{result}");
    }

    fn preview(&self, key: Option<&str>, wake: &str) -> Answer {
        self.send("GET", &format!("/api/v1/push/preview/{wake}"), key, b"")
    }

    /// The requests that reached Apple for `phone`.
    fn calls(&self, phone: &Phone) -> Vec<ApnsRequest> {
        self.fake()
            .requests()
            .into_iter()
            .filter(|r| r.token() == phone.apns)
            .collect()
    }

    /// Waits for the `n`-th request for `phone` and returns its wake number.
    fn woken(&self, phone: &Phone, n: usize) -> String {
        eventually("a wake-up for the phone", || self.calls(phone).len() >= n);
        wake_of(&self.calls(phone)[n - 1])
    }

    fn db(&self) -> Connection {
        Connection::open(self.dir.path().join("data").join("zerogrid.sqlite")).unwrap()
    }

    fn registrations(&self) -> i64 {
        self.db()
            .query_row("SELECT COUNT(*) FROM push_devices", [], |r| r.get(0))
            .unwrap()
    }
}

fn device_body(token: &str, key: &str) -> Value {
    json!({ "token": token, "sandbox": true, "topic": TOPIC, "preview_key": key })
}

fn wake_of(request: &ApnsRequest) -> String {
    let body: Value = serde_json::from_slice(&request.body).unwrap();
    body["wake"].as_str().unwrap().to_string()
}

/// Waits until `check` holds, for at most ten seconds.
fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A message of `from` to `to`, as a device sends it.
fn message(from: &User, to: &User, text: &str, attachment: Value) -> Item {
    let at = now_ms();
    Item {
        kind: KIND_MESSAGE.into(),
        id: Uuid::now_v7(),
        parent: None,
        updated_at_ms: at,
        deleted: false,
        format: if attachment.is_null() { 1 } else { 2 },
        data: json!({
            "chat": chat_id(from.id, to.id), "from": from.id, "peer": to.id,
            "sent_at_ms": at, "text": text, "attachment": attachment,
        }),
        files: Vec::new(),
    }
}

fn file(role: &str, content: &[u8]) -> FileRef {
    FileRef {
        role: role.into(),
        sha256: sha_hex(&Sha256::digest(content).into()),
        size: content.len() as u64,
        present: false,
    }
}

fn tour(name: &str) -> Value {
    json!({"type": "tour", "name": name, "activity": "hike", "started_at_ms": now_ms(),
        "ended_at_ms": now_ms(), "stats": null, "sections": [], "values": null, "parts": 1})
}

fn point(name: &str) -> Value {
    json!({"type": "point", "lat": 47.5432, "lon": 11.5678, "name": name, "address": "Weg 1"})
}

fn live(begins: bool, share: Uuid) -> Value {
    json!({"type": "live", "share": share, "begins": begins, "until_ms": null})
}

fn deletion(item: &Item) -> Item {
    let mut item = item.clone();
    item.deleted = true;
    item.updated_at_ms = now_ms() + 1;
    item.data = Value::Null;
    item.files.clear();
    item
}

#[test]
fn a_new_message_wakes_the_other_member() {
    let server = start();
    let alex = server.user("alex", "Alex");
    let kim = server.user("kim", "Kim");
    let sam = server.user("sam", "Sam");
    let alex_phone = server.phone(&alex);
    let (kim_phone, kim_tablet) = (server.phone(&kim), server.phone(&kim));
    let sam_phone = server.phone(&sam);

    server.write(&message(&alex, &kim, "Hallo", Value::Null), &alex);

    server.woken(&kim_phone, 1);
    server.woken(&kim_tablet, 1);
    std::thread::sleep(SETTLE);
    assert_eq!(server.calls(&kim_phone).len(), 1);
    assert_eq!(server.calls(&kim_tablet).len(), 1);
    assert!(server.calls(&alex_phone).is_empty());
    assert!(server.calls(&sam_phone).is_empty());
}

#[test]
fn live_begin_and_end_wake() {
    let server = start();
    let (alex, kim) = (server.user("alex", "Alex"), server.user("kim", "Kim"));
    let phone = server.phone(&kim);
    let share = Uuid::now_v7();

    server.write(&message(&alex, &kim, "", live(true, share)), &alex);
    let begun = server.woken(&phone, 1);
    server.write(&message(&alex, &kim, "", live(false, share)), &alex);
    let ended = server.woken(&phone, 2);

    let kind = |wake: &str| server.preview(Some(&phone.key), wake).json()["attachment"].clone();
    assert_eq!(kind(&begun), "live");
    assert_eq!(kind(&ended), "live_end");
}

#[test]
fn nothing_else_wakes() {
    let server = start();
    let (alex, kim) = (server.user("alex", "Alex"), server.user("kim", "Kim"));
    let phone = server.phone(&kim);
    let mut sent = message(&alex, &kim, "Runde", tour("Runde"));
    sent.files = vec![file("points", b"points")];
    server.write(&sent, &alex);
    server.woken(&phone, 1);

    // The same message again.
    server.write(&sent, &alex);
    // Kim reads the chat.
    let state = Item {
        kind: KIND_CHAT_STATE.into(),
        id: Uuid::now_v7(),
        parent: None,
        updated_at_ms: now_ms(),
        deleted: false,
        format: 1,
        data: json!({"chat": chat_id(alex.id, kim.id), "read_until_ms": now_ms()}),
        files: Vec::new(),
    };
    assert_eq!(server.push(&kim.token, &state)["status"], "accepted");
    // A photo of the tour.
    let photo = Item {
        kind: KIND_MESSAGE_PART.into(),
        id: Uuid::now_v7(),
        parent: Some(sent.id),
        updated_at_ms: now_ms(),
        deleted: false,
        format: 1,
        data: json!({
            "kind": "photo", "source": "camera", "time_ms": now_ms(), "lat": null, "lon": null,
            "section_id": null, "text": null, "transcribed": false, "original_name": null,
            "created_at_ms": now_ms(), "ext": "jpg",
        }),
        files: vec![file("file", b"photo")],
    };
    server.write(&photo, &alex);
    // The file of the tour arrives and is delivered.
    let sha = file("points", b"points").sha256;
    let begin = json!({"sha256": sha, "size": 6}).to_string();
    let path = format!("/api/v1/files/{sha}");
    let token = Some(alex.token.as_str());
    assert_eq!(
        server
            .send("POST", "/api/v1/files", token, begin.as_bytes())
            .status,
        200
    );
    let put = server.send("PUT", &format!("{path}?offset=0"), token, b"points");
    assert_eq!(put.status, 200);
    let commit = server.send("POST", &format!("{path}/commit"), token, b"");
    assert_eq!(commit.status, 204);
    let got = server.send("GET", &path, Some(&kim.token), b"");
    assert_eq!(got.status, 200, "the file reached kim");
    // Both delete their copy.
    assert_eq!(
        server.push(&kim.token, &deletion(&sent))["status"],
        "accepted"
    );
    assert_eq!(
        server.push(&alex.token, &deletion(&sent))["status"],
        "accepted"
    );

    std::thread::sleep(SETTLE);
    assert_eq!(server.calls(&phone).len(), 1);
}

#[test]
fn disabled_and_removed_devices_are_not_woken() {
    let server = start();
    let alex = server.user("alex", "Alex");
    let (kim, sam, lou) = (
        server.user("kim", "Kim"),
        server.user("sam", "Sam"),
        server.user("lou", "Lou"),
    );
    let (kim_phone, kim_old) = (server.phone(&kim), server.phone(&kim));

    // A removed device takes its registration along.
    let removed = server.send(
        "DELETE",
        &format!("/api/v1/devices/{}", kim_old.device),
        Some(&kim.token),
        b"",
    );
    assert_eq!(removed.status, 204);
    server.write(&message(&alex, &kim, "Hallo", Value::Null), &alex);
    server.woken(&kim_phone, 1);

    // Disabled or removed while a wake-up waits for its next try.
    testing::set_wake_retries(&server.running, [Duration::from_millis(400); 3]);
    let sam_phone = server.phone(&sam);
    let lou_phone = server.phone(&lou);
    for phone in [&sam_phone, &lou_phone] {
        server
            .fake()
            .answer_for(&phone.apns, FakeAnswer::Status(503));
    }
    server.write(&message(&alex, &sam, "Hallo", Value::Null), &alex);
    server.write(&message(&alex, &lou, "Hallo", Value::Null), &alex);
    server.woken(&sam_phone, 1);
    server.woken(&lou_phone, 1);
    let accounts = server.running.accounts().unwrap();
    accounts.set_disabled("sam", true).unwrap();
    let gone = server.send(
        "DELETE",
        &format!("/api/v1/devices/{}", lou_phone.device),
        Some(&lou.token),
        b"",
    );
    assert_eq!(gone.status, 204);
    std::thread::sleep(Duration::from_millis(1500));

    assert_eq!(server.calls(&kim_phone).len(), 1);
    assert!(server.calls(&kim_old).is_empty());
    assert_eq!(server.calls(&sam_phone).len(), 1);
    assert_eq!(server.calls(&lou_phone).len(), 1);
}

#[test]
fn the_wake_is_not_the_message() {
    let server = start();
    let (alex, kim) = (server.user("alex", "Alex Berg"), server.user("kim", "Kim"));
    let phone = server.phone(&kim);
    let first = message(&alex, &kim, "Bin am Parkplatz", Value::Null);
    let second = message(&alex, &kim, "Komme gleich", Value::Null);
    server.write(&first, &alex);
    let one = server.woken(&phone, 1);
    server.write(&second, &alex);
    let two = server.woken(&phone, 2);

    assert_ne!(one, two);
    let chat = chat_id(alex.id, kim.id);
    for (wake, sent) in [(&one, &first), (&two, &second)] {
        assert_eq!(wake.len(), 32);
        assert!(wake.bytes().all(|b| b.is_ascii_hexdigit()), "{wake}");
        assert_ne!(*wake, sent.id.simple().to_string());
    }
    for request in server.calls(&phone) {
        let body = String::from_utf8(request.body.clone()).unwrap();
        for secret in ["Alex", "alex", "Parkplatz", "Komme", "Kim"] {
            assert!(!body.contains(secret), "{secret} in {body}");
        }
        for id in [alex.id, kim.id, chat, first.id, second.id] {
            assert!(!body.contains(&id.to_string()), "{body}");
            assert!(!body.contains(&id.simple().to_string()), "{body}");
        }
    }
}

#[test]
fn a_hanging_apple_delays_nobody() {
    let server = start();
    let alex = server.user("alex", "Alex");
    let (kim, sam) = (server.user("kim", "Kim"), server.user("sam", "Sam"));
    let (kim_phone, sam_phone) = (server.phone(&kim), server.phone(&sam));
    server.fake().answer_for(&kim_phone.apns, FakeAnswer::Hang);

    let begun = Instant::now();
    server.write(&message(&alex, &kim, "Hallo", Value::Null), &alex);
    assert!(
        begun.elapsed() < Duration::from_secs(1),
        "{:?}",
        begun.elapsed()
    );
    server.woken(&kim_phone, 1);

    let begun = Instant::now();
    server.write(&message(&alex, &sam, "Hallo", Value::Null), &alex);
    assert!(
        begun.elapsed() < Duration::from_secs(1),
        "{:?}",
        begun.elapsed()
    );
    server.woken(&sam_phone, 1);
    assert!(
        begun.elapsed() < Duration::from_secs(5),
        "{:?}",
        begun.elapsed()
    );
}

#[test]
fn later_is_tried_again_and_then_dropped() {
    let server = start();
    let (alex, kim) = (server.user("alex", "Alex"), server.user("kim", "Kim"));
    let phone = server.phone(&kim);
    server.fake().answer(FakeAnswer::Status(503));

    server.write(&message(&alex, &kim, "Hallo", Value::Null), &alex);
    let wake = server.woken(&phone, 4);
    std::thread::sleep(SETTLE);

    let calls = server.calls(&phone);
    assert_eq!(calls.len(), 4);
    assert!(calls.iter().all(|r| wake_of(r) == wake));
}

#[test]
fn a_gone_device_is_forgotten() {
    let server = start();
    let (alex, kim) = (server.user("alex", "Alex"), server.user("kim", "Kim"));
    let phone = server.phone(&kim);
    let unregistered = FakeAnswer::Reason(410, "Unregistered".into());
    server.fake().answer_for(&phone.apns, unregistered);

    server.write(&message(&alex, &kim, "Hallo", Value::Null), &alex);
    server.woken(&phone, 1);
    eventually("the registration is gone", || server.registrations() == 0);
    server.write(&message(&alex, &kim, "Noch da?", Value::Null), &alex);
    std::thread::sleep(SETTLE);

    assert_eq!(server.calls(&phone).len(), 1);
}

#[test]
fn a_new_token_survives_the_answer_to_the_old() {
    let server = start();
    let (alex, kim) = (server.user("alex", "Alex"), server.user("kim", "Kim"));
    let old = server.phone(&kim);
    let late_gone = FakeAnswer::Slow(
        Duration::from_millis(600),
        Box::new(FakeAnswer::Reason(410, "Unregistered".into())),
    );
    server.fake().answer_for(&old.apns, late_gone);

    server.write(&message(&alex, &kim, "Hallo", Value::Null), &alex);
    server.woken(&old, 1);
    // The phone got a new token while Apple still thinks about the old one.
    let new = Phone {
        apns: random_hex(32),
        key: random_hex(32),
        token: old.token.clone(),
        device: old.device,
    };
    assert_eq!(
        server
            .register(&new.token, &device_body(&new.apns, &new.key))
            .status,
        204
    );
    std::thread::sleep(Duration::from_millis(1000));
    server.write(&message(&alex, &kim, "Noch da?", Value::Null), &alex);

    server.woken(&new, 1);
    assert_eq!(server.registrations(), 1);
    assert_eq!(server.calls(&old).len(), 1);
}

#[test]
fn the_preview_tells_name_text_and_kind() {
    let server = start();
    let (alex, kim) = (server.user("alex", "Alex Berg"), server.user("kim", "Kim"));
    let phone = server.phone(&kim);
    let chat = chat_id(alex.id, kim.id);

    server.write(&message(&alex, &kim, "Bin am Parkplatz", point("P")), &alex);
    let with_point = server.woken(&phone, 1);
    server.write(&message(&alex, &kim, "Komme gleich", Value::Null), &alex);
    let plain = server.woken(&phone, 2);

    let answer = server.preview(Some(&phone.key), &with_point);
    assert_eq!(answer.status, 200);
    assert_eq!(
        answer.json(),
        json!({"from": alex.id, "name": "Alex Berg", "chat": chat,
            "text": "Bin am Parkplatz", "attachment": "point"})
    );
    let answer = server.preview(Some(&phone.key), &plain);
    let preview: WakePreview = serde_json::from_slice(&answer.bytes).unwrap();
    assert_eq!(preview.text, "Komme gleich");
    assert_eq!(preview.attachment, None);
    assert_eq!(preview.from, alex.id);
}

#[test]
fn a_long_text_is_cut_at_500() {
    let server = start();
    let (alex, kim) = (server.user("alex", "Alex"), server.user("kim", "Kim"));
    let phone = server.phone(&kim);
    let text = format!("{}😀{}", "a".repeat(499), "b".repeat(100));

    server.write(&message(&alex, &kim, &text, Value::Null), &alex);
    let wake = server.woken(&phone, 1);

    let answer = server.preview(Some(&phone.key), &wake);
    assert_eq!(answer.status, 200);
    let shown = answer.json()["text"].as_str().unwrap().to_string();
    assert_eq!(shown.chars().count(), 500);
    assert_eq!(shown, format!("{}😀", "a".repeat(499)));
}

#[test]
fn a_tour_shows_no_name_or_place() {
    let server = start();
    let (alex, kim) = (server.user("alex", "Alex"), server.user("kim", "Kim"));
    let phone = server.phone(&kim);
    let mut sent = message(&alex, &kim, "", tour("Geheimer Gipfel"));
    sent.files = vec![file("points", b"points")];
    server.write(&sent, &alex);
    let tour_wake = server.woken(&phone, 1);
    server.write(&message(&alex, &kim, "", point("Versteckte Hütte")), &alex);
    let point_wake = server.woken(&phone, 2);

    for (wake, kind) in [(tour_wake, "tour"), (point_wake, "point")] {
        let answer = server.preview(Some(&phone.key), &wake);
        assert_eq!(answer.status, 200);
        assert_eq!(answer.json()["attachment"], kind);
        let body = String::from_utf8(answer.bytes).unwrap();
        for secret in ["Geheimer", "Versteckte", "47.54", "11.56", "Weg 1", "hike"] {
            assert!(!body.contains(secret), "{secret} in {body}");
        }
    }
}

#[test]
fn foreign_key_old_and_unknown_wakes_look_the_same() {
    let server = start();
    let alex = server.user("alex", "Alex");
    let (kim, sam) = (server.user("kim", "Kim"), server.user("sam", "Sam"));
    let (kim_phone, sam_phone) = (server.phone(&kim), server.phone(&sam));
    server.write(&message(&alex, &kim, "Eins", Value::Null), &alex);
    let wake = server.woken(&kim_phone, 1);
    server.write(&message(&alex, &kim, "Zwei", Value::Null), &alex);
    let later = server.woken(&kim_phone, 2);
    assert_eq!(server.preview(Some(&kim_phone.key), &wake).status, 200);
    assert_eq!(server.preview(Some(&kim_phone.key), &later).status, 200);

    let mut refused = vec![
        server.preview(Some(&sam_phone.key), &wake),
        server.preview(Some(&kim_phone.key), &random_hex(16)),
        server.preview(Some(&kim_phone.key), "not-a-wake"),
        server.preview(Some(&kim_phone.key), &wake.to_uppercase()[..31]),
        server.preview(None, &wake),
        server.preview(Some(&kim_phone.token), &wake),
        server.preview(Some(&kim.token), &wake),
        server.preview(Some(&random_hex(32)), &wake),
        server.preview(Some(&kim_phone.key[..63]), &wake),
    ];
    // Older than seven days.
    server
        .db()
        .execute(
            "UPDATE wakes SET created_at = created_at - ?1",
            [8 * DAY_MS],
        )
        .unwrap();
    refused.push(server.preview(Some(&kim_phone.key), &wake));
    // A disabled account.
    server
        .db()
        .execute("UPDATE wakes SET created_at = ?1", [now_ms()])
        .unwrap();
    assert_eq!(server.preview(Some(&kim_phone.key), &later).status, 200);
    server
        .running
        .accounts()
        .unwrap()
        .set_disabled("kim", true)
        .unwrap();
    refused.push(server.preview(Some(&kim_phone.key), &later));

    for (i, answer) in refused.iter().enumerate() {
        assert_eq!(answer.status, 404, "case {i}");
        assert_eq!(answer.bytes, refused[0].bytes, "case {i}");
    }
    assert_eq!(refused[0].json(), json!({"error": "not_found"}));
}

#[test]
fn a_deleted_message_has_no_preview() {
    let server = start();
    let (alex, kim) = (server.user("alex", "Alex"), server.user("kim", "Kim"));
    let phone = server.phone(&kim);
    let sent = message(&alex, &kim, "Gleich wieder weg", Value::Null);
    server.write(&sent, &alex);
    let wake = server.woken(&phone, 1);

    // The sender's copy is not the recipient's.
    server.push(&alex.token, &deletion(&sent));
    assert_eq!(server.preview(Some(&phone.key), &wake).status, 200);
    server.push(&kim.token, &deletion(&sent));
    let answer = server.preview(Some(&phone.key), &wake);
    assert_eq!(answer.status, 404);
    assert!(!String::from_utf8_lossy(&answer.bytes).contains("Gleich"));
}

#[test]
fn the_preview_key_opens_nothing_else() {
    let server = start();
    let kim = server.user("kim", "Kim");
    let phone = server.phone(&kim);
    let key = Some(phone.key.as_str());

    assert_eq!(server.send("GET", "/api/v1/me", key, b"").status, 401);
    let changes = server.send("GET", "/api/v1/sync/changes?since=0", key, b"");
    assert_eq!(changes.status, 401);
    let body = device_body(&random_hex(32), &random_hex(32)).to_string();
    let put = server.send("PUT", "/api/v1/push", key, body.as_bytes());
    assert_eq!(put.status, 401);
    assert_eq!(server.send("DELETE", "/api/v1/push", key, b"").status, 401);
    assert_eq!(server.registrations(), 1);
}

#[test]
fn one_token_belongs_to_one_device() {
    let server = start();
    let alex = server.user("alex", "Alex");
    let (kim, sam) = (server.user("kim", "Kim"), server.user("sam", "Sam"));
    let kim_phone = server.phone(&kim);
    // The phone now belongs to sam: Apple gave it the same token.
    let sam_phone = server.trail(&sam);
    let sam_phone = Phone {
        apns: kim_phone.apns.clone(),
        ..sam_phone
    };
    let body = device_body(&sam_phone.apns, &sam_phone.key);
    assert_eq!(server.register(&sam_phone.token, &body).status, 204);
    assert_eq!(server.registrations(), 1);

    server.write(&message(&alex, &kim, "An Kim", Value::Null), &alex);
    server.write(&message(&alex, &sam, "An Sam", Value::Null), &alex);
    let wake = server.woken(&sam_phone, 1);
    std::thread::sleep(SETTLE);
    assert_eq!(server.calls(&sam_phone).len(), 1);
    assert_eq!(
        server.preview(Some(&sam_phone.key), &wake).json()["text"],
        "An Sam"
    );

    // A new registration of the same device replaces its own.
    let new_key = random_hex(32);
    let body = device_body(&random_hex(32), &new_key);
    assert_eq!(server.register(&sam_phone.token, &body).status, 204);
    assert_eq!(server.registrations(), 1);
    assert_eq!(server.preview(Some(&sam_phone.key), &wake).status, 404);
    assert_eq!(server.preview(Some(&new_key), &wake).status, 200);
}

#[test]
fn a_wrong_topic_is_refused() {
    let server = start();
    let kim = server.user("kim", "Kim");
    let phone = server.trail(&kim);
    let status = server.send("GET", "/api/v1/status", None, b"").json();
    assert_eq!(status["wake"], true);
    assert_eq!(status["wake_topic"], TOPIC);

    let mut body = device_body(&phone.apns, &phone.key);
    body["topic"] = json!("de.zeibig.zerogrid.sky");
    let answer = server.register(&phone.token, &body);
    assert_eq!(answer.status, 409);
    assert_eq!(answer.json(), json!({"error": "wrong_topic"}));

    let client = SyncClient::new(&server.url, &phone.token).unwrap();
    let device = PushDevice {
        token: phone.apns.clone(),
        sandbox: false,
        topic: "de.zeibig.zerogrid.sky".into(),
        preview_key: phone.key.clone(),
    };
    assert_eq!(client.push_register(&device), Err(SyncError::WrongTopic));
    assert_eq!(server.registrations(), 0);
    let device = PushDevice {
        topic: TOPIC.into(),
        ..device
    };
    assert_eq!(client.push_register(&device), Ok(()));
    assert_eq!(server.registrations(), 1);
    assert_eq!(client.push_unregister(), Ok(()));
    assert_eq!(server.registrations(), 0);
    // Also without a registration.
    assert_eq!(client.push_unregister(), Ok(()));
}

#[test]
fn only_trail_registers() {
    let server = start();
    let kim = server.user("kim", "Kim");
    let body = device_body(&random_hex(32), &random_hex(32));

    let answer = server.register(&kim.token, &body);
    assert_eq!(answer.status, 403);
    assert_eq!(answer.json(), json!({"error": "forbidden"}));
    assert_eq!(server.registrations(), 0);
}

#[test]
fn a_token_or_key_of_another_form_is_refused() {
    let server = start();
    let kim = server.user("kim", "Kim");
    let phone = server.trail(&kim);
    let key = random_hex(32);
    let bad = [
        device_body(&"a".repeat(31), &key),
        device_body(&"a".repeat(201), &key),
        device_body(&format!("../{}", "a".repeat(40)), &key),
        device_body(&format!("{}?x=1", "a".repeat(40)), &key),
        device_body(&"g".repeat(64), &key),
        device_body(&random_hex(32), &key[..63]),
        device_body(&random_hex(32), &format!("{key}0")),
        device_body(&random_hex(32), &"z".repeat(64)),
        json!({"token": random_hex(32), "sandbox": true, "topic": TOPIC}),
    ];
    for body in bad {
        let answer = server.register(&phone.token, &body);
        assert_eq!(answer.status, 400, "{body}");
        assert_eq!(answer.json(), json!({"error": "bad_request"}));
    }
    assert_eq!(server.registrations(), 0);
    for token in ["a".repeat(32), "B".repeat(200)] {
        let answer = server.register(&phone.token, &device_body(&token, &key));
        assert_eq!(answer.status, 204, "{token}");
    }
}

#[test]
fn without_apple_nothing_changes() {
    let server = start_with(false);
    let (alex, kim) = (server.user("alex", "Alex"), server.user("kim", "Kim"));
    let phone = server.trail(&kim);
    let status = server.send("GET", "/api/v1/status", None, b"").json();
    assert_eq!(status["wake"], false);
    assert_eq!(status["wake_topic"], Value::Null);

    let answer = server.register(&phone.token, &device_body(&phone.apns, &phone.key));
    assert_eq!(answer.status, 404);
    assert_eq!(answer.json(), json!({"error": "not_found"}));
    assert_eq!(server.registrations(), 0);
    let sent = message(&alex, &kim, "Hallo", Value::Null);
    server.write(&sent, &alex);
    let changes = server.send("GET", "/api/v1/sync/changes?since=0", Some(&kim.token), b"");
    assert_eq!(changes.json()["items"][0]["id"], json!(sent.id));
    let preview = server.preview(Some(&phone.key), &random_hex(16));
    assert_eq!(preview.status, 404);
    assert_eq!(
        server
            .send("DELETE", "/api/v1/push", Some(&phone.token), b"")
            .status,
        204
    );
}

#[test]
fn no_secret_in_the_log() {
    let server = start();
    let (alex, kim) = (server.user("alex", "Alex"), server.user("kim", "Kim"));
    let phone = server.phone(&kim);
    server.write(&message(&alex, &kim, "Hallo", Value::Null), &alex);
    let wake = server.woken(&phone, 1);
    assert_eq!(server.preview(Some(&phone.key), &wake).status, 200);
    let gone = server.send("DELETE", "/api/v1/push", Some(&phone.token), b"");
    assert_eq!(gone.status, 204);

    let lines = server.running.log_lines();
    assert!(
        lines.iter().any(|l| l.contains("/api/v1/push")),
        "{lines:?}"
    );
    for line in &lines {
        assert!(!line.contains(&phone.apns), "{line}");
        assert!(!line.contains(&phone.key), "{line}");
        assert!(!line.contains(&phone.token), "{line}");
    }
}

#[test]
fn the_same_phone_under_a_new_device_keeps_its_key() {
    let server = start();
    let kim = server.user("kim", "Kim");
    let old = server.phone(&kim);
    // Trail signed in again: a new device id, but the same phone with the
    // same token and the preview key it kept in the keychain.
    let new = Phone {
        apns: old.apns.clone(),
        key: old.key.clone(),
        ..server.trail(&kim)
    };
    let answer = server.register(&new.token, &device_body(&new.apns, &new.key));
    assert_eq!(answer.status, 204, "{:?}", answer.json());
    let owner: Uuid = server
        .db()
        .query_row("SELECT device_id FROM push_devices", [], |r| r.get(0))
        .unwrap();
    assert_eq!((server.registrations(), owner), (1, new.device));
}

#[test]
fn a_refused_registration_deletes_nothing() {
    let server = start();
    let (kim, sam) = (server.user("kim", "Kim"), server.user("sam", "Sam"));
    let (kim_phone, sam_phone) = (server.phone(&kim), server.phone(&sam));
    let other = server.phone(&sam);
    // `other` sends kim's token and sam's preview key: the token would take
    // kim's registration, the key is taken by sam's phone.
    let body = device_body(&kim_phone.apns, &sam_phone.key);
    let answer = server.register(&other.token, &body);
    assert_eq!(answer.status, 400);
    assert_eq!(answer.json(), json!({"error": "bad_request"}));
    let mut devices: Vec<Uuid> = server
        .db()
        .prepare("SELECT device_id FROM push_devices")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    devices.sort();
    let mut expected = vec![kim_phone.device, sam_phone.device, other.device];
    expected.sort();
    assert_eq!(devices, expected);
}

/// The log lines that contain `part`.
fn lines_with(server: &Server, part: &str) -> Vec<String> {
    server
        .running
        .log_lines()
        .into_iter()
        .filter(|l| l.contains(part))
        .collect()
}

#[test]
fn failures_towards_apple_are_logged_without_the_token() {
    let server = start();
    let alex = server.user("alex", "Alex");
    let (kim, sam, lou) = (
        server.user("kim", "Kim"),
        server.user("sam", "Sam"),
        server.user("lou", "Lou"),
    );
    let (kim_phone, sam_phone, lou_phone) =
        (server.phone(&kim), server.phone(&sam), server.phone(&lou));
    let busy = FakeAnswer::Reason(503, "ServiceUnavailable".into());
    server.fake().answer_for(&kim_phone.apns, busy);

    // Given up after the last try: one line with Apple's answer.
    server.write(&message(&alex, &kim, "Hallo", Value::Null), &alex);
    server.woken(&kim_phone, 4);
    let given_up = "after 4 tries: 503 ServiceUnavailable";
    eventually("the line of the given-up wake-up", || {
        lines_with(&server, given_up).len() == 1
    });
    // Again within the hour: no second line.
    server.write(&message(&alex, &kim, "Noch da?", Value::Null), &alex);
    server.woken(&kim_phone, 8);
    std::thread::sleep(SETTLE);
    assert_eq!(lines_with(&server, given_up).len(), 1);

    // A refusal has a timer of its own: the line above does not hide it.
    let refused = FakeAnswer::Reason(403, "InvalidProviderToken".into());
    server.fake().answer_for(&sam_phone.apns, refused);
    server.write(&message(&alex, &sam, "Hallo", Value::Null), &alex);
    server.woken(&sam_phone, 1);
    eventually("the line of the refusal", || {
        lines_with(&server, "refused a wake-up: 403 InvalidProviderToken").len() == 1
    });

    // A device Apple no longer knows: one line, each time.
    let gone = FakeAnswer::Reason(410, "Unregistered".into());
    server.fake().answer_for(&lou_phone.apns, gone);
    server.write(&message(&alex, &lou, "Hallo", Value::Null), &alex);
    server.woken(&lou_phone, 1);
    eventually("the line of the forgotten device", || {
        lines_with(&server, "no longer knows a device: 410 Unregistered").len() == 1
    });

    for line in server.running.log_lines() {
        for phone in [&kim_phone, &sam_phone, &lou_phone] {
            assert!(!line.contains(&phone.apns), "{line}");
            assert!(!line.contains(&phone.apns[..16]), "{line}");
            assert!(!line.contains(&phone.key), "{line}");
            assert!(!line.contains(&phone.token), "{line}");
        }
    }
}

//! Synchronised items and files over HTTP, with a real server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::{Reply, eventually, parse_reply, sha256_hex};
use core_sync::chat::chat_id;
use core_sync::items::KIND_MESSAGE;
use core_sync::wire::{AppKind, Login, NewDevice, RedeemInvite};
use serde_json::{Value, json};
use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::testing::{self, RunningServer, Timeouts};

struct Server {
    url: String,
    key: String,
    _dir: TempDir,
    running: RunningServer,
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

fn start(data: bool) -> Server {
    start_with(data, Timeouts::default())
}

fn start_with(data: bool, timeouts: Timeouts) -> Server {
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
    let running = testing::spawn_with(config.clone(), timeouts).unwrap();
    Server {
        url: running.url.clone(),
        key: config.upload_key,
        _dir: dir,
        running,
    }
}

/// A message of `from` to `to`, as a device sends it.
fn message(from: Uuid, to: Uuid, text: &str) -> Value {
    let at = now_ms();
    json!({
        "kind": KIND_MESSAGE, "id": Uuid::now_v7(), "parent": null, "updated_at_ms": at,
        "deleted": false, "format": 1, "files": [],
        "data": {
            "chat": chat_id(from, to), "from": from, "peer": to,
            "sent_at_ms": at, "text": text, "attachment": null,
        },
    })
}

fn bytes(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

fn item(id: Uuid, name: &str) -> Value {
    json!({
        "kind": "track", "id": id, "parent": null, "updated_at_ms": now_ms(),
        "deleted": false, "format": 1, "data": {"name": name}, "files": [],
    })
}

impl Server {
    fn addr(&self) -> String {
        self.url
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_string()
    }

    /// A user `login` with one device; returns its token.
    fn device(&self, login: &str) -> String {
        self.user(login).0
    }

    /// A user `login` with one device; returns its token and the user's id.
    fn user(&self, login: &str) -> (String, Uuid) {
        let accounts = self.running.accounts().unwrap();
        let code = accounts.add_user(login, login, now_ms()).unwrap();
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
        (session.token, session.user.id)
    }

    /// Another device of `login`, created by `user`; returns its token.
    fn second_device(&self, login: &str) -> String {
        let accounts = self.running.accounts().unwrap();
        let request = Login {
            login: login.into(),
            password: "correct horse".into(),
            device: NewDevice {
                name: "Phone".into(),
                app: AppKind::Trail,
            },
        };
        accounts.login(&request, now_ms()).unwrap().token
    }

    fn send_with(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: &[u8],
        range: Option<&str>,
    ) -> Reply {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let url = format!("{}{}", self.url, path.trim_start_matches('/'));
        let auth = token.map(|token| format!("Bearer {token}"));
        let response = match method {
            "GET" => {
                let mut req = agent.get(&url);
                if let Some(auth) = &auth {
                    req = req.header("Authorization", auth);
                }
                if let Some(range) = range {
                    req = req.header("Range", range);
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
        let headers = response
            .headers()
            .iter()
            .map(|(n, v)| {
                (
                    n.as_str().to_string(),
                    String::from_utf8_lossy(v.as_bytes()).into_owned(),
                )
            })
            .collect();
        let body = response.into_body().read_to_vec().unwrap();
        Reply {
            status,
            headers,
            body,
        }
    }

    fn send(&self, method: &str, path: &str, token: &str, body: &[u8]) -> Reply {
        self.send_with(method, path, Some(token), body, None)
    }

    fn begin(&self, token: &str, sha: &str, size: usize) -> Reply {
        let body = json!({"sha256": sha, "size": size}).to_string();
        self.send("POST", "/api/v1/files", token, body.as_bytes())
    }

    fn put(&self, token: &str, sha: &str, offset: usize, data: &[u8]) -> Reply {
        self.send(
            "PUT",
            &format!("/api/v1/files/{sha}?offset={offset}"),
            token,
            data,
        )
    }

    fn commit(&self, token: &str, sha: &str) -> Reply {
        self.send("POST", &format!("/api/v1/files/{sha}/commit"), token, b"")
    }

    fn download(&self, token: &str, sha: &str) -> Reply {
        self.send("GET", &format!("/api/v1/files/{sha}"), token, b"")
    }

    fn push(&self, token: &str, items: &[Value]) -> Reply {
        let body = json!({ "items": items }).to_string();
        self.send("POST", "/api/v1/sync/items", token, body.as_bytes())
    }

    fn changes(&self, token: &str, query: &str) -> Reply {
        self.send("GET", &format!("/api/v1/sync/changes?{query}"), token, b"")
    }

    /// Uploads and commits `data` in one piece.
    fn upload(&self, token: &str, data: &[u8]) -> String {
        let sha = sha256_hex(data);
        assert_eq!(self.begin(token, &sha, data.len()).status, 200);
        assert_eq!(self.put(token, &sha, 0, data).status, 200);
        assert_eq!(self.commit(token, &sha).status, 204);
        sha
    }

    /// Sends `head`, then as much of `body` as the server takes, and reads
    /// the reply until the server closes the connection.
    fn raw(&self, head: &[u8], body: &[u8]) -> Reply {
        let mut stream = TcpStream::connect(self.addr()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        stream.write_all(head).unwrap();
        // The server may close before the body is through.
        let _ = stream.write_all(body);
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes);
        parse_reply(&bytes)
    }

    /// A `PUT` whose head and first `send` bytes went out; the rest of
    /// `total` is never sent while the stream lives.
    fn open_put(&self, token: &str, sha: &str, total: usize, send: &[u8]) -> TcpStream {
        let mut stream = TcpStream::connect(self.addr()).unwrap();
        let head = format!(
            "PUT /api/v1/files/{sha}?offset=0 HTTP/1.1\r\nHost: {}\r\n\
             Authorization: Bearer {token}\r\nContent-Length: {total}\r\n\r\n",
            self.addr()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(send).unwrap();
        stream.flush().unwrap();
        stream
    }
}

fn assert_error(reply: &Reply, status: u16, code: &str) {
    assert_eq!(
        reply.status,
        status,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
    assert_eq!(reply.json()["error"], code);
}

/// Every new route once, for a file `sha`.
fn routes(sha: &str) -> Vec<(&'static str, String, Vec<u8>)> {
    let begin = json!({"sha256": sha, "size": 3}).to_string().into_bytes();
    vec![
        ("GET", "/api/v1/sync/changes?since=0".into(), Vec::new()),
        (
            "POST",
            "/api/v1/sync/items".into(),
            br#"{"items":[]}"#.to_vec(),
        ),
        ("POST", "/api/v1/files".into(), begin),
        (
            "PUT",
            format!("/api/v1/files/{sha}?offset=0"),
            b"abc".to_vec(),
        ),
        ("POST", format!("/api/v1/files/{sha}/commit"), Vec::new()),
        ("GET", format!("/api/v1/files/{sha}"), Vec::new()),
    ]
}

#[test]
fn push_then_changes() {
    let server = start(true);
    let alex = server.device("alex");
    let ids: Vec<Uuid> = (0..3).map(|_| Uuid::now_v7()).collect();
    let items: Vec<Value> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| item(*id, &format!("Runde {i}")))
        .collect();

    let reply = server.push(&alex, &items);
    assert_eq!(reply.status, 200);
    let results = reply.json()["results"].as_array().unwrap().clone();
    assert_eq!(results.len(), 3);
    for result in &results {
        assert_eq!(result["status"], "accepted");
    }
    let last_seq = results[2]["seq"].as_i64().unwrap();

    let reply = server.changes(&alex, "since=0");
    assert_eq!(reply.status, 200);
    let changes = reply.json();
    let got: Vec<&str> = changes["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["data"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(got, ["Runde 0", "Runde 1", "Runde 2"]);
    assert_eq!(changes["next"], last_seq);
    assert_eq!(changes["more"], false);

    let paged = server.changes(&alex, "since=0&limit=2").json();
    assert_eq!(paged["items"].as_array().unwrap().len(), 2);
    assert_eq!(paged["more"], true);
    let rest = server.changes(&alex, &format!("since={}", paged["next"]));
    assert_eq!(rest.json()["items"].as_array().unwrap().len(), 1);

    let after = server.changes(&alex, &format!("since={last_seq}")).json();
    assert!(after["items"].as_array().unwrap().is_empty());
    assert_eq!(after["next"], last_seq);

    assert_error(&server.changes(&alex, "since=soon"), 400, "bad_request");
    assert_error(
        &server.send("GET", "/api/v1/sync/changes", &alex, b""),
        400,
        "bad_request",
    );
}

#[test]
fn file_up_and_down_over_http() {
    let server = start(true);
    let alex = server.device("alex");
    let data = bytes(1000);
    let sha = sha256_hex(&data);

    assert_eq!(server.download(&alex, &sha).status, 404);
    let reply = server.begin(&alex, &sha, data.len());
    assert_eq!(reply.status, 200);
    assert_eq!(reply.json(), json!({"received": 0, "complete": false}));

    let reply = server.put(&alex, &sha, 0, &data[..400]);
    assert_eq!(reply.status, 200);
    assert_eq!(reply.json(), json!({"received": 400}));

    let reply = server.commit(&alex, &sha);
    assert_error(&reply, 409, "incomplete");
    assert_eq!(reply.json()["received"], 400);
    let reply = server.put(&alex, &sha, 0, &data[..10]);
    assert_error(&reply, 409, "wrong_offset");
    assert_eq!(reply.json()["received"], 400);
    assert_error(&server.put(&alex, &sha, 400, &bytes(601)), 413, "too_large");

    let reply = server.put(&alex, &sha, 400, &data[400..]);
    assert_eq!(reply.status, 200);
    assert_eq!(reply.json(), json!({"received": 1000}));
    let reply = server.commit(&alex, &sha);
    assert_eq!(reply.status, 204);

    let reply = server.begin(&alex, &sha, data.len());
    assert_eq!(reply.json(), json!({"received": 1000, "complete": true}));

    let whole = server.download(&alex, &sha);
    assert_eq!(whole.status, 200);
    assert_eq!(whole.header("content-length"), Some("1000"));
    assert_eq!(whole.body, data);

    let path = format!("/api/v1/files/{sha}");
    let part = server.send_with("GET", &path, Some(&alex), b"", Some("bytes=5-"));
    assert_eq!(part.status, 206);
    assert_eq!(part.header("content-length"), Some("995"));
    assert_eq!(part.header("content-range"), Some("bytes 5-999/1000"));
    assert_eq!(part.body, &data[5..]);
    let beyond = server.send_with("GET", &path, Some(&alex), b"", Some("bytes=1000-"));
    assert_eq!(beyond.status, 416);

    // The log names the path, never the token.
    let log = server.running.log_lines().join("\n");
    assert!(
        log.contains(&format!("GET /api/v1/files/{sha} 206")),
        "{log}"
    );
    assert!(!log.contains(&alex), "{log}");
}

#[test]
fn begin_refuses_what_it_cannot_take() {
    let server = start(true);
    let alex = server.device("alex");
    let sha = sha256_hex(b"x");
    assert_error(
        &server.send("POST", "/api/v1/files", &alex, b"not json"),
        400,
        "bad_request",
    );
    assert_error(&server.begin(&alex, "ABC", 3), 400, "bad_request");
    assert_error(&server.begin(&alex, &sha, (1 << 30) + 1), 413, "too_large");
    assert_error(
        &server.send("PUT", &format!("/api/v1/files/{sha}"), &alex, b"x"),
        400,
        "bad_request",
    );
    assert_error(&server.download(&alex, "nonsense"), 404, "not_found");
}

#[test]
fn put_without_begin_is_404() {
    let server = start(true);
    let alex = server.device("alex");
    let sha = sha256_hex(b"abc");
    assert_error(&server.put(&alex, &sha, 0, b"abc"), 404, "not_found");
    assert_error(&server.commit(&alex, &sha), 404, "not_found");
    assert_error(&server.download(&alex, &sha), 404, "not_found");
}

#[test]
fn broken_upload_resumes() {
    let server = start(true);
    let alex = server.device("alex");
    let data = bytes(200_000);
    let sha = sha256_hex(&data);
    assert_eq!(server.begin(&alex, &sha, data.len()).status, 200);

    let stream = server.open_put(&alex, &sha, data.len(), &data[..100_000]);
    drop(stream);

    let mut received = 0;
    eventually("the first half is kept", || {
        received = server.begin(&alex, &sha, data.len()).json()["received"]
            .as_u64()
            .unwrap();
        received == 100_000
    });
    let mut reply = None;
    eventually("the rest goes up", || {
        let put = server.put(&alex, &sha, 100_000, &data[100_000..]);
        let done = put.status == 200;
        reply = Some(put);
        done
    });
    assert_eq!(reply.unwrap().json(), json!({"received": 200_000}));
    assert_eq!(server.commit(&alex, &sha).status, 204);
    assert_eq!(server.download(&alex, &sha).body, data);
}

#[test]
fn corrupt_upload_is_422_and_starts_over() {
    let server = start(true);
    let alex = server.device("alex");
    let data = bytes(500);
    let sha = sha256_hex(&data);
    assert_eq!(server.begin(&alex, &sha, 500).status, 200);
    assert_eq!(server.put(&alex, &sha, 0, &[7u8; 500]).status, 200);
    assert_error(&server.commit(&alex, &sha), 422, "checksum_mismatch");

    let reply = server.begin(&alex, &sha, 500);
    assert_eq!(reply.json(), json!({"received": 0, "complete": false}));
    assert_eq!(server.put(&alex, &sha, 0, &data).status, 200);
    assert_eq!(server.commit(&alex, &sha).status, 204);
    assert_eq!(server.download(&alex, &sha).body, data);
}

#[test]
fn foreign_token_reaches_nothing() {
    let server = start(true);
    let alex = server.device("alex");
    let kim = server.device("kim");
    let id = Uuid::now_v7();
    assert_eq!(server.push(&alex, &[item(id, "Alex' Runde")]).status, 200);
    let done = bytes(300);
    let done_sha = server.upload(&alex, &done);
    let begun = bytes(301);
    let begun_sha = sha256_hex(&begun);
    assert_eq!(server.begin(&alex, &begun_sha, 301).status, 200);
    assert_eq!(server.put(&alex, &begun_sha, 0, &begun[..100]).status, 200);

    let changes = server.changes(&kim, "since=0").json();
    assert!(changes["items"].as_array().unwrap().is_empty());
    assert_eq!(changes["next"], 0);

    for sha in [&done_sha, &begun_sha] {
        assert_error(&server.download(&kim, sha), 404, "not_found");
        assert_error(&server.put(&kim, sha, 0, b"abc"), 404, "not_found");
        assert_error(&server.put(&kim, sha, 100, b"abc"), 404, "not_found");
        assert_error(&server.commit(&kim, sha), 404, "not_found");
    }
    // Kim's own upload of the same SHA starts from nothing.
    let reply = server.begin(&kim, &done_sha, 300);
    assert_eq!(reply.json(), json!({"received": 0, "complete": false}));
    let reply = server.begin(&kim, &begun_sha, 301);
    assert_eq!(reply.json(), json!({"received": 0, "complete": false}));

    // The same id from kim is kim's own item.
    let reply = server.push(&kim, &[item(id, "Kims Runde")]);
    assert_eq!(reply.json()["results"][0]["status"], "accepted");
    let alex_items = server.changes(&alex, "since=0").json();
    let alex_items = alex_items["items"].as_array().unwrap();
    assert_eq!(alex_items.len(), 1);
    assert_eq!(alex_items[0]["data"]["name"], "Alex' Runde");

    // Alex' files are as they were.
    assert_eq!(server.download(&alex, &done_sha).body, done);
    let reply = server.begin(&alex, &begun_sha, 301);
    assert_eq!(reply.json(), json!({"received": 100, "complete": false}));
}

#[test]
fn upload_key_is_no_device_token() {
    let server = start(true);
    let sha = sha256_hex(b"abc");
    for (method, path, body) in routes(&sha) {
        let reply = server.send(method, &path, &server.key, &body);
        assert_error(&reply, 401, "unauthorized");
        let reply = server.send_with(method, &path, None, &body, None);
        assert_error(&reply, 401, "unauthorized");
    }
}

#[test]
fn everything_is_off_without_data() {
    let server = start(false);
    let sha = sha256_hex(b"abc");
    for (method, path, body) in routes(&sha) {
        let reply = server.send(method, &path, "some-token", &body);
        assert_error(&reply, 404, "accounts_off");
    }
    let status = server.send_with("GET", "/api/v1/status", None, b"", None);
    assert_eq!(status.json()["sync"], false);
    assert_eq!(status.json()["accounts"], false);

    let on = start(true);
    let status = on.send_with("GET", "/api/v1/status", None, b"", None);
    assert_eq!(status.json()["sync"], true);
}

#[test]
fn too_many_items_and_too_large_body() {
    let server = start(true);
    let alex = server.device("alex");
    let items: Vec<Value> = (0..101).map(|_| item(Uuid::now_v7(), "x")).collect();
    assert_error(&server.push(&alex, &items), 400, "bad_request");
    assert_eq!(server.push(&alex, &items[..100]).status, 200);
    assert_error(
        &server.send("POST", "/api/v1/sync/items", &alex, b"{"),
        400,
        "bad_request",
    );

    // Just over 8 MiB, as one item with a large name; announced, and sent
    // without a length. The server answers before it read everything.
    let mut large = item(Uuid::now_v7(), "x");
    large["data"]["name"] = json!("x".repeat(8 << 20));
    let body = json!({ "items": [large] }).to_string();
    assert!(body.len() > 8 << 20);
    let head = |framing: String| {
        format!(
            "POST /api/v1/sync/items HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {alex}\r\n\
             Connection: close\r\n{framing}\r\n",
            server.addr()
        )
    };
    let announced = head(format!("Content-Length: {}\r\n", body.len()));
    let reply = server.raw(announced.as_bytes(), &[]);
    assert_error(&reply, 413, "too_large");
    let chunked = head("Transfer-Encoding: chunked\r\n".into());
    let chunks: Vec<u8> = body
        .as_bytes()
        .chunks(1 << 20)
        .flat_map(|chunk| {
            let mut framed = format!("{:x}\r\n", chunk.len()).into_bytes();
            framed.extend_from_slice(chunk);
            framed.extend_from_slice(b"\r\n");
            framed
        })
        .chain(b"0\r\n\r\n".iter().copied())
        .collect();
    let reply = server.raw(chunked.as_bytes(), &chunks);
    assert_error(&reply, 413, "too_large");
}

#[test]
fn maps_answer_while_a_file_uploads() {
    let server = start(true);
    let alex = server.device("alex");
    let data = bytes(100_000);
    let sha = sha256_hex(&data);
    assert_eq!(server.begin(&alex, &sha, data.len()).status, 200);
    let stream = server.open_put(&alex, &sha, data.len(), &data[..1000]);
    eventually("the upload has begun", || {
        server.begin(&alex, &sha, data.len()).json()["received"] == 1000
    });

    let start = Instant::now();
    let catalog = server.send_with("GET", "/catalog.json", None, b"", None);
    assert_eq!(catalog.status, 200);
    assert!(start.elapsed() < Duration::from_secs(1));
    let changes = server.changes(&alex, "since=0");
    assert_eq!(changes.status, 200);
    assert!(start.elapsed() < Duration::from_secs(1));
    drop(stream);
}

/// The texts of the messages in a `changes` answer.
fn texts(changes: &Value) -> Vec<String> {
    changes["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["kind"] == KIND_MESSAGE)
        .map(|i| i["data"]["text"].as_str().unwrap().to_string())
        .collect()
}

/// The answer to `changes` with `query`, asked in a thread, and how long it
/// took; `meanwhile` runs after `delay`.
fn waiting(
    server: &Server,
    token: &str,
    query: &str,
    delay: Duration,
    meanwhile: impl FnOnce(),
) -> (Reply, Duration) {
    std::thread::scope(|scope| {
        let asked = scope.spawn(|| {
            let start = Instant::now();
            let reply = server.changes(token, query);
            (reply, start.elapsed())
        });
        std::thread::sleep(delay);
        meanwhile();
        asked.join().unwrap()
    })
}

#[test]
fn wait_answers_at_once_when_there_is_something() {
    let server = start(true);
    let alex = server.device("alex");
    assert_eq!(
        server.push(&alex, &[item(Uuid::now_v7(), "Runde")]).status,
        200
    );

    let start = Instant::now();
    let reply = server.changes(&alex, "since=0&wait=20");
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(reply.status, 200);
    assert_eq!(reply.json()["items"].as_array().unwrap().len(), 1);
}

#[test]
fn wait_returns_when_a_message_arrives() {
    let server = start(true);
    let (alex, alex_id) = server.user("alex");
    let (kim, kim_id) = server.user("kim");

    let (reply, took) = waiting(
        &server,
        &kim,
        "since=0&wait=20",
        Duration::from_millis(300),
        || {
            let sent = server.push(&alex, &[message(alex_id, kim_id, "Hallo Kim")]);
            assert_eq!(sent.status, 200);
        },
    );
    assert!(took < Duration::from_secs(2), "took {took:?}");
    assert_eq!(reply.status, 200);
    assert_eq!(texts(&reply.json()), ["Hallo Kim"]);
}

#[test]
fn wait_ends_empty_after_the_time() {
    let server = start(true);
    let alex = server.device("alex");
    assert_eq!(
        server.push(&alex, &[item(Uuid::now_v7(), "Runde")]).status,
        200
    );
    let since = server.changes(&alex, "since=0").json()["next"]
        .as_i64()
        .unwrap();

    let start = Instant::now();
    let reply = server.changes(&alex, &format!("since={since}&wait=1"));
    let took = start.elapsed();
    assert!(took >= Duration::from_secs(1), "took {took:?}");
    assert!(took < Duration::from_secs(3), "took {took:?}");
    assert_eq!(reply.status, 200);
    let changes = reply.json();
    assert!(changes["items"].as_array().unwrap().is_empty());
    assert_eq!(changes["next"], since);
}

#[test]
fn wait_is_not_woken_by_others() {
    let server = start(true);
    let (_alex, alex_id) = server.user("alex");
    let kim = server.device("kim");
    let (sam, sam_id) = server.user("sam");

    let (reply, took) = waiting(
        &server,
        &kim,
        "since=0&wait=1",
        Duration::from_millis(300),
        || {
            let sent = server.push(&sam, &[message(sam_id, alex_id, "Hallo Alex")]);
            assert_eq!(sent.status, 200);
        },
    );
    assert!(took >= Duration::from_secs(1), "took {took:?}");
    assert_eq!(reply.status, 200);
    assert!(reply.json()["items"].as_array().unwrap().is_empty());
}

#[test]
fn wait_is_clamped() {
    let server = start(true);
    let (alex, alex_id) = server.user("alex");
    let (kim, kim_id) = server.user("kim");

    let (reply, took) = waiting(
        &server,
        &kim,
        "since=0&wait=100000",
        Duration::from_millis(300),
        || {
            let sent = server.push(&alex, &[message(alex_id, kim_id, "Hallo Kim")]);
            assert_eq!(sent.status, 200);
        },
    );
    assert!(took < Duration::from_secs(2), "took {took:?}");
    assert_eq!(reply.status, 200);
    assert_eq!(texts(&reply.json()), ["Hallo Kim"]);
}

#[test]
fn own_push_wakes_own_other_device() {
    let server = start(true);
    let laptop = server.device("alex");
    let phone = server.second_device("alex");

    let (reply, took) = waiting(
        &server,
        &phone,
        "since=0&wait=20",
        Duration::from_millis(300),
        || {
            assert_eq!(
                server
                    .push(&laptop, &[item(Uuid::now_v7(), "Runde")])
                    .status,
                200
            )
        },
    );
    assert!(took < Duration::from_secs(2), "took {took:?}");
    assert_eq!(reply.status, 200);
    let changes = reply.json();
    let items = changes["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["data"]["name"], "Runde");
}

#[test]
fn commit_wakes_the_waiting_device() {
    let server = start(true);
    let laptop = server.device("alex");
    let phone = server.second_device("alex");
    let data = bytes(1000);
    let sha = sha256_hex(&data);
    let mut track = item(Uuid::now_v7(), "Runde");
    track["files"] = json!([{"role": "points", "sha256": sha, "size": data.len()}]);
    assert_eq!(server.push(&laptop, &[track]).status, 200);
    let since = server.changes(&phone, "since=0").json()["next"]
        .as_i64()
        .unwrap();

    let (reply, took) = waiting(
        &server,
        &phone,
        &format!("since={since}&wait=20"),
        Duration::from_millis(300),
        || {
            server.upload(&laptop, &data);
        },
    );
    assert!(took < Duration::from_secs(2), "took {took:?}");
    assert_eq!(reply.status, 200);
    let changes = reply.json();
    let items = changes["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["files"][0]["present"], true);
}

#[test]
fn wait_outlasts_the_short_timeouts() {
    let short = Timeouts {
        body_idle: Duration::from_millis(500),
        write_idle: Duration::from_millis(500),
    };
    let server = start_with(true, short);
    let alex = server.device("alex");

    let start = Instant::now();
    let reply = server.changes(&alex, "since=0&wait=2");
    let took = start.elapsed();
    assert!(took >= Duration::from_secs(2), "took {took:?}");
    assert_eq!(reply.status, 200);
    assert!(reply.json()["items"].as_array().unwrap().is_empty());
}

#[test]
fn a_removed_device_is_refused_at_once_also_with_wait() {
    let server = start(true);
    let laptop = server.device("alex");
    let phone = server.second_device("alex");
    let accounts = server.running.accounts().unwrap();
    let alex = accounts.authenticate(&laptop, now_ms()).unwrap();
    let phone_id = accounts.authenticate(&phone, now_ms()).unwrap().device;
    accounts.remove_device(&alex, phone_id).unwrap();

    let start = Instant::now();
    let reply = server.changes(&phone, "since=0&wait=20");
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(reply.status, 401);
}

#[test]
fn a_device_removed_while_waiting_is_refused() {
    let server = start(true);
    let laptop = server.device("alex");
    let phone = server.second_device("alex");
    let accounts = server.running.accounts().unwrap();
    let alex = accounts.authenticate(&laptop, now_ms()).unwrap();
    let phone_id = accounts.authenticate(&phone, now_ms()).unwrap().device;

    let (reply, took) = waiting(
        &server,
        &phone,
        "since=0&wait=20",
        Duration::from_millis(300),
        || {
            accounts.remove_device(&alex, phone_id).unwrap();
            assert_eq!(
                server
                    .push(&laptop, &[item(Uuid::now_v7(), "Runde")])
                    .status,
                200
            );
        },
    );
    assert!(took < Duration::from_secs(2), "took {took:?}");
    let fresh = server.changes(&phone, "since=0");
    assert_error(&reply, fresh.status, "unauthorized");
    assert_eq!(reply.body, fresh.body);
}

#[test]
fn an_account_disabled_while_waiting_is_refused() {
    let server = start(true);
    server.device("alex");
    let phone = server.second_device("alex");
    let accounts = server.running.accounts().unwrap();

    // A disabled account gets no new entries, so nothing wakes it: the
    // phone looks again when its time is up.
    let (reply, took) = waiting(
        &server,
        &phone,
        "since=0&wait=1",
        Duration::from_millis(300),
        || accounts.set_disabled("alex", true).unwrap(),
    );
    assert!(took >= Duration::from_secs(1), "took {took:?}");
    let fresh = server.changes(&phone, "since=0");
    assert_error(&reply, fresh.status, "disabled");
    assert_eq!(reply.body, fresh.body);
}

#[test]
fn stopping_answers_waiting_requests_at_once() {
    let server = start(true);
    let alex = server.device("alex");
    let url = format!("{}api/v1/sync/changes?since=0&wait=20", server.url);
    let asked = std::thread::spawn(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let mut response = agent
            .get(&url)
            .header("Authorization", &format!("Bearer {alex}"))
            .call()
            .unwrap();
        let status = response.status().as_u16();
        let body: Value =
            serde_json::from_slice(&response.body_mut().read_to_vec().unwrap()).unwrap();
        (status, body)
    });
    std::thread::sleep(Duration::from_millis(300));

    let start = Instant::now();
    drop(server);
    let took = start.elapsed();
    assert!(took < Duration::from_secs(2), "took {took:?}");
    let (status, body) = asked.join().unwrap();
    assert_eq!(status, 200);
    assert!(body["items"].as_array().unwrap().is_empty());
}

impl Server {
    /// Sends a request and closes the connection without reading the reply.
    fn send_and_hang_up(&self, method: &str, path: &str, token: &str, body: &[u8]) {
        let mut stream = TcpStream::connect(self.addr()).unwrap();
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {token}\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            self.addr(),
            body.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        stream.flush().unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }

    /// A write transaction on the server's database, open until dropped.
    fn hold_database(&self) -> rusqlite::Connection {
        let path = self._dir.path().join("data").join("zerogrid.sqlite");
        let db = rusqlite::Connection::open(path).unwrap();
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        db
    }
}

#[test]
fn a_push_wakes_even_if_its_client_hangs_up() {
    let server = start(true);
    let (alex, alex_id) = server.user("alex");
    let (kim, kim_id) = server.user("kim");
    let body = json!({"items": [message(alex_id, kim_id, "Hallo Kim")]}).to_string();

    let (reply, took) = waiting(
        &server,
        &kim,
        "since=0&wait=5",
        Duration::from_millis(300),
        || {
            // Holding the database keeps the push waiting until its client is gone.
            let held = server.hold_database();
            server.send_and_hang_up("POST", "/api/v1/sync/items", &alex, body.as_bytes());
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        },
    );
    assert!(took < Duration::from_secs(2), "took {took:?}");
    assert_eq!(texts(&reply.json()), ["Hallo Kim"]);
}

#[test]
fn a_commit_wakes_even_if_its_client_hangs_up() {
    let server = start(true);
    let laptop = server.device("alex");
    let phone = server.second_device("alex");
    let data = bytes(1000);
    let sha = sha256_hex(&data);
    let mut track = item(Uuid::now_v7(), "Runde");
    track["files"] = json!([{"role": "points", "sha256": sha, "size": data.len()}]);
    assert_eq!(server.push(&laptop, &[track]).status, 200);
    assert_eq!(server.begin(&laptop, &sha, data.len()).status, 200);
    assert_eq!(server.put(&laptop, &sha, 0, &data).status, 200);
    let since = server.changes(&phone, "since=0").json()["next"]
        .as_i64()
        .unwrap();
    // The commit takes long enough for the client to be gone before it ends.
    server
        .running
        .files()
        .unwrap()
        .after_commit_check(|_| std::thread::sleep(Duration::from_millis(500)));

    let (reply, took) = waiting(
        &server,
        &phone,
        &format!("since={since}&wait=5"),
        Duration::from_millis(300),
        || server.send_and_hang_up("POST", &format!("/api/v1/files/{sha}/commit"), &laptop, b""),
    );
    assert!(took < Duration::from_secs(2), "took {took:?}");
    let changes = reply.json();
    assert_eq!(changes["items"][0]["files"][0]["present"], true);
}

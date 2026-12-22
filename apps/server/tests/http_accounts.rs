//! The account interface over HTTP, the rate limit, and the timeouts.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::{Reply, V1, manifest, parse_reply};
use serde_json::{Value, json};
use tempfile::TempDir;
use zerogrid_server::Config;
use zerogrid_server::accounts::{Accounts, INVITE_VALID_MS};
use zerogrid_server::testing::{self, RunningServer, Timeouts};

const PASSWORD: &str = "correct horse";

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

fn start_with(accounts: bool, timeouts: Timeouts) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let config = Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        library: dir.path().join("library"),
        upload_key: zerogrid_server::new_key().unwrap(),
        keep_old_hours: 24,
        min_free_mb: 0,
        data: accounts.then(|| dir.path().join("data")),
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

fn start(accounts: bool) -> Server {
    start_with(accounts, Timeouts::default())
}

impl Server {
    fn accounts(&self) -> Arc<Accounts> {
        self.running.accounts().unwrap()
    }

    fn addr(&self) -> String {
        self.url
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_string()
    }

    fn send(&self, method: &str, path: &str, token: Option<&str>, body: &[u8]) -> Reply {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let url = format!("{}{}", self.url, path.trim_start_matches('/'));
        let auth = token.map(|token| format!("Bearer {token}"));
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
                req.header("Content-Type", "application/json").send(body)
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

    fn post(&self, path: &str, token: Option<&str>, body: &Value) -> Reply {
        self.send("POST", path, token, &serde_json::to_vec(body).unwrap())
    }

    fn get(&self, path: &str, token: Option<&str>) -> Reply {
        self.send("GET", path, token, b"")
    }

    /// A user `login` with the password set over HTTP; returns the session.
    fn user(&self, login: &str) -> Value {
        let code = self.accounts().add_user(login, login, now_ms()).unwrap();
        let reply = self.post("/api/v1/invites/redeem", None, &redeem(&code, PASSWORD));
        assert_eq!(reply.status, 200, "{}", text(&reply));
        reply.json()
    }
}

fn text(reply: &Reply) -> String {
    String::from_utf8_lossy(&reply.body).into_owned()
}

fn device(name: &str) -> Value {
    json!({"name": name, "app": "base"})
}

fn redeem(code: &str, password: &str) -> Value {
    json!({"code": code, "password": password, "device": device("Laptop")})
}

fn login(name: &str, password: &str) -> Value {
    json!({"login": name, "password": password, "device": device("Phone")})
}

fn token(session: &Value) -> String {
    session["token"].as_str().unwrap().to_string()
}

fn assert_error(reply: &Reply, status: u16, code: &str) {
    assert_eq!(reply.status, status, "{}", text(reply));
    assert_eq!(reply.json()["error"], code, "{}", text(reply));
}

#[test]
fn status_tells_whether_accounts_are_on() {
    for on in [false, true] {
        let server = start(on);
        let reply = server.get("/api/v1/status", None);
        assert_eq!(reply.status, 200);
        let status = reply.json();
        assert_eq!(status["accounts"], json!(on));
        assert_eq!(status["api"], json!(1));
        assert!(status["free_bytes"].is_u64());
    }
}

#[test]
fn status_reports_messages() {
    for on in [false, true] {
        let server = start(on);
        let status = server.get("/api/v1/status", None).json();
        assert_eq!(status["messages"], json!(on));
    }
}

#[test]
fn contacts_lists_the_others() {
    let server = start(true);
    let me = server.user("alex");
    for (login, display) in [
        ("zoe", "Anna"),
        ("kim", "Kim"),
        ("bea", "Anna"),
        ("gone", "Gone"),
    ] {
        server
            .accounts()
            .add_user(login, display, now_ms())
            .unwrap();
    }
    server.accounts().set_disabled("gone", true).unwrap();
    let ids: Vec<(String, String)> = server
        .accounts()
        .users()
        .unwrap()
        .into_iter()
        .map(|row| (row.user.login, row.user.id.to_string()))
        .collect();
    let id_of = |login: &str| ids.iter().find(|(l, _)| l == login).unwrap().1.clone();

    let reply = server.get("/api/v1/users", Some(&token(&me)));

    assert_eq!(reply.status, 200, "{}", text(&reply));
    assert_eq!(
        reply.json(),
        json!([
            {"id": id_of("bea"), "display": "Anna"},
            {"id": id_of("zoe"), "display": "Anna"},
            {"id": id_of("kim"), "display": "Kim"},
        ])
    );
    assert_error(&server.get("/api/v1/users", None), 401, "unauthorized");
}

#[test]
fn everything_is_off_without_data() {
    let server = start(false);
    let id = "0190a0a0-0000-7000-8000-000000000000";
    let requests: [(&str, String, Value); 10] = [
        (
            "POST",
            "/api/v1/invites/redeem".into(),
            redeem("ABCD-EFGH-JKLM", PASSWORD),
        ),
        ("POST", "/api/v1/login".into(), login("kim", PASSWORD)),
        (
            "POST",
            "/api/v1/device-codes/redeem".into(),
            json!({"code": "ABCD-EFGH-JKLM", "device": device("Phone")}),
        ),
        ("GET", "/api/v1/me".into(), Value::Null),
        ("POST", "/api/v1/device-codes".into(), Value::Null),
        ("GET", "/api/v1/devices".into(), Value::Null),
        ("DELETE", format!("/api/v1/devices/{id}"), Value::Null),
        (
            "POST",
            "/api/v1/password".into(),
            json!({"old": PASSWORD, "new": "another horse"}),
        ),
        (
            "POST",
            "/api/v1/password/check".into(),
            json!({"password": PASSWORD}),
        ),
        ("GET", "/api/v1/me".into(), Value::Null),
    ];
    for (method, path, body) in &requests {
        let body = if body.is_null() {
            Vec::new()
        } else {
            serde_json::to_vec(body).unwrap()
        };
        let reply = server.send(method, path, Some("some-token"), &body);
        assert_error(&reply, 404, "accounts_off");
        let reply = server.send(method, path, None, &body);
        assert_error(&reply, 404, "accounts_off");
    }
}

#[test]
fn redeem_login_me_devices_logout() {
    let server = start(true);
    let code = server
        .accounts()
        .add_user("alex", "Alex", now_ms())
        .unwrap();
    let redeemed = server.post("/api/v1/invites/redeem", None, &redeem(&code, PASSWORD));
    assert_eq!(redeemed.status, 200, "{}", text(&redeemed));
    let first = redeemed.json();
    assert_eq!(first["user"]["login"], "alex");
    assert_eq!(first["device"]["name"], "Laptop");
    assert_eq!(first["device"]["current"], true);

    // Login with sloppy input.
    let logged_in = server.post("/api/v1/login", None, &login("  Alex ", PASSWORD));
    assert_eq!(logged_in.status, 200, "{}", text(&logged_in));
    let second = logged_in.json();
    let token = token(&second);

    let me = server.get("/api/v1/me", Some(&token));
    assert_eq!(me.status, 200, "{}", text(&me));
    let me = me.json();
    assert_eq!(me["user"]["login"], "alex");
    assert_eq!(me["device"]["id"], second["device"]["id"]);
    assert_eq!(me["device"]["current"], true);

    let devices = server.get("/api/v1/devices", Some(&token));
    assert_eq!(devices.status, 200);
    let devices = devices.json();
    let devices = devices.as_array().unwrap();
    assert_eq!(devices.len(), 2);
    let current: Vec<&Value> = devices.iter().filter(|d| d["current"] == true).collect();
    assert_eq!(current.len(), 1);
    assert_eq!(current[0]["id"], second["device"]["id"]);

    // A device code logs in a third device.
    let code = server.post("/api/v1/device-codes", Some(&token), &Value::Null);
    assert_eq!(code.status, 200, "{}", text(&code));
    let code = code.json();
    assert_eq!(code["expires_in_s"], 600);
    let third = server.post(
        "/api/v1/device-codes/redeem",
        None,
        &json!({"code": code["code"], "device": {"name": "Watch", "app": "sky"}}),
    );
    assert_eq!(third.status, 200, "{}", text(&third));
    assert_eq!(third.json()["device"]["app"], "sky");

    // Password check and change.
    let check = server.post(
        "/api/v1/password/check",
        Some(&token),
        &json!({"password": PASSWORD}),
    );
    assert_eq!(check.status, 204, "{}", text(&check));
    let change = server.post(
        "/api/v1/password",
        Some(&token),
        &json!({"old": PASSWORD, "new": "another horse"}),
    );
    assert_eq!(change.status, 204, "{}", text(&change));
    let weak = server.post(
        "/api/v1/password",
        Some(&token),
        &json!({"old": "another horse", "new": "short"}),
    );
    assert_error(&weak, 400, "weak_password");

    // Logging out is removing the own device.
    let id = second["device"]["id"].as_str().unwrap();
    let removed = server.send(
        "DELETE",
        &format!("/api/v1/devices/{id}"),
        Some(&token),
        b"",
    );
    assert_eq!(removed.status, 204, "{}", text(&removed));
    assert_error(&server.get("/api/v1/me", Some(&token)), 401, "unauthorized");
    // The other devices stay.
    assert_eq!(
        server.get("/api/v1/me", Some(&self::token(&first))).status,
        200
    );
}

#[test]
fn disabled_user_is_403() {
    let server = start(true);
    let session = server.user("kim");
    server.accounts().set_disabled("kim", true).unwrap();
    assert_error(
        &server.get("/api/v1/me", Some(&token(&session))),
        403,
        "disabled",
    );
    assert_error(
        &server.post("/api/v1/login", None, &login("kim", PASSWORD)),
        403,
        "disabled",
    );
}

#[test]
fn foreign_token_reaches_nothing() {
    let server = start(true);
    let alex = server.user("alex");
    let kim = server.user("kim");
    let kim_token = token(&kim);
    let alex_device = alex["device"]["id"].as_str().unwrap();

    let removed = server.send(
        "DELETE",
        &format!("/api/v1/devices/{alex_device}"),
        Some(&kim_token),
        b"",
    );
    assert_error(&removed, 404, "not_found");
    // Alex is still logged in.
    assert_eq!(server.get("/api/v1/me", Some(&token(&alex))).status, 200);
    // Not a device id at all is a 404 as well.
    let nonsense = server.send("DELETE", "/api/v1/devices/nonsense", Some(&kim_token), b"");
    assert_error(&nonsense, 404, "not_found");

    let devices = server.get("/api/v1/devices", Some(&kim_token));
    assert_eq!(devices.status, 200);
    let listed = text(&devices);
    assert!(!listed.contains(alex_device), "{listed}");
    assert!(!listed.contains("alex"), "{listed}");
    let me = text(&server.get("/api/v1/me", Some(&kim_token)));
    assert!(!me.contains("alex"), "{me}");
}

#[test]
fn upload_key_is_no_device_token_and_back() {
    let server = start(true);
    let session = server.user("kim");
    let device_token = token(&session);

    assert_error(
        &server.get("/api/v1/me", Some(&server.key)),
        401,
        "unauthorized",
    );
    assert_error(&server.get("/api/v1/me", None), 401, "unauthorized");
    let files = [("dem.pmtiles", b"elevation".as_slice())];
    let upload = server.send(
        "POST",
        "/api/v1/uploads",
        Some(&device_token),
        &manifest(V1, &files),
    );
    assert_error(&upload, 401, "unauthorized");
    let remove = server.send("DELETE", "/api/v1/packages/mini", Some(&device_token), b"");
    assert_error(&remove, 401, "unauthorized");
    let unknown = server.get("/api/v1/anything", Some(&device_token));
    assert_error(&unknown, 401, "unauthorized");
}

#[test]
fn sixth_wrong_password_waits() {
    let server = start(true);
    server.user("kim");
    for _ in 0..5 {
        let wrong = server.post("/api/v1/login", None, &login("kim", "wrong horse"));
        assert_error(&wrong, 401, "wrong_credentials");
    }
    let right = server.post("/api/v1/login", None, &login("kim", PASSWORD));
    assert_error(&right, 429, "too_many_attempts");
    let wait = right.json()["retry_after_s"].as_u64().unwrap();
    assert!((1..=60).contains(&wait), "{wait}");
    let header: u64 = right.header("retry-after").unwrap().parse().unwrap();
    assert_eq!(header, wait);
}

#[test]
fn wrong_password_check_waits_too() {
    let server = start(true);
    let session = server.user("kim");
    let token = token(&session);
    for _ in 0..5 {
        let wrong = server.post(
            "/api/v1/password/check",
            Some(&token),
            &json!({"password": "wrong horse"}),
        );
        assert_error(&wrong, 401, "wrong_credentials");
    }
    let right = server.post(
        "/api/v1/password/check",
        Some(&token),
        &json!({"password": PASSWORD}),
    );
    assert_error(&right, 429, "too_many_attempts");
    let change = server.post(
        "/api/v1/password",
        Some(&token),
        &json!({"old": PASSWORD, "new": "another horse"}),
    );
    assert_error(&change, 429, "too_many_attempts");
}

#[test]
fn expired_and_unknown_code_differ() {
    let server = start(true);
    let eight_days_ago = now_ms() - INVITE_VALID_MS - 24 * 3600 * 1000;
    let old = server
        .accounts()
        .add_user("kim", "Kim", eight_days_ago)
        .unwrap();
    let expired = server.post("/api/v1/invites/redeem", None, &redeem(&old, PASSWORD));
    assert_error(&expired, 400, "expired_code");
    let unknown = server.post(
        "/api/v1/invites/redeem",
        None,
        &redeem("abcd efgh-jkln", PASSWORD),
    );
    assert_error(&unknown, 400, "invalid_code");
    let device_code = server.post(
        "/api/v1/device-codes/redeem",
        None,
        &json!({"code": "ABCD-EFGH-JKLN", "device": device("Phone")}),
    );
    assert_error(&device_code, 400, "invalid_code");

    let fresh = server
        .accounts()
        .add_user("alex", "Alex", now_ms())
        .unwrap();
    let weak = server.post("/api/v1/invites/redeem", None, &redeem(&fresh, "short"));
    assert_error(&weak, 400, "weak_password");
    let no_name = server.post(
        "/api/v1/invites/redeem",
        None,
        &json!({"code": fresh, "password": PASSWORD, "device": device("  ")}),
    );
    assert_error(&no_name, 400, "bad_request");
    // Lower case with spaces is accepted.
    let sloppy = format!(" {} ", fresh.to_lowercase());
    let ok = server.post("/api/v1/invites/redeem", None, &redeem(&sloppy, PASSWORD));
    assert_eq!(ok.status, 200, "{}", text(&ok));
    // Used is expired, not unknown.
    let again = server.post("/api/v1/invites/redeem", None, &redeem(&fresh, PASSWORD));
    assert_error(&again, 400, "expired_code");
}

#[test]
fn request_log_has_no_secret() {
    let server = start(true);
    let code = server.accounts().add_user("kim", "Kim", now_ms()).unwrap();
    let session = server.post("/api/v1/invites/redeem", None, &redeem(&code, PASSWORD));
    assert_eq!(session.status, 200);
    let session = session.json();
    let logged_in = server.post("/api/v1/login", None, &login("kim", PASSWORD));
    assert_eq!(logged_in.status, 200);
    let second = token(&logged_in.json());
    assert_eq!(server.get("/api/v1/me", Some(&token(&session))).status, 200);
    let device_code = server.post("/api/v1/device-codes", Some(&second), &Value::Null);
    let device_code = device_code.json()["code"].as_str().unwrap().to_string();

    let lines = server.running.log_lines();
    assert!(lines.len() >= 4, "{lines:?}");
    for line in &lines {
        for secret in [
            PASSWORD,
            "horse",
            &code,
            &token(&session),
            &second,
            &device_code,
        ] {
            assert!(!line.contains(secret), "{line}");
        }
    }
}

#[test]
fn too_large_and_broken_bodies() {
    let server = start(true);
    let big = vec![b' '; 17 << 10];
    let reply = server.send("POST", "/api/v1/login", None, &big);
    assert_eq!(reply.status, 413, "{}", text(&reply));
    let broken = server.send("POST", "/api/v1/login", None, b"{");
    assert_error(&broken, 400, "bad_request");
    let wrong_shape = server.send("POST", "/api/v1/login", None, br#"{"login": 3}"#);
    assert_error(&wrong_shape, 400, "bad_request");

    // The same for routes behind a device token.
    let session = server.user("kim");
    let token = token(&session);
    let reply = server.send("POST", "/api/v1/password/check", Some(&token), &big);
    assert_eq!(reply.status, 413, "{}", text(&reply));
    let broken = server.send("POST", "/api/v1/password", Some(&token), b"{");
    assert_error(&broken, 400, "bad_request");
}

/// Sends a head with `Content-Length: 100` and ten bytes of body, then waits.
fn stalled_body(server: &Server, path: &str, auth: Option<&str>) -> Reply {
    let mut stream = TcpStream::connect(server.addr()).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let auth = auth
        .map(|key| format!("Authorization: Bearer {key}\r\n"))
        .unwrap_or_default();
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: x\r\n{auth}Content-Length: 100\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(b"{\"login\":\"").unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    parse_reply(&bytes)
}

#[test]
fn stalled_body_gets_408() {
    let server = start_with(
        true,
        Timeouts {
            body_idle: Duration::from_secs(1),
            ..Timeouts::default()
        },
    );
    let reply = stalled_body(&server, "/api/v1/login", None);
    assert_eq!(reply.status, 408);
    // The manifest of an upload as well.
    let key = server.key.clone();
    let reply = stalled_body(&server, "/api/v1/uploads", Some(&key));
    assert_eq!(reply.status, 408);
}

#[test]
fn reader_that_stalls_is_dropped() {
    let server = start_with(
        false,
        Timeouts {
            write_idle: Duration::from_secs(1),
            ..Timeouts::default()
        },
    );
    // Larger than what the socket buffers of both ends hold.
    let big: Vec<u8> = (0..32u32 << 20).map(|i| (i % 251) as u8).collect();
    let files = [("basemap.pmtiles", big.as_slice())];
    let begun = server.send(
        "POST",
        "/api/v1/uploads",
        Some(&server.key),
        &manifest(V1, &files),
    );
    assert_eq!(begun.status, 200, "{}", text(&begun));
    let put = server.send(
        "PUT",
        &format!("/api/v1/uploads/mini/{V1}/basemap.pmtiles?offset=0"),
        Some(&server.key),
        &big,
    );
    assert_eq!(put.status, 200, "{}", text(&put));
    let commit = server.send(
        "POST",
        &format!("/api/v1/uploads/mini/{V1}/commit"),
        Some(&server.key),
        b"",
    );
    assert_eq!(commit.status, 200, "{}", text(&commit));

    let mut stream = TcpStream::connect(server.addr()).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let request = format!(
        "GET /packages/mini/{V1}/basemap.pmtiles HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).unwrap();
    // Read nothing for a while: the server gives up on this connection.
    std::thread::sleep(Duration::from_secs(4));
    let mut bytes = Vec::new();
    // A reset is a dropped connection as well.
    let _ = stream.read_to_end(&mut bytes);
    assert!(
        bytes.len() < big.len(),
        "read {} of {} bytes",
        bytes.len(),
        big.len()
    );
    assert!(bytes.starts_with(b"HTTP/1.1 200"));
}

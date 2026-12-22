//! Live positions over HTTP: held in memory, shown only to the recipients.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{SystemTime, UNIX_EPOCH};

use core_sync::chat::chat_id;
use core_sync::wire::{AppKind, Login, NewDevice, RedeemInvite};
use serde_json::{Value, json};
use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::testing::{self, RunningServer};

struct Server {
    url: String,
    _dir: TempDir,
    running: RunningServer,
}

struct User {
    id: Uuid,
    token: String,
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

fn start() -> Server {
    let dir = tempfile::tempdir().unwrap();
    let config = Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        library: dir.path().join("library"),
        upload_key: zerogrid_server::new_key().unwrap(),
        keep_old_hours: 24,
        min_free_mb: 0,
        data: Some(dir.path().join("data")),
        public_url: None,
        apple: None,
        calls: None,
    };
    let running = testing::spawn(config).unwrap();
    Server {
        url: running.url.clone(),
        _dir: dir,
        running,
    }
}

/// What a request answered.
struct Answer {
    status: u16,
    body: Value,
}

impl Answer {
    fn error(&self) -> &str {
        self.body["error"].as_str().unwrap_or("")
    }
}

impl Server {
    fn user(&self, login: &str) -> User {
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
        User {
            id: session.user.id,
            token: session.token,
        }
    }

    /// Another device of `login`: its token and its id.
    fn second_device(&self, login: &str) -> (String, Uuid) {
        let session = self
            .running
            .accounts()
            .unwrap()
            .login(
                &Login {
                    login: login.into(),
                    password: "correct horse".into(),
                    device: NewDevice {
                        name: "Phone".into(),
                        app: AppKind::Trail,
                    },
                },
                now_ms(),
            )
            .unwrap();
        (session.token, session.device.id)
    }

    fn send(&self, method: &str, path: &str, token: Option<&str>, body: &[u8]) -> Answer {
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
                req.send(body)
            }
        }
        .unwrap();
        let status = response.status().as_u16();
        let bytes = response.into_body().read_to_vec().unwrap();
        Answer {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    fn report(&self, token: &str, body: &Value) -> Answer {
        self.send(
            "PUT",
            "/api/v1/live",
            Some(token),
            body.to_string().as_bytes(),
        )
    }

    fn end(&self, token: &str, share: Uuid) -> Answer {
        self.send(
            "DELETE",
            &format!("/api/v1/live?share={share}"),
            Some(token),
            b"",
        )
    }

    /// What `token` sees, as the list of the answer.
    fn seen(&self, token: &str) -> Vec<Value> {
        let answer = self.send("GET", "/api/v1/live", Some(token), b"");
        assert_eq!(answer.status, 200, "{}", answer.body);
        answer.body.as_array().unwrap().clone()
    }
}

fn body(share: Uuid, to: &[&User], lat: f64) -> Value {
    json!({
        "share": share, "recipients": to.iter().map(|u| u.id).collect::<Vec<_>>(),
        "lat": lat, "lon": 13.25, "accuracy_m": 5.0, "course_deg": 90.0,
        "age_ms": 1500, "ends_in_s": null,
    })
}

#[test]
fn only_recipients_see_it() {
    let server = start();
    let (alex, kim, sam) = (server.user("alex"), server.user("kim"), server.user("sam"));
    let share = Uuid::now_v7();
    assert_eq!(
        server
            .report(&alex.token, &body(share, &[&kim], 51.5))
            .status,
        204
    );
    let seen = server.seen(&kim.token);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["user"], json!(alex.id));
    assert_eq!(seen[0]["lat"], json!(51.5));
    assert_eq!(seen[0]["lon"], json!(13.25));
    assert_eq!(seen[0]["accuracy_m"], json!(5.0));
    assert_eq!(seen[0]["course_deg"], json!(90.0));
    assert!(seen[0]["age_ms"].as_u64().unwrap() >= 1500);
    assert_eq!(seen[0]["ends_in_s"], Value::Null);
    assert!(server.seen(&sam.token).is_empty());
    assert!(server.seen(&alex.token).is_empty());
}

#[test]
fn only_the_last_position_is_kept() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let share = Uuid::now_v7();
    for lat in [50.0, 50.5, 51.0] {
        assert_eq!(
            server
                .report(&alex.token, &body(share, &[&kim], lat))
                .status,
            204
        );
    }
    let seen = server.seen(&kim.token);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["lat"], json!(51.0));
}

#[test]
fn ending_takes_it_away() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let share = Uuid::now_v7();
    server.report(&alex.token, &body(share, &[&kim], 51.0));
    assert_eq!(server.end(&alex.token, share).status, 204);
    assert!(server.seen(&kim.token).is_empty());
    // Ending what does not run is no error.
    assert_eq!(server.end(&alex.token, share).status, 204);
    assert_eq!(server.end(&alex.token, Uuid::now_v7()).status, 204);
}

#[test]
fn ending_another_share_leaves_the_running_one() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    server.report(&alex.token, &body(Uuid::now_v7(), &[&kim], 51.0));
    assert_eq!(server.end(&alex.token, Uuid::now_v7()).status, 204);
    assert_eq!(server.seen(&kim.token).len(), 1);
}

#[test]
fn a_late_report_does_not_bring_it_back() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let share = Uuid::now_v7();
    server.report(&alex.token, &body(share, &[&kim], 51.0));
    server.end(&alex.token, share);
    let late = server.report(&alex.token, &body(share, &[&kim], 51.1));
    assert_eq!((late.status, late.error()), (409, "live_ended"));
    assert!(server.seen(&kim.token).is_empty());
    // Also when the end came before the first report.
    let early = Uuid::now_v7();
    server.end(&alex.token, early);
    let late = server.report(&alex.token, &body(early, &[&kim], 51.1));
    assert_eq!((late.status, late.error()), (409, "live_ended"));
    assert!(server.seen(&kim.token).is_empty());
}

#[test]
fn a_second_device_replaces_the_first() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let (phone, _) = server.second_device("alex");
    let (old, new) = (Uuid::now_v7(), Uuid::now_v7());
    server.report(&alex.token, &body(old, &[&kim], 50.0));
    assert_eq!(server.report(&phone, &body(new, &[&kim], 52.0)).status, 204);
    let late = server.report(&alex.token, &body(old, &[&kim], 50.1));
    assert_eq!((late.status, late.error()), (409, "live_ended"));
    assert_eq!(server.seen(&kim.token)[0]["lat"], json!(52.0));
}

#[test]
fn a_recipient_left_out_sees_nothing_more() {
    let server = start();
    let (alex, kim, sam) = (server.user("alex"), server.user("kim"), server.user("sam"));
    let share = Uuid::now_v7();
    server.report(&alex.token, &body(share, &[&kim, &sam], 51.0));
    assert_eq!(server.seen(&kim.token).len(), 1);
    server.report(&alex.token, &body(share, &[&sam], 51.1));
    assert!(server.seen(&kim.token).is_empty());
    assert_eq!(server.seen(&sam.token).len(), 1);
}

#[test]
fn a_disabled_sender_is_not_shown() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    server.report(&alex.token, &body(Uuid::now_v7(), &[&kim], 51.0));
    let accounts = server.running.accounts().unwrap();
    accounts.set_disabled("alex", true).unwrap();
    assert!(server.seen(&kim.token).is_empty());
    accounts.set_disabled("alex", false).unwrap();
    assert_eq!(server.seen(&kim.token).len(), 1);
}

#[test]
fn a_disabled_recipient_alone_is_refused() {
    let server = start();
    let (alex, kim, sam) = (server.user("alex"), server.user("kim"), server.user("sam"));
    server
        .running
        .accounts()
        .unwrap()
        .set_disabled("kim", true)
        .unwrap();
    // A refused report ends its share, so each try has its own.
    let share = Uuid::now_v7();
    let refused = server.report(&alex.token, &body(share, &[&kim], 51.0));
    assert_eq!((refused.status, refused.error()), (409, "no_recipient"));
    // Alone, or with nobody who exists, or the sender only.
    let nobody = json!({"share": Uuid::now_v7(), "recipients": [Uuid::now_v7()], "lat": 1.0, "lon": 2.0,
        "accuracy_m": null, "course_deg": null, "age_ms": 0, "ends_in_s": null});
    assert_eq!(server.report(&alex.token, &nobody).error(), "no_recipient");
    assert_eq!(
        server
            .report(&alex.token, &body(Uuid::now_v7(), &[&alex], 51.0))
            .error(),
        "no_recipient"
    );
    // With another one the disabled one just drops out.
    assert_eq!(
        server
            .report(&alex.token, &body(Uuid::now_v7(), &[&kim, &sam], 51.0))
            .status,
        204
    );
    assert_eq!(server.seen(&sam.token).len(), 1);
}

#[test]
fn signing_the_device_out_ends_it() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let (phone, phone_id) = server.second_device("alex");
    let share = Uuid::now_v7();
    server.report(&phone, &body(share, &[&kim], 51.0));
    assert_eq!(server.seen(&kim.token).len(), 1);
    let gone = server.send(
        "DELETE",
        &format!("/api/v1/devices/{phone_id}"),
        Some(&alex.token),
        b"",
    );
    assert_eq!(gone.status, 204);
    assert!(server.seen(&kim.token).is_empty());
}

#[test]
fn without_a_token_nothing() {
    let server = start();
    let kim = server.user("kim");
    let report = body(Uuid::now_v7(), &[&kim], 51.0).to_string();
    let share = Uuid::now_v7();
    let answers = [
        server.send("PUT", "/api/v1/live", None, report.as_bytes()),
        server.send("DELETE", &format!("/api/v1/live?share={share}"), None, b""),
        server.send("GET", "/api/v1/live", None, b""),
    ];
    for answer in answers {
        assert_eq!((answer.status, answer.error()), (401, "unauthorized"));
    }
}

#[test]
fn bad_places_are_refused() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let share = Uuid::now_v7();
    for (lat, lon) in [(91.0, 13.0), (-91.0, 13.0), (50.0, 181.0)] {
        let mut report = body(share, &[&kim], lat);
        report["lon"] = json!(lon);
        let answer = server.report(&alex.token, &report);
        assert_eq!(
            (answer.status, answer.error()),
            (400, "bad_request"),
            "{lat} {lon}"
        );
    }
    let mut none = body(share, &[&kim], 51.0);
    none["recipients"] = json!([]);
    assert_eq!(server.report(&alex.token, &none).status, 400);
    let mut many = body(share, &[&kim], 51.0);
    many["recipients"] = json!((0..51).map(|_| Uuid::now_v7()).collect::<Vec<_>>());
    assert_eq!(server.report(&alex.token, &many).status, 400);
    let mut fifty = body(share, &[&kim], 51.0);
    let mut ids: Vec<Uuid> = (0..49).map(|_| Uuid::now_v7()).collect();
    ids.push(kim.id);
    fifty["recipients"] = json!(ids);
    assert_eq!(server.report(&alex.token, &fifty).status, 204);
    // Not JSON, and an end without a share.
    assert_eq!(
        server
            .send("PUT", "/api/v1/live", Some(&alex.token), b"nope")
            .status,
        400
    );
    for path in ["/api/v1/live", "/api/v1/live?share=x"] {
        let answer = server.send("DELETE", path, Some(&alex.token), b"");
        assert_eq!(
            (answer.status, answer.error()),
            (400, "bad_request"),
            "{path}"
        );
    }
}

#[test]
fn a_report_with_no_time_left_is_over() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let share = Uuid::now_v7();
    let mut report = body(share, &[&kim], 51.0);
    report["ends_in_s"] = json!(600);
    assert_eq!(server.report(&alex.token, &report).status, 204);
    let seen = server.seen(&kim.token);
    let left = seen[0]["ends_in_s"].as_u64().unwrap();
    assert!((599..=600).contains(&left), "{left}");
    report["ends_in_s"] = json!(0);
    assert_eq!(server.report(&alex.token, &report).error(), "live_ended");
    assert!(server.seen(&kim.token).is_empty());
}

#[test]
fn an_end_more_than_a_day_off_is_refused() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let share = Uuid::now_v7();
    let mut report = body(share, &[&kim], 51.0);
    for ends_in_s in [24 * 3600 + 1, u64::MAX] {
        report["ends_in_s"] = json!(ends_in_s);
        let answer = server.report(&alex.token, &report);
        assert_eq!((answer.status, answer.error()), (400, "bad_request"));
    }
    assert!(server.seen(&kim.token).is_empty());
    // It is not over by that.
    report["ends_in_s"] = json!(24 * 3600);
    assert_eq!(server.report(&alex.token, &report).status, 204);
    assert_eq!(server.seen(&kim.token).len(), 1);
}

#[test]
fn nobody_left_takes_the_position_away() {
    let server = start();
    let (alex, kim, sam) = (server.user("alex"), server.user("kim"), server.user("sam"));
    let share = Uuid::now_v7();
    server.report(&alex.token, &body(share, &[&kim, &sam], 51.0));
    server
        .running
        .accounts()
        .unwrap()
        .set_disabled("sam", true)
        .unwrap();
    let refused = server.report(&alex.token, &body(share, &[&sam], 51.1));
    assert_eq!((refused.status, refused.error()), (409, "no_recipient"));
    assert!(server.seen(&kim.token).is_empty());
    let late = server.report(&alex.token, &body(share, &[&kim], 51.2));
    assert_eq!((late.status, late.error()), (409, "live_ended"));
}

#[test]
fn a_device_removed_while_reporting_shares_nothing() {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let (phone, phone_id) = server.second_device("alex");
    let report = body(Uuid::now_v7(), &[&kim], 51.0).to_string();
    let (first, rest) = report.as_bytes().split_at(report.len() / 2);
    let addr = server
        .url
        .trim_start_matches("http://")
        .trim_end_matches('/');
    let mut stream = TcpStream::connect(addr).unwrap();
    let head = format!(
        "PUT /api/v1/live HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {phone}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        report.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(first).unwrap();
    stream.flush().unwrap();
    // The server has the head, so the device is checked; the body is not in.
    std::thread::sleep(std::time::Duration::from_millis(500));
    let accounts = server.running.accounts().unwrap();
    let caller = accounts.authenticate(&alex.token, now_ms()).unwrap();
    accounts.remove_device(&caller, phone_id).unwrap();
    stream.write_all(rest).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 401"), "{answer}");
    assert!(server.seen(&kim.token).is_empty());
}

#[test]
fn the_log_names_no_place() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let share = Uuid::now_v7();
    server.report(&alex.token, &body(share, &[&kim], 51.123_456));
    server.seen(&kim.token);
    server.end(&alex.token, share);
    // Refused reports: out of range (400), and late (409).
    let mut bad = body(share, &[&kim], 91.987_654);
    bad["lon"] = json!(13.456_789);
    let refused = [
        server.report(&alex.token, &bad),
        server.report(&alex.token, &body(share, &[&kim], 51.654_321)),
    ];
    assert_eq!((refused[0].status, refused[1].status), (400, 409));
    let log = server.running.log_lines().join("\n");
    assert!(log.contains("PUT /api/v1/live 204"), "{log}");
    for number in ["51.12", "13.25", "91.98", "13.45", "51.65"] {
        assert!(!log.contains(number), "{number} in {log}");
        for answer in &refused {
            assert!(!answer.body.to_string().contains(number), "{}", answer.body);
        }
    }
}

#[test]
fn the_status_says_live() {
    let server = start();
    let status = server.send("GET", "/api/v1/status", None, b"").body;
    assert_eq!(status["live"], json!(true));
}

#[test]
fn a_live_message_is_delivered() {
    let server = start();
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let at = now_ms();
    let item = json!({
        "kind": "message", "id": Uuid::now_v7(), "parent": null, "updated_at_ms": at,
        "deleted": false, "format": 2, "files": [],
        "data": {
            "chat": chat_id(alex.id, kim.id), "from": alex.id, "peer": kim.id,
            "sent_at_ms": at, "text": "",
            "attachment": {"type": "live", "share": Uuid::now_v7(), "begins": true,
                "until_ms": at + 3_600_000},
        },
    });
    let body = json!({"items": [item]}).to_string();
    let pushed = server.send(
        "POST",
        "/api/v1/sync/items",
        Some(&alex.token),
        body.as_bytes(),
    );
    assert_eq!(pushed.status, 200, "{}", pushed.body);
    assert_eq!(
        pushed.body["results"][0]["status"],
        json!("accepted"),
        "{}",
        pushed.body
    );
    let changes = server.send("GET", "/api/v1/sync/changes?since=0", Some(&kim.token), b"");
    let items = changes.body["items"].as_array().unwrap();
    let delivered = items
        .iter()
        .find(|i| i["kind"] == json!("message"))
        .unwrap_or_else(|| panic!("no message in {}", changes.body));
    assert_eq!(delivered["data"]["attachment"]["type"], json!("live"));
    assert_eq!(delivered["format"], json!(2));
    assert_eq!(delivered["data"]["text"], json!(""));
}

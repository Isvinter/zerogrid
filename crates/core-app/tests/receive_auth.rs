//! Pairing and sessions, seen from a device that only knows the protocol.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use common::{open, open_with, temp_dir};
use core_app::wire::{
    self, HELLO_TARGET, Hello, HelloReply, PAIR_TARGET, PairCode, PairRequest, Secret, sha256,
    to_hex,
};
use core_app::{
    App, AppListener, Receiver, ReceiverOptions, RecordingStatus, Reply, SignedHead, TransferEvent,
};
use core_location::{Fix, GpxReplaySource, SourceStatus};
use core_track::TrackPoint;
use serde_json::{Value, json};
use uuid::Uuid;

const T0: i64 = 1_800_000_000_000;
const MINUTE: i64 = 60_000;
const ADDRESS: &str = "http://192.0.2.1:8080/";

fn options() -> ReceiverOptions {
    ReceiverOptions {
        free_space: Arc::new(|_| Ok(1 << 40)),
    }
}

/// A Base with its own folder, removed at the end.
struct Base {
    dir: PathBuf,
    app: App,
    receiver: Arc<Receiver>,
}

impl Base {
    fn new(name: &str) -> Base {
        let dir = temp_dir(&format!("receive-{name}"));
        let app = open(&dir);
        let receiver = app.receiver(options()).unwrap();
        Base { dir, app, receiver }
    }

    fn code(&self, now_ms: i64) -> PairCode {
        self.receiver.start_pairing(ADDRESS, now_ms).unwrap().code
    }

    /// A paired phone and the session it paired with.
    fn paired(&self) -> (Phone, Session) {
        let phone = Phone::new(self.code(T0));
        let mut session = phone.connect(&self.receiver, T0).unwrap();
        assert_eq!(session.pair(&self.receiver, T0), (200, json!({})));
        (phone, session)
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn unsigned(reply: &Reply) -> (u16, Value) {
    assert_eq!(reply.mac, None);
    (reply.status, serde_json::from_slice(&reply.body).unwrap())
}

#[derive(Clone)]
struct Phone {
    code: PairCode,
    installation: Uuid,
}

struct Session {
    id: Uuid,
    key: Secret,
    counter: u64,
}

impl Phone {
    /// A new installation that scanned `code`.
    fn new(code: PairCode) -> Phone {
        Phone {
            code,
            installation: Uuid::now_v7(),
        }
    }

    fn hello(&self) -> Hello {
        Hello {
            version: 1,
            device_id: self.code.device_id,
            installation_id: self.installation,
            client_nonce: sha256(Uuid::now_v7().as_bytes()),
        }
    }

    /// The session, if `reply` proves that the paired Base sent it.
    fn check(&self, hello: &Hello, reply: &HelloReply) -> Option<Session> {
        if reply.base_id != self.code.base_id {
            return None;
        }
        let parts: [&[u8]; 6] = [
            reply.base_id.as_bytes(),
            hello.device_id.as_bytes(),
            hello.installation_id.as_bytes(),
            reply.session_id.as_bytes(),
            &hello.client_nonce,
            &reply.server_nonce,
        ];
        wire::verify(&self.code.key, "zg1 base", &parts, &reply.proof).then(|| Session {
            id: reply.session_id,
            key: wire::mac(&self.code.key, "zg1 session", &parts).into(),
            counter: 0,
        })
    }

    fn connect(&self, base: &Receiver, now_ms: i64) -> Result<Session, Reply> {
        let hello = self.hello();
        let reply = base.hello(&serde_json::to_vec(&hello).unwrap(), now_ms);
        if reply.status != 200 {
            return Err(reply);
        }
        assert_eq!(reply.mac, None);
        let reply = serde_json::from_slice(&reply.body).unwrap();
        Ok(self.check(&hello, &reply).expect("Base proves itself"))
    }

    /// The unsigned refusal of a `hello`.
    fn refused(&self, base: &Receiver, now_ms: i64) -> (u16, Value) {
        match self.connect(base, now_ms) {
            Ok(_) => panic!("hello was accepted"),
            Err(reply) => unsigned(&reply),
        }
    }
}

impl Session {
    /// The head of the next request.
    fn head(&mut self, method: &str, target: &str, body: &[u8]) -> SignedHead {
        self.head_of_length(method, target, body, body.len() as u64)
    }

    fn head_of_length(
        &mut self,
        method: &str,
        target: &str,
        body: &[u8],
        length: u64,
    ) -> SignedHead {
        self.counter += 1;
        let digest = sha256(body);
        let parts: [&[u8]; 5] = [
            method.as_bytes(),
            target.as_bytes(),
            &self.counter.to_be_bytes(),
            &length.to_be_bytes(),
            &digest,
        ];
        SignedHead {
            method: method.into(),
            target: target.into(),
            session: self.id.to_string(),
            counter: self.counter.to_string(),
            digest: to_hex(&digest),
            mac: to_hex(&wire::mac(&self.key, "zg1 request", &parts)),
            content_length: length,
        }
    }

    /// Whether `reply` is signed as the answer to request number `counter`.
    fn verifies(&self, reply: &Reply, counter: u64) -> bool {
        let tag = reply.mac.as_deref().and_then(wire::parse_hex);
        tag.is_some_and(|tag| {
            let parts: [&[u8]; 3] = [
                &counter.to_be_bytes(),
                &reply.status.to_be_bytes(),
                &sha256(&reply.body),
            ];
            wire::verify(&self.key, "zg1 response", &parts, &tag)
        })
    }

    /// Reads a signed answer to the last request.
    fn signed(&self, reply: &Reply) -> (u16, Value) {
        assert!(self.verifies(reply, self.counter), "{reply:?}");
        (reply.status, serde_json::from_slice(&reply.body).unwrap())
    }

    fn send(&mut self, base: &Receiver, target: &str, body: &[u8], now_ms: i64) -> Reply {
        let head = self.head("POST", target, body);
        match base.authorize(&head, now_ms) {
            Ok(request) => base.answer(request, body, now_ms),
            Err(reply) => reply,
        }
    }

    fn pair_as(&mut self, base: &Receiver, name: &str, now_ms: i64) -> Reply {
        let body = serde_json::to_vec(&PairRequest { name: name.into() }).unwrap();
        self.send(base, PAIR_TARGET, &body, now_ms)
    }

    /// Pairs and reads the signed answer.
    fn pair(&mut self, base: &Receiver, now_ms: i64) -> (u16, Value) {
        let reply = self.pair_as(base, "iPhone von T", now_ms);
        self.signed(&reply)
    }

    /// Whether the session still works, shown by an unknown path.
    fn works(&mut self, base: &Receiver, now_ms: i64) -> bool {
        let reply = self.send(base, "/transfer/v1/nothing", b"", now_ms);
        match reply.mac {
            Some(_) => {
                assert_eq!(self.signed(&reply), (404, json!({"code": "not_found"})));
                true
            }
            None => {
                assert_eq!(unsigned(&reply), (401, json!({})));
                false
            }
        }
    }
}

fn error(status: u16, code: &str) -> (u16, Value) {
    (status, json!({ "code": code }))
}

fn gone() -> (u16, Value) {
    (401, json!({}))
}

#[test]
fn pairing_works_once() {
    let base = Base::new("once");
    let receiver = &base.receiver;
    assert!(!receiver.active(T0));
    let pairing = receiver.start_pairing(ADDRESS, T0).unwrap();
    assert_eq!(pairing.expires_at_ms, T0 + 10 * MINUTE);
    let code = PairCode::parse(&pairing.code.to_url()).unwrap();
    assert!(receiver.active(T0));

    // Two installations scanned the code and said hello, which uses nothing up.
    let phone = Phone::new(code.clone());
    let other = Phone::new(code);
    let mut session = phone.connect(receiver, T0).unwrap();
    let mut other_session = other.connect(receiver, T0).unwrap();
    assert!(receiver.devices().unwrap().is_empty());

    assert_eq!(session.pair(receiver, T0 + 1), (200, json!({})));
    let devices = receiver.devices().unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].id, phone.code.device_id);
    assert_eq!(devices[0].name, "iPhone von T");
    assert_eq!(devices[0].paired_at_ms, T0 + 1);
    assert_eq!(devices[0].last_sent_at_ms, None);
    assert!(session.works(receiver, T0 + 1));

    assert_eq!(
        other_session.pair(receiver, T0 + 2),
        error(403, "pair_used")
    );
    assert_eq!(other.refused(receiver, T0 + 2), error(403, "pair_used"));
    // Also once the code would have expired.
    let late = T0 + 11 * MINUTE;
    assert_eq!(other.refused(receiver, late), error(403, "pair_used"));
    assert_eq!(receiver.devices().unwrap(), devices);

    // The device and the id of Base outlive a restart, the sessions do not.
    let again = base.app.receiver(options()).unwrap();
    assert!(again.active(late));
    assert!(!session.works(&again, late));
    assert!(phone.connect(&again, late).unwrap().works(&again, late));
    assert_eq!(other.refused(&again, late), error(403, "pair_used"));
    let code = again.start_pairing(ADDRESS, late).unwrap().code;
    assert_eq!(code.base_id, phone.code.base_id);
    assert_ne!(code.device_id, phone.code.device_id);

    let refused = receiver.start_pairing("file:///x", T0).unwrap_err();
    assert_eq!(refused.code(), "transfer_pair_code");
}

#[test]
fn pairing_expires_after_ten_minutes() {
    let base = Base::new("expires");
    let receiver = &base.receiver;
    let end = T0 + 600_000;

    let phone = Phone::new(base.code(T0));
    let mut session = phone.connect(receiver, end - 1).unwrap();
    assert!(receiver.active(end - 1));
    assert!(!receiver.active(end));
    assert_eq!(phone.refused(receiver, end), error(403, "pair_expired"));
    // The session that is still alive is told so as well, with a signature.
    assert_eq!(session.pair(receiver, end), error(403, "pair_expired"));
    assert!(receiver.devices().unwrap().is_empty());

    let phone = Phone::new(base.code(T0));
    let mut session = phone.connect(receiver, end - 1).unwrap();
    assert_eq!(session.pair(receiver, end - 1), (200, json!({})));
    assert!(receiver.active(end));
}

#[test]
fn closing_dialog_voids_unused_code() {
    let base = Base::new("closing");
    let receiver = &base.receiver;
    let phone = Phone::new(base.code(T0));
    let mut session = phone.connect(receiver, T0).unwrap();
    let mut reading = phone.connect(receiver, T0).unwrap();
    let body = br#"{"name":"x"}"#;
    let request = receiver
        .authorize(&reading.head("POST", PAIR_TARGET, body), T0)
        .unwrap();
    receiver.close_pairing();
    assert!(!receiver.active(T0));
    assert_eq!(unsigned(&receiver.answer(request, body, T0)), gone());
    assert_eq!(unsigned(&session.pair_as(receiver, "x", T0)), gone());
    assert_eq!(phone.refused(receiver, T0), gone());

    // So does a new code.
    let old = Phone::new(base.code(T0));
    let mut session = old.connect(receiver, T0).unwrap();
    let new = Phone::new(base.code(T0));
    assert_eq!(unsigned(&session.pair_as(receiver, "x", T0)), gone());
    assert_eq!(old.refused(receiver, T0), gone());
    assert!(receiver.devices().unwrap().is_empty());
    let mut session = new.connect(receiver, T0).unwrap();
    assert_eq!(session.pair(receiver, T0), (200, json!({})));
}

#[test]
fn lost_pair_answer_can_be_repeated() {
    let base = Base::new("repeated");
    let receiver = &base.receiver;
    let (phone, mut session) = base.paired();
    let devices = receiver.devices().unwrap();

    // Neither closing the dialog nor a new code matters any more.
    receiver.close_pairing();
    base.code(T0 + 1);
    assert_eq!(session.pair(receiver, T0 + MINUTE), (200, json!({})));
    let end = T0 + 10 * MINUTE;
    let mut session = phone.connect(receiver, end - 1).unwrap();
    let reply = session.pair_as(receiver, "another name", end - 1);
    assert_eq!(session.signed(&reply), (200, json!({})));
    assert_eq!(session.pair(receiver, end), error(403, "pair_expired"));
    // Nothing but pairing again has expired.
    assert!(session.works(receiver, end));
    assert_eq!(receiver.devices().unwrap(), devices);

    let other = Phone::new(phone.code.clone());
    assert_eq!(
        other.refused(receiver, T0 + MINUTE),
        error(403, "pair_used")
    );
}

#[test]
fn base_proves_itself_first() {
    let base = Base::new("proves");
    let phone = Phone::new(base.code(T0));
    let hello = phone.hello();
    let reply = base
        .receiver
        .hello(&serde_json::to_vec(&hello).unwrap(), T0);
    let reply: HelloReply = serde_json::from_slice(&reply.body).unwrap();
    assert!(phone.check(&hello, &reply).is_some());

    let changes: [fn(&mut Hello, &mut HelloReply); 7] = [
        |_, reply| reply.proof[0] ^= 1,
        |_, reply| reply.proof[31] ^= 0x80,
        |_, reply| reply.base_id = Uuid::now_v7(),
        |_, reply| reply.session_id = Uuid::now_v7(),
        |_, reply| reply.server_nonce[0] ^= 1,
        |hello, _| hello.client_nonce[31] ^= 1,
        |hello, _| hello.installation_id = Uuid::now_v7(),
    ];
    for (i, change) in changes.iter().enumerate() {
        let (mut hello, mut reply) = (hello.clone(), reply.clone());
        change(&mut hello, &mut reply);
        assert!(phone.check(&hello, &reply).is_none(), "change {i}");
    }
    // The id of Base is part of the proof, not just compared.
    let mut fooled = phone.clone();
    fooled.code.base_id = Uuid::now_v7();
    let mut reply_of_other = reply.clone();
    reply_of_other.base_id = fooled.code.base_id;
    assert!(fooled.check(&hello, &reply_of_other).is_none());
    // Another Base cannot know the key.
    let mut foreign = phone.clone();
    foreign.code.key = [9; 32].into();
    assert!(foreign.check(&hello, &reply).is_none());
}

#[test]
fn hello_refuses_what_it_does_not_understand() {
    let base = Base::new("hello");
    let phone = Phone::new(base.code(T0));
    let answer = |body: &[u8]| unsigned(&base.receiver.hello(body, T0));
    assert_eq!(answer(b""), error(400, "bad_request"));
    assert_eq!(answer(br#"{"version":1}"#), error(400, "bad_request"));
    // Whatever else another version contains.
    assert_eq!(
        answer(br#"{"version":2,"x":0}"#),
        error(426, "transfer_version")
    );
    let mut body = serde_json::to_vec(&phone.hello()).unwrap();
    body.resize(4096, b' ');
    assert_eq!(answer(&body).0, 200);
    body.push(b' ');
    assert_eq!(answer(&body), (413, json!({})));
    let mut unknown = phone;
    unknown.code.device_id = Uuid::now_v7();
    assert_eq!(unknown.refused(&base.receiver, T0), gone());
}

#[test]
fn changed_or_replayed_request_is_refused() {
    let base = Base::new("changed");
    let receiver = &base.receiver;
    let (phone, mut session) = base.paired();
    let target = "/transfer/v1/uploads/1?offset=0";
    let body = b"some bytes";

    let good = session.head("PUT", target, body);
    let refused = |head: &SignedHead, now_ms| {
        unsigned(&receiver.authorize(head, now_ms).expect_err("was accepted"))
    };
    let changes: [fn(&mut SignedHead); 20] = [
        |head| head.method = "POST".into(),
        |head| head.target = "/transfer/v1/uploads/1?offset=1".into(),
        |head| head.target = "/transfer/v1/uploads/1".into(),
        |head| head.counter = "1000".into(),
        |head| head.counter = format!("0{}", head.counter),
        |head| head.counter = format!("+{}", head.counter),
        |head| head.counter = "0".into(),
        |head| head.counter = String::new(),
        |head| head.content_length += 1,
        |head| head.digest = to_hex(&sha256(b"other bytes")),
        |head| head.digest = head.digest.to_uppercase(),
        |head| head.digest = String::new(),
        |head| head.mac = to_hex(&[0; 32]),
        |head| head.mac = head.mac.to_uppercase(),
        |head| head.mac = head.mac[..62].into(),
        |head| head.mac = String::new(),
        |head| head.session = Uuid::now_v7().to_string(),
        |head| head.session = head.session.to_uppercase(),
        |head| head.session = head.session.replace('-', ""),
        |head| head.session = String::new(),
    ];
    for (i, change) in changes.iter().enumerate() {
        let mut head = good.clone();
        change(&mut head);
        assert_eq!(refused(&head, T0), gone(), "change {i}");
    }

    // None of these used up the counter. Changed content is found later, and
    // the refusal is signed.
    for changed in [&b"some bytez"[..], b"some byte", b"some bytes!", b""] {
        let head = session.head("PUT", target, body);
        let request = receiver.authorize(&head, T0).unwrap();
        let reply = receiver.answer(request, changed, T0);
        assert_eq!(session.signed(&reply), error(400, "bad_request"));
    }
    let last = session.head("PUT", target, body);
    receiver.authorize(&last, T0).unwrap();
    assert_eq!(refused(&last, T0), (409, json!({})));
    assert_eq!(refused(&good, T0), (409, json!({})));

    // A recorded request belongs to its session.
    let mut other = phone.connect(receiver, T0).unwrap();
    let mut moved = last.clone();
    moved.session = other.id.to_string();
    assert_eq!(refused(&moved, T0), gone());
    assert!(other.works(receiver, T0));

    // The same requests from two threads at once. Each thread waits for the
    // other before every request without sleeping: waking up takes longer than
    // checking a request, and the two would never meet.
    let heads: Vec<SignedHead> = (0..5000)
        .map(|_| session.head("PUT", target, body))
        .collect();
    let arrived = AtomicUsize::new(0);
    let send_all = || -> Vec<u16> {
        let send = |(i, head)| {
            arrived.fetch_add(1, Ordering::SeqCst);
            while arrived.load(Ordering::SeqCst) < 2 * (i + 1) {
                std::hint::spin_loop();
            }
            receiver
                .authorize(head, T0)
                .map_or_else(|r| r.status, |_| 200)
        };
        heads.iter().enumerate().map(send).collect()
    };
    let [one, two] = std::thread::scope(|scope| {
        [scope.spawn(send_all), scope.spawn(send_all)].map(|thread| thread.join().unwrap())
    });
    for statuses in one.iter().zip(&two) {
        assert!(matches!(statuses, (200, 409) | (409, 200)), "{statuses:?}");
    }
}

#[test]
fn invalid_requests_keep_no_session_alive() {
    let base = Base::new("invalid");
    let receiver = &base.receiver;
    let (phone, mut session) = base.paired();

    // An invalid signature does not confirm a session.
    let mut unconfirmed = phone.connect(receiver, T0).unwrap();
    let mut forged = unconfirmed.head("GET", "/transfer/v1/uploads/1", b"");
    forged.mac = to_hex(&[0; 32]);
    assert_eq!(receiver.authorize(&forged, T0 + 1).unwrap_err().status, 401);
    assert!(!unconfirmed.works(receiver, T0 + MINUTE));
    // Without one, a session is confirmed until a minute has passed.
    let mut just = phone.connect(receiver, T0).unwrap();
    assert!(just.works(receiver, T0 + MINUTE - 1));
    assert!(just.works(receiver, T0 + 20 * MINUTE));

    // Neither an invalid signature nor a repeated request makes it last longer.
    let head = session.head("GET", "/transfer/v1/uploads/1", b"");
    receiver.authorize(&head, T0).unwrap();
    let mut forged = session.head("GET", "/transfer/v1/uploads/1", b"");
    forged.mac = to_hex(&[0; 32]);
    let later = T0 + 29 * MINUTE;
    assert_eq!(receiver.authorize(&forged, later).unwrap_err().status, 401);
    assert_eq!(receiver.authorize(&head, later).unwrap_err().status, 409);
    assert!(!session.works(receiver, T0 + 30 * MINUTE));
}

#[test]
fn too_large_bodies_are_refused_after_the_signature() {
    let base = Base::new("large");
    let receiver = &base.receiver;
    let (_, mut session) = base.paired();
    let json = 1 << 20;
    let chunk = 4 << 20;
    let mut status = |method: &str, target: &str, length: u64| {
        let head = session.head_of_length(method, target, b"", length);
        let mut forged = head.clone();
        forged.mac = to_hex(&[0; 32]);
        assert_eq!(receiver.authorize(&forged, T0).unwrap_err().status, 401);
        match receiver.authorize(&head, T0) {
            Ok(_) => 200,
            Err(reply) => unsigned(&reply).0,
        }
    };
    let upload = "/transfer/v1/uploads/1?offset=0";
    assert_eq!(status("PUT", upload, chunk), 200);
    assert_eq!(status("PUT", upload, chunk + 1), 413);
    assert_eq!(status("PUT", upload, u64::MAX), 413);
    assert_eq!(status("POST", "/transfer/v1/compare", json), 200);
    assert_eq!(status("POST", "/transfer/v1/compare", json + 1), 413);
    assert_eq!(status("POST", "/transfer/v1/uploads", json + 1), 413);
    assert_eq!(
        status("POST", "/transfer/v1/uploads/1/finish", json + 1),
        413
    );
    assert_eq!(status("PUT", "/transfer/v1/compare", json + 1), 413);
}

#[test]
fn response_is_bound_to_request() {
    let base = Base::new("response");
    let receiver = &base.receiver;
    let (phone, mut session) = base.paired();
    let other = phone.connect(receiver, T0).unwrap();
    let reply = session.send(receiver, "/transfer/v1/nothing", b"", T0);
    let counter = session.counter;
    assert!(session.verifies(&reply, counter));
    assert!(!session.verifies(&reply, counter - 1));
    assert!(!session.verifies(&reply, counter + 1));
    assert!(!other.verifies(&reply, counter));

    let changes: [fn(&mut Reply); 5] = [
        |reply| reply.status = 200,
        |reply| reply.body = b"{}".to_vec(),
        |reply| reply.body.push(b' '),
        |reply| reply.mac = None,
        |reply| reply.mac = Some(to_hex(&[0; 32])),
    ];
    for (i, change) in changes.iter().enumerate() {
        let mut changed = reply.clone();
        change(&mut changed);
        assert!(!session.verifies(&changed, counter), "change {i}");
    }
}

#[test]
fn pending_device_can_only_pair() {
    let base = Base::new("pending");
    let receiver = &base.receiver;
    let phone = Phone::new(base.code(T0));
    let mut session = phone.connect(receiver, T0).unwrap();
    for (method, target) in [
        ("POST", "/transfer/v1/compare"),
        ("POST", "/transfer/v1/uploads"),
        ("PUT", "/transfer/v1/uploads/1?offset=0"),
        ("GET", "/transfer/v1/tours/1"),
        ("POST", "/transfer/v1/pair?x"),
        ("GET", PAIR_TARGET),
        ("POST", HELLO_TARGET),
    ] {
        let head = session.head(method, target, b"");
        let reply = receiver.authorize(&head, T0).expect_err(target);
        assert_eq!(unsigned(&reply), gone(), "{method} {target}");
    }
    // Something that is no pair request uses nothing up either.
    let reply = session.send(receiver, PAIR_TARGET, b"{}", T0);
    assert_eq!(session.signed(&reply), error(400, "bad_request"));
    assert!(receiver.devices().unwrap().is_empty());

    // The installation that comes too late can still only ask to pair.
    let mut late = Phone::new(phone.code.clone())
        .connect(receiver, T0)
        .unwrap();
    assert_eq!(session.pair(receiver, T0), (200, json!({})));
    assert!(session.works(receiver, T0));
    assert!(!late.works(receiver, T0));
    assert_eq!(late.pair(receiver, T0), error(403, "pair_used"));
}

#[test]
fn removed_device_is_out_at_once() {
    let base = Base::new("removed");
    let receiver = &base.receiver;
    let (phone, mut session) = base.paired();
    let (kept, mut kept_session) = base.paired();

    let target = "/transfer/v1/compare";
    let mut authorized = |body: &[u8]| {
        let head = session.head("POST", target, body);
        receiver.authorize(&head, T0).unwrap()
    };
    let (intact, broken) = (authorized(b"{}"), authorized(b"{}"));
    let body = br#"{"name":"x"}"#;
    let pairing = receiver
        .authorize(&session.head("POST", PAIR_TARGET, body), T0)
        .unwrap();
    receiver.remove_device(phone.code.device_id).unwrap();
    assert_eq!(unsigned(&receiver.answer(intact, b"{}", T0)), gone());
    // Not even wrong content gets a signed answer.
    assert_eq!(unsigned(&receiver.answer(broken, b"??", T0)), gone());
    // The code is used up, although its ten minutes are not over.
    assert_eq!(unsigned(&receiver.answer(pairing, body, T0)), gone());
    assert!(!session.works(receiver, T0));
    assert_eq!(phone.refused(receiver, T0), gone());

    let devices = receiver.devices().unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].id, kept.code.device_id);
    assert!(kept_session.works(receiver, T0));
    receiver.remove_device(kept.code.device_id).unwrap();
    assert!(!receiver.active(T0));

    // Two receivers of one app: the database decides.
    let (phone, mut session) = base.paired();
    let second = base.app.receiver(options()).unwrap();
    second.remove_device(phone.code.device_id).unwrap();
    assert!(!session.works(receiver, T0));
}

#[test]
fn sessions_end_after_thirty_minutes() {
    let base = Base::new("thirty");
    let receiver = &base.receiver;
    let (phone, mut session) = base.paired();
    let half_hour = 30 * MINUTE;
    // Counted from the last request.
    assert!(session.works(receiver, T0 + half_hour - 1));
    assert!(session.works(receiver, T0 + 2 * half_hour - 2));
    // A request that is a bit late does not set the time back.
    assert!(session.works(receiver, T0 + half_hour));
    assert!(session.works(receiver, T0 + 3 * half_hour - 3));
    let end = T0 + 4 * half_hour - 3;
    assert!(!session.works(receiver, end));

    // The device is still paired.
    let mut session = phone.connect(receiver, end).unwrap();
    assert!(session.works(receiver, end));
    let request = receiver
        .authorize(&session.head("POST", "/transfer/v1/compare", b""), end)
        .unwrap();
    receiver.end_sessions();
    assert_eq!(unsigned(&receiver.answer(request, b"", end)), gone());
    assert!(!session.works(receiver, end));
    assert!(phone.connect(receiver, end).unwrap().works(receiver, end));
}

#[test]
fn hello_flood_keeps_confirmed_sessions() {
    let base = Base::new("flood");
    let receiver = &base.receiver;
    let (phone, mut session) = base.paired();
    let mut waiting: Vec<Session> = (0..1000)
        .map(|_| phone.connect(receiver, T0).unwrap())
        .collect();
    let ids: HashSet<Uuid> = waiting.iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), 1000);
    assert!(session.works(receiver, T0));

    // Only the last eight are left. Two sessions of a device can be confirmed:
    // each further one replaces the one unused for longest.
    assert!(!waiting[991].works(receiver, T0 + 1));
    assert!(waiting[992].works(receiver, T0 + 1));
    assert!(session.works(receiver, T0 + 2));
    assert!(waiting[999].works(receiver, T0 + 3));
    assert!(!waiting[992].works(receiver, T0 + 4));
    assert!(session.works(receiver, T0 + 4));
    assert!(waiting[999].works(receiver, T0 + 4));

    // Other devices have their own two.
    let (_, mut other) = base.paired();
    assert!(other.works(receiver, T0 + 5));
    assert!(session.works(receiver, T0 + 5));
    assert!(waiting[999].works(receiver, T0 + 5));
}

#[test]
fn device_name_is_cleaned() {
    let base = Base::new("name");
    let receiver = &base.receiver;
    let long = format!("  {}", "ä".repeat(70));
    let sixty_four = "ä".repeat(64);
    let padded = format!("{} tail", "b".repeat(63));
    let sixty_three = "b".repeat(63);
    for (name, shown) in [
        ("Annas iPhone", "Annas iPhone"),
        (" An\u{0}na\n\r\t\u{1b}[1m\u{7f}\u{85} ", "Anna[1m"),
        ("", "iPhone"),
        (" \n\u{0} ", "iPhone"),
        (&long, &sixty_four),
        (&padded, &sixty_three),
    ] {
        let phone = Phone::new(base.code(T0));
        let mut session = phone.connect(receiver, T0).unwrap();
        assert_eq!(session.pair_as(receiver, name, T0).status, 200);
        let devices = receiver.devices().unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].name, shown);
        receiver.remove_device(phone.code.device_id).unwrap();
    }
}

/// Counts the positions and keeps the events. Asks the receiver back on each
/// event, which would never return if a lock were held.
#[derive(Default)]
struct Events {
    positions: Mutex<usize>,
    transfers: Mutex<Vec<(TransferEvent, usize)>>,
    receiver: OnceLock<Weak<Receiver>>,
}

impl AppListener for Events {
    fn on_position(&self, _: &Fix) {
        *self.positions.lock().unwrap() += 1;
    }
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, message: &str) {
        panic!("{message}");
    }
    fn on_transfer(&self, event: &TransferEvent) {
        let receiver = self.receiver.get().unwrap().upgrade().unwrap();
        receiver.active(T0);
        receiver.close_pairing();
        let devices = receiver.devices().unwrap().len();
        self.transfers
            .lock()
            .unwrap()
            .push((event.clone(), devices));
    }
}

#[test]
fn listener_hears_of_devices_without_locks() {
    let dir = temp_dir("receive-events");
    let events = Arc::new(Events::default());
    let app = open_with(&dir, events.clone());
    let receiver = app.receiver(options()).unwrap();
    events.receiver.set(Arc::downgrade(&receiver)).unwrap();

    let phone = Phone::new(receiver.start_pairing(ADDRESS, T0).unwrap().code);
    let mut session = phone.connect(&receiver, T0).unwrap();
    assert!(events.transfers.lock().unwrap().is_empty());
    assert_eq!(session.pair(&receiver, T0), (200, json!({})));
    assert_eq!(session.pair(&receiver, T0), (200, json!({})));
    receiver.remove_device(phone.code.device_id).unwrap();
    assert_eq!(
        *events.transfers.lock().unwrap(),
        [(TransferEvent::Devices, 1), (TransferEvent::Devices, 0)]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dropping_receiver_keeps_location_source() {
    let dir = temp_dir("receive-location");
    let events = Arc::new(Events::default());
    let app = open_with(&dir, events.clone());
    // One position per 10 ms, for far longer than the test takes.
    let points: Vec<TrackPoint> = (0..6000)
        .map(|i| {
            let fix = Fix {
                lat: 47.0,
                lon: 11.0,
                ele: None,
                time_ms: T0 + i * 1000,
                h_accuracy_m: None,
                speed_mps: None,
                course_deg: None,
            };
            fix.to_track_point()
        })
        .collect();
    app.set_location_source(Box::new(GpxReplaySource::new(points, 100.0)))
        .unwrap();
    let seen = || *events.positions.lock().unwrap();
    let wait_for_more_than = |count: usize| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while seen() <= count {
            assert!(Instant::now() < deadline, "no more positions");
            std::thread::sleep(Duration::from_millis(5));
        }
    };

    wait_for_more_than(0);
    let receiver = app.receiver(options()).unwrap();
    wait_for_more_than(seen());
    drop(receiver);
    // One position may have been on its way already.
    wait_for_more_than(seen() + 2);
    drop(app);
    std::fs::remove_dir_all(&dir).unwrap();
}

//! Uploads, seen from devices that only know the protocol.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use common::phone::{ADDRESS, MINUTE, Phone, Session, error, unsigned};
use common::{open, temp_dir};
use core_app::wire::{BeginUpload, sha256};
use core_app::{App, MediaInput, Receiver, ReceiverOptions, Reply, TourMarks};
use core_storage::{MediaKind, MediaSource, Storage, UploadRow};
use core_track::Activity;
use serde_json::{Value, json};
use uuid::Uuid;

/// Later than the real time, which counts when a receiver is opened.
const T0: i64 = 4_000_000_000_000;
const DAY: i64 = 24 * 60 * MINUTE;
const MIB: usize = 1 << 20;
const GIB: u64 = 1 << 30;
const UPLOADS: &str = "/transfer/v1/uploads";
const COMPARE: &str = "/transfer/v1/compare";

type Hook = Box<dyn Fn() + Send>;

/// A Base with its own folder, removed at the end.
struct Base {
    dir: PathBuf,
    app: App,
    receiver: Arc<Receiver>,
    /// What the receiver is told is free; `u64::MAX` is an error.
    free: Arc<AtomicU64>,
    /// Called once, when the receiver next asks for the free space.
    on_free_space: Arc<Mutex<Option<Hook>>>,
}

impl Base {
    fn new(name: &str) -> Base {
        let dir = temp_dir(&format!("uploads-{name}"));
        let app = open(&dir);
        let free = Arc::new(AtomicU64::new(1 << 40));
        let on_free_space = Arc::default();
        let receiver = receiver(&app, &free, &on_free_space);
        Base {
            dir,
            app,
            receiver,
            free,
            on_free_space,
        }
    }

    fn paired(&self) -> (Phone, Session) {
        let phone = Phone::new(self.receiver.start_pairing(ADDRESS, T0).unwrap().code);
        let mut session = phone.connect(&self.receiver, T0).unwrap();
        assert_eq!(session.pair(&self.receiver, T0), (200, json!({})));
        (phone, session)
    }

    /// Base starts again; the sessions are gone.
    fn restart(&mut self) {
        self.app = open(&self.dir);
        self.receiver = receiver(&self.app, &self.free, &self.on_free_space);
    }

    /// The database, seen from outside.
    fn storage(&self) -> Storage {
        Storage::open(&self.dir.join("app.sqlite")).unwrap()
    }

    fn rows(&self) -> Vec<UploadRow> {
        self.storage().list_transfer_uploads().unwrap()
    }

    /// Changes the stored upload `id`.
    fn change(&self, id: &str, change: impl FnOnce(&mut UploadRow)) {
        let mut storage = self.storage();
        let mut row = storage
            .transfer_upload(id.parse().unwrap())
            .unwrap()
            .unwrap();
        change(&mut row);
        storage.save_transfer_upload(&row).unwrap();
    }

    /// Puts the upload `id` into a state that only the import gets it to.
    fn set_state(&self, id: &str, kind: &str, state: Value) {
        self.change(id, |row| {
            let mut stored: Value = serde_json::from_str(&row.state_json).unwrap();
            assert_eq!(stored["state"]["kind"], kind);
            stored["state"] = state;
            row.state_json = stored.to_string();
        });
    }

    fn incoming(&self, name: &str) -> PathBuf {
        self.dir.join("incoming").join(name)
    }

    fn part(&self, id: &str) -> PathBuf {
        self.incoming(&format!("{id}.part"))
    }

    fn zip(&self, id: &str) -> PathBuf {
        self.incoming(&format!("{id}.zip"))
    }

    /// The names in the folder of the uploads.
    fn files(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.dir.join("incoming")) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn receiver(app: &App, free: &Arc<AtomicU64>, hook: &Arc<Mutex<Option<Hook>>>) -> Arc<Receiver> {
    let (free, hook) = (Arc::clone(free), Arc::clone(hook));
    // These packages are no tours; `receive_import.rs` has the imports.
    app.receiver_without_imports(ReceiverOptions {
        free_space: Arc::new(move |path| {
            assert!(path.is_dir());
            let hook = hook.lock().unwrap().take();
            if let Some(hook) = hook {
                hook();
            }
            match free.load(Ordering::SeqCst) {
                u64::MAX => Err(io::Error::other("no idea")),
                free => Ok(free),
            }
        }),
    })
    .unwrap()
}

/// A device that sends to a Base.
struct Sender {
    base: Arc<Receiver>,
    phone: Phone,
    session: Session,
    now: i64,
}

impl Sender {
    fn new(base: &Base) -> Sender {
        let (phone, session) = base.paired();
        Sender {
            base: Arc::clone(&base.receiver),
            phone,
            session,
            now: T0,
        }
    }

    /// Continues with a Base that was restarted.
    fn reconnect(&mut self, base: &Base) {
        self.base = Arc::clone(&base.receiver);
        self.session = self.phone.connect(&self.base, self.now).unwrap();
    }

    fn raw(&mut self, method: &str, target: &str, body: &[u8]) -> Reply {
        self.session
            .request(&self.base, method, target, body, self.now)
    }

    /// Sends a request and reads the signed answer.
    fn send(&mut self, method: &str, target: &str, body: &[u8]) -> (u16, Value) {
        let reply = self.raw(method, target, body);
        self.session.signed(&reply)
    }

    fn begin(&mut self, tour: Uuid, package: &[u8]) -> (u16, Value) {
        self.send("POST", UPLOADS, &announce(tour, package))
    }

    /// Begins an upload that starts at `offset` and returns its id.
    fn begun(&mut self, tour: Uuid, package: &[u8], offset: usize) -> String {
        let (status, reply) = self.begin(tour, package);
        let id = reply["id"].as_str().unwrap().to_owned();
        assert_eq!((status, reply), receiving(200, &id, offset));
        id
    }

    fn put(&mut self, id: &str, offset: impl ToString, piece: &[u8]) -> (u16, Value) {
        let target = format!("{UPLOADS}/{id}?offset={}", offset.to_string());
        self.send("PUT", &target, piece)
    }

    fn finish(&mut self, id: &str) -> (u16, Value) {
        self.send("POST", &format!("{UPLOADS}/{id}/finish"), b"")
    }

    fn state(&mut self, id: &str) -> (u16, Value) {
        self.send("GET", &format!("{UPLOADS}/{id}"), b"")
    }

    fn cancel(&mut self, id: &str) -> (u16, Value) {
        self.send("DELETE", &format!("{UPLOADS}/{id}"), b"")
    }

    fn last_of(&mut self, tour: Uuid) -> (u16, Value) {
        self.send("GET", &format!("/transfer/v1/tours/{tour}"), b"")
    }

    /// Uploads a whole small package and returns the id of the upload.
    fn upload(&mut self, tour: Uuid, package: &[u8]) -> String {
        let id = self.begun(tour, package, 0);
        assert_eq!(
            self.put(&id, 0, package),
            receiving(200, &id, package.len())
        );
        assert_eq!(self.finish(&id), importing(&id));
        id
    }
}

fn announce(tour: Uuid, package: &[u8]) -> Vec<u8> {
    announce_size(tour, package, package.len() as u64)
}

fn announce_size(item_id: Uuid, package: &[u8], size: u64) -> Vec<u8> {
    serde_json::to_vec(&BeginUpload {
        kind: "tour".into(),
        item_id,
        size,
        sha256: sha256(package),
        name: None,
    })
    .unwrap()
}

fn in_state(status: u16, id: &str, state: Value) -> (u16, Value) {
    (status, json!({ "id": id, "state": state }))
}

fn receiving(status: u16, id: &str, offset: usize) -> (u16, Value) {
    let state = json!({ "kind": "receiving", "offset": offset });
    in_state(status, id, state)
}

fn importing(id: &str) -> (u16, Value) {
    in_state(200, id, json!({ "kind": "importing" }))
}

/// Bytes that differ from each other at any two positions of a piece.
fn bytes(len: usize) -> Vec<u8> {
    (0..len)
        .flat_map(|i| u32::try_from(i).unwrap().to_le_bytes())
        .take(len)
        .collect()
}

fn not_found() -> (u16, Value) {
    error(404, "not_found")
}

fn bad_request() -> (u16, Value) {
    error(400, "bad_request")
}

#[test]
fn pieces_resume_at_confirmed_offset() {
    let mut base = Base::new("resume");
    let package = bytes(9 * MIB);
    let tour = Uuid::now_v7();
    let mut sender = Sender::new(&base);
    let id = sender.begun(tour, &package, 0);
    let mut offset = 0;
    for piece in package.chunks(4 * MIB) {
        base.restart();
        sender.reconnect(&base);
        assert_eq!(sender.begun(tour, &package, offset), id);
        assert_eq!(sender.state(&id), receiving(200, &id, offset));
        offset += piece.len();
        // Not all of a piece that was never confirmed may be in the file.
        if offset < package.len() {
            let mut file = std::fs::read(base.part(&id)).unwrap_or_default();
            file.extend_from_slice(&[0xee; 5000]);
            std::fs::create_dir_all(base.dir.join("incoming")).unwrap();
            std::fs::write(base.part(&id), file).unwrap();
        }
        let from = offset - piece.len();
        assert_eq!(sender.put(&id, from, piece), receiving(200, &id, offset));
        assert_eq!(base.rows()[0].received, offset as u64);
        assert!(std::fs::read(base.part(&id)).unwrap() == package[..offset]);
    }
    assert_eq!(offset, package.len());
    // What is too much at the end is cut off as well.
    let mut file = package.clone();
    file.push(1);
    std::fs::write(base.part(&id), file).unwrap();

    base.restart();
    sender.reconnect(&base);
    assert_eq!(sender.finish(&id), importing(&id));
    assert!(std::fs::read(base.zip(&id)).unwrap() == package);
    assert_eq!(base.files(), [format!("{id}.zip")]);

    // Everything may be repeated, also after another restart.
    base.restart();
    sender.reconnect(&base);
    assert_eq!(sender.finish(&id), importing(&id));
    assert_eq!(sender.state(&id), importing(&id));
    assert_eq!(sender.put(&id, 0, &package[..MIB]), importing(&id));
    assert_eq!(sender.begin(tour, &package), importing(&id));
    assert_eq!(base.files(), [format!("{id}.zip")]);
    assert!(std::fs::read(base.zip(&id)).unwrap() == package);
    let rows = base.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].device_name, "iPhone von T");
    assert_eq!(rows[0].kind, "tour");
    assert_eq!(rows[0].item_id, tour);
    assert_eq!(rows[0].sha256, sha256(&package));
}

#[test]
fn shorter_file_counts() {
    let mut base = Base::new("shorter");
    let mut sender = Sender::new(&base);
    let package = bytes(1000);
    let tour = Uuid::now_v7();
    let id = sender.begun(tour, &package, 0);
    sender.put(&id, 0, &package[..600]);
    std::fs::write(base.part(&id), &package[..250]).unwrap();
    assert_eq!(
        sender.put(&id, 600, &package[600..]),
        receiving(409, &id, 250)
    );
    // It stays lost: a file that grows again without being confirmed does not
    // bring the old position back.
    assert_eq!(base.rows()[0].received, 250);
    std::fs::write(base.part(&id), [0xee; 600]).unwrap();
    assert_eq!(sender.state(&id), receiving(200, &id, 250));
    std::fs::write(base.part(&id), &package[..100]).unwrap();
    assert_eq!(sender.begun(tour, &package, 100), id);
    std::fs::remove_file(base.part(&id)).unwrap();
    assert_eq!(sender.state(&id), receiving(200, &id, 0));
    assert_eq!(sender.put(&id, 0, &package), receiving(200, &id, 1000));
    std::fs::write(base.part(&id), &package[..999]).unwrap();
    assert_eq!(sender.finish(&id), receiving(409, &id, 999));
    assert_eq!(
        sender.put(&id, 999, &package[999..]),
        receiving(200, &id, 1000)
    );

    // Base ended after renaming the file, before that was stored.
    let moved = |base: &Base| std::fs::rename(base.part(&id), base.zip(&id)).unwrap();
    moved(&base);
    base.restart();
    sender.reconnect(&base);
    assert_eq!(sender.begun(tour, &package, 1000), id);
    moved(&base);
    assert_eq!(sender.finish(&id), importing(&id));
    assert_eq!(std::fs::read(base.zip(&id)).unwrap(), package);

    // The same, and then it is cancelled.
    let id = sender.begun(Uuid::now_v7(), &package, 0);
    sender.put(&id, 0, &package);
    std::fs::rename(base.part(&id), base.zip(&id)).unwrap();
    assert_eq!(sender.cancel(&id), (200, json!({})));
    assert!(!base.zip(&id).exists() && !base.part(&id).exists());
}

#[test]
fn repeated_piece_is_confirmed_not_written() {
    let base = Base::new("repeated-piece");
    let mut sender = Sender::new(&base);
    let package = bytes(1000);
    let id = sender.begun(Uuid::now_v7(), &package, 0);
    sender.put(&id, 0, &package[..400]);
    sender.put(&id, 400, &package[400..700]);
    let row = base.rows().remove(0);

    sender.now += 1;
    for (from, to) in [(400, 700), (0, 400), (0, 700), (10, 20), (699, 700)] {
        let other = vec![0xee; to - from];
        assert_eq!(sender.put(&id, from, &other), receiving(200, &id, 700));
    }
    assert_eq!(std::fs::read(base.part(&id)).unwrap(), package[..700]);
    assert_eq!(base.rows(), [row]);
}

#[test]
fn wrong_offset_names_the_right_one() {
    let base = Base::new("wrong-offset");
    let mut sender = Sender::new(&base);
    let package = bytes(1000);
    let id = sender.begun(Uuid::now_v7(), &package, 0);
    assert_eq!(sender.put(&id, 1, &package[1..2]), receiving(409, &id, 0));
    assert_eq!(base.files(), [""; 0]);
    sender.put(&id, 0, &package[..500]);
    // Too late, and overlapping what is confirmed.
    for (from, to) in [(501, 600), (499, 501), (0, 501), (999, 1000)] {
        let reply = sender.put(&id, from, &package[from..to]);
        assert_eq!(reply, receiving(409, &id, 500), "{from}..{to}");
    }
    assert_eq!(std::fs::read(base.part(&id)).unwrap(), package[..500]);
    assert_eq!(sender.finish(&id), receiving(409, &id, 500));
    assert!(base.part(&id).exists() && !base.zip(&id).exists());
}

#[test]
fn same_begin_gives_same_upload() {
    let base = Base::new("same");
    let mut sender = Sender::new(&base);
    let package = bytes(100);
    let tour = Uuid::now_v7();
    let id = sender.begun(tour, &package, 0);
    sender.put(&id, 0, &package[..30]);
    assert_eq!(sender.begun(tour, &package, 30), id);
    sender.put(&id, 30, &package[30..]);
    assert_eq!(sender.begun(tour, &package, 100), id);
    // While only a partial upload exists, there is no result.
    assert_eq!(sender.last_of(tour), not_found());
    sender.finish(&id);
    assert_eq!(sender.begin(tour, &package), importing(&id));
    assert_eq!(sender.last_of(tour), importing(&id));
    assert_eq!(base.rows().len(), 1);

    // Two sessions at the same time get the same one, too.
    let other = Uuid::now_v7();
    let mut second = Sender {
        base: Arc::clone(&sender.base),
        phone: sender.phone.clone(),
        session: sender.phone.connect(&sender.base, T0).unwrap(),
        now: T0,
    };
    let [one, two] = std::thread::scope(|scope| {
        [&mut sender, &mut second]
            .map(|sender| scope.spawn(|| sender.begin(other, &package)))
            .map(|thread| thread.join().unwrap())
    });
    assert_eq!(one, two);
    assert_eq!(base.rows().len(), 2);

    // Once it is done or waits for an answer, a new one begins.
    let mut last = id;
    for state in [
        json!({ "kind": "waiting", "missing": 1 }),
        json!({ "kind": "done", "missing": 2 }),
        json!({ "kind": "deleted_in_base" }),
        json!({ "kind": "superseded" }),
        json!({ "kind": "failed", "code": "transfer_rejected" }),
    ] {
        base.set_state(&last, "importing", state.clone());
        assert_eq!(sender.state(&last), in_state(200, &last, state.clone()));
        let id = sender.begun(tour, &package, 0);
        assert_ne!(id, last);
        // The result stays the last one until there is another.
        assert_eq!(sender.last_of(tour), in_state(200, &last, state));
        sender.put(&id, 0, &package);
        assert_eq!(sender.finish(&id), importing(&id));
        assert_eq!(sender.last_of(tour), importing(&id));
        last = id;
    }

    // Of the results only the last is kept, but nothing that waits is lost.
    base.set_state(&last, "importing", json!({ "kind": "done", "missing": 0 }));
    base.receiver.clean_up(T0 + 100 * DAY).unwrap();
    let rows = base.rows();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].state_json.contains("waiting"));
    assert!(base.zip(&rows[0].id.to_string()).exists());
    assert_eq!(rows[1].id.to_string(), last);
}

#[test]
fn other_package_replaces_partial() {
    let base = Base::new("replaces");
    let mut sender = Sender::new(&base);
    let mut other = Sender::new(&base);
    let (one, two) = (bytes(1000), bytes(500));
    let tour = Uuid::now_v7();
    let others = other.begun(tour, &one, 0);
    other.put(&others, 0, &one[..10]);
    let waiting = sender.upload(tour, &one);
    base.set_state(
        &waiting,
        "importing",
        json!({ "kind": "waiting", "missing": 0 }),
    );

    let old = sender.begun(tour, &one, 0);
    sender.put(&old, 0, &one[..10]);
    // Not while the new one is refused.
    base.free.store(1000, Ordering::SeqCst);
    assert_eq!(sender.begin(tour, &two), error(507, "base_full"));
    assert_eq!(sender.state(&old), receiving(200, &old, 10));
    base.free.store(u64::MAX, Ordering::SeqCst);
    assert_eq!(sender.begin(tour, &two), error(500, "internal"));
    assert!(base.part(&old).exists());

    base.free.store(1 << 40, Ordering::SeqCst);
    let mut replaced = old;
    // Another package of the same tour, of another tour, of another size or
    // with another checksum.
    for body in [
        announce(tour, &two),
        announce(Uuid::now_v7(), &two),
        announce_size(tour, &two, 499),
        announce_size(tour, &one, 499),
    ] {
        let (status, reply) = sender.send("POST", UPLOADS, &body);
        assert_eq!(status, 200);
        let id = reply["id"].as_str().unwrap().to_owned();
        assert_eq!(sender.state(&replaced), not_found());
        assert!(!base.part(&replaced).exists());
        assert_eq!(sender.put(&replaced, 0, &one[..10]), not_found());
        assert_eq!(sender.put(&id, 0, &one[..10]), receiving(200, &id, 10));
        replaced = id;
    }
    assert_eq!(base.rows().len(), 3);
    assert_eq!(base.files().len(), 3);
    assert_eq!(other.state(&others), receiving(200, &others, 10));
    assert!(base.zip(&waiting).exists());
}

#[test]
fn uploads_of_other_devices_are_not_found() {
    let base = Base::new("others");
    let mut owner = Sender::new(&base);
    let mut other = Sender::new(&base);
    let package = bytes(100);
    let tour = Uuid::now_v7();
    let done = owner.upload(tour, &package);
    let id = owner.begun(Uuid::now_v7(), &package, 0);
    owner.put(&id, 0, &package[..50]);
    let before = (base.rows(), base.files());

    for id in [&id, &done, &Uuid::now_v7().to_string()] {
        assert_eq!(other.state(id), not_found());
        assert_eq!(other.put(id, 50, &package[50..]), not_found());
        assert_eq!(other.put(id, 0, &package[..50]), not_found());
        assert_eq!(other.put(id, 0, b""), not_found());
        assert_eq!(other.finish(id), not_found());
        assert_eq!(other.cancel(id), not_found());
    }
    assert_eq!(other.last_of(tour), not_found());
    assert_eq!((base.rows(), base.files()), before);
    // The same package from another device is another upload.
    assert_ne!(other.begun(tour, &package, 0), done);
    assert_eq!(owner.last_of(tour), importing(&done));
    assert_eq!(owner.state(&id), receiving(200, &id, 50));
}

#[test]
fn oversized_piece_and_total_are_refused() {
    let base = Base::new("oversized");
    let mut sender = Sender::new(&base);
    let package = bytes(4 * MIB + 2);
    let id = sender.begun(Uuid::now_v7(), &package, 0);

    let target = format!("{UPLOADS}/{id}?offset=0");
    let reply = sender.raw("PUT", &target, &package[..4 * MIB + 1]);
    assert_eq!(unsigned(&reply), (413, json!({})));
    assert_eq!(base.files(), [""; 0]);
    sender.put(&id, 0, &package[..4 * MIB]);

    let end = 4 * MIB;
    for (offset, piece) in [
        (end as u64, &b"abc"[..]),
        (end as u64 + 2, b"a"),
        (end as u64, b""),
        (0, b""),
        (u64::MAX, b"a"),
        (u64::MAX - 1, b"abc"),
    ] {
        assert_eq!(sender.put(&id, offset, piece), bad_request(), "{offset}");
    }
    assert_eq!(sender.state(&id), receiving(200, &id, end));
    assert_eq!(base.part(&id).metadata().unwrap().len(), end as u64);

    let tour = Uuid::now_v7();
    for size in [0, 1 << 63, u64::MAX] {
        let body = announce_size(tour, b"", size);
        assert_eq!(sender.send("POST", UPLOADS, &body), bad_request(), "{size}");
    }
    let good = String::from_utf8(announce(tour, b"abc")).unwrap();
    for body in [
        good.replace("\"tour\"", "\"flight\""),
        good.replace("\"size\":3", "\"size\":-3"),
        good.replace(&tour.to_string(), "../x"),
        good.replace("\"sha256\":\"", "\"sha256\":\"0"),
        "{}".into(),
        String::new(),
    ] {
        assert_eq!(
            sender.send("POST", UPLOADS, body.as_bytes()),
            bad_request(),
            "{body}"
        );
    }
    assert_eq!(base.rows().len(), 1);
}

#[test]
fn only_exact_targets_are_known() {
    let base = Base::new("targets");
    let mut sender = Sender::new(&base);
    let package = bytes(100);
    let id = sender.begun(Uuid::now_v7(), &package, 0);
    let upper = id.to_uppercase();
    let simple = id.replace('-', "");
    for (method, path) in [
        ("GET", "uploads".to_owned()),
        ("POST", "uploads/".into()),
        ("POST", "uploads?x".into()),
        ("POST", "uploads?".into()),
        ("POST", "/uploads".into()),
        ("PUT", format!("uploads/{id}")),
        ("PUT", format!("uploads/{id}?")),
        ("PUT", format!("uploads/{id}?offset=")),
        ("PUT", format!("uploads/{id}?offset=00")),
        ("PUT", format!("uploads/{id}?offset=+0")),
        ("PUT", format!("uploads/{id}?offset=-0")),
        ("PUT", format!("uploads/{id}?offset=0&")),
        ("PUT", format!("uploads/{id}?offset=0&offset=0")),
        ("PUT", format!("uploads/{id}?offset=0&x=1")),
        ("PUT", format!("uploads/{id}?offset=0?")),
        ("PUT", format!("uploads/{id}?offset=0#")),
        ("PUT", format!("uploads/{id}?offset=18446744073709551616")),
        ("PUT", format!("uploads/{id}?Offset=0")),
        ("PUT", format!("uploads/{id}/?offset=0")),
        ("PUT", format!("uploads/{upper}?offset=0")),
        ("PUT", format!("uploads/{simple}?offset=0")),
        ("PUT", format!("uploads/{{{id}}}?offset=0")),
        ("PUT", format!("uploads/../uploads/{id}?offset=0")),
        ("PUT", format!("uploads/{id}%00?offset=0")),
        ("PUT", "uploads/../../app.sqlite?offset=0".into()),
        ("POST", format!("uploads/{id}?offset=0")),
        ("PATCH", format!("uploads/{id}?offset=0")),
        ("put", format!("uploads/{id}?offset=0")),
        ("POST", format!("uploads/{id}")),
        ("GET", format!("uploads/{id}/finish")),
        ("POST", format!("uploads/{id}/finish?")),
        ("POST", format!("uploads/{id}/finish/")),
        ("POST", format!("uploads//{id}/finish")),
        ("GET", format!("uploads/{id}?offset=0")),
        ("GET", format!("uploads/{upper}")),
        ("DELETE", format!("uploads/{id}?")),
        ("DELETE", format!("uploads/{simple}")),
        ("GET", "tours".into()),
        ("GET", "tours/..".into()),
        ("POST", format!("tours/{id}")),
        ("GET", "compare".into()),
        ("POST", "compare?".into()),
        ("GET", "pair".into()),
        ("POST", "hello".into()),
        ("POST", String::new()),
    ] {
        let reply = sender.send(method, &format!("/transfer/v1/{path}"), b"");
        assert_eq!(reply, not_found(), "{method} {path}");
    }
    let target = format!("/transfer/v2/uploads/{id}");
    assert_eq!(sender.send("GET", &target, b""), not_found());

    // Where there is nothing to say, nothing must be said.
    let target = format!("{UPLOADS}/{id}");
    assert_eq!(sender.send("GET", &target, b"{}"), bad_request());
    assert_eq!(sender.send("DELETE", &target, b"{}"), bad_request());
    let target = format!("{target}/finish");
    assert_eq!(sender.send("POST", &target, b"{}"), bad_request());
    assert_eq!(sender.send("POST", COMPARE, b"{"), bad_request());
    assert_eq!(sender.state(&id), receiving(200, &id, 0));
    assert_eq!(base.files(), [""; 0]);
}

#[test]
fn full_disk_is_refused_before_upload() {
    let base = Base::new("full");
    let mut sender = Sender::new(&base);
    let package = bytes(100);
    let tour = Uuid::now_v7();
    let free = |bytes| base.free.store(bytes, Ordering::SeqCst);

    free(200 + GIB - 1);
    assert_eq!(sender.begin(tour, &package), error(507, "base_full"));
    assert!(base.rows().is_empty());
    free(200 + GIB);
    let id = sender.begun(tour, &package, 0);
    // To continue, what is already there is not needed again.
    sender.put(&id, 0, &package[..60]);
    free(140 + GIB - 1);
    assert_eq!(sender.begin(tour, &package), error(507, "base_full"));
    assert_eq!(sender.state(&id), receiving(200, &id, 60));
    free(140 + GIB);
    assert_eq!(sender.begun(tour, &package, 60), id);
    // Nothing more is needed for what is already being imported.
    sender.put(&id, 60, &package[60..]);
    sender.finish(&id);
    free(0);
    assert_eq!(sender.begin(tour, &package), importing(&id));

    // More than can be counted is not enough space either.
    free(u64::MAX - 1);
    let largest = u64::try_from(i64::MAX).unwrap();
    let body = announce_size(tour, b"", largest);
    assert_eq!(sender.send("POST", UPLOADS, &body), error(507, "base_full"));
    assert_eq!(base.rows().len(), 1);
}

#[test]
fn write_error_keeps_offset() {
    let base = Base::new("write-error");
    let mut sender = Sender::new(&base);
    let package = bytes(1000);
    let id = sender.begun(Uuid::now_v7(), &package, 0);

    #[cfg(target_os = "linux")]
    {
        std::os::unix::fs::symlink("/dev/full", base.part(&id)).unwrap();
        assert_eq!(sender.put(&id, 0, &package), error(507, "base_full"));
        assert_eq!(sender.state(&id), receiving(200, &id, 0));
        std::fs::remove_file(base.part(&id)).unwrap();
    }

    sender.put(&id, 0, &package[..400]);
    let row = base.rows().remove(0);
    // A folder in place of the file; its length means nothing.
    let kept = base.incoming("kept");
    std::fs::rename(base.part(&id), &kept).unwrap();
    std::fs::create_dir(base.part(&id)).unwrap();
    sender.now += 1;
    let reply = sender.put(&id, 400, &package[400..]);
    assert_eq!(reply, error(500, "internal"));
    assert_eq!(sender.finish(&id).0, 500);
    assert_eq!(base.rows(), [row]);
    std::fs::remove_dir(base.part(&id)).unwrap();
    std::fs::rename(&kept, base.part(&id)).unwrap();

    assert_eq!(
        sender.put(&id, 400, &package[400..]),
        receiving(200, &id, 1000)
    );
    // The same for renaming.
    std::fs::create_dir(base.zip(&id)).unwrap();
    assert_eq!(sender.finish(&id), error(500, "internal"));
    assert_eq!(sender.state(&id), receiving(200, &id, 1000));
    std::fs::remove_dir(base.zip(&id)).unwrap();
    assert_eq!(sender.finish(&id), importing(&id));
    assert_eq!(std::fs::read(base.zip(&id)).unwrap(), package);
}

#[test]
fn partials_expire_after_seven_days() {
    let mut base = Base::new("expire");
    let mut sender = Sender::new(&base);
    let package = bytes(1000);
    let tour = Uuid::now_v7();
    let importing_id = sender.upload(Uuid::now_v7(), &package);
    let waiting = sender.upload(Uuid::now_v7(), &package);
    let state = json!({ "kind": "waiting", "missing": 0 });
    base.set_state(&waiting, "importing", state);
    let done = sender.upload(tour, &package);
    let state = json!({ "kind": "done", "missing": 0 });
    base.set_state(&done, "importing", state);
    let id = sender.begun(tour, &package, 0);

    // Counted from the last piece that was new.
    let put = |sender: &mut Sender, now, from: usize, to: usize| {
        sender.now = now;
        sender.session = sender.phone.connect(&sender.base, now).unwrap();
        assert_eq!(sender.put(&id, from, &package[from..to]).0, 200);
    };
    put(&mut sender, T0 + 6 * DAY, 0, 10);
    put(&mut sender, T0 + 7 * DAY, 0, 10);
    let end = T0 + 13 * DAY;
    base.receiver.clean_up(end - 1).unwrap();
    assert_eq!(sender.state(&id), receiving(200, &id, 10));
    base.receiver.clean_up(end).unwrap();
    assert_eq!(sender.state(&id), not_found());
    assert!(!base.part(&id).exists());
    base.receiver.clean_up(T0 + 1000 * DAY).unwrap();
    assert_eq!(base.rows().len(), 3);
    for id in [&importing_id, &waiting] {
        assert!(base.zip(id).exists());
    }
    assert_eq!(sender.last_of(tour).1["state"]["kind"], "done");

    // Each begin cleans up, also one of another device or a refused one.
    let mut other = Sender::new(&base);
    let old = sender.begun(tour, &package, 0);
    sender.put(&old, 0, &package[..10]);
    other.now = sender.now + 7 * DAY;
    other.session = other.phone.connect(&other.base, other.now).unwrap();
    base.free.store(0, Ordering::SeqCst);
    let reply = other.begin(Uuid::now_v7(), &package);
    assert_eq!(reply, error(507, "base_full"));
    assert!(!base.part(&old).exists());

    // Opening does, too: what expired, files without an entry, and what a
    // device that is gone had not finished, and the package of an upload that
    // ended. It leaves everything else alone.
    base.free.store(1 << 40, Ordering::SeqCst);
    sender.reconnect(&base);
    let kept = sender.begun(tour, &package, 0);
    sender.put(&kept, 0, &package[..10]);
    let mut late = Sender::new(&base);
    let expired = late.begun(tour, &package, 0);
    late.put(&expired, 0, &package[..10]);
    let mut gone = Sender::new(&base);
    let orphan = gone.begun(tour, &package, 0);
    gone.put(&orphan, 0, &package[..10]);
    base.change(&expired, |row| row.updated_at = 0);
    let device = gone.phone.code.device_id;
    base.storage().delete_transfer_device(device).unwrap();
    let stray = Uuid::now_v7().to_string();
    std::fs::write(base.part(&stray), b"x").unwrap();
    std::fs::write(base.zip(&stray), b"x").unwrap();
    std::fs::write(base.incoming("note.txt"), b"x").unwrap();
    base.restart();
    let mut left = vec![
        format!("{importing_id}.zip"),
        format!("{waiting}.zip"),
        format!("{kept}.part"),
        "note.txt".into(),
    ];
    left.sort();
    assert_eq!(base.files(), left);
    assert_eq!(base.rows().len(), 4);
}

#[test]
fn delete_only_while_receiving() {
    let base = Base::new("delete");
    let mut sender = Sender::new(&base);
    let package = bytes(100);
    let tour = Uuid::now_v7();
    // Neither before nor after the first piece is anything left.
    for length in [0, 50, 100] {
        let id = sender.begun(tour, &package, 0);
        if length > 0 {
            sender.put(&id, 0, &package[..length]);
        }
        assert_eq!(sender.cancel(&id), (200, json!({})));
        assert_eq!(sender.cancel(&id), not_found());
        assert_eq!(sender.put(&id, 0, &package), not_found());
        assert!(base.rows().is_empty());
        assert_eq!(base.files(), [""; 0]);
    }

    let id = sender.upload(tour, &package);
    let refused = error(409, "not_cancellable");
    assert_eq!(sender.cancel(&id), refused);
    let mut before = "importing";
    for state in [
        json!({ "kind": "waiting", "missing": 0 }),
        json!({ "kind": "failed", "code": "x" }),
    ] {
        base.set_state(&id, before, state.clone());
        assert_eq!(sender.cancel(&id), refused);
        assert_eq!(sender.last_of(tour), in_state(200, &id, state));
        before = "waiting";
    }
    assert!(base.zip(&id).exists());
}

#[test]
fn removing_device_deletes_only_partials() {
    let base = Base::new("removing");
    let mut sender = Sender::new(&base);
    let mut other = Sender::new(&base);
    let package = bytes(100);
    let others = other.begun(Uuid::now_v7(), &package, 0);
    other.put(&others, 0, &package[..10]);
    let importing_id = sender.upload(Uuid::now_v7(), &package);
    let waiting = sender.upload(Uuid::now_v7(), &package);
    let state = json!({ "kind": "waiting", "missing": 0 });
    base.set_state(&waiting, "importing", state);
    let tour = Uuid::now_v7();
    let id = sender.begun(tour, &package, 0);
    sender.put(&id, 0, &package[..10]);

    // Requests that were let through before.
    let upload = format!("{UPLOADS}/{id}");
    let begin = announce(tour, &package);
    let requests: Vec<_> = [
        ("POST", UPLOADS, &begin[..]),
        ("PUT", &format!("{upload}?offset=10"), &package[10..]),
        ("PUT", &format!("{upload}?offset=0"), &package[..10]),
        ("POST", &format!("{upload}/finish"), b""),
        ("GET", &upload, b""),
        ("DELETE", &upload, b""),
    ]
    .into_iter()
    .map(|(method, target, body)| {
        let head = sender.session.head(method, target, body);
        (sender.base.authorize(&head, T0).unwrap(), body.to_vec())
    })
    .collect();

    let device = sender.phone.code.device_id;
    sender.base.remove_device(device).unwrap();
    let mut left = vec![
        format!("{others}.part"),
        format!("{importing_id}.zip"),
        format!("{waiting}.zip"),
    ];
    left.sort();
    for (request, body) in requests {
        let reply = sender.base.answer(request, &body, T0);
        assert_eq!(unsigned(&reply), (401, json!({})));
        assert_eq!(base.files(), left);
        assert_eq!(base.rows().len(), 3);
    }
    assert_eq!(other.state(&others), receiving(200, &others, 10));

    // Removed while its upload begins: `answer` has let the request through,
    // and is about to store the upload.
    let mut sender = Sender::new(&base);
    let device = sender.phone.code.device_id;
    let remover = Arc::clone(&base.receiver);
    *base.on_free_space.lock().unwrap() =
        Some(Box::new(move || remover.remove_device(device).unwrap()));
    let reply = sender.raw("POST", UPLOADS, &begin);
    assert_eq!(unsigned(&reply), (401, json!({})));
    assert_eq!(base.files(), left);
    assert_eq!(base.rows().len(), 3);

    // The same for a piece, also from another receiver. The device is removed
    // as soon as the file is there: while the piece is written, and before
    // that is stored.
    for i in 0..6 {
        let mut sender = Sender::new(&base);
        let device = sender.phone.code.device_id;
        let package = bytes(4 * MIB);
        let id = sender.begun(tour, &package, 0);
        let head = sender
            .session
            .head("PUT", &format!("{UPLOADS}/{id}?offset=0"), &package);
        let request = sender.base.authorize(&head, T0).unwrap();
        let remover = receiver(&base.app, &base.free, &base.on_free_space);
        let remover = [&base.receiver, &remover][i % 2];
        std::thread::scope(|scope| {
            let piece = scope.spawn(|| {
                let reply = sender.base.answer(request, &package, T0);
                assert!(matches!(reply.status, 200 | 401), "{reply:?}");
            });
            while !base.part(&id).exists() && !piece.is_finished() {
                std::thread::yield_now();
            }
            remover.remove_device(device).unwrap();
            // Already now, whether or not the piece was answered.
            assert_eq!(base.files(), left);
        });
        assert_eq!(base.files(), left);
        assert_eq!(base.rows().len(), 3);
    }
}

/// Two sections of three points each.
const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>T</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2027-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2027-01-15T08:01:00Z</time></trkpt>
 <trkpt lat="47.002" lon="11"><time>2027-01-15T08:02:00Z</time></trkpt></trkseg>
 <trkseg><trkpt lat="47.1" lon="11"><time>2027-01-15T09:00:00Z</time></trkpt>
 <trkpt lat="47.101" lon="11"><time>2027-01-15T09:01:00Z</time></trkpt>
 <trkpt lat="47.102" lon="11"><time>2027-01-15T09:02:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

/// Every file in the folder of a Base, so also everything in its database.
fn snapshot(base: &Base) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![base.dir.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            // Only coordinates those who have the database open.
            if path.extension().is_some_and(|e| e == "sqlite-shm") {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else {
                let content = std::fs::read(&path).unwrap();
                files.insert(path, content);
            }
        }
    }
    files
}

#[test]
fn compare_changes_nothing() {
    let base = Base::new("compare");
    let app = &base.app;
    let tour = || app.import_gpx(GPX, None).unwrap()[0].id;
    let note = |tour| {
        let input = MediaInput {
            kind: MediaKind::Text,
            source: MediaSource::Typed,
            file: None,
            text: Some("x".into()),
            time_ms: None,
            lat: None,
            lon: None,
        };
        app.add_track_media(tour, None, input).unwrap().record.id
    };
    let id = tour();
    note(id);
    let deleted_note = note(id);
    let marks = app.tour_marks(id).unwrap();
    assert_eq!((marks.sections.len(), marks.media.len()), (2, 2));
    app.delete_media(deleted_note).unwrap();

    let deleted = tour();
    let deleted_marks = app.tour_marks(deleted).unwrap();
    app.delete_track(deleted).unwrap();

    let changed = |change: &dyn Fn(&mut TourMarks)| {
        let mut marks = marks.clone();
        change(&mut marks);
        marks
    };
    let declined = changed(&|marks| marks.sections[1].points += 5);
    // Only its track counts.
    let stored = TourMarks {
        media: Vec::new(),
        ..declined.clone()
    };
    base.storage()
        .save_transfer_declined(id, &serde_json::to_string(&stored).unwrap())
        .unwrap();
    let odd = tour();
    let odd_marks = app.tour_marks(odd).unwrap();
    base.storage().save_transfer_declined(odd, "?").unwrap();

    let mut sender = Sender::new(&base);
    let package = bytes(10);
    let partial = sender.begun(id, &package, 0);
    sender.put(&partial, 0, &package[..5]);

    let cases = [
        // What is deleted here counts as known.
        (marks.clone(), "complete"),
        (changed(&|marks| marks.media.clear()), "complete"),
        (declined.clone(), "complete"),
        (
            changed(&|marks| marks.media.push(Uuid::now_v7())),
            "updates",
        ),
        (changed(&|marks| marks.sections[0].points += 5), "updates"),
        (changed(&|marks| marks.sections.clear()), "updates"),
        (
            changed(&|marks| marks.activity = Some(Activity::Bike)),
            "updates",
        ),
        (
            TourMarks {
                media: vec![Uuid::now_v7()],
                ..declined
            },
            "updates",
        ),
        (odd_marks.clone(), "complete"),
        (
            TourMarks {
                activity: None,
                ..odd_marks
            },
            "updates",
        ),
        (changed(&|marks| marks.tour_id = Uuid::now_v7()), "new"),
        (deleted_marks, "deleted"),
    ];
    let before = snapshot(&base);
    assert!(before.len() >= 2, "{:?}", before.keys());
    for (i, (marks, state)) in cases.into_iter().enumerate() {
        let body = serde_json::to_vec(&marks).unwrap();
        let reply = sender.send("POST", COMPARE, &body);
        assert_eq!(reply, (200, json!({ "state": state })), "case {i}");
    }
    assert!(snapshot(&base) == before);
}

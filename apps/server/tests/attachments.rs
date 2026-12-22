//! Messages with attachments: what is accepted, how their parts travel and
//! how their files reach the recipient.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_sync::chat::chat_id;
use core_sync::items::{
    FileRef, Item, KIND_MESSAGE, KIND_MESSAGE_PART, PushOutcome, ServerItem, reason, sha_hex,
};
use core_sync::wire::{AppKind, NewDevice, RedeemInvite};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::accounts::{Accounts, Caller};
use zerogrid_server::db::Db;
use zerogrid_server::files::{Files, FilesError, KEEP_UNUSED_MS, MAX_FILE_BYTES};
use zerogrid_server::items::{Items, Pushed};
use zerogrid_server::testing::{self, RunningServer};

const T: i64 = 1_800_000_000_000;
const TOO_LARGE: u64 = MAX_FILE_BYTES + 1;
const DAY_MS: i64 = 24 * 3600 * 1000;

struct Setup {
    data: PathBuf,
    accounts: Arc<Accounts>,
    items: Arc<Items>,
    files: Arc<Files>,
    _dir: TempDir,
}

impl Setup {
    fn new() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let db = Db::open(&data).unwrap();
        Setup {
            accounts: Arc::new(Accounts::new(db.clone())),
            items: Arc::new(Items::new(db.clone())),
            files: Arc::new(Files::new(db, &data)),
            data,
            _dir: dir,
        }
    }

    fn caller(&self, login: &str) -> Caller {
        self.accounts.add_user(login, login, T).unwrap();
        let rows = self.accounts.users().unwrap();
        let row = rows.into_iter().find(|r| r.user.login == login).unwrap();
        Caller {
            user: row.user,
            device: Uuid::now_v7(),
        }
    }

    fn push_at(&self, caller: &Caller, item: &Item, now_ms: i64) -> (PushOutcome, Pushed) {
        let mut pushed = self
            .items
            .push(caller, std::slice::from_ref(item), now_ms)
            .unwrap();
        (pushed.outcomes.remove(0), pushed)
    }

    fn push(&self, caller: &Caller, item: &Item) -> PushOutcome {
        self.push_at(caller, item, T).0
    }

    fn begin(&self, caller: &Caller, content: &[u8], now_ms: i64) -> [u8; 32] {
        let sha: [u8; 32] = Sha256::digest(content).into();
        let size = content.len() as u64;
        self.files.begin(caller, sha, size, now_ms).unwrap();
        let (path, _) = self.files.append_target(caller, sha, 0).unwrap();
        let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(content).unwrap();
        sha
    }

    /// Uploads and commits without delivering.
    fn upload(&self, caller: &Caller, content: &[u8], now_ms: i64) {
        let sha = self.begin(caller, content, now_ms);
        self.files.commit(caller, sha, now_ms).unwrap();
    }

    fn deliver(&self, sender: &Caller, now_ms: i64) -> Vec<Uuid> {
        let touched = self.files.deliver(sender.user.id, now_ms).unwrap();
        touched.into_iter().collect()
    }

    fn find(&self, caller: &Caller, id: Uuid) -> Option<ServerItem> {
        let changes = self.items.changes(caller, 0, 0).unwrap();
        changes.items.into_iter().find(|i| i.item.id == id)
    }

    fn read(&self, caller: &Caller, content: &[u8]) -> Option<Vec<u8>> {
        match self.files.open(caller, Sha256::digest(content).into()) {
            Ok((mut file, _)) => {
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes).unwrap();
                Some(bytes)
            }
            Err(FilesError::NotFound) => None,
            Err(e) => panic!("{e}"),
        }
    }

    fn path(&self, caller: &Caller, content: &[u8]) -> PathBuf {
        let hex = hex(content);
        self.data
            .join("files")
            .join(caller.user.id.to_string())
            .join(&hex[..2])
            .join(hex)
    }

    fn conn(&self) -> Connection {
        Connection::open(self.data.join("zerogrid.sqlite")).unwrap()
    }

    fn count(&self, table: &str) -> i64 {
        self.conn()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    fn unneeded_since(&self, caller: &Caller, content: &[u8]) -> Option<i64> {
        self.conn()
            .query_row(
                "SELECT unneeded_since FROM files WHERE user_id = ?1 AND sha256 = ?2",
                params![caller.user.id, hex(content)],
                |r| r.get(0),
            )
            .unwrap()
    }
}

fn hex(content: &[u8]) -> String {
    sha_hex(&Sha256::digest(content).into())
}

fn file(role: &str, content: &[u8]) -> FileRef {
    FileRef {
        role: role.into(),
        sha256: hex(content),
        size: content.len() as u64,
        present: false,
    }
}

/// `content` under another size than it has.
fn sized(role: &str, content: &[u8], size: u64) -> FileRef {
    FileRef {
        size,
        ..file(role, content)
    }
}

/// A message of `from` to `to` with `attachment`, as a device sends it.
fn message(
    id: u128,
    from: &Caller,
    to: &Caller,
    attachment: Value,
    files: Vec<FileRef>,
    at: i64,
) -> Item {
    let (from, to) = (from.user.id, to.user.id);
    Item {
        kind: KIND_MESSAGE.into(),
        id: Uuid::from_u128(id),
        parent: None,
        updated_at_ms: at,
        deleted: false,
        format: 2,
        data: json!({
            "chat": chat_id(from, to), "from": from, "peer": to, "sent_at_ms": at,
            "text": "", "attachment": attachment,
        }),
        files,
    }
}

fn image() -> Value {
    json!({"type": "image", "width": 2048, "height": 1536, "ext": "jpg"})
}

fn point() -> Value {
    json!({"type": "point", "lat": 47.5, "lon": 11.5, "name": "Parkplatz", "address": null})
}

fn route() -> Value {
    json!({"type": "route", "name": "Runde", "profile": "hike", "distance_m": 1200.5,
        "ascent_m": 80.0})
}

fn tour() -> Value {
    json!({"type": "tour", "name": "Runde", "activity": "hike", "started_at_ms": T,
        "ended_at_ms": T, "stats": null, "sections": [], "values": null, "parts": 2})
}

fn picture(id: u128, from: &Caller, to: &Caller, content: &[u8], at: i64) -> Item {
    message(id, from, to, image(), vec![file("file", content)], at)
}

fn tour_message(id: u128, from: &Caller, to: &Caller, content: &[u8]) -> Item {
    message(id, from, to, tour(), vec![file("points", content)], T)
}

/// A photo of the tour in the message `parent`.
fn part(id: u128, parent: &Item, content: &[u8]) -> Item {
    Item {
        kind: KIND_MESSAGE_PART.into(),
        id: Uuid::from_u128(id),
        parent: Some(parent.id),
        updated_at_ms: T,
        deleted: false,
        format: 1,
        data: json!({
            "kind": "photo", "source": "camera", "time_ms": T, "lat": null, "lon": null,
            "section_id": null, "text": null, "transcribed": false, "original_name": null,
            "created_at_ms": T, "ext": "jpg",
        }),
        files: vec![file("file", content)],
    }
}

fn deletion(item: &Item, at: i64) -> Item {
    let mut item = item.clone();
    item.deleted = true;
    item.updated_at_ms = at;
    item.data = Value::Null;
    item.files.clear();
    item
}

#[track_caller]
fn accepted(outcome: PushOutcome) -> (i64, Vec<FileRef>) {
    match outcome {
        PushOutcome::Accepted { seq, files } => (seq, files),
        other => panic!("not accepted: {other:?}"),
    }
}

fn rejected(reason: &str) -> PushOutcome {
    PushOutcome::Rejected {
        reason: reason.into(),
    }
}

#[test]
fn each_kind_reaches_the_recipient() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    setup.upload(&alex, b"plan", T);
    let sent = [
        picture(1, &alex, &kim, b"picture", T),
        message(2, &alex, &kim, point(), vec![], T),
        message(3, &alex, &kim, route(), vec![file("plan", b"plan")], T),
        tour_message(4, &alex, &kim, b"points"),
    ];
    for item in &sent {
        let (outcome, pushed) = setup.push_at(&alex, item, T);
        let (_, files) = accepted(outcome);
        // The caller's own files, marked.
        let mut expected = item.files.clone();
        for file in &mut expected {
            file.present = file.role == "plan";
        }
        assert_eq!(files, expected);
        assert_eq!(pushed.touched, [alex.user.id, kim.user.id].into());

        let got = setup.find(&kim, item.id).unwrap().item;
        assert_eq!(got.format, 2);
        assert_eq!(got.data["attachment"], item.data["attachment"]);
        assert_eq!(got.files, item.files);
        assert!(got.data["server_at_ms"].as_i64().unwrap() >= T);
    }
    // Only tours have parts.
    assert_eq!(setup.count("chat_messages"), 1);
    assert_eq!(setup.count("deliveries"), 3);
}

#[test]
fn what_is_refused() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let of = |attachment: Value, files: Vec<FileRef>| message(1, &alex, &kim, attachment, files, T);
    let one = || vec![file("file", b"a")];
    let mut old_format = of(point(), vec![]);
    old_format.format = 1;
    let mut newer_format = of(point(), vec![]);
    newer_format.format = 3;
    let mut plain = of(Value::Null, vec![]);
    plain.data["text"] = json!("Hallo");
    let mut flat = image();
    flat["width"] = json!(0);
    let mut long = of(point(), vec![]);
    long.data["text"] = json!("a".repeat(4001));
    let cases = [
        ("format 1 with attachment", old_format),
        ("format 3", newer_format),
        ("format 2 without", plain),
        ("live", of(json!({"type": "live", "until_ms": T}), vec![])),
        ("image without file", of(image(), vec![])),
        ("point with file", of(point(), one())),
        ("route with points", of(route(), vec![file("points", b"a")])),
        (
            "two files",
            of(image(), vec![file("file", b"a"), file("file", b"b")]),
        ),
        ("width 0", of(flat, one())),
        (
            "too large",
            of(image(), vec![sized("file", b"a", TOO_LARGE)]),
        ),
        ("long text", long),
    ];
    for (what, item) in &cases {
        assert_eq!(setup.push(&alex, item), rejected(reason::INVALID), "{what}");
    }
    for table in [
        "items",
        "item_files",
        "chats",
        "chat_members",
        "chat_messages",
        "deliveries",
    ] {
        assert_eq!(setup.count(table), 0, "{table}");
    }
}

#[test]
fn a_message_id_of_another_chat_is_refused() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let (sam, lee) = (setup.caller("sam"), setup.caller("lee"));
    accepted(setup.push(&alex, &tour_message(1, &alex, &kim, b"points")));
    let same_id = tour_message(1, &sam, &lee, b"points");
    assert_eq!(setup.push(&sam, &same_id), rejected(reason::INVALID));
    assert!(setup.find(&lee, same_id.id).is_none());
}

#[test]
fn naming_a_file_gives_no_access() {
    let setup = Setup::new();
    let (alex, kim, sam) = (
        setup.caller("alex"),
        setup.caller("kim"),
        setup.caller("sam"),
    );
    setup.upload(&sam, b"secret", T);
    accepted(setup.push(&alex, &picture(1, &alex, &kim, b"secret", T)));

    for sender in [&alex, &kim, &sam] {
        assert!(setup.deliver(sender, T).is_empty());
    }
    assert!(setup.files.deliver_all(T).unwrap().is_empty());

    assert_eq!(setup.read(&alex, b"secret"), None);
    assert_eq!(setup.read(&kim, b"secret"), None);
    assert_eq!(setup.read(&sam, b"secret").unwrap(), b"secret");
}

#[test]
fn deleting_before_the_upload_takes_nothing_away() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let sent = picture(1, &alex, &kim, b"picture", T);
    accepted(setup.push(&alex, &sent));
    accepted(setup.push(&alex, &deletion(&sent, T + 1)));

    setup.upload(&alex, b"picture", T + 2);
    assert_eq!(setup.deliver(&alex, T + 2), [kim.user.id]);

    assert_eq!(setup.read(&kim, b"picture").unwrap(), b"picture");
    assert!(setup.find(&kim, sent.id).unwrap().item.files[0].present);
    assert_eq!(setup.unneeded_since(&alex, b"picture"), Some(T + 2));
    assert_eq!(setup.unneeded_since(&kim, b"picture"), None);

    // Once the sender's own is cleaned up, the recipient's stays.
    setup.files.cleanup(T + 2 + KEEP_UNUSED_MS).unwrap();
    assert_eq!(setup.read(&alex, b"picture"), None);
    assert_eq!(setup.read(&kim, b"picture").unwrap(), b"picture");
}

/// Alex sent `picture` to Kim, deleted the message and has uploaded the file;
/// it is not delivered yet.
fn owed_but_deleted_by_the_sender(setup: &Setup) -> (Caller, Caller, Item) {
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let sent = picture(1, &alex, &kim, b"picture", T);
    accepted(setup.push(&alex, &sent));
    accepted(setup.push(&alex, &deletion(&sent, T + 1)));
    setup.upload(&alex, b"picture", T + 2);
    (alex, kim, sent)
}

#[test]
fn cleanup_keeps_a_file_that_is_still_owed() {
    let setup = Setup::new();
    let (alex, kim, _) = owed_but_deleted_by_the_sender(&setup);

    // It could not be delivered for a long time, e.g. for want of space.
    setup.files.cleanup(T + 2 + KEEP_UNUSED_MS).unwrap();

    assert_eq!(setup.read(&alex, b"picture").unwrap(), b"picture");
    assert_eq!(setup.deliver(&alex, T + 3 + KEEP_UNUSED_MS), [kim.user.id]);
    assert_eq!(setup.read(&kim, b"picture").unwrap(), b"picture");
    setup.files.cleanup(T + 4 + KEEP_UNUSED_MS).unwrap();
    assert_eq!(setup.read(&alex, b"picture"), None);
    assert_eq!(setup.read(&kim, b"picture").unwrap(), b"picture");
}

#[test]
fn a_debt_nobody_needs_keeps_no_file() {
    let setup = Setup::new();
    let (alex, kim, sent) = owed_but_deleted_by_the_sender(&setup);
    accepted(setup.push(&kim, &deletion(&sent, T + 3)));

    setup.files.cleanup(T + 2 + KEEP_UNUSED_MS).unwrap();

    assert_eq!(setup.count("deliveries"), 0);
    assert_eq!(setup.read(&alex, b"picture"), None);
    assert!(!setup.path(&alex, b"picture").exists());
}

#[test]
fn a_debt_nobody_needs_ends_also_without_the_file() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let sent = picture(1, &alex, &kim, b"picture", T);
    accepted(setup.push(&alex, &sent));
    setup.files.cleanup(T).unwrap();
    // Kim still waits for it.
    assert_eq!(setup.count("deliveries"), 1);

    accepted(setup.push(&kim, &deletion(&sent, T + 1)));
    setup.files.cleanup(T + 1).unwrap();

    assert_eq!(setup.count("deliveries"), 0);
}

#[test]
fn a_file_lost_on_the_disk_is_not_kept_for_a_debt() {
    let setup = Setup::new();
    let (alex, _, _) = owed_but_deleted_by_the_sender(&setup);
    std::fs::remove_file(setup.path(&alex, b"picture")).unwrap();

    setup.files.cleanup(T + 2 + KEEP_UNUSED_MS).unwrap();

    // Without its row it can be uploaded again and pay the debt.
    assert_eq!(setup.count("files"), 0);
    assert_eq!(setup.count("deliveries"), 1);
}

#[test]
fn a_recipient_who_has_the_file_is_owed_nothing() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    // Nobody names it yet, so it would be cleaned up some day.
    setup.upload(&kim, b"picture", T);
    assert_eq!(setup.unneeded_since(&kim, b"picture"), Some(T));

    accepted(setup.push(&alex, &picture(1, &alex, &kim, b"picture", T)));

    assert_eq!(setup.count("deliveries"), 0);
    assert_eq!(setup.unneeded_since(&kim, b"picture"), None);
    let got = setup.find(&kim, Uuid::from_u128(1)).unwrap();
    assert!(got.item.files[0].present);
    // The sender gets nothing from the recipient having it.
    assert!(setup.deliver(&kim, T).is_empty());
    assert_eq!(setup.read(&alex, b"picture"), None);
}

#[test]
fn a_file_of_another_size_than_named_is_not_delivered() {
    for size in [5, 5000] {
        let setup = Setup::new();
        let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
        let mut wrong = picture(1, &alex, &kim, b"picture", T);
        wrong.files = vec![sized("file", b"picture", size)];
        let tour = tour_message(2, &alex, &kim, b"points");
        let mut wrong_part = part(3, &tour, b"picture");
        wrong_part.files = wrong.files.clone();
        for item in [&wrong, &tour, &wrong_part] {
            accepted(setup.push(&alex, item));
        }
        setup.upload(&alex, b"picture", T);

        assert!(setup.deliver(&alex, T).is_empty());

        assert_eq!(setup.read(&kim, b"picture"), None);
        // Neither the recipient nor another device of the sender fetches it.
        let present = |caller: &Caller, item: &Item| {
            setup.find(caller, item.id).unwrap().item.files[0].present
        };
        for caller in [&alex, &kim] {
            assert!(!present(caller, &wrong));
            assert!(!present(caller, &wrong_part));
        }

        // Named as it is, it arrives; the others stay as they are.
        let right = picture(4, &alex, &kim, b"picture", T);
        accepted(setup.push(&alex, &right));
        assert_eq!(setup.deliver(&alex, T), [kim.user.id]);
        assert_eq!(setup.read(&kim, b"picture").unwrap(), b"picture");
        assert!(present(&kim, &right) && present(&alex, &right));
        assert!(!present(&kim, &wrong) && !present(&kim, &wrong_part));
    }
}

#[test]
fn a_file_the_recipient_uploads_first_is_not_delivered_again() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let sent = picture(1, &alex, &kim, b"picture", T);
    accepted(setup.push(&alex, &sent));
    setup.upload(&kim, b"picture", T);
    let seq = setup.find(&kim, sent.id).unwrap().seq;
    setup.upload(&alex, b"picture", T);

    assert!(setup.deliver(&alex, T).is_empty());

    assert_eq!(setup.count("deliveries"), 0);
    assert_eq!(setup.find(&kim, sent.id).unwrap().seq, seq);
    assert_eq!(setup.read(&kim, b"picture").unwrap(), b"picture");
}

#[test]
fn a_deleted_message_gets_no_file() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let sent = picture(1, &alex, &kim, b"picture", T);
    accepted(setup.push(&alex, &sent));
    accepted(setup.push(&kim, &deletion(&sent, T + 1)));
    setup.upload(&alex, b"picture", T + 2);

    assert!(setup.deliver(&alex, T + 2).is_empty());

    assert_eq!(setup.count("deliveries"), 0);
    assert_eq!(setup.read(&kim, b"picture"), None);
    assert!(!setup.path(&kim, b"picture").exists());
}

#[test]
fn an_account_disabled_meanwhile_finds_the_file_later() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    accepted(setup.push(&alex, &picture(1, &alex, &kim, b"picture", T)));
    setup.accounts.set_disabled("kim", true).unwrap();
    setup.upload(&alex, b"picture", T);
    setup.deliver(&alex, T);

    setup.accounts.set_disabled("kim", false).unwrap();
    assert_eq!(setup.read(&kim, b"picture").unwrap(), b"picture");
}

#[test]
fn parts_follow_their_message() {
    let setup = Setup::new();
    let (alex, kim, sam) = (
        setup.caller("alex"),
        setup.caller("kim"),
        setup.caller("sam"),
    );
    let sent = tour_message(1, &alex, &kim, b"points");
    accepted(setup.push(&alex, &sent));

    let first = part(10, &sent, b"photo 1");
    let (outcome, pushed) = setup.push_at(&alex, &first, T);
    assert_eq!(accepted(outcome).1, first.files);
    assert_eq!(pushed.touched, [alex.user.id, kim.user.id].into());
    assert_eq!(setup.find(&kim, first.id).unwrap().item, first);
    setup.upload(&alex, b"photo 1", T);
    assert_eq!(setup.deliver(&alex, T), [kim.user.id]);
    assert_eq!(setup.read(&kim, b"photo 1").unwrap(), b"photo 1");

    // Not a message of the caller, or none that has parts.
    let photo = picture(2, &alex, &kim, b"picture", T);
    accepted(setup.push(&alex, &photo));
    let mut orphan = part(11, &photo, b"x");
    let unknown = rejected(reason::UNKNOWN_PARENT);
    assert_eq!(setup.push(&alex, &orphan), unknown);
    orphan.parent = None;
    assert_eq!(setup.push(&alex, &orphan), unknown);
    for other in [&kim, &sam] {
        assert_eq!(setup.push(other, &part(11, &sent, b"x")), unknown);
    }

    // Disabled: refused, and it goes through later.
    let second = part(12, &sent, b"photo 2");
    setup.accounts.set_disabled("kim", true).unwrap();
    assert_eq!(setup.push(&alex, &second), rejected(reason::NO_RECIPIENT));
    assert!(setup.find(&alex, second.id).is_none());
    setup.accounts.set_disabled("kim", false).unwrap();

    // The sender deleted the message: parts still arrive.
    accepted(setup.push(&alex, &deletion(&sent, T + 1)));
    accepted(setup.push(&alex, &second));
    setup.upload(&alex, b"photo 2", T);
    setup.deliver(&alex, T);
    assert!(setup.find(&kim, second.id).unwrap().item.files[0].present);

    // The recipient deleted it: only the sender keeps the part.
    accepted(setup.push(&kim, &deletion(&sent, T + 1)));
    let third = part(13, &sent, b"photo 3");
    let (outcome, pushed) = setup.push_at(&alex, &third, T);
    accepted(outcome);
    assert_eq!(pushed.touched, [alex.user.id].into());
    assert!(setup.find(&alex, third.id).is_some());
    assert!(setup.find(&kim, third.id).is_none());
}

#[test]
fn what_is_no_part() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let sent = tour_message(1, &alex, &kim, b"points");
    accepted(setup.push(&alex, &sent));
    let changed = |change: &dyn Fn(&mut Item)| {
        let mut item = part(10, &sent, b"photo");
        change(&mut item);
        item
    };
    let cases = [
        ("format", changed(&|i| i.format = 2)),
        ("deleted", changed(&|i| i.deleted = true)),
        ("kind", changed(&|i| i.data["kind"] = json!("video"))),
        ("data", changed(&|i| i.data = json!({"kind": "photo"}))),
        ("role", changed(&|i| i.files[0].role = "points".into())),
        ("two files", changed(&|i| i.files.push(file("file", b"b")))),
        ("too large", changed(&|i| i.files[0].size = TOO_LARGE)),
    ];
    for (what, item) in &cases {
        assert_eq!(setup.push(&alex, item), rejected(reason::INVALID), "{what}");
    }

    // The id is taken at the recipient.
    let mut own = part(10, &sent, b"photo");
    own.kind = "track".into();
    own.parent = None;
    accepted(setup.push(&kim, &own));
    let taken = part(10, &sent, b"photo");
    assert_eq!(setup.push(&alex, &taken), rejected(reason::INVALID));
    assert!(setup.find(&alex, taken.id).is_none());
    assert_eq!(setup.find(&kim, own.id).unwrap().item, own);

    // A typed note has no file.
    let mut note = part(11, &sent, b"");
    note.files.clear();
    note.data["kind"] = json!("text");
    accepted(setup.push(&alex, &note));
    assert_eq!(setup.find(&kim, note.id).unwrap().item, note);
}

#[test]
fn a_repeated_part_distributes_once() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let sent = tour_message(1, &alex, &kim, b"points");
    accepted(setup.push(&alex, &sent));
    let photo = part(10, &sent, b"photo");
    let (seq, _) = accepted(setup.push(&alex, &photo));
    let at_kim = setup.find(&kim, photo.id).unwrap();

    let (outcome, pushed) = setup.push_at(&alex, &photo, T + 1);
    assert_eq!(accepted(outcome).0, seq);
    assert!(pushed.touched.is_empty());

    let mut edited = photo.clone();
    edited.updated_at_ms = T + 1;
    edited.data["text"] = json!("neu");
    match setup.push_at(&alex, &edited, T + 1) {
        (PushOutcome::Stale { current }, pushed) => {
            assert_eq!(current.item, photo);
            assert!(pushed.touched.is_empty());
        }
        other => panic!("not stale: {other:?}"),
    }
    assert_eq!(setup.find(&kim, photo.id).unwrap(), at_kim);
}

#[test]
fn cleanup_is_per_account() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let one = picture(1, &alex, &kim, b"once", T);
    let two = picture(2, &alex, &kim, b"twice", T);
    let again = picture(3, &alex, &kim, b"twice", T);
    let walk = tour_message(4, &alex, &kim, b"points");
    let photo = part(5, &walk, b"photo");
    for item in [&one, &two, &again, &walk, &photo] {
        accepted(setup.push(&alex, item));
    }
    for content in [&b"once"[..], b"twice", b"points", b"photo"] {
        setup.upload(&alex, content, T);
    }
    assert_eq!(setup.deliver(&alex, T), [kim.user.id]);

    for item in [&one, &two, &walk] {
        accepted(setup.push(&kim, &deletion(item, T + 1)));
    }
    setup.files.cleanup(T + 31 * DAY_MS).unwrap();

    for content in [&b"once"[..], b"points", b"photo"] {
        assert_eq!(setup.read(&kim, content), None);
        assert!(!setup.path(&kim, content).exists());
        assert_eq!(setup.read(&alex, content).unwrap(), content);
    }
    // Another message still names it.
    assert_eq!(setup.read(&kim, b"twice").unwrap(), b"twice");
}

#[test]
fn an_interrupted_delivery_is_finished_later() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let sent = picture(1, &alex, &kim, b"picture", T);
    accepted(setup.push(&alex, &sent));
    setup.upload(&alex, b"picture", T);
    setup.deliver(&alex, T);
    let path = setup.path(&kim, b"picture");
    // As after a crash between placing the file and writing its row.
    let conn = setup.conn();
    conn.execute("DELETE FROM files WHERE user_id = ?1", [kim.user.id])
        .unwrap();
    conn.execute(
        "INSERT INTO deliveries (sender, sha256, recipient) VALUES (?1, ?2, ?3)",
        params![alex.user.id, hex(b"picture"), kim.user.id],
    )
    .unwrap();
    assert!(path.is_file());
    let before = setup.find(&kim, sent.id).unwrap();
    assert!(!before.item.files[0].present);

    assert_eq!(setup.files.deliver_all(T).unwrap(), [kim.user.id].into());

    let after = setup.find(&kim, sent.id).unwrap();
    assert!(after.item.files[0].present);
    assert!(after.seq > before.seq);
    assert_eq!(setup.read(&kim, b"picture").unwrap(), b"picture");
    assert_eq!(setup.count("deliveries"), 0);

    assert!(setup.deliver(&alex, T).is_empty());
    assert_eq!(setup.find(&kim, sent.id).unwrap(), after);
    setup.files.cleanup(T).unwrap();
    assert!(path.is_file());
}

#[test]
fn one_lost_file_does_not_hold_up_the_others() {
    let setup = Setup::new();
    let (alex, kim) = (setup.caller("alex"), setup.caller("kim"));
    let contents = [&b"one"[..], b"two", b"three"];
    for (id, content) in (1..).zip(contents) {
        accepted(setup.push(&alex, &picture(id, &alex, &kim, content, T)));
        setup.upload(&alex, content, T);
    }
    std::fs::remove_file(setup.path(&alex, b"two")).unwrap();

    assert_eq!(setup.deliver(&alex, T), [kim.user.id]);

    assert!(setup.read(&kim, b"one").is_some());
    assert_eq!(setup.read(&kim, b"two"), None);
    assert!(setup.read(&kim, b"three").is_some());
    assert_eq!(setup.count("deliveries"), 1);
}

// Over HTTP, with a real server.

struct Server {
    setup: Setup,
    running: RunningServer,
}

struct User {
    caller: Caller,
    token: String,
}

fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(since.as_millis()).unwrap()
}

fn spawn(dir: &TempDir, data: Option<PathBuf>) -> RunningServer {
    testing::spawn(Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        library: dir.path().join("library"),
        upload_key: zerogrid_server::new_key().unwrap(),
        keep_old_hours: 24,
        min_free_mb: 0,
        data,
        public_url: None,
        apple: None,
        calls: None,
    })
    .unwrap()
}

impl Server {
    fn start() -> Server {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let running = spawn(&dir, Some(data.clone()));
        Server {
            setup: Setup {
                data,
                accounts: running.accounts().unwrap(),
                items: running.items().unwrap(),
                files: running.files().unwrap(),
                _dir: dir,
            },
            running,
        }
    }

    fn user(&self, login: &str) -> User {
        let accounts = &self.setup.accounts;
        let request = RedeemInvite {
            code: accounts.add_user(login, login, now_ms()).unwrap(),
            password: "correct horse".into(),
            device: NewDevice {
                name: "Laptop".into(),
                app: AppKind::Base,
            },
        };
        let session = accounts.redeem_invite(&request, now_ms()).unwrap();
        User {
            caller: Caller {
                user: session.user,
                device: Uuid::now_v7(),
            },
            token: session.token,
        }
    }

    fn get(&self, path: &str, token: &str) -> (u16, Vec<u8>) {
        let reply = agent()
            .get(format!("{}{path}", self.running.url))
            .header("Authorization", format!("Bearer {token}"))
            .call()
            .unwrap();
        let status = reply.status().as_u16();
        (status, reply.into_body().read_to_vec().unwrap())
    }

    fn post(&self, path: &str, token: &str, body: &str) -> u16 {
        agent()
            .post(format!("{}{path}", self.running.url))
            .header("Authorization", format!("Bearer {token}"))
            .send(body)
            .unwrap()
            .status()
            .as_u16()
    }

    /// The items `user` gets with `query`, and how long that took;
    /// `meanwhile` runs after a moment.
    fn waiting(
        &self,
        user: &User,
        query: &str,
        meanwhile: impl FnOnce(),
    ) -> (Vec<Value>, Duration) {
        std::thread::scope(|scope| {
            let asked = scope.spawn(|| {
                let start = Instant::now();
                let path = format!("api/v1/sync/changes?{query}");
                let (status, body) = self.get(&path, &user.token);
                assert_eq!(status, 200);
                let body: Value = serde_json::from_slice(&body).unwrap();
                (body["items"].as_array().unwrap().clone(), start.elapsed())
            });
            std::thread::sleep(Duration::from_millis(300));
            meanwhile();
            asked.join().unwrap()
        })
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into()
}

#[test]
fn a_file_reaches_the_recipient_after_the_commit() {
    let server = Server::start();
    let setup = &server.setup;
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    let sent = picture(1, &alex.caller, &kim.caller, b"picture", now_ms());
    accepted(setup.push_at(&alex.caller, &sent, now_ms()).0);
    let before = setup.find(&kim.caller, sent.id).unwrap();
    assert!(!before.item.files[0].present);
    let path = format!("api/v1/files/{}", hex(b"picture"));
    assert_eq!(server.get(&path, &kim.token).0, 404);
    setup.begin(&alex.caller, b"picture", now_ms());

    let query = format!("since={}&wait=20", before.seq);
    let (items, took) = server.waiting(&kim, &query, || {
        assert_eq!(server.post(&format!("{path}/commit"), &alex.token, ""), 204);
    });

    assert!(took < Duration::from_secs(2), "took {took:?}");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], json!(sent.id));
    assert_eq!(items[0]["files"][0]["present"], true);
    assert!(items[0]["seq"].as_i64().unwrap() > before.seq);
    assert_eq!(server.get(&path, &kim.token), (200, b"picture".to_vec()));
}

#[test]
fn a_file_the_sender_has_already_arrives_at_once() {
    let server = Server::start();
    let setup = &server.setup;
    let (alex, kim) = (server.user("alex"), server.user("kim"));
    setup.upload(&alex.caller, b"picture", now_ms());
    let sent = picture(1, &alex.caller, &kim.caller, b"picture", now_ms());

    let body = json!({"items": [sent]}).to_string();
    assert_eq!(server.post("api/v1/sync/items", &alex.token, &body), 200);

    let got = setup.find(&kim.caller, sent.id).unwrap();
    assert!(got.item.files[0].present);
    let inode = |user: &User| {
        std::fs::metadata(setup.path(&user.caller, b"picture"))
            .unwrap()
            .ino()
    };
    assert_eq!(inode(&alex), inode(&kim));
}

#[test]
fn status_reports_attachments() {
    let dir = tempfile::tempdir().unwrap();
    for data in [None, Some(dir.path().join("data"))] {
        let on = data.is_some();
        let running = spawn(&dir, data);
        let mut reply = agent()
            .get(format!("{}api/v1/status", running.url))
            .call()
            .unwrap();
        let status: Value =
            serde_json::from_slice(&reply.body_mut().read_to_vec().unwrap()).unwrap();
        assert_eq!(status["attachments"], json!(on));
        assert_eq!(status["messages"], json!(on));
    }
}

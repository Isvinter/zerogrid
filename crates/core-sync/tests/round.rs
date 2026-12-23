//! The sync round between two devices of one user, against the real test server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use common::memory_store::MemoryStore;
use core_sync::client::AccountClient;
use core_sync::error::SyncError;
use core_sync::items::{FileRef, Item, KIND_MEDIA, KIND_TRACK, PushOutcome, sha_from_hex};
use core_sync::round::{Policy, Progress, Report, RoundError, run_round};
use core_sync::store::{MAX_FILE_BYTES, Store};
use core_sync::sync_client::SyncClient;
use core_sync::wire::{AppKind, Login, NewDevice, RedeemInvite};
use serde_json::json;
use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::testing::{self, RunningServer};

const WIFI: Policy = Policy { large_files: true };
const MOBILE: Policy = Policy { large_files: false };

struct Device {
    client: SyncClient,
    store: MemoryStore,
}

struct World {
    running: RunningServer,
    dir: TempDir,
    user: Uuid,
    a: Device,
    b: Device,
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

/// A time a minute ago, so that `+ n` stays in the past.
fn t0() -> i64 {
    now_ms() - 60_000
}

impl World {
    /// A server with `data`, user `alex` and two devices of alex.
    fn new() -> World {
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
        let code = running
            .accounts()
            .unwrap()
            .add_user("alex", "alex", now_ms())
            .unwrap();
        let accounts = AccountClient::new(&running.url).unwrap();
        let first = accounts
            .redeem_invite(&RedeemInvite {
                code,
                password: "correct horse".into(),
                device: NewDevice {
                    name: "a".into(),
                    app: AppKind::Base,
                },
            })
            .unwrap();
        let second = accounts
            .login(&Login {
                login: "alex".into(),
                password: "correct horse".into(),
                device: NewDevice {
                    name: "b".into(),
                    app: AppKind::Trail,
                },
            })
            .unwrap();
        let device = |token: &str| Device {
            client: SyncClient::new(&running.url, token).unwrap(),
            store: MemoryStore::new(),
        };
        World {
            a: device(&first.token),
            b: device(&second.token),
            user: first.user.id,
            running,
            dir,
        }
    }

    /// Where the server keeps a complete file of alex.
    fn stored(&self, file: &FileRef) -> std::path::PathBuf {
        self.dir
            .path()
            .join("data/files")
            .join(self.user.to_string())
            .join(&file.sha256[..2])
            .join(&file.sha256)
    }

    fn log_len(&self) -> usize {
        self.running.log_lines().len()
    }

    fn log_since(&self, start: usize) -> Vec<String> {
        self.running.log_lines()[start..].to_vec()
    }

    /// Seq of `id` at the server.
    fn seq_of(&self, id: Uuid) -> i64 {
        let changes = self.a.client.changes(0).unwrap();
        assert!(!changes.more);
        changes
            .items
            .iter()
            .find(|i| i.item.id == id)
            .map(|i| i.seq)
            .unwrap()
    }
}

fn round(device: &mut Device, policy: Policy) -> Result<Report, RoundError> {
    run_round(
        &device.client,
        &mut device.store,
        policy,
        &AtomicBool::new(false),
        &mut |_| {},
    )
}

fn sync(device: &mut Device) -> Report {
    round(device, WIFI).unwrap()
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn tour(n: u128, at: i64, name: &str) -> Item {
    Item {
        kind: KIND_TRACK.into(),
        id: id(n),
        parent: None,
        updated_at_ms: at,
        deleted: false,
        format: 1,
        data: json!({ "name": name }),
        files: vec![],
    }
}

fn photo(n: u128, parent: u128, at: i64, file: FileRef) -> Item {
    Item {
        kind: KIND_MEDIA.into(),
        id: id(n),
        parent: Some(id(parent)),
        updated_at_ms: at,
        deleted: false,
        format: 1,
        data: json!({ "caption": format!("photo {n}") }),
        files: vec![file],
    }
}

fn deleted(mut item: Item, at: i64) -> Item {
    item.deleted = true;
    item.updated_at_ms = at;
    item
}

fn bytes(seed: u8, len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| ((i * 7 + i / 251) as u8).wrapping_add(seed))
        .collect()
}

fn sha(file: &FileRef) -> [u8; 32] {
    sha_from_hex(&file.sha256).unwrap()
}

fn name(store: &MemoryStore, n: u128) -> Option<String> {
    store
        .get(id(n))
        .and_then(|i| i.data["name"].as_str().map(str::to_owned))
}

#[test]
fn new_tour_travels() {
    let mut w = World::new();
    let at = t0();
    let file = w.a.store.add_file(&bytes(1, 5000));
    w.a.store.edit(tour(1, at, "Ridge"));
    w.a.store.edit(photo(2, 1, at, file.clone()));

    let ra = sync(&mut w.a);
    assert_eq!((ra.pushed, ra.uploaded), (2, 1));
    let rb = sync(&mut w.b);
    assert_eq!((rb.taken, rb.downloaded), (2, 1));
    assert_eq!(w.b.store.get(id(1)).unwrap(), &tour(1, at, "Ridge"));
    assert_eq!(
        w.b.store.get(id(2)).unwrap().data,
        json!({"caption": "photo 2"})
    );
    assert!(w.b.store.holds(&sha(&file)));
    assert!(!w.b.store.is_changed(id(1)) && !w.b.store.is_changed(id(2)));
}

#[test]
fn later_change_wins_on_both() {
    let mut w = World::new();
    let at = t0();
    w.a.store.edit(tour(1, at, "Start"));
    sync(&mut w.a);
    sync(&mut w.b);
    w.a.store.edit(tour(1, at + 10, "From A"));
    w.b.store.edit(tour(1, at + 20, "From B"));
    sync(&mut w.a);
    let rb = sync(&mut w.b);
    assert_eq!((rb.kept, rb.pushed), (1, 1));
    sync(&mut w.a);
    assert_eq!(name(&w.a.store, 1).as_deref(), Some("From B"));
    assert_eq!(name(&w.b.store, 1).as_deref(), Some("From B"));
}

/// A tour with one photo on both devices.
fn shared_tour(w: &mut World, at: i64) -> FileRef {
    let file = w.a.store.add_file(&bytes(2, 3000));
    w.a.store.edit(tour(1, at, "Start"));
    w.a.store.edit(photo(2, 1, at, file.clone()));
    sync(&mut w.a);
    sync(&mut w.b);
    assert!(w.b.store.holds(&sha(&file)));
    file
}

#[test]
fn delete_against_later_edit_and_back() {
    // Deleted on A, renamed later on B: lives on both, with its photo.
    let mut w = World::new();
    let at = t0();
    shared_tour(&mut w, at);
    w.a.store.edit(deleted(tour(1, at, "Start"), at + 10));
    w.b.store.edit(tour(1, at + 20, "Renamed"));
    sync(&mut w.a);
    sync(&mut w.b);
    sync(&mut w.a);
    for store in [&w.a.store, &w.b.store] {
        assert_eq!(name(store, 1).as_deref(), Some("Renamed"));
        assert!(!store.get(id(1)).unwrap().deleted);
        assert!(store.get(id(2)).is_some(), "the photo came back");
    }

    // Renamed on B, deleted later on A: gone on both.
    let mut w = World::new();
    shared_tour(&mut w, at);
    w.b.store.edit(tour(1, at + 10, "Renamed"));
    w.a.store.edit(deleted(tour(1, at, "Start"), at + 20));
    sync(&mut w.a);
    sync(&mut w.b);
    sync(&mut w.a);
    for store in [&w.a.store, &w.b.store] {
        assert!(store.get(id(1)).unwrap().deleted);
        assert!(store.get(id(2)).is_none());
    }
}

#[test]
fn same_tour_on_both_before_the_first_sync() {
    let mut w = World::new();
    let at = t0();
    let file_a = w.a.store.add_file(&bytes(3, 4000));
    let file_b = w.b.store.add_file(&bytes(4, 4000));
    w.a.store.edit(tour(1, at, "On A"));
    w.a.store.edit(photo(2, 1, at, file_a.clone()));
    w.b.store.edit(tour(1, at + 5, "On B"));
    w.b.store.edit(photo(3, 1, at + 5, file_b.clone()));
    sync(&mut w.a);
    sync(&mut w.b);
    sync(&mut w.a);

    let at_server = w.a.client.changes(0).unwrap();
    assert_eq!(
        at_server
            .items
            .iter()
            .filter(|i| i.item.id == id(1))
            .count(),
        1
    );
    for store in [&w.a.store, &w.b.store] {
        assert_eq!(name(store, 1).as_deref(), Some("On B"));
        assert!(store.get(id(2)).is_some() && store.get(id(3)).is_some());
        assert!(store.holds(&sha(&file_a)) && store.holds(&sha(&file_b)));
    }
}

#[test]
fn same_time_other_content_settles() {
    let mut w = World::new();
    let at = t0();
    w.a.store.edit(tour(1, at, "On A"));
    w.b.store.edit(tour(1, at, "On B"));
    for _ in 0..3 {
        sync(&mut w.a);
        sync(&mut w.b);
    }
    assert_eq!(w.a.store.get(id(1)), w.b.store.get(id(1)));
    assert!(!w.a.store.is_changed(id(1)) && !w.b.store.is_changed(id(1)));
    for device in [&mut w.a, &mut w.b] {
        let report = sync(device);
        assert_eq!((report.pushed, report.taken), (0, 0), "{report:?}");
    }
}

#[test]
fn second_round_moves_nothing() {
    let mut w = World::new();
    let at = t0();
    let file = w.a.store.add_file(&bytes(5, 2000));
    w.a.store.edit(tour(1, at, "Ridge"));
    w.a.store.edit(photo(2, 1, at, file));
    sync(&mut w.a);
    sync(&mut w.b);
    sync(&mut w.a);

    let start = w.log_len();
    assert_eq!(sync(&mut w.a), Report::default());
    assert_eq!(sync(&mut w.b), Report::default());
    let lines = w.log_since(start);
    assert!(!lines.is_empty());
    for line in &lines {
        assert!(!line.contains("POST /api/v1/sync/items"), "{line}");
        assert!(!line.contains(" PUT "), "{line}");
        assert!(!line.contains("GET /api/v1/files/"), "{line}");
    }
}

#[test]
fn repeated_push_does_no_harm() {
    let mut w = World::new();
    w.a.store.edit(tour(1, t0(), "Ridge"));
    w.a.store.drop_accepted = 1;
    assert_eq!(sync(&mut w.a).pushed, 1);
    assert!(w.a.store.is_changed(id(1)));
    let seq = w.seq_of(id(1));

    let again = sync(&mut w.a);
    assert_eq!(again.pushed, 1);
    assert_eq!(w.seq_of(id(1)), seq);
    assert!(!w.a.store.is_changed(id(1)));
}

#[test]
fn entry_before_its_file() {
    let mut w = World::new();
    let at = t0();
    let file = w.a.store.add_file(&bytes(6, 3000));
    w.a.store.edit(tour(1, at, "Ridge"));
    w.a.store.edit(photo(2, 1, at, file.clone()));
    let ra = round(&mut w.a, MOBILE).unwrap();
    assert_eq!((ra.pushed, ra.held_back, ra.uploaded), (2, 1, 0));

    sync(&mut w.b);
    assert!(w.b.store.get(id(2)).is_some());
    assert!(w.b.store.downloads(&Default::default()).unwrap().is_empty());
    assert!(!w.b.store.holds(&sha(&file)));

    assert_eq!(sync(&mut w.a).uploaded, 1);
    assert_eq!(sync(&mut w.b).downloaded, 1);
    assert!(w.b.store.holds(&sha(&file)));
}

#[test]
fn forced_file_goes_without_wifi() {
    let mut w = World::new();
    let at = t0();
    let file = w.a.store.add_file(&bytes(7, 3000));
    w.a.store.edit(tour(1, at, "Ridge"));
    w.a.store.edit(photo(2, 1, at, file.clone()));
    w.a.store.force.insert(sha(&file));
    let ra = round(&mut w.a, MOBILE).unwrap();
    assert_eq!((ra.uploaded, ra.held_back), (1, 0));
}

#[test]
fn interrupted_file_resumes() {
    let mut w = World::new();
    let at = t0();
    let file = w.a.store.add_file(&bytes(8, 600_000));
    w.a.store.edit(tour(1, at, "Ridge"));
    w.a.store.edit(photo(2, 1, at, file.clone()));
    sync(&mut w.a);

    let cancel = AtomicBool::new(false);
    let result = run_round(&w.b.client, &mut w.b.store, WIFI, &cancel, &mut |p| {
        if matches!(p, Progress::Downloading { .. }) {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert_eq!(result.unwrap_err(), RoundError::Sync(SyncError::Cancelled));
    let cursor = w.b.store.cursor_value();
    assert!(cursor > 0);
    assert!(w.b.store.get(id(1)).is_some() && w.b.store.get(id(2)).is_some());
    assert!(!w.b.store.holds(&sha(&file)));
    let part = w.b.store.part_path(&sha(&file)).unwrap();
    let kept = std::fs::metadata(&part).unwrap().len();
    assert!(kept > 0 && kept < 600_000, "{kept}");

    let start = w.log_len();
    let mut first = None;
    let rb = run_round(
        &w.b.client,
        &mut w.b.store,
        WIFI,
        &AtomicBool::new(false),
        &mut |p| {
            if let Progress::Downloading { done, .. } = p {
                first.get_or_insert(done);
            }
        },
    )
    .unwrap();
    assert_eq!((rb.downloaded, rb.taken), (1, 0));
    // Only the rest came: the first step already counts the kept bytes.
    assert!(first.unwrap() > kept, "{first:?} {kept}");
    assert!(w.b.store.holds(&sha(&file)));
    assert_eq!(w.b.store.cursor_value(), cursor);
    let lines = w.log_since(start);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("GET /api/v1/files/") && l.contains(" 206 ")),
        "{lines:?}"
    );
}

#[test]
fn files_make_way_but_each_round_moves_one() {
    let mut w = World::new();
    let at = t0();
    w.a.store.edit(tour(1, at, "Runde"));
    let files: Vec<FileRef> = (0..4).map(|n| w.a.store.add_file(&bytes(n, 500))).collect();
    for (n, file) in (2..).zip(&files) {
        w.a.store.edit(photo(n, 1, at, file.clone()));
    }
    // The first one fails in every round and is offered first again.
    w.a.store.corrupt(&sha(&files[0]));
    w.a.store.relist_failed = true;
    w.a.store.always_wanted = true;
    for n in 0..3 {
        let report = sync(&mut w.a);
        assert_eq!((report.uploaded, report.failed_files), (1, 1), "{n}");
        assert!(report.cut_short);
    }
    assert_eq!(w.a.store.entries_done, [0, 1, 2]);
    let report = sync(&mut w.a);
    assert_eq!((report.uploaded, report.cut_short), (0, false));

    // The same for what comes in; a file that failed there is done with.
    std::fs::write(w.stored(&files[1]), bytes(9, 500)).unwrap();
    w.b.store.always_wanted = true;
    for (downloaded, failed) in [(0, 1), (1, 0), (1, 0)] {
        let report = sync(&mut w.b);
        assert_eq!(
            (report.downloaded, report.failed_files),
            (downloaded, failed)
        );
        assert!(report.cut_short);
    }
    assert!(w.b.store.holds(&sha(&files[2])) && w.b.store.holds(&sha(&files[3])));
    assert_eq!(sync(&mut w.b), Report::default());
}

#[test]
fn damaged_local_file_does_not_loop() {
    let mut w = World::new();
    let at = t0();
    let bad = w.a.store.add_file(&bytes(9, 3000));
    let good = w.a.store.add_file(&bytes(10, 3000));
    w.a.store.edit(tour(1, at, "Ridge"));
    w.a.store.edit(photo(2, 1, at, bad.clone()));
    w.a.store.edit(photo(3, 1, at, good.clone()));
    w.a.store.corrupt(&sha(&bad));
    // Like a store that hashes again: the failed file is offered again at once.
    w.a.store.relist_failed = true;

    let ra = sync(&mut w.a);
    assert_eq!((ra.failed_files, ra.uploaded), (1, 1));
    assert_eq!(w.a.store.upload_failed, vec![sha(&bad)]);
    // The next round tries once more, once.
    let again = sync(&mut w.a);
    assert_eq!((again.failed_files, again.uploaded), (1, 0));
    assert_eq!(w.a.store.upload_failed, vec![sha(&bad); 2]);
}

#[test]
fn damaged_server_file_does_not_loop() {
    let mut w = World::new();
    let at = t0();
    let bad = w.a.store.add_file(&bytes(13, 3000));
    let good = w.a.store.add_file(&bytes(14, 3000));
    w.a.store.edit(tour(1, at, "Ridge"));
    w.a.store.edit(photo(2, 1, at, bad.clone()));
    w.a.store.edit(photo(3, 1, at, good.clone()));
    sync(&mut w.a);
    let mut damaged = bytes(13, 3000);
    damaged[0] ^= 0xff;
    std::fs::write(w.stored(&bad), damaged).unwrap();
    w.b.store.relist_failed = true;

    let start = w.log_len();
    let rb = sync(&mut w.b);
    assert_eq!((rb.failed_files, rb.downloaded), (1, 1));
    assert_eq!(w.b.store.download_failed, vec![sha(&bad)]);
    assert!(w.b.store.holds(&sha(&good)) && !w.b.store.holds(&sha(&bad)));
    // One try and one more from the start, no further.
    let gets = w
        .log_since(start)
        .iter()
        .filter(|l| l.contains(&format!("GET /api/v1/files/{} ", bad.sha256)))
        .count();
    assert_eq!(gets, 2);
}

#[test]
fn file_above_the_limit_is_never_sent() {
    let mut w = World::new();
    let at = t0();
    let mut huge = w.a.store.add_file(&bytes(15, 100));
    huge.size = MAX_FILE_BYTES + 1;
    let fine = w.a.store.add_file(&bytes(16, 3000));
    w.a.store.edit(tour(1, at, "Ridge"));
    w.a.store.edit(photo(2, 1, at, huge));
    w.a.store.edit(photo(3, 1, at, fine));

    let start = w.log_len();
    let ra = sync(&mut w.a);
    assert_eq!((ra.failed_files, ra.uploaded), (1, 1));
    // Only the fine file began an upload.
    let begins = w
        .log_since(start)
        .iter()
        .filter(|l| l.contains("POST /api/v1/files "))
        .count();
    assert_eq!(begins, 1);
}

#[test]
fn a_push_never_exceeds_one_hundred() {
    let mut w = World::new();
    let at = t0();
    for n in 1..=250 {
        w.a.store.edit(tour(n, at, "Many"));
    }
    w.a.store.ignore_limit = true;
    let start = w.log_len();
    assert_eq!(sync(&mut w.a).pushed, 250);
    for line in w.log_since(start) {
        if line.contains("POST /api/v1/sync/items") {
            assert!(line.contains(" 200 "), "{line}");
        }
    }
    let mut since = 0;
    let mut at_server = 0;
    loop {
        let page = w.a.client.changes(since).unwrap();
        at_server += page.items.len();
        since = page.next;
        if !page.more {
            break;
        }
    }
    assert_eq!(at_server, 250);
}

#[test]
fn children_arrive_before_their_parent() {
    let mut w = World::new();
    let at = t0();
    w.a.store.edit(tour(1, at, "Ridge"));
    let mut files = Vec::new();
    for n in 2..5 {
        let file = w.a.store.add_file(&bytes(n as u8, 2000));
        w.a.store.edit(photo(n, 1, at, file.clone()));
        files.push(file);
    }
    sync(&mut w.a);
    w.a.store.edit(tour(1, at + 10, "Renamed"));
    sync(&mut w.a);
    let seqs: Vec<i64> = (2..5).map(|n| w.seq_of(id(n))).collect();
    assert!(seqs.iter().all(|&s| s < w.seq_of(id(1))));

    let rb = sync(&mut w.b);
    assert_eq!(rb.taken, 4);
    assert_eq!(name(&w.b.store, 1).as_deref(), Some("Renamed"));
    for n in 2..5 {
        assert!(w.b.store.get(id(n)).is_some(), "photo {n}");
    }
    assert!(files.iter().all(|f| w.b.store.holds(&sha(f))));
}

#[test]
fn revived_parent_brings_its_children_back() {
    let mut w = World::new();
    let at = t0();
    let file = w.a.store.add_file(&bytes(11, 2000));
    w.a.store.edit(tour(1, at, "Ridge"));
    w.a.store.edit(photo(2, 1, at, file.clone()));
    let other = w.a.store.add_file(&bytes(12, 2000));
    w.a.store.edit(photo(3, 1, at, other));
    sync(&mut w.a);
    sync(&mut w.b);
    // B deletes the tour, its photos go with it locally.
    w.b.store.edit(deleted(tour(1, at, "Ridge"), at + 10));
    assert!(w.b.store.get(id(2)).is_none());
    sync(&mut w.b);
    // A renames it later, before it has seen the deletion.
    w.a.store.edit(tour(1, at + 20, "Renamed"));
    sync(&mut w.a);

    let rb = sync(&mut w.b);
    for n in 2..4 {
        let state = w.b.store.state(KIND_MEDIA, id(n)).unwrap();
        assert!(state.is_some(), "photo {n}");
        assert!(rb.touched.contains(&(KIND_MEDIA.to_owned(), id(n))));
    }
    assert_eq!(name(&w.b.store, 1).as_deref(), Some("Renamed"));
    assert!(w.b.store.holds(&sha(&file)));
    let latest = w.a.client.changes(0).unwrap().next;
    assert_eq!(w.b.store.cursor_value(), latest);
}

#[test]
fn revival_by_a_stale_answer_brings_children_back() {
    let mut w = World::new();
    let at = t0();
    shared_tour(&mut w, at);
    w.b.store.edit(tour(1, at + 20, "Renamed"));
    sync(&mut w.b);
    // A deletes earlier and, with its cursor past the rename, learns of it
    // only from the answer to its push.
    w.a.store.edit(deleted(tour(1, at, "Start"), at + 10));
    assert!(w.a.store.get(id(2)).is_none());
    w.a.store.set_cursor(1_000_000).unwrap();
    let ra = sync(&mut w.a);
    assert_eq!(ra.stale, 1);
    assert_eq!(name(&w.a.store, 1).as_deref(), Some("Renamed"));
    assert!(w.a.store.get(id(2)).is_some(), "the photo came back");
    assert_eq!(
        w.a.store.cursor_value(),
        w.a.client.changes(0).unwrap().next
    );
}

#[test]
fn clock_ahead_is_reported() {
    let mut w = World::new();
    let at = t0();
    w.a.store
        .edit(tour(1, now_ms() + 48 * 3600 * 1000, "Ahead"));
    w.a.store.edit(tour(2, at, "Fine"));
    w.a.store.edit(tour(3, at, "Also fine"));
    let ra = sync(&mut w.a);
    assert_eq!((ra.rejected_clock, ra.pushed), (1, 2));
    assert_eq!(w.a.store.rejected, vec![(id(1), "clock_ahead".to_owned())]);
    assert!(w.a.store.is_changed(id(1)));
}

#[test]
fn unknown_kind_is_skipped_and_the_cursor_moves() {
    let mut w = World::new();
    let at = t0();
    let mut route = tour(9, at, "A route");
    route.kind = "route".into();
    let results = w.a.client.push(&[tour(1, at, "Ridge"), route]).unwrap();
    let PushOutcome::Accepted { seq, .. } = results[1] else {
        panic!("{results:?}");
    };

    let rb = sync(&mut w.b);
    assert_eq!(rb.taken, 1);
    assert!(w.b.store.get(id(9)).is_none());
    assert_eq!(w.b.store.cursor_value(), seq);
}

/// A server of the previous milestone: accounts, no sync; every other
/// `/api/v1/*` route is `401 unauthorized`. Records the paths asked for.
fn old_server() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let paths = Arc::new(Mutex::new(Vec::new()));
    let seen = paths.clone();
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
            let path = head.split_whitespace().nth(1).unwrap_or("").to_owned();
            seen.lock().unwrap().push(path.clone());
            let (status, text) = if path == "/api/v1/status" {
                (
                    200,
                    r#"{"api":1,"server":"0.1.0","free_bytes":0,"accounts":true}"#,
                )
            } else {
                (401, r#"{"error":"unauthorized"}"#)
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    (url, paths)
}

#[test]
fn old_server_says_no_sync() {
    let (url, paths) = old_server();
    let mut device = Device {
        client: SyncClient::new(&url, "token").unwrap(),
        store: MemoryStore::new(),
    };
    device.store.edit(tour(1, t0(), "Ridge"));
    assert_eq!(
        round(&mut device, WIFI).unwrap_err(),
        RoundError::Sync(SyncError::NoSync)
    );
    assert_eq!(*paths.lock().unwrap(), vec!["/api/v1/status".to_owned()]);
}

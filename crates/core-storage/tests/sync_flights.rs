//! What the synchronisation of flight recordings and of the flight log reads
//! and writes: the marks of both, what changes a flight locally, the server's
//! state taken over without counting as a change, the state of each flight
//! and raising the level of an account.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use core_storage::{
    AccountRow, FlightFields, FlightRow, HandTime, MediaKind, MediaSource, NewMedia, PutSynced,
    RecordingRow, Scope, Storage, StorageError, SyncBacklog, SyncFile, SyncFlight, SyncKind,
    SyncMark, SyncState, TrackState, Unsynced,
};
use core_track::{Activity, SECTION_RULES_VERSION, TourSections, TourValues, Track, TrackStats};
use uuid::Uuid;

const DAY_MS: i64 = 86_400_000;

/// Values of a track without statistics and without sections.
fn no_values() -> TourValues {
    TourValues {
        stats: TrackStats::default(),
        sections: TourSections {
            v: SECTION_RULES_VERSION,
            sections: Vec::new(),
        },
    }
}

fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

/// An empty storage that sees the entries of `alex`.
fn db() -> Storage {
    let mut db = Storage::open_in_memory().unwrap();
    db.set_scope(Scope::Owner(alex()));
    db
}

/// A storage in a throw-away folder that sees the entries of `alex`, and its file.
fn file_db(name: &str) -> (Storage, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "core-storage-sync-flights-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let mut db = Storage::open(&path).unwrap();
    db.set_scope(Scope::Owner(alex()));
    (db, path)
}

fn remove(path: PathBuf) {
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

fn changed(db: &Storage) -> Vec<(SyncKind, Uuid)> {
    db.sync_changed(100, &HashSet::new()).unwrap()
}

fn mark(db: &Storage, kind: SyncKind, id: Uuid) -> SyncMark {
    db.sync_mark(kind, id).unwrap().unwrap()
}

/// Takes the entry as synchronised at its present `rev`.
fn accept(db: &mut Storage, kind: SyncKind, id: Uuid) {
    let rev = mark(db, kind, id).rev;
    db.set_synced(kind, id, rev).unwrap();
}

fn row(track: Uuid, edited_at: i64) -> FlightRow {
    FlightRow {
        track_id: track,
        by_hand: false,
        confirmed: true,
        hand: None,
        fields: FlightFields {
            pilot: Some("alex".into()),
            ..FlightFields::default()
        },
        active: None,
        data_json: None,
        edited_at,
    }
}

/// A confirmed flight without a track, created at `now`.
fn flight(db: &mut Storage, now: i64) -> Uuid {
    let id = db
        .import_track(&Track::default(), Activity::Flight, &no_values(), now)
        .unwrap();
    db.put_flight(&row(id, now)).unwrap();
    id
}

fn recording(n: u128, flight: Option<Uuid>) -> RecordingRow {
    RecordingRow {
        id: Uuid::from_u128(n),
        sha256: [n as u8; 32],
        flight,
        waiting: false,
        asked: None,
        deleted: false,
        file_name: format!("{n}.igc"),
        device: None,
        pilot: None,
        glider: None,
        damaged: 0,
        first_ms: 1_000,
        last_ms: 9_000,
        detected_start_ms: 2_000,
        detected_end_ms: 8_000,
        note: String::new(),
        corrected: None,
        seq: 0,
    }
}

fn add(db: &mut Storage, n: u128, flight: Option<Uuid>) -> Uuid {
    db.add_recording(&recording(n, flight)).unwrap();
    Uuid::from_u128(n)
}

fn tour(db: &mut Storage, now: i64) -> Uuid {
    db.create_track(Some("Tour"), Activity::Hike, TrackState::Finished, now)
        .unwrap()
}

fn photo(track: Uuid) -> NewMedia<'static> {
    NewMedia {
        track_id: track,
        segment_id: None,
        kind: MediaKind::Photo,
        source: MediaSource::Camera,
        time_ms: Some(5),
        lat: None,
        lon: None,
        file: Some("media/a.jpg"),
        text: None,
    }
}

fn igc(item: Uuid, held: bool, at_server: bool) -> SyncFile {
    SyncFile {
        item,
        role: "igc".into(),
        sha256: [9; 32],
        size: 100,
        held,
        at_server,
        wanted: 2,
        failed: false,
    }
}

/// A flight as the server hands it over.
fn remote(id: Uuid, updated_at_ms: i64) -> SyncFlight {
    SyncFlight {
        id,
        name: "From the server".into(),
        created_at_ms: 1_000,
        updated_at_ms,
        deleted: false,
        row: FlightRow {
            by_hand: true,
            hand: Some(HandTime {
                date: "2026-05-01".into(),
                start_ms: Some(10_000),
                duration_s: Some(600),
            }),
            fields: FlightFields {
                glider: Some("Wing".into()),
                ..FlightFields::default()
            },
            ..row(id, 77)
        },
        recordings: Vec::new(),
        apart: Vec::new(),
        pending: Some("{\"recordings\":[]}".into()),
    }
}

fn account(user: Uuid, sync_level: u32) -> AccountRow {
    AccountRow {
        user_id: user,
        login: "alex".into(),
        display: "Alex".into(),
        server: "http://192.0.2.1:8080".into(),
        device_id: Uuid::from_u128(0xd1),
        token: None,
        verifier: None,
        cursor: 0,
        added_at: 1,
        last_login_at: None,
        last_sync_at: None,
        sync_level,
    }
}

#[test]
fn recording_time_is_its_end_until_deleted() {
    let mut db = db();
    let id = add(&mut db, 1, None);
    let new = mark(&db, SyncKind::Recording, id);
    assert_eq!(
        new,
        SyncMark {
            rev: 1,
            synced_rev: 0,
            updated_at_ms: 9_000,
            deleted: false
        }
    );
    assert_eq!(changed(&db), [(SyncKind::Recording, id)]);
    accept(&mut db, SyncKind::Recording, id);
    assert!(changed(&db).is_empty());

    // Deleted at a time before its end: still later than the state before.
    let row = db.recording(id).unwrap().unwrap();
    db.update_recording(
        &RecordingRow {
            deleted: true,
            ..row.clone()
        },
        5_000,
    )
    .unwrap();
    let deleted = mark(&db, SyncKind::Recording, id);
    assert_eq!((deleted.rev, deleted.synced_rev), (2, 1));
    assert!(deleted.deleted);
    assert_eq!(deleted.updated_at_ms, 9_001);
    assert_eq!(changed(&db), [(SyncKind::Recording, id)]);

    // Made anew later: rev rises again, the time is the one given.
    db.update_recording(&row, 20_000).unwrap();
    let anew = mark(&db, SyncKind::Recording, id);
    assert_eq!(
        (anew.rev, anew.updated_at_ms, anew.deleted),
        (3, 20_000, false)
    );
}

#[test]
fn deleting_a_flight_deletes_its_recordings_as_a_change() {
    let mut db = db();
    let f = flight(&mut db, 1_000);
    let r = add(&mut db, 1, Some(f));
    accept(&mut db, SyncKind::Recording, r);
    accept(&mut db, SyncKind::Flight, f);

    db.delete_track(f, 50_000).unwrap();
    let recording = mark(&db, SyncKind::Recording, r);
    assert_eq!(
        recording,
        SyncMark {
            rev: 2,
            synced_rev: 1,
            updated_at_ms: 50_000,
            deleted: true
        }
    );
    let flight = mark(&db, SyncKind::Flight, f);
    assert!(flight.deleted && flight.rev > flight.synced_rev);
    assert_eq!(
        changed(&db),
        [(SyncKind::Recording, r), (SyncKind::Flight, f)]
    );
}

#[test]
fn recording_rev_ignores_membership() {
    let mut db = db();
    let a = flight(&mut db, 1_000);
    let b = flight(&mut db, 1_000);
    let r = add(&mut db, 1, Some(a));
    for (kind, id) in [
        (SyncKind::Flight, a),
        (SyncKind::Flight, b),
        (SyncKind::Recording, r),
    ] {
        accept(&mut db, kind, id);
    }
    let before = |db: &Storage, id| mark(db, SyncKind::Flight, id);
    let (a0, b0) = (before(&db, a), before(&db, b));

    // To another flight: both flights change, the recording does not.
    let row = db.recording(r).unwrap().unwrap();
    let moved = RecordingRow {
        flight: Some(b),
        ..row
    };
    db.update_recording(&moved, 20_000).unwrap();
    assert_eq!(mark(&db, SyncKind::Recording, r).rev, 1);
    let (a1, b1) = (before(&db, a), before(&db, b));
    assert_eq!((a1.rev, a1.updated_at_ms), (a0.rev + 1, 20_000));
    assert_eq!((b1.rev, b1.updated_at_ms), (b0.rev + 1, 20_000));
    accept(&mut db, SyncKind::Flight, a);
    accept(&mut db, SyncKind::Flight, b);

    // Times set by the pilot: its flight changes.
    let timed = RecordingRow {
        corrected: Some((3_000, 7_000)),
        ..moved.clone()
    };
    db.update_recording(&timed, 30_000).unwrap();
    assert_eq!(mark(&db, SyncKind::Recording, r).rev, 1);
    assert_eq!(before(&db, a).rev, a1.rev);
    assert_eq!(before(&db, b).rev, b1.rev + 1);
    accept(&mut db, SyncKind::Flight, b);

    // A question or waiting changes nothing.
    db.update_recording(
        &RecordingRow {
            waiting: true,
            asked: Some(a),
            ..timed
        },
        40_000,
    )
    .unwrap();
    assert!(changed(&db).is_empty());
}

#[test]
fn flight_changes_only_on_logbook_content() {
    let mut db = db();
    let f = flight(&mut db, 1_000);
    let r = add(&mut db, 1, Some(f));
    accept(&mut db, SyncKind::Recording, r);
    accept(&mut db, SyncKind::Flight, f);
    let stored = db.flight(f).unwrap().unwrap();

    // Data computed here and the time of the edit are no content.
    db.put_flight(&FlightRow {
        data_json: Some("{\"a\":1}".into()),
        edited_at: 2_000,
        ..stored.clone()
    })
    .unwrap();
    assert!(changed(&db).is_empty());

    let rev = |db: &Storage| mark(db, SyncKind::Flight, f).rev;
    let mut last = rev(&db);
    let changes = [
        FlightRow {
            fields: FlightFields {
                takeoff_site: Some("Hill".into()),
                ..stored.fields.clone()
            },
            edited_at: 3_000,
            ..stored.clone()
        },
        FlightRow {
            confirmed: false,
            edited_at: 4_000,
            ..stored.clone()
        },
        FlightRow {
            active: Some(r),
            edited_at: 5_000,
            ..stored.clone()
        },
    ];
    for (n, change) in changes.iter().enumerate() {
        db.put_flight(change).unwrap();
        let now = mark(&db, SyncKind::Flight, f);
        assert_eq!(now.rev, last + 1, "change {n}");
        assert_eq!(now.updated_at_ms, change.edited_at, "change {n}");
        last = now.rev;
    }

    db.set_apart(Uuid::from_u128(2), f, 6_000).unwrap();
    assert_eq!(rev(&db), last + 1);
    // Already set: nothing new.
    db.set_apart(Uuid::from_u128(2), f, 7_000).unwrap();
    assert_eq!(rev(&db), last + 1);
    db.clear_apart(Uuid::from_u128(2), 8_000).unwrap();
    let cleared = mark(&db, SyncKind::Flight, f);
    assert_eq!((cleared.rev, cleared.updated_at_ms), (last + 2, 8_000));
    // Nothing to clear: nothing new.
    db.clear_apart(Uuid::from_u128(2), 9_000).unwrap();
    assert_eq!(rev(&db), last + 2);
    // Never a change of the recording.
    assert_eq!(mark(&db, SyncKind::Recording, r).rev, 1);
}

#[test]
fn changed_lists_parents_first() {
    let mut db = db();
    let t = tour(&mut db, 1);
    let tour_photo = db.add_media(&photo(t), 2).unwrap();
    let f = flight(&mut db, 3);
    // Media of flights as those of tours, after their parents.
    let flight_photo = db.add_media(&photo(f), 4).unwrap();
    let r = add(&mut db, 1, Some(f));

    let listed = changed(&db);
    assert_eq!(
        listed,
        [
            (SyncKind::Recording, r),
            (SyncKind::Flight, f),
            (SyncKind::Track, t),
            (SyncKind::Media, tour_photo),
            (SyncKind::Media, flight_photo),
        ]
    );
    // A flight never as a track: as a track it is not changed.
    db.set_synced(SyncKind::Flight, f, mark(&db, SyncKind::Flight, f).rev)
        .unwrap();
    assert!(!changed(&db).iter().any(|(_, id)| *id == f));
    // Limit and skip as for the others.
    assert_eq!(
        db.sync_changed(1, &HashSet::from([r])).unwrap(),
        [(SyncKind::Track, t)]
    );
}

#[test]
fn sync_flight_reads_the_flight_with_its_recordings() {
    let mut db = db();
    let f = flight(&mut db, 1_000);
    db.rename_track(f, "Morning", 1_500).unwrap();
    // Added out of the order of their ids; a deleted one and one of another flight.
    add(&mut db, 7, Some(f));
    add(&mut db, 3, Some(f));
    db.add_recording(&RecordingRow {
        deleted: true,
        ..recording(5, Some(f))
    })
    .unwrap();
    add(&mut db, 4, None);
    for n in [9, 2] {
        db.set_apart(Uuid::from_u128(n), f, 2_000).unwrap();
    }
    db.set_flight_pending(f, Some("{}")).unwrap();

    let read = db.sync_flight(f).unwrap();
    assert_eq!(read.id, f);
    assert_eq!(read.name, "Morning");
    assert_eq!(read.created_at_ms, 1_000);
    // The second answer at the same time is still a later change.
    assert_eq!(read.updated_at_ms, 2_001);
    assert!(!read.deleted);
    assert_eq!(read.row, db.flight(f).unwrap().unwrap());
    let ids: Vec<Uuid> = read.recordings.iter().map(|r| r.id).collect();
    assert_eq!(ids, [Uuid::from_u128(3), Uuid::from_u128(7)]);
    assert_eq!(read.apart, [Uuid::from_u128(2), Uuid::from_u128(9)]);
    assert_eq!(read.pending.as_deref(), Some("{}"));
    // The pending state is no change.
    assert_eq!(
        read.updated_at_ms,
        mark(&db, SyncKind::Flight, f).updated_at_ms
    );

    let r = db.sync_recording(Uuid::from_u128(5)).unwrap();
    assert!(r.deleted);
    let missing = db.sync_flight(Uuid::from_u128(4));
    assert!(
        matches!(missing, Err(StorageError::NotFound(_))),
        "{missing:?}"
    );
    let not_a_flight = tour(&mut db, 1);
    assert!(matches!(
        db.sync_flight(not_a_flight),
        Err(StorageError::NotFound(_))
    ));
    assert!(
        db.sync_mark(SyncKind::Flight, not_a_flight)
            .unwrap()
            .is_none()
    );
}

#[test]
fn pending_flights_are_listed() {
    let mut db = db();
    let a = flight(&mut db, 1_000);
    let b = flight(&mut db, 1_000);
    flight(&mut db, 1_000);
    accept(&mut db, SyncKind::Flight, a);
    db.set_flight_pending(b, Some("{\"b\":1}")).unwrap();
    db.set_flight_pending(a, Some("{\"a\":1}")).unwrap();
    let mut expected = vec![a, b];
    expected.sort();
    assert_eq!(db.flights_pending().unwrap(), expected);
    // No change of the flight.
    assert!(!changed(&db).contains(&(SyncKind::Flight, a)));

    db.set_flight_pending(a, None).unwrap();
    assert_eq!(db.flights_pending().unwrap(), [b]);
    // Putting the flight's row again keeps what waits.
    let stored = db.flight(b).unwrap().unwrap();
    db.put_flight(&FlightRow {
        edited_at: 5_000,
        ..stored
    })
    .unwrap();
    assert_eq!(
        db.sync_flight(b).unwrap().pending.as_deref(),
        Some("{\"b\":1}")
    );
    // A deleted flight does not wait.
    db.delete_track(b, 6_000).unwrap();
    assert!(db.flights_pending().unwrap().is_empty());

    let missing = db.set_flight_pending(Uuid::from_u128(1), None);
    assert!(
        matches!(missing, Err(StorageError::NotFound(_))),
        "{missing:?}"
    );
}

#[test]
fn put_server_flight_creates_and_is_not_a_change() {
    let mut db = db();
    let id = Uuid::now_v7();
    let server = remote(id, 5_000);
    assert_eq!(
        db.put_server_flight(&server, None).unwrap(),
        PutSynced::Done
    );

    let read = db.sync_flight(id).unwrap();
    assert_eq!(read, server);
    assert_eq!(db.flights().unwrap().len(), 1);
    assert_eq!(db.track(id).unwrap().activity, Activity::Flight);
    // Not yet synchronised: the caller places its recordings and then says so.
    let new = mark(&db, SyncKind::Flight, id);
    assert_eq!((new.rev, new.synced_rev, new.updated_at_ms), (1, 0, 5_000));
    db.set_synced(SyncKind::Flight, id, new.rev).unwrap();
    assert!(changed(&db).is_empty());

    // A known one: name, fields and times, never the choice or computed data.
    let r = add(&mut db, 1, Some(id));
    accept(&mut db, SyncKind::Recording, r);
    let stored = db.flight(id).unwrap().unwrap();
    db.put_flight(&FlightRow {
        active: Some(r),
        data_json: Some("{\"d\":1}".into()),
        ..stored
    })
    .unwrap();
    accept(&mut db, SyncKind::Flight, id);
    let seen = mark(&db, SyncKind::Flight, id).rev;
    let newer = SyncFlight {
        name: "Renamed".into(),
        updated_at_ms: 6_000,
        row: FlightRow {
            confirmed: false,
            fields: FlightFields {
                landing_site: Some("Field".into()),
                ..FlightFields::default()
            },
            active: None,
            data_json: None,
            ..server.row.clone()
        },
        pending: None,
        ..server.clone()
    };
    assert_eq!(
        db.put_server_flight(&newer, Some(seen)).unwrap(),
        PutSynced::Done
    );
    let read = db.sync_flight(id).unwrap();
    assert_eq!(read.name, "Renamed");
    assert_eq!(read.updated_at_ms, 6_000);
    assert_eq!(read.pending, None);
    assert!(!read.row.confirmed);
    assert_eq!(read.row.fields.landing_site.as_deref(), Some("Field"));
    assert_eq!(read.row.active, Some(r));
    assert_eq!(read.row.data_json.as_deref(), Some("{\"d\":1}"));
    assert_eq!(read.recordings.len(), 1);
    let after = mark(&db, SyncKind::Flight, id);
    db.set_synced(SyncKind::Flight, id, after.rev).unwrap();
    assert!(changed(&db).is_empty());
}

#[test]
fn put_server_flight_refuses_a_changed_one() {
    let mut db = db();
    let f = flight(&mut db, 1_000);
    let rev = mark(&db, SyncKind::Flight, f).rev;
    let before = db.sync_flight(f).unwrap();
    for seen in [None, Some(rev - 1), Some(rev + 1)] {
        let put = db.put_server_flight(&remote(f, 9_000), seen).unwrap();
        assert_eq!(put, PutSynced::Changed, "{seen:?}");
    }
    assert_eq!(db.sync_flight(f).unwrap(), before);
    let absent = db.put_server_flight(&remote(Uuid::now_v7(), 9_000), Some(1));
    assert_eq!(absent.unwrap(), PutSynced::Changed);
    assert_eq!(db.flights().unwrap().len(), 1);

    // Another owner's id, and a row of another flight.
    let theirs = db.with_scope(Scope::Owner(kim()), |db| flight(db, 1_000));
    let foreign = db.put_server_flight(&remote(theirs, 9_000), None);
    assert!(
        matches!(foreign, Err(StorageError::OtherOwner)),
        "{foreign:?}"
    );
    let mut wrong = remote(Uuid::now_v7(), 9_000);
    wrong.row.track_id = f;
    let invalid = db.put_server_flight(&wrong, None);
    assert!(
        matches!(invalid, Err(StorageError::Invalid(_))),
        "{invalid:?}"
    );
    // A tour of the same id is no flight to take.
    let t = tour(&mut db, 1);
    let tour = db.put_server_flight(&remote(t, 9_000), None);
    assert!(matches!(tour, Err(StorageError::Invalid(_))), "{tour:?}");
}

#[test]
fn put_server_flight_deleted_keeps_recordings() {
    let mut db = db();
    let f = flight(&mut db, 1_000);
    let r = add(&mut db, 1, Some(f));
    let medium = db.add_media(&photo(f), 1_500).unwrap();
    accept(&mut db, SyncKind::Flight, f);
    accept(&mut db, SyncKind::Recording, r);
    let seen = mark(&db, SyncKind::Flight, f).rev;

    let deleted = SyncFlight {
        deleted: true,
        pending: None,
        ..remote(f, 50_000)
    };
    assert_eq!(
        db.put_server_flight(&deleted, Some(seen)).unwrap(),
        PutSynced::Done
    );
    let gone = mark(&db, SyncKind::Flight, f);
    assert!(gone.deleted);
    assert_eq!(gone.updated_at_ms, 50_000);
    assert!(db.flight(f).unwrap().is_none());
    assert_eq!(db.deleted_tracks().unwrap(), [(f, 50_000)]);
    assert!(db.list_media(f).unwrap().is_empty());
    // The recording keeps its flight and lives; its own entry deletes it.
    let recording = db.sync_recording(r).unwrap();
    assert!(!recording.deleted);
    assert_eq!(recording.flight, Some(f));
    assert_eq!(mark(&db, SyncKind::Recording, r).rev, 1);
    db.set_synced(SyncKind::Flight, f, gone.rev).unwrap();
    assert!(changed(&db).is_empty());

    // It lives again, and so does what was deleted with it.
    let revived = remote(f, 60_000);
    assert_eq!(
        db.put_server_flight(&revived, Some(gone.rev)).unwrap(),
        PutSynced::Revived
    );
    assert!(!mark(&db, SyncKind::Flight, f).deleted);
    assert_eq!(
        db.list_media(f)
            .unwrap()
            .iter()
            .map(|m| m.id)
            .collect::<Vec<_>>(),
        [medium]
    );
}

#[test]
fn put_server_recording_deleted_leaves_the_flight() {
    let mut db = db();
    let f = flight(&mut db, 1_000);
    let r = add(&mut db, 1, Some(f));
    accept(&mut db, SyncKind::Flight, f);
    let flight_before = mark(&db, SyncKind::Flight, f);

    let stale = db.put_server_recording_deleted(r, 30_000, 2).unwrap();
    assert_eq!(stale, PutSynced::Changed);
    assert!(!db.sync_recording(r).unwrap().deleted);

    let put = db.put_server_recording_deleted(r, 30_000, 1).unwrap();
    assert_eq!(put, PutSynced::Done);
    let read = db.sync_recording(r).unwrap();
    assert!(read.deleted);
    assert_eq!(read.flight, None);
    let m = mark(&db, SyncKind::Recording, r);
    assert_eq!((m.updated_at_ms, m.deleted), (30_000, true));
    assert_eq!(m.rev, m.synced_rev);
    assert_eq!(mark(&db, SyncKind::Flight, f), flight_before);
    assert!(changed(&db).is_empty());

    let missing = db.put_server_recording_deleted(Uuid::from_u128(99), 1, 1);
    assert!(
        matches!(missing, Err(StorageError::NotFound(_))),
        "{missing:?}"
    );
}

#[test]
fn level_3_forgets_unsent_deletions() {
    let mut db = db();
    db.save_account(&account(alex(), 2)).unwrap();
    // Deleted with its recording, neither ever at the server.
    let never = flight(&mut db, 1_000);
    let never_recording = add(&mut db, 1, Some(never));
    db.delete_track(never, 2_000).unwrap();
    // At the server, then deleted here: still to send.
    let sent = flight(&mut db, 1_000);
    let sent_recording = add(&mut db, 2, Some(sent));
    accept(&mut db, SyncKind::Flight, sent);
    accept(&mut db, SyncKind::Recording, sent_recording);
    db.delete_track(sent, 3_000).unwrap();
    // Live and changed.
    let live = flight(&mut db, 1_000);

    assert!(db.raise_sync_level(alex(), 3).unwrap());
    let row = db.account(alex()).unwrap().unwrap();
    assert_eq!((row.cursor, row.sync_level), (0, 3));
    let never_mark = mark(&db, SyncKind::Flight, never);
    assert_eq!(never_mark.synced_rev, never_mark.rev);
    let never_recording = mark(&db, SyncKind::Recording, never_recording);
    assert_eq!(never_recording.synced_rev, never_recording.rev);
    let mut listed = changed(&db);
    listed.sort_by_key(|(_, id)| *id);
    let mut expected = vec![
        (SyncKind::Recording, sent_recording),
        (SyncKind::Flight, sent),
        (SyncKind::Flight, live),
    ];
    expected.sort_by_key(|(_, id)| *id);
    assert_eq!(listed, expected);
    assert!(!db.raise_sync_level(alex(), 3).unwrap());
}

#[test]
fn level_3_from_level_1_also_takes_routes() {
    let mut db = db();
    db.save_account(&account(alex(), 1)).unwrap();
    let route = db.save_route("Gone", "hike", 1.0, None, "{}", 1).unwrap();
    db.delete_route(route, 2).unwrap();
    let f = flight(&mut db, 1_000);
    db.delete_track(f, 2_000).unwrap();
    assert!(db.raise_sync_level(alex(), 3).unwrap());
    assert!(changed(&db).is_empty());
}

#[test]
fn level_3_leaves_the_flights_of_others() {
    let mut db = db();
    db.save_account(&account(alex(), 2)).unwrap();
    let theirs = db.with_scope(Scope::Owner(kim()), |db| {
        let f = flight(db, 1_000);
        db.delete_track(f, 2_000).unwrap();
        f
    });
    db.raise_sync_level(alex(), 3).unwrap();
    db.set_scope(Scope::Owner(kim()));
    let m = mark(&db, SyncKind::Flight, theirs);
    assert!(m.rev > m.synced_rev);
}

#[test]
fn future_flights_and_recordings_are_restamped() {
    let mut db = db();
    let now = 100 * DAY_MS;
    let future = now + 2 * DAY_MS;
    let ahead = db
        .import_track(&Track::default(), Activity::Flight, &no_values(), future)
        .unwrap();
    db.put_flight(&row(ahead, future)).unwrap();
    let gone = flight(&mut db, future);
    let medium = db.add_media(&photo(gone), future).unwrap();
    db.delete_track(gone, future).unwrap();
    let r = db
        .add_recording(&RecordingRow {
            first_ms: future - 1_000,
            last_ms: future,
            ..recording(1, None)
        })
        .map(|()| Uuid::from_u128(1))
        .unwrap();
    // Within a day: left alone.
    let near = flight(&mut db, now + DAY_MS / 2);

    let before: HashMap<Uuid, i64> = [ahead, gone, near]
        .iter()
        .map(|id| (*id, mark(&db, SyncKind::Flight, *id).rev))
        .collect();
    // The two flights, the recording and the medium deleted with the flight
    // (as those of a tour, without a change of its own).
    assert_eq!(db.restamp_future(now).unwrap(), 4);
    assert_eq!(
        db.sync_mark(SyncKind::Media, medium)
            .unwrap()
            .unwrap()
            .updated_at_ms,
        now
    );
    for id in [ahead, gone] {
        let m = mark(&db, SyncKind::Flight, id);
        assert_eq!((m.updated_at_ms, m.rev), (now, before[&id] + 1));
    }
    assert_eq!(db.deleted_tracks().unwrap(), [(gone, now)]);
    let m = mark(&db, SyncKind::Recording, r);
    assert_eq!((m.updated_at_ms, m.rev), (now, 2));
    assert_eq!(mark(&db, SyncKind::Flight, near).rev, before[&near]);
    // The medium deleted with the flight kept its time: it lives again with it.
    let seen = mark(&db, SyncKind::Flight, gone).rev;
    let revived = db
        .put_server_flight(&remote(gone, now + 1), Some(seen))
        .unwrap();
    assert_eq!(revived, PutSynced::Revived);
    let media: Vec<Uuid> = db.list_media(gone).unwrap().iter().map(|m| m.id).collect();
    assert_eq!(media, [medium]);
}

#[test]
fn unsynced_counts_only_unsent_flights() {
    let mut db = db();
    // At the server with its recording and file.
    let synced = flight(&mut db, 1_000);
    let r = add(&mut db, 1, Some(synced));
    db.put_sync_file(&igc(r, true, true)).unwrap();
    accept(&mut db, SyncKind::Flight, synced);
    accept(&mut db, SyncKind::Recording, r);
    // Never sent.
    flight(&mut db, 1_000);
    // At the server, its recording not.
    let partly = flight(&mut db, 1_000);
    add(&mut db, 2, Some(partly));
    accept(&mut db, SyncKind::Flight, partly);
    // At the server with its recording, the file not uploaded.
    let file_unsent = flight(&mut db, 1_000);
    let r3 = add(&mut db, 3, Some(file_unsent));
    db.put_sync_file(&igc(r3, true, false)).unwrap();
    accept(&mut db, SyncKind::Flight, file_unsent);
    accept(&mut db, SyncKind::Recording, r3);
    // Deleted and never sent.
    let gone = flight(&mut db, 1_000);
    db.delete_track(gone, 2_000).unwrap();

    assert_eq!(
        db.unsynced().unwrap(),
        Unsynced {
            flights: 3,
            ..Unsynced::default()
        }
    );
    for scope in [Scope::Owner(kim()), Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert_eq!(db.unsynced().unwrap(), Unsynced::default(), "{scope:?}");
    }
}

#[test]
fn states_of_flights() {
    let mut db = db();
    let accept_all = |db: &mut Storage, f: Uuid, recordings: &[Uuid]| {
        accept(db, SyncKind::Flight, f);
        for r in recordings {
            accept(db, SyncKind::Recording, *r);
        }
    };
    let synced = flight(&mut db, 1_000);
    let r1 = add(&mut db, 1, Some(synced));
    db.put_sync_file(&igc(r1, true, true)).unwrap();
    accept_all(&mut db, synced, &[r1]);
    // The flight changed here.
    let changed_here = flight(&mut db, 1_000);
    // One of its recordings changed here.
    let recording_changed = flight(&mut db, 1_000);
    add(&mut db, 2, Some(recording_changed));
    accept(&mut db, SyncKind::Flight, recording_changed);
    // The file of its recording is not uploaded.
    let file_unsent = flight(&mut db, 1_000);
    let r3 = add(&mut db, 3, Some(file_unsent));
    db.put_sync_file(&igc(r3, true, false)).unwrap();
    accept_all(&mut db, file_unsent, &[r3]);
    // The server's state waits for recordings.
    let pending = flight(&mut db, 1_000);
    accept(&mut db, SyncKind::Flight, pending);
    db.set_flight_pending(pending, Some("{}")).unwrap();
    // Refused by the server at its rev.
    let refused = flight(&mut db, 1_000);
    accept(&mut db, SyncKind::Flight, refused);
    let rev = mark(&db, SyncKind::Flight, refused).rev;
    db.set_sync_problem(refused, rev, "invalid").unwrap();
    // Its recording refused.
    let recording_refused = flight(&mut db, 1_000);
    let r4 = add(&mut db, 4, Some(recording_refused));
    accept_all(&mut db, recording_refused, &[r4]);
    db.set_sync_problem(r4, 1, "missing_file").unwrap();
    // The file of its recording failed.
    let failed = flight(&mut db, 1_000);
    let r5 = add(&mut db, 5, Some(failed));
    db.put_sync_file(&SyncFile {
        failed: true,
        ..igc(r5, false, true)
    })
    .unwrap();
    accept_all(&mut db, failed, &[r5]);
    // Deleted: no state.
    let gone = flight(&mut db, 1_000);
    db.delete_track(gone, 2_000).unwrap();
    // A tour beside them keeps its own state.
    let t = tour(&mut db, 1);

    let expected = HashMap::from([
        (synced, SyncState::Synced),
        (changed_here, SyncState::Waiting),
        (recording_changed, SyncState::Waiting),
        (file_unsent, SyncState::Waiting),
        (pending, SyncState::Incomplete),
        (refused, SyncState::Error),
        (recording_refused, SyncState::Error),
        (failed, SyncState::Error),
        (t, SyncState::Waiting),
    ]);
    assert_eq!(db.sync_states().unwrap(), expected);
}

#[test]
fn backlog_counts_flights_and_recordings() {
    let mut db = db();
    // Two entries to send, the file to upload.
    let f = flight(&mut db, 1_000);
    let r = add(&mut db, 1, Some(f));
    db.put_sync_file(&igc(r, true, false)).unwrap();
    // A file to download.
    let down = add(&mut db, 2, None);
    accept(&mut db, SyncKind::Recording, down);
    db.put_sync_file(&igc(down, false, true)).unwrap();
    // Refused at its rev.
    let refused = add(&mut db, 3, None);
    accept(&mut db, SyncKind::Recording, refused);
    db.set_sync_problem(refused, 1, "invalid").unwrap();
    // A deleted one: its file neither goes up nor comes down.
    let gone = add(&mut db, 4, None);
    db.put_sync_file(&igc(gone, true, false)).unwrap();
    let row = db.recording(gone).unwrap().unwrap();
    db.update_recording(
        &RecordingRow {
            deleted: true,
            ..row
        },
        20_000,
    )
    .unwrap();
    accept(&mut db, SyncKind::Recording, gone);

    assert_eq!(
        db.sync_backlog().unwrap(),
        SyncBacklog {
            entries: 2,
            uploads: 1,
            downloads: 1,
            elsewhere: 0,
            problems: 1,
        }
    );
    let items = |files: Vec<SyncFile>| files.iter().map(|f| f.item).collect::<Vec<_>>();
    assert_eq!(items(db.sync_uploads().unwrap()), [r]);
    assert_eq!(items(db.sync_downloads().unwrap()), [down]);
}

#[test]
fn touched_entries_are_sent_again() {
    let mut db = db();
    let f = flight(&mut db, 1_000);
    let r = add(&mut db, 1, Some(f));
    accept(&mut db, SyncKind::Flight, f);
    accept(&mut db, SyncKind::Recording, r);
    db.touch_synced(SyncKind::Recording, r, 5_000).unwrap();
    db.touch_synced(SyncKind::Flight, f, 5_000).unwrap();
    let m = mark(&db, SyncKind::Recording, r);
    assert_eq!((m.rev, m.updated_at_ms), (2, 9_001));
    let m = mark(&db, SyncKind::Flight, f);
    assert_eq!(m.updated_at_ms, 5_000);
    assert_eq!(changed(&db).len(), 2);
    // A problem at the touched rev, forgotten once synchronised.
    db.set_sync_problem(r, 2, "invalid").unwrap();
    assert!(!changed(&db).contains(&(SyncKind::Recording, r)));
    db.set_synced(SyncKind::Recording, r, 2).unwrap();
    assert_eq!(db.sync_backlog().unwrap().problems, 0);
}

#[test]
fn purge_takes_the_new_columns_along() {
    let (mut db, path) = file_db("purge");
    let f = flight(&mut db, 1_000);
    let r = add(&mut db, 1, Some(f));
    db.set_flight_pending(f, Some("{}")).unwrap();
    db.put_sync_file(&igc(r, true, false)).unwrap();
    db.set_sync_problem(r, 1, "invalid").unwrap();
    let (theirs, their_recording) = db.with_scope(Scope::Owner(kim()), |db| {
        let f = flight(db, 1_000);
        db.add_recording(&recording(2, Some(f))).unwrap();
        db.put_sync_file(&igc(Uuid::from_u128(2), true, false))
            .unwrap();
        (f, Uuid::from_u128(2))
    });

    let (_, recordings) = db.purge_owner(alex()).unwrap();
    assert_eq!(recordings, [r]);
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let count =
        |sql: &str, id: Uuid| -> i64 { conn.query_row(sql, [id], |row| row.get(0)).unwrap() };
    for (sql, own, other) in [
        (
            "SELECT COUNT(*) FROM flights WHERE track_id = ?1",
            f,
            theirs,
        ),
        (
            "SELECT COUNT(*) FROM flight_recordings WHERE id = ?1",
            r,
            their_recording,
        ),
        (
            "SELECT COUNT(*) FROM sync_files WHERE item_id = ?1",
            r,
            their_recording,
        ),
    ] {
        assert_eq!(count(sql, own), 0, "{sql}");
        assert_eq!(count(sql, other), 1, "{sql}");
    }
    assert_eq!(
        count("SELECT COUNT(*) FROM sync_problems WHERE item_id = ?1", r),
        0
    );
    drop(conn);
    remove(path);
}

#[test]
fn nothing_without_an_account() {
    let mut db = Storage::open_in_memory().unwrap();
    let f = flight(&mut db, 1_000);
    let r = add(&mut db, 1, Some(f));
    for scope in [Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert!(changed(&db).is_empty(), "{scope:?}");
        assert!(db.sync_mark(SyncKind::Flight, f).unwrap().is_none());
        assert!(db.sync_mark(SyncKind::Recording, r).unwrap().is_none());
        assert!(matches!(db.sync_flight(f), Err(StorageError::NotFound(_))));
        assert!(matches!(
            db.sync_recording(r),
            Err(StorageError::NotFound(_))
        ));
        assert!(db.flights_pending().unwrap().is_empty());
        assert!(db.sync_states().unwrap().is_empty());
        let put = db.put_server_flight(&remote(Uuid::now_v7(), 1), None);
        assert!(matches!(put, Err(StorageError::NoOwner)), "{put:?}");
        let deleted = db.put_server_recording_deleted(r, 1, 1);
        assert!(matches!(deleted, Err(StorageError::NoOwner)), "{deleted:?}");
        let pending = db.set_flight_pending(f, None);
        assert!(matches!(pending, Err(StorageError::NoOwner)), "{pending:?}");
        let synced = db.set_synced(SyncKind::Recording, r, 1);
        assert!(matches!(synced, Err(StorageError::NotFound(_))));
    }
}

#[test]
fn an_awaited_recording_has_files_of_its_account_only() {
    let mut db = db();
    let r = Uuid::from_u128(1);
    // Without being awaited, a file row of a recording that is not here is refused.
    let refused = db.put_sync_file(&igc(r, false, true));
    assert!(
        matches!(refused, Err(StorageError::NotFound(_))),
        "{refused:?}"
    );

    db.await_recording(r, "flug.igc").unwrap();
    db.put_sync_file(&igc(r, false, true)).unwrap();
    assert_eq!(
        db.awaited_recording(r).unwrap().as_deref(),
        Some("flug.igc")
    );
    assert_eq!(db.sync_downloads().unwrap(), [igc(r, false, true)]);
    let backlog = db.sync_backlog().unwrap();
    assert_eq!((backlog.downloads, backlog.problems), (1, 0));
    // No entry of its own: nothing is changed or has a mark.
    assert!(changed(&db).is_empty());
    assert!(db.sync_mark(SyncKind::Recording, r).unwrap().is_none());

    // Kim sees none of it.
    db.with_scope(Scope::Owner(kim()), |db| {
        assert_eq!(db.awaited_recording(r).unwrap(), None);
        assert!(db.sync_file(r, "igc").unwrap().is_none());
        assert!(db.sync_downloads().unwrap().is_empty());
        assert_eq!(db.sync_backlog().unwrap(), SyncBacklog::default());
    });

    // Its row made, the file row is the recording's.
    db.add_recording(&recording(1, None)).unwrap();
    db.forget_awaited_recording(r).unwrap();
    assert_eq!(db.awaited_recording(r).unwrap(), None);
    assert_eq!(db.sync_file(r, "igc").unwrap(), Some(igc(r, false, true)));
}

#[test]
fn another_accounts_recording_is_never_awaited() {
    let mut db = db();
    let theirs = db.with_scope(Scope::Owner(kim()), |db| add(db, 2, None));
    let refused = db.await_recording(theirs, "flug.igc");
    assert!(
        matches!(refused, Err(StorageError::OtherOwner)),
        "{refused:?}"
    );
    let own = add(&mut db, 1, None);
    let refused = db.await_recording(own, "flug.igc");
    assert!(
        matches!(refused, Err(StorageError::Invalid(_))),
        "{refused:?}"
    );

    // Shown as a problem of alex's; kim's rows stay.
    db.with_scope(Scope::Owner(kim()), |db| {
        db.put_sync_file(&igc(theirs, true, true)).unwrap();
    });
    db.set_awaited_problem(theirs, "other_owner").unwrap();
    assert_eq!(db.sync_backlog().unwrap().problems, 1);
    assert!(db.sync_file(theirs, "igc").unwrap().is_none());
    db.with_scope(Scope::Owner(kim()), |db| {
        assert!(db.sync_file(theirs, "igc").unwrap().is_some());
        assert_eq!(db.sync_backlog().unwrap().problems, 0);
    });
}

#[test]
fn a_problem_replaces_what_was_awaited() {
    let (mut db, path) = file_db("awaited");
    let r = Uuid::from_u128(1);
    db.await_recording(r, "flug.igc").unwrap();
    db.put_sync_file(&igc(r, false, true)).unwrap();
    // Kim awaits another one; it stays through all of alex's.
    let k = Uuid::from_u128(3);
    db.with_scope(Scope::Owner(kim()), |db| {
        db.await_recording(k, "k.igc").unwrap();
        db.put_sync_file(&igc(k, false, true)).unwrap();
    });

    db.set_awaited_problem(r, "invalid").unwrap();
    assert_eq!(db.awaited_recording(r).unwrap(), None);
    assert!(db.sync_downloads().unwrap().is_empty());
    assert_eq!(db.sync_backlog().unwrap().problems, 1);
    // A state that can be taken clears the problem.
    db.await_recording(r, "flug.igc").unwrap();
    assert_eq!(db.sync_backlog().unwrap().problems, 0);
    db.put_sync_file(&igc(r, false, true)).unwrap();
    // A deletion forgets it with its file.
    db.forget_awaited_recording(r).unwrap();
    assert_eq!(db.sync_backlog().unwrap(), SyncBacklog::default());

    db.await_recording(r, "flug.igc").unwrap();
    db.put_sync_file(&igc(r, false, true)).unwrap();
    db.purge_owner(alex()).unwrap();
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |row| row.get(0)).unwrap() };
    assert_eq!(count("SELECT COUNT(*) FROM sync_awaited"), 1);
    assert_eq!(count("SELECT COUNT(*) FROM sync_files"), 1);
    drop(conn);
    remove(path);
}

#[test]
fn purge_leaves_what_another_account_awaits() {
    let (mut db, path) = file_db("purge-awaited");
    let shared = Uuid::from_u128(1);
    db.await_recording(shared, "flug.igc").unwrap();
    db.put_sync_file(&igc(shared, false, true)).unwrap();
    db.with_scope(Scope::Owner(kim()), |db| {
        db.await_recording(shared, "flug.igc").unwrap();
    });

    db.purge_owner(alex()).unwrap();
    db.set_scope(Scope::Owner(kim()));
    assert_eq!(
        db.sync_file(shared, "igc").unwrap(),
        Some(igc(shared, false, true))
    );
    assert_eq!(db.sync_downloads().unwrap().len(), 1);
    drop(db);
    remove(path);
}

#[test]
fn apart_names_only_the_own_recordings() {
    let mut db = db();
    let f = flight(&mut db, 1_000);
    let theirs = db.with_scope(Scope::Owner(kim()), |db| add(db, 5, None));
    // Not here at all, of this account, and of another account.
    let later = Uuid::from_u128(7);
    db.replace_flight_apart(f, &[Uuid::from_u128(9), Uuid::from_u128(3), theirs, later])
        .unwrap();
    add(&mut db, 3, None);
    // Became a recording of another account after the answer was stored.
    db.with_scope(Scope::Owner(kim()), |db| add(db, 7, None));
    assert_eq!(
        db.sync_flight(f).unwrap().apart,
        [Uuid::from_u128(3), Uuid::from_u128(9)]
    );
    // Replacing them leaves the answer about the other account's recording.
    db.replace_flight_apart(f, &[]).unwrap();
    assert!(db.sync_flight(f).unwrap().apart.is_empty());
    db.with_scope(Scope::Owner(kim()), |db| add(db, 9, None));
    db.replace_flight_apart(f, &[later]).unwrap();
    assert!(db.sync_flight(f).unwrap().apart.is_empty());
}

#[test]
fn replacing_answers_is_no_change() {
    let mut db = db();
    let f = flight(&mut db, 1_000);
    db.set_apart(Uuid::from_u128(1), f, 1_100).unwrap();
    accept(&mut db, SyncKind::Flight, f);
    let before = mark(&db, SyncKind::Flight, f);
    db.replace_flight_apart(f, &[Uuid::from_u128(2)]).unwrap();
    assert_eq!(mark(&db, SyncKind::Flight, f), before);
    assert_eq!(db.sync_flight(f).unwrap().apart, [Uuid::from_u128(2)]);
    assert!(!db.is_apart(Uuid::from_u128(1), f).unwrap());
    // Only flights of the account.
    let t = tour(&mut db, 1_000);
    assert!(matches!(
        db.replace_flight_apart(t, &[]),
        Err(StorageError::NotFound(_))
    ));
}

#[test]
fn an_empty_name_from_the_server_is_none() {
    let mut db = db();
    let id = Uuid::from_u128(0xf1);
    let nameless = SyncFlight {
        name: String::new(),
        ..remote(id, 2_000)
    };
    db.put_server_flight(&nameless, None).unwrap();
    assert_eq!(db.track(id).unwrap().name, None);
    assert_eq!(db.sync_flight(id).unwrap().name, "");
}

#[test]
fn media_of_flights_count_as_those_of_tours() {
    let mut db = db();
    let f = flight(&mut db, 1_000);
    accept(&mut db, SyncKind::Flight, f);
    let photo = db.add_media(&photo(f), 2_000).unwrap();
    // Changed, to be sent, and counted as not at the server.
    assert_eq!(changed(&db), [(SyncKind::Media, photo)]);
    assert_eq!(db.sync_states().unwrap()[&f], SyncState::Waiting);
    assert_eq!(db.unsynced().unwrap().media, 1);
    assert_eq!(db.sync_backlog().unwrap().entries, 1);
    // Sent, its file held here and not at the server yet.
    accept(&mut db, SyncKind::Media, photo);
    let file = SyncFile {
        item: photo,
        role: "file".into(),
        ..igc(photo, true, false)
    };
    db.put_sync_file(&file).unwrap();
    assert_eq!(db.sync_uploads().unwrap(), std::slice::from_ref(&file));
    assert_eq!(db.sync_states().unwrap()[&f], SyncState::Waiting);
    assert_eq!(db.unsynced().unwrap().media, 1);
    // At the server: nothing left.
    db.put_sync_file(&SyncFile {
        at_server: true,
        ..file
    })
    .unwrap();
    assert_eq!(db.sync_states().unwrap()[&f], SyncState::Synced);
    assert_eq!(db.unsynced().unwrap(), Unsynced::default());
    // A problem of the medium is one of the flight.
    let rev = mark(&db, SyncKind::Media, photo).rev;
    db.set_sync_problem(photo, rev, "invalid").unwrap();
    assert_eq!(db.sync_states().unwrap()[&f], SyncState::Error);
    assert_eq!(db.sync_backlog().unwrap().problems, 1);
}

#[test]
fn level_3_forgets_unsent_deletions_of_media_of_flights() {
    let mut db = db();
    db.save_account(&account(alex(), 2)).unwrap();
    let f = flight(&mut db, 1_000);
    accept(&mut db, SyncKind::Flight, f);
    let photo = db.add_media(&photo(f), 2_000).unwrap();
    db.delete_media(photo, 3_000).unwrap();
    assert_eq!(changed(&db), [(SyncKind::Media, photo)]);
    db.raise_sync_level(alex(), 3).unwrap();
    assert!(changed(&db).is_empty());
}

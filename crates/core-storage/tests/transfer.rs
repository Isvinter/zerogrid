#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use core_storage::{
    DeviceRow, MediaKind, MediaSource, NewMedia, PairedBaseRow, SentRow, Storage, TrackState,
    UploadRow,
};
use core_track::{Activity, SegmentReason, TrackPoint};
use uuid::Uuid;

fn temp_db(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "core-storage-transfer-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("test.sqlite")
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

#[test]
fn migration_7_keeps_existing_data() {
    let path = temp_db("migration-7");
    let (track, medium) = {
        let mut db = Storage::open(&path).unwrap();
        let track = db
            .create_track(Some("Ride"), Activity::Bike, TrackState::Recording, 1000)
            .unwrap();
        let segment = db
            .begin_segment(track, Activity::Bike, SegmentReason::Start, 1000)
            .unwrap();
        db.append_point(segment, &TrackPoint::new(47.0, 11.0))
            .unwrap();
        let medium = db
            .add_media(
                &NewMedia {
                    track_id: track,
                    segment_id: None,
                    kind: MediaKind::Text,
                    source: MediaSource::Typed,
                    time_ms: None,
                    lat: None,
                    lon: None,
                    file: None,
                    text: Some("note"),
                },
                1000,
            )
            .unwrap();
        db.set_setting("unit", "metric", 1000).unwrap();
        (track, medium)
    };
    // Turn the database back into schema 6.
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "DROP TABLE transfer_devices;
         DROP TABLE transfer_uploads;
         DROP TABLE transfer_declined;
         DROP TABLE transfer_base;
         DROP TABLE transfer_sent;
         DROP TABLE flights;
         DROP TABLE flight_recordings;
         DROP TABLE flight_apart;
         DROP INDEX tracks_owner;
         ALTER TABLE tracks DROP COLUMN owner;
         ALTER TABLE tracks DROP COLUMN sections_json;
         ALTER TABLE tracks DROP COLUMN sections_checked;
         ALTER TABLE routes DROP COLUMN owner;
         ALTER TABLE routes DROP COLUMN server_rev;
         ALTER TABLE tracks DROP COLUMN taken_from;
         ALTER TABLE tracks DROP COLUMN counts;
         ALTER TABLE routes DROP COLUMN taken_from;
         DROP TABLE message_parts;
         DROP TABLE message_files;
         DROP TABLE accounts;
         DROP TABLE sync_files;
         DROP TABLE sync_problems;
         DROP TABLE sync_awaited;
         DROP TABLE gear;
         DROP TABLE pack_modules;
         DROP TABLE pack_lists;
         DROP TABLE contacts;
         DROP TABLE messages;
         DROP TABLE chat_states;
         DROP TABLE body_profiles;
         DROP TABLE photo_labels;
         ALTER TABLE tracks DROP COLUMN extra_load_g;",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 6).unwrap();
    drop(conn);

    let db = Storage::open(&path).unwrap();
    assert_eq!(db.schema_version().unwrap(), 18);
    assert_eq!(Storage::CURRENT_SCHEMA_VERSION, 18);
    let loaded = db.load_track(track).unwrap();
    assert_eq!(loaded.name.as_deref(), Some("Ride"));
    assert_eq!(loaded.segments[0].points, [TrackPoint::new(47.0, 11.0)]);
    assert_eq!(db.media(medium).unwrap().text.as_deref(), Some("note"));
    assert_eq!(db.setting("unit").unwrap().as_deref(), Some("metric"));
    assert!(db.list_transfer_devices().unwrap().is_empty());
}

fn device(n: u128) -> DeviceRow {
    DeviceRow {
        id: id(n),
        installation_id: id(n + 100),
        name: format!("Phone {n}"),
        key: [n as u8; 32],
        paired_at: 1_000 + n as i64,
        last_sent_at: None,
        owner: None,
    }
}

fn upload(n: u128, device_id: Uuid) -> UploadRow {
    UploadRow {
        id: id(n),
        device_id,
        device_name: "Phone".into(),
        kind: "tour".into(),
        item_id: id(n + 500),
        size: 9 << 20,
        sha256: [7; 32],
        received: 4 << 20,
        state_json: r#"{"state":"receiving"}"#.into(),
        answer: None,
        created_at: 10,
        updated_at: 20,
        owner: None,
    }
}

#[test]
fn transfer_rows_roundtrip() {
    let mut db = Storage::open_in_memory().unwrap();

    // Devices.
    let (a, b) = (device(1), device(2));
    db.save_transfer_device(&a).unwrap();
    db.save_transfer_device(&b).unwrap();
    assert_eq!(db.transfer_device(a.id).unwrap(), Some(a.clone()));
    assert_eq!(db.transfer_device(id(99)).unwrap(), None);
    assert_eq!(db.list_transfer_devices().unwrap(), [a.clone(), b.clone()]);
    db.set_transfer_device_last_sent(a.id, 5_000).unwrap();
    assert_eq!(
        db.transfer_device(a.id).unwrap().unwrap().last_sent_at,
        Some(5_000)
    );

    // Uploads survive the removal of their device.
    let mut u = upload(10, a.id);
    db.save_transfer_upload(&u).unwrap();
    u.received = 9 << 20;
    u.answer = Some("yes".into());
    db.save_transfer_upload(&u).unwrap();
    db.delete_transfer_device(a.id).unwrap();
    assert_eq!(db.transfer_device(a.id).unwrap(), None);
    assert_eq!(db.transfer_upload(u.id).unwrap(), Some(u.clone()));
    assert_eq!(db.list_transfer_uploads().unwrap(), [u.clone()]);
    db.delete_transfer_upload(u.id).unwrap();
    assert!(db.list_transfer_uploads().unwrap().is_empty());

    // Declined changes.
    assert_eq!(db.transfer_declined(id(7)).unwrap(), None);
    db.save_transfer_declined(id(7), "{\"a\":1}").unwrap();
    db.save_transfer_declined(id(7), "{\"a\":2}").unwrap();
    assert_eq!(
        db.transfer_declined(id(7)).unwrap().as_deref(),
        Some("{\"a\":2}")
    );
    db.delete_transfer_declined(id(7)).unwrap();
    assert_eq!(db.transfer_declined(id(7)).unwrap(), None);

    // The paired Base.
    assert_eq!(db.paired_base().unwrap(), None);
    let base = PairedBaseRow {
        base_id: id(3),
        device_id: id(4),
        key: [9; 32],
        address: "http://192.0.2.1:8080/".into(),
        paired_at: 77,
    };
    db.save_paired_base(&base).unwrap();
    let newer = PairedBaseRow {
        address: "http://192.0.2.2:8080/".into(),
        ..base.clone()
    };
    db.save_paired_base(&newer).unwrap();
    assert_eq!(db.paired_base().unwrap(), Some(newer));
    db.delete_paired_base().unwrap();
    assert_eq!(db.paired_base().unwrap(), None);

    // Sending status.
    let sent = |base: u128, tour: u128, status: &str| SentRow {
        base_id: id(base),
        tour_id: id(tour),
        status: status.into(),
        missing: 2,
        done_json: Some("[]".into()),
        pending_json: None,
        upload_json: Some("{}".into()),
        updated_at: 123,
    };
    db.save_transfer_sent(&sent(1, 1, "news")).unwrap();
    db.save_transfer_sent(&sent(1, 1, "sent")).unwrap();
    db.save_transfer_sent(&sent(1, 2, "news")).unwrap();
    db.save_transfer_sent(&sent(2, 1, "news")).unwrap();
    assert_eq!(
        db.transfer_sent(id(1), id(1)).unwrap(),
        Some(sent(1, 1, "sent"))
    );
    assert_eq!(db.list_transfer_sent(id(1)).unwrap().len(), 2);
    db.delete_transfer_sent_for(id(1)).unwrap();
    assert_eq!(db.transfer_sent(id(1), id(1)).unwrap(), None);
    assert_eq!(db.transfer_sent(id(2), id(1)).unwrap(), None);
    assert_eq!(db.list_transfer_sent(id(1)).unwrap().len(), 1);
}

#[test]
fn secrets_are_redacted() {
    // 171 is 0xab: neither a byte list nor hex may show the key.
    let key = [0xab; 32];
    let device = DeviceRow {
        id: id(1),
        installation_id: id(2),
        name: "Phone".into(),
        key,
        paired_at: 1_000,
        last_sent_at: None,
        owner: None,
    };
    let base = PairedBaseRow {
        base_id: id(3),
        device_id: id(4),
        key,
        address: "http://192.0.2.1:8080/".into(),
        paired_at: 1_000,
    };
    for shown in [format!("{device:?}"), format!("{base:?}")] {
        assert!(!shown.contains("171"), "{shown}");
        assert!(!shown.contains("abab"), "{shown}");
        assert!(shown.contains("[redacted]"), "{shown}");
    }
}

#[test]
fn track_marks_count_points_and_resolve_activity() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = db
        .create_track(None, Activity::Hike, TrackState::Finished, 1)
        .unwrap();
    let first = db
        .begin_segment(track, Activity::Hike, SegmentReason::Start, 1)
        .unwrap();
    let second = db
        .begin_segment(track, Activity::Bike, SegmentReason::ActivityChange, 2)
        .unwrap();
    for lat in [47.0, 47.1, 47.2] {
        db.append_point(first, &TrackPoint::new(lat, 11.0)).unwrap();
    }
    db.append_point(second, &TrackPoint::new(47.3, 11.0))
        .unwrap();
    let (activity, sections) = db.track_marks(track).unwrap();
    assert_eq!(activity, Some(Activity::Hike));
    assert_eq!(
        sections,
        [
            (first, Activity::Hike, SegmentReason::Start, 3),
            (second, Activity::Bike, SegmentReason::ActivityChange, 1),
        ]
    );
    assert!(db.track_marks(id(404)).is_err());
}

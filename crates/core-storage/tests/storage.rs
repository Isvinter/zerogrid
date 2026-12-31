#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use core_storage::{
    MediaKind, MediaSource, NewMedia, Presence, Scope, Storage, StorageError, TrackState,
};
use core_track::{
    Activity, SECTION_RULES_VERSION, Segment, SegmentReason, TourValues, Track, TrackPoint,
    tour_values,
};
use uuid::Uuid;

fn point(i: i64) -> TrackPoint {
    let mut p = TrackPoint::new(47.0 + i as f64 * 1e-4, 11.0);
    p.ele = Some(700.0 + i as f64);
    p.time_ms = Some(1_700_000_000_000 + i * 1000);
    p.h_accuracy_m = Some(4.5);
    p.speed_mps = Some(3.25);
    p
}

fn temp_db(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("core-storage-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("test.sqlite")
}

#[test]
fn new_database_is_migrated_to_the_current_schema() {
    let db = Storage::open_in_memory().unwrap();
    assert_eq!(
        db.schema_version().unwrap(),
        Storage::CURRENT_SCHEMA_VERSION
    );
    assert!(db.list_tracks().unwrap().is_empty());
}

#[test]
fn recorded_points_come_back_in_order_and_unchanged() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = db
        .create_track(
            Some("Morning ride"),
            Activity::Bike,
            TrackState::Recording,
            1000,
        )
        .unwrap();
    let first = db
        .begin_segment(track, Activity::Bike, SegmentReason::Start, 1000)
        .unwrap();
    for i in 0..3 {
        db.append_point(first, &point(i)).unwrap();
    }
    let second = db
        .begin_segment(track, Activity::Bike, SegmentReason::Start, 5000)
        .unwrap();
    db.append_points(second, &[point(10), point(11)]).unwrap();

    let loaded = db.load_track(track).unwrap();
    assert_eq!(loaded.name.as_deref(), Some("Morning ride"));
    assert_eq!(loaded.activity, Some(Activity::Bike));
    assert_eq!(loaded.segments.len(), 2);
    assert_eq!(loaded.segments[0].points, [point(0), point(1), point(2)]);
    assert_eq!(loaded.segments[1].points, [point(10), point(11)]);
}

#[test]
fn track_record_reflects_state_changes_and_timestamps() {
    let mut db = Storage::open_in_memory().unwrap();
    let id = db
        .create_track(None, Activity::Hike, TrackState::Recording, 1000)
        .unwrap();
    let rec = db.track(id).unwrap();
    assert_eq!(
        (
            rec.state,
            rec.created_at_ms,
            rec.updated_at_ms,
            rec.ended_at_ms
        ),
        (TrackState::Recording, 1000, 1000, None)
    );

    db.set_track_state(id, TrackState::Paused, 2000).unwrap();
    assert_eq!(db.track(id).unwrap().state, TrackState::Paused);

    db.set_track_state(id, TrackState::Finished, 3000).unwrap();
    let rec = db.track(id).unwrap();
    assert_eq!(
        (rec.state, rec.updated_at_ms, rec.ended_at_ms),
        (TrackState::Finished, 3000, Some(3000))
    );
    assert!(rec.rev > 0);
}

#[test]
fn unfinished_recording_is_found_after_reopening_the_database() {
    let path = temp_db("reopen");
    let id = {
        let mut db = Storage::open(&path).unwrap();
        assert!(db.open_recording().unwrap().is_none());
        let id = db
            .create_track(None, Activity::Mtb, TrackState::Recording, 1000)
            .unwrap();
        let seg = db
            .begin_segment(id, Activity::Bike, SegmentReason::Start, 1000)
            .unwrap();
        db.append_point(seg, &point(0)).unwrap();
        db.append_point(seg, &point(1)).unwrap();
        id
        // dropped without finishing: the app went away mid-recording
    };
    let mut db = Storage::open(&path).unwrap();
    let open = db.open_recording().unwrap().unwrap();
    assert_eq!(
        (open.id, open.state, open.activity),
        (id, TrackState::Recording, Activity::Mtb)
    );
    assert_eq!(db.load_track(id).unwrap().segments[0].points.len(), 2);

    db.set_track_state(id, TrackState::Finished, 9000).unwrap();
    assert!(db.open_recording().unwrap().is_none());
}

#[test]
fn stats_and_name_are_stored_with_the_track() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = Track {
        name: Some("Imported".into()),
        activity: None,
        segments: vec![Segment {
            points: (0..50).map(point).collect(),
            ..Default::default()
        }],
    };
    let values = tour_values(&track);
    let id = db
        .import_track(&track, Activity::Hike, &values, 7000)
        .unwrap();

    let rec = db.track(id).unwrap();
    assert_eq!(rec.state, TrackState::Finished);
    assert_eq!(rec.stats.as_ref(), Some(&values.stats));
    assert_eq!(rec.started_at_ms, Some(1_700_000_000_000));
    assert_eq!(rec.ended_at_ms, Some(1_700_000_049_000));
    assert_eq!(db.load_track(id).unwrap().segments, track.segments);

    db.rename_track(id, "Renamed", 8000).unwrap();
    let rec = db.track(id).unwrap();
    assert_eq!(
        (rec.name.as_deref(), rec.updated_at_ms),
        (Some("Renamed"), 8000)
    );
}

#[test]
fn tracks_are_listed_newest_first() {
    let mut db = Storage::open_in_memory().unwrap();
    let old = db
        .create_track(Some("old"), Activity::Bike, TrackState::Finished, 1000)
        .unwrap();
    let new = db
        .create_track(Some("new"), Activity::Bike, TrackState::Finished, 2000)
        .unwrap();
    let ids: Vec<Uuid> = db.list_tracks().unwrap().iter().map(|t| t.id).collect();
    assert_eq!(ids, [new, old]);
}

#[test]
fn deleted_track_disappears_but_is_kept_as_tombstone() {
    let mut db = Storage::open_in_memory().unwrap();
    let id = db
        .create_track(None, Activity::Bike, TrackState::Finished, 1000)
        .unwrap();
    db.delete_track(id, 2000).unwrap();
    assert!(db.list_tracks().unwrap().is_empty());
    assert!(matches!(db.track(id), Err(StorageError::NotFound(missing)) if missing == id));
    assert!(matches!(db.load_track(id), Err(StorageError::NotFound(_))));
    assert_eq!(db.deleted_tracks().unwrap(), [(id, 2000)]);
}

#[test]
fn operations_on_unknown_ids_report_not_found() {
    let mut db = Storage::open_in_memory().unwrap();
    let unknown = Uuid::now_v7();
    assert!(matches!(
        db.set_track_state(unknown, TrackState::Paused, 1),
        Err(StorageError::NotFound(_))
    ));
    assert!(matches!(
        db.delete_track(unknown, 1),
        Err(StorageError::NotFound(_))
    ));
    assert!(matches!(
        db.begin_segment(unknown, Activity::Bike, SegmentReason::Start, 1),
        Err(StorageError::NotFound(_))
    ));
    assert!(matches!(
        db.append_point(unknown, &point(0)),
        Err(StorageError::NotFound(_))
    ));
}

#[test]
fn settings_can_be_stored_overwritten_and_survive_reopening() {
    let path = temp_db("settings");
    {
        let mut db = Storage::open(&path).unwrap();
        assert_eq!(db.setting("ui.language").unwrap(), None);
        db.set_setting("ui.language", "en", 1).unwrap();
        db.set_setting("ui.language", "de", 2).unwrap();
    }
    let db = Storage::open(&path).unwrap();
    assert_eq!(db.setting("ui.language").unwrap().as_deref(), Some("de"));
}

#[test]
fn a_setting_can_be_removed() {
    let mut db = Storage::open_in_memory().unwrap();
    db.set_setting("a", "1", 1).unwrap();
    db.set_setting("b", "2", 1).unwrap();
    db.delete_setting("a").unwrap();
    // Removing what is not there is no error.
    db.delete_setting("a").unwrap();
    assert_eq!(db.setting("a").unwrap(), None);
    assert_eq!(db.setting("b").unwrap().as_deref(), Some("2"));
}

#[test]
fn database_from_a_newer_app_version_is_refused() {
    let path = temp_db("newer");
    drop(Storage::open(&path).unwrap());
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", Storage::CURRENT_SCHEMA_VERSION + 1)
        .unwrap();
    drop(conn);
    assert!(matches!(
        Storage::open(&path),
        Err(StorageError::SchemaTooNew { found, supported })
            if found == Storage::CURRENT_SCHEMA_VERSION + 1 && supported == Storage::CURRENT_SCHEMA_VERSION
    ));
}

#[test]
fn routes_are_saved_listed_renamed_and_deleted() {
    let mut storage = Storage::open(&temp_db("routes")).unwrap();
    assert!(storage.list_routes().unwrap().is_empty());

    let first = storage
        .save_route(
            "Neureuth",
            "hike",
            3630.0,
            Some(520.0),
            "{\"plan\":1}",
            1_000,
        )
        .unwrap();
    let second = storage
        .save_route(
            "Achensee-Runde",
            "mtb",
            42_000.0,
            None,
            "{\"plan\":2}",
            2_000,
        )
        .unwrap();

    let routes = storage.list_routes().unwrap();
    assert_eq!(
        routes.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["Achensee-Runde", "Neureuth"]
    );
    assert_eq!(routes[1].id, first);
    assert_eq!(
        (
            routes[1].profile.as_str(),
            routes[1].distance_m,
            routes[1].ascent_m
        ),
        ("hike", 3630.0, Some(520.0))
    );
    assert_eq!(routes[0].ascent_m, None);
    assert_eq!(routes[0].created_at_ms, 2_000);
    assert_eq!(storage.route_plan(first).unwrap(), "{\"plan\":1}");

    storage
        .rename_route(first, "Neureuth über Sommerweg", 3_000)
        .unwrap();
    assert_eq!(
        storage.list_routes().unwrap()[1].name,
        "Neureuth über Sommerweg"
    );
    assert_eq!(storage.list_routes().unwrap()[1].updated_at_ms, 3_000);

    storage.delete_route(second, 4_000).unwrap();
    assert_eq!(storage.list_routes().unwrap().len(), 1);
    assert!(matches!(
        storage.route_plan(second),
        Err(StorageError::NotFound(_))
    ));
    assert!(matches!(
        storage.delete_route(second, 5_000),
        Err(StorageError::NotFound(_))
    ));
    assert!(matches!(
        storage.rename_route(Uuid::now_v7(), "x", 5_000),
        Err(StorageError::NotFound(_))
    ));
}

#[test]
fn routes_survive_reopening_and_old_databases_gain_the_table() {
    let path = temp_db("routes-reopen");
    let id = {
        let mut storage = Storage::open(&path).unwrap();
        storage
            .save_route("Tour", "manual", 1.0, None, "{}", 1)
            .unwrap()
    };
    let storage = Storage::open(&path).unwrap();
    assert_eq!(storage.list_routes().unwrap()[0].id, id);
    assert_eq!(
        storage.schema_version().unwrap(),
        Storage::CURRENT_SCHEMA_VERSION
    );
}

#[test]
fn replace_route_bumps_rev() {
    let mut storage = Storage::open(&temp_db("routes-replace")).unwrap();
    let id = storage
        .save_route("Tour", "hike", 1000.0, Some(10.0), "{\"v\":1}", 1_000)
        .unwrap();
    assert_eq!(storage.list_routes().unwrap()[0].rev, 1);

    storage
        .replace_route(id, "Tour 2", "hike+mtb", 2000.0, None, "{\"v\":2}", 2_000)
        .unwrap();

    let routes = storage.list_routes().unwrap();
    assert_eq!(routes.len(), 1);
    let route = &routes[0];
    assert_eq!(
        (
            route.id,
            route.name.as_str(),
            route.profile.as_str(),
            route.distance_m,
            route.ascent_m
        ),
        (id, "Tour 2", "hike+mtb", 2000.0, None)
    );
    assert_eq!(
        (route.created_at_ms, route.updated_at_ms, route.rev),
        (1_000, 2_000, 2)
    );
    assert_eq!(storage.route_plan(id).unwrap(), "{\"v\":2}");
}

#[test]
fn replace_deleted_route_is_not_found() {
    let mut storage = Storage::open(&temp_db("routes-replace-deleted")).unwrap();
    let id = storage
        .save_route("Tour", "hike", 1.0, None, "{}", 1)
        .unwrap();
    storage.delete_route(id, 2).unwrap();
    assert!(matches!(
        storage.replace_route(id, "x", "hike", 1.0, None, "{}", 3),
        Err(StorageError::NotFound(_))
    ));
    assert!(matches!(
        storage.replace_route(Uuid::now_v7(), "x", "hike", 1.0, None, "{}", 3),
        Err(StorageError::NotFound(_))
    ));
}

#[test]
fn migration_4_keeps_old_segments() {
    let path = temp_db("migration-4");
    let id = {
        let mut db = Storage::open(&path).unwrap();
        let id = db
            .create_track(Some("Old"), Activity::Hike, TrackState::Recording, 1000)
            .unwrap();
        let seg = db
            .begin_segment(id, Activity::Hike, SegmentReason::Start, 1000)
            .unwrap();
        db.append_point(seg, &point(0)).unwrap();
        id
    };
    // Turn the database back into schema 3.
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "DROP TABLE track_media;
         ALTER TABLE track_segments DROP COLUMN activity;
         ALTER TABLE track_segments DROP COLUMN reason;
         DROP TABLE transfer_devices;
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
         DROP TABLE message_parts;
         DROP TABLE message_files;
         ALTER TABLE tracks DROP COLUMN taken_from;
         ALTER TABLE tracks DROP COLUMN counts;
         ALTER TABLE routes DROP COLUMN taken_from;
         DROP TABLE body_profiles;
         DROP TABLE photo_labels;
         ALTER TABLE tracks DROP COLUMN extra_load_g;",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 3).unwrap();
    drop(conn);

    let db = Storage::open(&path).unwrap();
    assert_eq!(
        db.schema_version().unwrap(),
        Storage::CURRENT_SCHEMA_VERSION
    );
    let loaded = db.load_track(id).unwrap();
    assert_eq!(loaded.segments.len(), 1);
    assert_eq!(loaded.segments[0].points, [point(0)]);
    assert_eq!(loaded.segments[0].activity, None);
    assert_eq!(loaded.segments[0].reason, SegmentReason::Start);
}

#[test]
fn segments_keep_activity_and_reason() {
    let mut db = Storage::open_in_memory().unwrap();
    let id = db
        .create_track(None, Activity::Bike, TrackState::Recording, 1000)
        .unwrap();
    let a = db
        .begin_segment(id, Activity::Bike, SegmentReason::Start, 1000)
        .unwrap();
    db.append_point(a, &point(0)).unwrap();
    let b = db
        .begin_segment(id, Activity::Hike, SegmentReason::Rest, 2000)
        .unwrap();
    db.append_point(b, &point(1)).unwrap();

    let loaded = db.load_track(id).unwrap();
    assert_eq!(loaded.segments[0].activity, Some(Activity::Bike));
    assert_eq!(loaded.segments[0].reason, SegmentReason::Start);
    assert_eq!(loaded.segments[1].activity, Some(Activity::Hike));
    assert_eq!(loaded.segments[1].reason, SegmentReason::Rest);
}

#[test]
fn imported_segments_keep_activity_and_reason() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = Track {
        name: None,
        activity: Some(Activity::Bike),
        segments: vec![Segment {
            points: vec![point(0)],
            activity: Some(Activity::Hike),
            reason: SegmentReason::Gap,
        }],
    };
    let id = db
        .import_track(&track, Activity::Bike, &tour_values(&track), 1)
        .unwrap();
    assert_eq!(db.load_track(id).unwrap().segments, track.segments);
}

#[test]
fn set_segment_activity_changes_one_and_bumps_rev() {
    let mut db = Storage::open_in_memory().unwrap();
    let id = db
        .create_track(None, Activity::Bike, TrackState::Recording, 1000)
        .unwrap();
    for (i, reason) in [SegmentReason::Start, SegmentReason::Rest]
        .into_iter()
        .enumerate()
    {
        let seg = db.begin_segment(id, Activity::Bike, reason, 1000).unwrap();
        db.append_point(seg, &point(i as i64)).unwrap();
    }
    let rev = db.track(id).unwrap().rev;
    db.set_segment_activity(id, 1, Activity::Hike, 5000)
        .unwrap();
    let loaded = db.load_track(id).unwrap();
    assert_eq!(loaded.segments[0].activity, Some(Activity::Bike));
    assert_eq!(loaded.segments[1].activity, Some(Activity::Hike));
    let record = db.track(id).unwrap();
    assert_eq!(record.rev, rev + 1);
    assert_eq!(record.updated_at_ms, 5000);
    assert!(matches!(
        db.set_segment_activity(id, 7, Activity::Hike, 6000),
        Err(StorageError::NotFound(_))
    ));
}

fn two_segment_track() -> Track {
    let seg = |i: i64, reason| Segment {
        points: vec![point(i), point(i + 1)],
        activity: Some(Activity::Hike),
        reason,
    };
    Track {
        name: Some("Tour".into()),
        activity: Some(Activity::Hike),
        segments: vec![seg(0, SegmentReason::Start), seg(10, SegmentReason::Rest)],
    }
}

fn values_of(track: &Track) -> TourValues {
    tour_values(track)
}

#[test]
fn import_track_with_ids_keeps_ids() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = two_segment_track();
    let id = Uuid::now_v7();
    let segs = [Uuid::now_v7(), Uuid::now_v7()];
    db.import_track_with_ids(id, &segs, &track, Activity::Hike, &values_of(&track), 5)
        .unwrap();
    assert_eq!(db.segment_ids(id).unwrap(), segs);
    assert_eq!(db.load_track(id).unwrap().segments, track.segments);

    let err = db
        .import_track_with_ids(
            Uuid::now_v7(),
            &segs[..1],
            &track,
            Activity::Hike,
            &values_of(&track),
            5,
        )
        .unwrap_err();
    assert!(matches!(err, StorageError::Invalid(_)));
}

#[test]
fn track_presence_sees_tombstones() {
    let mut db = Storage::open_in_memory().unwrap();
    let id = db
        .create_track(None, Activity::Bike, TrackState::Finished, 1)
        .unwrap();
    assert_eq!(db.track_presence(id).unwrap(), Presence::Live);
    db.delete_track(id, 2).unwrap();
    assert_eq!(db.track_presence(id).unwrap(), Presence::Deleted);
    assert_eq!(db.track_presence(Uuid::now_v7()).unwrap(), Presence::Absent);
}

#[test]
fn purge_track_removes_everything() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = two_segment_track();
    let segs = [Uuid::now_v7(), Uuid::now_v7()];
    let id = Uuid::now_v7();
    db.import_track_with_ids(id, &segs, &track, Activity::Hike, &values_of(&track), 5)
        .unwrap();
    let media = Uuid::now_v7();
    db.add_media_with_id(
        media,
        &NewMedia {
            track_id: id,
            segment_id: Some(segs[0]),
            kind: MediaKind::Text,
            source: MediaSource::Typed,
            time_ms: None,
            lat: None,
            lon: None,
            file: None,
            text: Some("x"),
        },
        false,
        5,
        5,
    )
    .unwrap();
    db.delete_track(id, 6).unwrap();
    db.purge_track(id).unwrap();
    assert_eq!(db.track_presence(id).unwrap(), Presence::Absent);
    assert!(!db.media_known(media).unwrap());
    assert!(db.segment_ids(id).unwrap().is_empty());
    // The id can be used again.
    db.import_track_with_ids(id, &segs, &track, Activity::Hike, &values_of(&track), 7)
        .unwrap();
    assert_eq!(db.load_track(id).unwrap().segments, track.segments);
}

#[test]
fn replace_segments_swaps_points_and_ids() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = two_segment_track();
    let id = Uuid::now_v7();
    let old = [Uuid::now_v7(), Uuid::now_v7()];
    db.import_track_with_ids(id, &old, &track, Activity::Hike, &values_of(&track), 5)
        .unwrap();
    let rev = db.track(id).unwrap().rev;

    let new = Track {
        name: None,
        activity: Some(Activity::Hike),
        segments: vec![
            Segment {
                points: vec![point(20)],
                activity: Some(Activity::Bike),
                reason: SegmentReason::Gap,
            },
            track.segments[0].clone(),
        ],
    };
    let ids = [Uuid::now_v7(), old[0]];
    db.replace_segments(id, &ids, &new, &values_of(&new), 9)
        .unwrap();
    assert_eq!(db.segment_ids(id).unwrap(), ids);
    assert_eq!(db.load_track(id).unwrap().segments, new.segments);
    let rec = db.track(id).unwrap();
    assert_eq!(rec.rev, rev + 1);
    assert_eq!(rec.updated_at_ms, 9);

    let err = db
        .replace_segments(id, &ids[..1], &new, &values_of(&new), 10)
        .unwrap_err();
    assert!(matches!(err, StorageError::Invalid(_)));
    assert!(matches!(
        db.replace_segments(Uuid::now_v7(), &ids, &new, &values_of(&new), 10),
        Err(StorageError::NotFound(_))
    ));
}

#[test]
fn migration_13_adds_the_columns_and_keeps_tours() {
    let path = temp_db("migration-13");
    let track = two_segment_track();
    let (id, stats) = {
        let mut db = Storage::open(&path).unwrap();
        let values = values_of(&track);
        let id = db.import_track(&track, Activity::Hike, &values, 5).unwrap();
        (id, values.stats)
    };
    // Turn the database back into schema 12.
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE tracks DROP COLUMN sections_json;
         ALTER TABLE tracks DROP COLUMN sections_checked;
         DROP TABLE gear;
         DROP TABLE pack_modules;
         DROP TABLE pack_lists;
         DROP TABLE contacts;
         DROP TABLE messages;
         DROP TABLE chat_states;
         DROP TABLE message_parts;
         DROP TABLE message_files;
         ALTER TABLE tracks DROP COLUMN taken_from;
         ALTER TABLE tracks DROP COLUMN counts;
         ALTER TABLE routes DROP COLUMN taken_from;
         DROP TABLE body_profiles;
         DROP TABLE photo_labels;
         ALTER TABLE tracks DROP COLUMN extra_load_g;
         ALTER TABLE accounts DROP COLUMN profile_key;
         ALTER TABLE accounts DROP COLUMN profile_key_fresh;",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 12).unwrap();
    drop(conn);

    let db = Storage::open(&path).unwrap();
    assert_eq!(db.schema_version().unwrap(), 18);
    let rec = db.track(id).unwrap();
    assert_eq!(rec.stats, Some(stats));
    assert_eq!(rec.sections, None);
    assert_eq!(db.load_track(id).unwrap().segments, track.segments);
    assert_eq!(db.tours_to_check(1, SECTION_RULES_VERSION).unwrap(), [id]);
}

#[test]
fn finished_tours_are_named_whatever_is_wrong_with_them() {
    let path = temp_db("finished-tours");
    let mut db = Storage::open(&path).unwrap();
    let mut add = |activity, state| db.create_track(None, activity, state, 1).unwrap();
    let fine = add(Activity::Hike, TrackState::Finished);
    let damaged = add(Activity::Hike, TrackState::Finished);
    let gone = add(Activity::Hike, TrackState::Finished);
    add(Activity::Flight, TrackState::Finished);
    add(Activity::Hike, TrackState::Recording);
    db.delete_track(gone, 2).unwrap();
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute(
            "UPDATE tracks SET stats_json = '{' WHERE id = ?1",
            [damaged],
        )
        .unwrap();
    assert!(db.list_tracks().is_err());

    let mut ids = db.finished_tours().unwrap();
    ids.sort();
    assert_eq!(ids, [fine, damaged]);
    db.set_scope(Scope::Nobody);
    assert!(db.finished_tours().unwrap().is_empty());
}

#[test]
fn import_stores_sections_with_the_stats() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = two_segment_track();
    let values = values_of(&track);
    assert_eq!(values.sections.sections.len(), 2);
    let id = db.import_track(&track, Activity::Hike, &values, 5).unwrap();
    let rec = db.track(id).unwrap();
    assert_eq!(rec.stats.as_ref(), Some(&values.stats));
    assert_eq!(rec.sections.as_ref(), Some(&values.sections));
    let listed = db.list_tracks().unwrap();
    assert_eq!(listed[0].sections.as_ref(), Some(&values.sections));
    let readable = db.readable_tracks().unwrap();
    assert_eq!(readable[0].sections.as_ref(), Some(&values.sections));
    // Newly stored values are not checked yet.
    assert_eq!(db.tours_to_check(1, SECTION_RULES_VERSION).unwrap(), [id]);
}

#[test]
fn replace_segments_stores_sections_with_the_stats() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = two_segment_track();
    let id = Uuid::now_v7();
    let old = [Uuid::now_v7(), Uuid::now_v7()];
    db.import_track_with_ids(id, &old, &track, Activity::Hike, &values_of(&track), 5)
        .unwrap();
    db.set_sections_checked(id, 1).unwrap();
    assert!(
        db.tours_to_check(1, SECTION_RULES_VERSION)
            .unwrap()
            .is_empty()
    );

    let new = Track {
        segments: vec![track.segments[0].clone()],
        ..track.clone()
    };
    let values = values_of(&new);
    db.replace_segments(id, &old[..1], &new, &values, 9)
        .unwrap();
    let rec = db.track(id).unwrap();
    assert_eq!(rec.stats.as_ref(), Some(&values.stats));
    assert_eq!(rec.sections.as_ref(), Some(&values.sections));
    assert_eq!(db.tours_to_check(1, SECTION_RULES_VERSION).unwrap(), [id]);
}

#[test]
fn set_track_activity_stores_sections_with_the_stats() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = two_segment_track();
    let id = db
        .import_track(&track, Activity::Hike, &values_of(&track), 5)
        .unwrap();
    db.set_sections_checked(id, 1).unwrap();

    let bike = Track {
        activity: Some(Activity::Bike),
        ..track.clone()
    };
    let values = values_of(&bike);
    db.set_track_activity(id, Activity::Bike, &values, 9)
        .unwrap();
    let rec = db.track(id).unwrap();
    assert_eq!(rec.activity, Activity::Bike);
    assert_eq!(rec.stats.as_ref(), Some(&values.stats));
    assert_eq!(rec.sections.as_ref(), Some(&values.sections));
    assert_eq!(db.tours_to_check(1, SECTION_RULES_VERSION).unwrap(), [id]);
}

#[test]
fn damaged_sections_read_as_none() {
    let path = temp_db("damaged-sections");
    let track = two_segment_track();
    let values = values_of(&track);
    let id = {
        let mut db = Storage::open(&path).unwrap();
        db.import_track(&track, Activity::Hike, &values, 5).unwrap()
    };
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute("UPDATE tracks SET sections_json = 'x'", [])
        .unwrap();
    drop(conn);

    let mut db = Storage::open(&path).unwrap();
    for listed in [db.list_tracks().unwrap(), db.readable_tracks().unwrap()] {
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, id);
        assert_eq!(listed[0].sections, None);
        assert_eq!(listed[0].stats.as_ref(), Some(&values.stats));
    }
    assert_eq!(db.track(id).unwrap().sections, None);
    // Their rules version cannot be read; once checked, they are not taken again.
    assert_eq!(db.tours_to_check(1, SECTION_RULES_VERSION).unwrap(), [id]);
    db.set_sections_checked(id, 1).unwrap();
    assert!(
        db.tours_to_check(1, SECTION_RULES_VERSION)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn set_tour_values_is_a_change_and_marks_checked() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = two_segment_track();
    let id = db
        .import_track(&track, Activity::Hike, &values_of(&track), 5)
        .unwrap();
    let rev = db.track(id).unwrap().rev;

    let mut values = values_of(&track);
    values.sections.sections[0].dem_ascent_m = Some(12.0);
    values.stats.ascent_m = 99.0;
    db.set_tour_values(id, &values, 7, 20).unwrap();
    let rec = db.track(id).unwrap();
    assert_eq!(rec.rev, rev + 1);
    assert_eq!(rec.updated_at_ms, 20);
    assert_eq!(rec.stats.as_ref(), Some(&values.stats));
    assert_eq!(rec.sections.as_ref(), Some(&values.sections));
    assert!(
        db.tours_to_check(7, SECTION_RULES_VERSION)
            .unwrap()
            .is_empty()
    );
    assert_eq!(db.tours_to_check(8, SECTION_RULES_VERSION).unwrap(), [id]);
    assert!(matches!(
        db.set_tour_values(Uuid::now_v7(), &values, 7, 20),
        Err(StorageError::NotFound(_))
    ));
}

#[test]
fn set_sections_checked_is_no_change() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = two_segment_track();
    let id = db
        .import_track(&track, Activity::Hike, &values_of(&track), 5)
        .unwrap();
    let before = db.track(id).unwrap();
    db.set_sections_checked(id, 3).unwrap();
    let after = db.track(id).unwrap();
    assert_eq!(
        (after.rev, after.updated_at_ms),
        (before.rev, before.updated_at_ms)
    );
    assert!(
        db.tours_to_check(3, SECTION_RULES_VERSION)
            .unwrap()
            .is_empty()
    );
    assert_eq!(db.tours_to_check(4, SECTION_RULES_VERSION).unwrap(), [id]);
    assert!(matches!(
        db.set_sections_checked(Uuid::now_v7(), 3),
        Err(StorageError::NotFound(_))
    ));
}

#[test]
fn tours_to_check_leaves_out_flights_and_other_owners() {
    let mut db = Storage::open_in_memory().unwrap();
    let alex = Scope::Owner(Uuid::from_u128(0xa1));
    let kim = Scope::Owner(Uuid::from_u128(0xb2));
    let track = two_segment_track();
    let mine = db.with_scope(alex, |db| {
        let tour = db
            .import_track(&track, Activity::Hike, &values_of(&track), 5)
            .unwrap();
        db.import_track(&track, Activity::Flight, &values_of(&track), 5)
            .unwrap();
        // Neither deleted nor unfinished ones.
        let gone = db
            .import_track(&track, Activity::Hike, &values_of(&track), 5)
            .unwrap();
        db.delete_track(gone, 6).unwrap();
        db.create_track(None, Activity::Hike, TrackState::Recording, 7)
            .unwrap();
        tour
    });
    let theirs = db.with_scope(kim, |db| {
        db.import_track(&track, Activity::Hike, &values_of(&track), 5)
            .unwrap()
    });
    db.with_scope(alex, |db| {
        assert_eq!(db.tours_to_check(1, SECTION_RULES_VERSION).unwrap(), [mine]);
        assert!(matches!(
            db.set_sections_checked(theirs, 1),
            Err(StorageError::NotFound(_))
        ));
        db.set_sections_checked(mine, 1).unwrap();
        assert!(
            db.tours_to_check(1, SECTION_RULES_VERSION)
                .unwrap()
                .is_empty()
        );
    });
    db.with_scope(kim, |db| {
        assert_eq!(
            db.tours_to_check(1, SECTION_RULES_VERSION).unwrap(),
            [theirs]
        );
    });
}

//! Owners of stored entries: what each scope sees, changes and creates.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, HashSet};
use std::fmt::Debug;

use core_storage::{
    AccountRow, DeviceRow, FlightFields, FlightRow, GearFields, MediaKind, MediaSource, NewMedia,
    OwnedCounts, PhotoLabel, RecordingRow, Scope, Storage, StorageError, SyncFile, SyncKind,
    SyncMedia, SyncRoute, SyncTrack, SyncedRoute, TrackState, UploadRow,
};
use core_track::{Activity, Segment, SegmentReason, TourValues, Track, TrackPoint};
use uuid::Uuid;

fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

fn point(i: i64) -> TrackPoint {
    let mut p = TrackPoint::new(47.0 + i as f64 * 1e-4, 11.0);
    p.time_ms = Some(1_000 + i * 1000);
    p
}

fn photo(track: Uuid, segment: Option<Uuid>) -> NewMedia<'static> {
    NewMedia {
        track_id: track,
        segment_id: segment,
        kind: MediaKind::Photo,
        source: MediaSource::Camera,
        time_ms: Some(1_500),
        lat: Some(47.0),
        lon: Some(11.0),
        file: Some("media/a.jpg"),
        text: None,
    }
}

fn flight_row(track: Uuid, edited_at: i64) -> FlightRow {
    FlightRow {
        track_id: track,
        by_hand: false,
        confirmed: false,
        hand: None,
        fields: FlightFields::default(),
        active: None,
        data_json: None,
        edited_at,
    }
}

fn recording(id: Uuid, flight: Option<Uuid>) -> RecordingRow {
    RecordingRow {
        id,
        sha256: [3; 32],
        flight,
        waiting: false,
        asked: None,
        deleted: false,
        file_name: "a.igc".into(),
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

fn device(id: Uuid) -> DeviceRow {
    DeviceRow {
        id,
        installation_id: Uuid::now_v7(),
        name: "Phone".into(),
        key: [7; 32],
        paired_at: 1_000,
        last_sent_at: None,
        owner: None,
    }
}

fn upload(id: Uuid, device_id: Uuid) -> UploadRow {
    UploadRow {
        id,
        device_id,
        device_name: "Phone".into(),
        kind: "tour".into(),
        item_id: Uuid::now_v7(),
        size: 10,
        sha256: [9; 32],
        received: 4,
        state_json: "{}".into(),
        answer: None,
        created_at: 10,
        updated_at: 20,
        owner: None,
    }
}

fn synced_route() -> SyncedRoute<'static> {
    SyncedRoute {
        name: "Taken",
        profile: "hike",
        distance_m: 2.0,
        ascent_m: None,
        plan_json: "{\"taken\":1}",
        source_rev: 4,
    }
}

fn one_segment() -> (Vec<Uuid>, Track) {
    let track = Track {
        name: Some("Imported".into()),
        activity: Some(Activity::Hike),
        segments: vec![Segment {
            points: vec![point(0), point(1)],
            activity: None,
            reason: SegmentReason::Start,
        }],
    };
    (vec![Uuid::now_v7()], track)
}

/// What one owner stores.
#[derive(Debug, Clone, Copy)]
struct Ids {
    track: Uuid,
    segment: Uuid,
    media: Uuid,
    flight: Uuid,
    route: Uuid,
    recording: Uuid,
    device: Uuid,
    upload: Uuid,
    /// Deleted.
    gone: Uuid,
    /// Still being recorded.
    running: Uuid,
}

impl Ids {
    /// Ids nobody has.
    fn unknown() -> Ids {
        let id = Uuid::now_v7;
        Ids {
            track: id(),
            segment: id(),
            media: id(),
            flight: id(),
            route: id(),
            recording: id(),
            device: id(),
            upload: id(),
            gone: id(),
            running: id(),
        }
    }
}

fn sync_file(item: Uuid, role: &str) -> SyncFile {
    SyncFile {
        item,
        role: role.into(),
        sha256: [1; 32],
        size: 10,
        held: false,
        at_server: true,
        wanted: 1,
        failed: false,
    }
}

/// Stores one of everything under `scope`.
fn fill(db: &mut Storage, scope: Scope, edited_at: i64) -> Ids {
    db.with_scope(scope, |db| {
        let track = db
            .create_track(Some("Tour"), Activity::Hike, TrackState::Finished, 10)
            .unwrap();
        let segment = db
            .begin_segment(track, Activity::Hike, SegmentReason::Start, 10)
            .unwrap();
        db.append_points(segment, &[point(0), point(1)]).unwrap();
        let media = db.add_media(&photo(track, Some(segment)), 11).unwrap();
        assert!(db.set_photo_label(media, &photo_label()).unwrap());
        let flight = db
            .create_track(None, Activity::Flight, TrackState::Finished, 12)
            .unwrap();
        db.put_flight(&flight_row(flight, edited_at)).unwrap();
        let route = db.save_route("Route", "hike", 1.0, None, "{}", 13).unwrap();
        let recording_id = Uuid::now_v7();
        db.add_recording(&recording(recording_id, Some(flight)))
            .unwrap();
        db.set_apart(recording_id, flight, 1).unwrap();
        let device_id = Uuid::now_v7();
        db.save_transfer_device(&device(device_id)).unwrap();
        let upload_id = Uuid::now_v7();
        db.save_transfer_upload(&upload(upload_id, device_id))
            .unwrap();
        let gone = db
            .create_track(None, Activity::Bike, TrackState::Finished, 14)
            .unwrap();
        db.delete_track(gone, 15).unwrap();
        let running = db
            .create_track(None, Activity::Bike, TrackState::Recording, 16)
            .unwrap();
        // Only an account's entries are synchronised.
        if let Scope::Owner(_) = scope {
            db.put_sync_file(&sync_file(track, "points")).unwrap();
            db.put_sync_file(&sync_file(media, "photo")).unwrap();
            db.set_sync_problem(media, 1, "clock_ahead").unwrap();
            let failed = SyncFile {
                sha256: [2; 32],
                failed: true,
                ..sync_file(track, "failed")
            };
            db.put_sync_file(&failed).unwrap();
        }
        Ids {
            track,
            segment,
            media,
            flight,
            route,
            recording: recording_id,
            device: device_id,
            upload: upload_id,
            gone,
            running,
        }
    })
}

fn photo_label() -> PhotoLabel {
    PhotoLabel {
        kind: "landscape".into(),
        people: 0,
        words: vec!["Berg".into()],
        sentence: "Ein Berg.".into(),
        model: "seer:1b".into(),
        version: 1,
        made_at_ms: 20,
    }
}

/// Everyone's entries: (scope, ids).
fn world() -> (Storage, Vec<(Scope, Ids)>) {
    let mut db = Storage::open_in_memory().unwrap();
    let owners = [Scope::Unowned, Scope::Owner(alex()), Scope::Owner(kim())];
    let filled = owners
        .iter()
        .enumerate()
        .map(|(n, scope)| (*scope, fill(&mut db, *scope, 100 + n as i64)))
        .collect();
    (db, filled)
}

/// A result without the id of an error, which differs between ids.
fn out<T: Debug>(result: Result<T, StorageError>) -> String {
    match result {
        Ok(value) => format!("Ok({value:?})"),
        Err(StorageError::NotFound(_)) => "NotFound".into(),
        Err(e) => format!("Err({e})"),
    }
}

fn sorted<T: Ord>(mut v: Vec<T>) -> Vec<T> {
    v.sort();
    v
}

/// Everything `scope` sees of the entries `ids`, as text.
fn snapshot(db: &mut Storage, scope: Scope, ids: &Ids) -> Vec<String> {
    db.with_scope(scope, |db| {
        let states: BTreeMap<_, _> = db.recording_states().unwrap().into_iter().collect();
        let activities: BTreeMap<_, _> = db.track_activities().unwrap().into_iter().collect();
        let sync_states: BTreeMap<_, _> = db.sync_states().unwrap().into_iter().collect();
        vec![
            out(db.list_tracks()),
            out(db.deleted_tracks()),
            out(db.open_recording()),
            out(db.load_track(ids.track)),
            out(db.load_track(ids.flight)),
            out(db.track_marks(ids.track)),
            out(db.list_media(ids.track)),
            out(db.photo_labels(None)),
            out(db.flights()),
            out(db.recordings()),
            out(db.list_routes()),
            out(db.route_plan(ids.route)),
            out(db.route_sync(ids.route)),
            out(db.list_transfer_devices()),
            out(db.list_transfer_uploads()),
            out(db.is_apart(ids.recording, ids.flight)),
            format!("{states:?}"),
            format!("{activities:?}"),
            out(db.sync_changed(100, &HashSet::new())),
            out(db.sync_mark(SyncKind::Track, ids.track)),
            out(db.sync_mark(SyncKind::Media, ids.media)),
            out(db.sync_track(ids.track)),
            out(db.sync_media(ids.media)),
            out(db.sync_mark(SyncKind::Route, ids.route)),
            out(db.sync_route(ids.route)),
            out(db.sync_route_plan(ids.route)),
            out(db.sync_mark(SyncKind::Recording, ids.recording)),
            out(db.sync_mark(SyncKind::Flight, ids.flight)),
            out(db.sync_recording(ids.recording)),
            out(db.sync_flight(ids.flight)),
            out(db.flights_pending()),
            out(db.sync_file(ids.track, "points")),
            out(db.sync_file(ids.media, "photo")),
            out(db.sync_file(ids.track, "failed")),
            out(db.sync_files_by_sha(&[1; 32])),
            out(db.photos_around(ids.track, 0..=i64::MAX).map(|photos| {
                let ids = photos.iter().map(|photo| photo.media);
                ids.collect::<Vec<_>>()
            })),
            out(db.sync_uploads()),
            out(db.sync_downloads()),
            format!("{sync_states:?}"),
            out(db.sync_backlog()),
            out(db.unsynced(None)),
        ]
    })
}

#[test]
fn a_new_storage_is_unowned() {
    let db = Storage::open_in_memory().unwrap();
    assert_eq!(db.scope(), Scope::Unowned);
}

#[test]
fn lists_name_exactly_the_own() {
    let (mut db, filled) = world();
    for (scope, own) in &filled {
        db.set_scope(*scope);
        let ids = |records: Vec<Uuid>| sorted(records);
        let tracks = ids(db.list_tracks().unwrap().iter().map(|t| t.id).collect());
        assert_eq!(tracks, sorted(vec![own.track, own.flight]), "{scope:?}");
        let readable = ids(db.readable_tracks().unwrap().iter().map(|t| t.id).collect());
        assert_eq!(readable, tracks, "{scope:?}");
        let deleted = db.deleted_tracks().unwrap();
        assert_eq!(deleted, [(own.gone, 15)], "{scope:?}");
        assert_eq!(db.open_recording().unwrap().unwrap().id, own.running);
        let activities = ids(db.track_activities().unwrap().into_keys().collect());
        assert_eq!(
            activities,
            sorted(vec![own.track, own.flight, own.running]),
            "{scope:?}"
        );
        let routes: Vec<Uuid> = db.list_routes().unwrap().iter().map(|r| r.id).collect();
        assert_eq!(routes, [own.route], "{scope:?}");
        let flights: Vec<Uuid> = db.flights().unwrap().iter().map(|f| f.track_id).collect();
        assert_eq!(flights, [own.flight], "{scope:?}");
        let readable: Vec<Uuid> = db
            .readable_flights()
            .unwrap()
            .iter()
            .map(|f| f.track_id)
            .collect();
        assert_eq!(readable, [own.flight], "{scope:?}");
        let last = db.last_edited_flight().unwrap().unwrap();
        assert_eq!(last.track_id, own.flight, "{scope:?}");
        assert_eq!(
            db.last_flight_edit().unwrap(),
            Some(last.edited_at),
            "{scope:?}"
        );
        let recordings =
            |rows: Vec<RecordingRow>| -> Vec<Uuid> { rows.iter().map(|r| r.id).collect() };
        assert_eq!(recordings(db.recordings().unwrap()), [own.recording]);
        assert_eq!(
            recordings(db.readable_recordings().unwrap()),
            [own.recording]
        );
        assert_eq!(
            recordings(db.recordings_of(own.flight).unwrap()),
            [own.recording]
        );
        assert_eq!(db.recording_ids_of(own.flight).unwrap(), [own.recording]);
        let states: Vec<Uuid> = db.recording_states().unwrap().into_keys().collect();
        assert_eq!(states, [own.recording], "{scope:?}");
        let devices: Vec<Uuid> = db
            .list_transfer_devices()
            .unwrap()
            .iter()
            .map(|d| d.id)
            .collect();
        assert_eq!(devices, [own.device], "{scope:?}");
        let uploads: Vec<Uuid> = db
            .list_transfer_uploads()
            .unwrap()
            .iter()
            .map(|u| u.id)
            .collect();
        assert_eq!(uploads, [own.upload], "{scope:?}");
        assert_eq!(db.segment_ids(own.track).unwrap(), [own.segment]);
        let media: Vec<Uuid> = db
            .list_media(own.track)
            .unwrap()
            .iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(media, [own.media], "{scope:?}");
        assert!(db.is_apart(own.recording, own.flight).unwrap());
    }
}

/// Uses `target`'s ids; `own` are those of the scope it runs under.
type Case = (&'static str, fn(&mut Storage, &Ids, &Ids) -> String);

const CASES: &[Case] = &[
    ("track", |db, t, _| out(db.track(t.track))),
    ("load_track", |db, t, _| out(db.load_track(t.track))),
    ("track_presence", |db, t, _| out(db.track_presence(t.track))),
    ("track_presence of a deleted one", |db, t, _| {
        out(db.track_presence(t.gone))
    }),
    (
        "stored_activity",
        |db, t, _| out(db.stored_activity(t.gone)),
    ),
    ("track_marks", |db, t, _| out(db.track_marks(t.track))),
    ("segment_ids", |db, t, _| out(db.segment_ids(t.track))),
    ("list_media", |db, t, _| out(db.list_media(t.track))),
    ("media", |db, t, _| out(db.media(t.media))),
    ("photo_labels", |db, t, _| {
        out(db.photo_labels(Some(&[t.track])))
    }),
    ("photos_without_label", |db, t, _| {
        out(db.photos_without_label(Some(&[t.track])))
    }),
    ("label_count", |db, t, _| {
        out(db.label_count(Some(&[t.track])))
    }),
    ("set_photo_label", |db, t, _| {
        let other = PhotoLabel {
            people: 9,
            ..photo_label()
        };
        out(db.set_photo_label(t.media, &other))
    }),
    ("media_known", |db, t, _| out(db.media_known(t.media))),
    ("flight", |db, t, _| out(db.flight(t.flight))),
    ("route_plan", |db, t, _| out(db.route_plan(t.route))),
    ("route_sync", |db, t, _| out(db.route_sync(t.route))),
    ("recording", |db, t, _| out(db.recording(t.recording))),
    ("recordings_of", |db, t, _| out(db.recordings_of(t.flight))),
    ("recording_ids_of", |db, t, _| {
        out(db.recording_ids_of(t.flight))
    }),
    ("is_apart", |db, t, _| {
        out(db.is_apart(t.recording, t.flight))
    }),
    ("rename_track", |db, t, _| {
        out(db.rename_track(t.track, "X", 50))
    }),
    ("set_track_state", |db, t, _| {
        out(db.set_track_state(t.running, TrackState::Finished, 50))
    }),
    ("set_tour_values", |db, t, _| {
        out(db.set_tour_values(t.track, &TourValues::empty(), 1, 50))
    }),
    ("set_sections_checked", |db, t, _| {
        out(db.set_sections_checked(t.track, 1))
    }),
    ("set_track_activity", |db, t, _| {
        out(db.set_track_activity(t.track, Activity::Mtb, &TourValues::empty(), 50))
    }),
    ("replace_segments", |db, t, _| {
        let (ids, track) = one_segment();
        out(db.replace_segments(t.track, &ids, &track, &TourValues::empty(), 50))
    }),
    ("begin_segment", |db, t, _| {
        let begun = db.begin_segment(t.running, Activity::Bike, SegmentReason::Start, 50);
        out(begun.map(|_| ()))
    }),
    ("set_segment_activity", |db, t, _| {
        out(db.set_segment_activity(t.track, 0, Activity::Mtb, 50))
    }),
    ("append_points", |db, t, _| {
        out(db.append_points(t.segment, &[point(5)]))
    }),
    ("add_media", |db, t, _| {
        out(db.add_media(&photo(t.track, None), 50).map(|_| ()))
    }),
    ("set_media_segment", |db, t, _| {
        out(db.set_media_segment(t.media, None, 50))
    }),
    ("move_media", |db, t, own| {
        out(db.move_media(t.track, own.track, 50))
    }),
    ("clear_media_file", |db, t, _| {
        out(db.clear_media_file(t.media, 50))
    }),
    ("set_media_original_name", |db, t, _| {
        out(db.set_media_original_name(t.media, "x.jpg"))
    }),
    ("set_media_text", |db, t, _| {
        out(db.set_media_text(t.media, Some("x"), false, 50))
    }),
    ("delete_media", |db, t, _| out(db.delete_media(t.media, 50))),
    ("put_flight", |db, t, _| {
        out(db.put_flight(&flight_row(t.flight, 999)))
    }),
    ("update_recording", |db, t, _| {
        let mut row = recording(t.recording, None);
        row.note = "changed".into();
        out(db.update_recording(&row, 1))
    }),
    ("set_apart", |db, t, _| {
        out(db.set_apart(t.recording, t.track, 1))
    }),
    (
        "clear_apart",
        |db, t, _| out(db.clear_apart(t.recording, 1)),
    ),
    ("replace_route", |db, t, _| {
        out(db.replace_route(t.route, "X", "bike", 2.0, None, "{\"x\":1}", 50))
    }),
    ("rename_route", |db, t, _| {
        out(db.rename_route(t.route, "X", 50))
    }),
    ("delete_route", |db, t, _| out(db.delete_route(t.route, 50))),
    ("set_transfer_device_last_sent", |db, t, _| {
        out(db.set_transfer_device_last_sent(t.device, 50))
    }),
    ("delete_transfer_device", |db, t, _| {
        out(db.delete_transfer_device(t.device))
    }),
    ("delete_transfer_upload", |db, t, _| {
        out(db.delete_transfer_upload(t.upload))
    }),
    ("sync_mark", |db, t, _| {
        out(db.sync_mark(SyncKind::Track, t.track))
    }),
    ("sync_mark of a medium", |db, t, _| {
        out(db.sync_mark(SyncKind::Media, t.media))
    }),
    ("sync_track", |db, t, _| out(db.sync_track(t.gone))),
    ("sync_mark of a recording", |db, t, _| {
        out(db.sync_mark(SyncKind::Recording, t.recording))
    }),
    ("sync_mark of a flight", |db, t, _| {
        out(db.sync_mark(SyncKind::Flight, t.flight))
    }),
    ("sync_recording", |db, t, _| {
        out(db.sync_recording(t.recording))
    }),
    ("sync_flight", |db, t, _| out(db.sync_flight(t.flight))),
    ("flights_pending", |db, _, _| out(db.flights_pending())),
    ("set_flight_pending", |db, t, _| {
        out(db.set_flight_pending(t.flight, Some("{}")))
    }),
    ("put_server_recording_deleted", |db, t, _| {
        out(db.put_server_recording_deleted(t.recording, 50, 1))
    }),
    ("set_synced of a recording", |db, t, _| {
        out(db.set_synced(SyncKind::Recording, t.recording, 1))
    }),
    ("set_synced of a flight", |db, t, _| {
        out(db.set_synced(SyncKind::Flight, t.flight, 1))
    }),
    ("touch_synced of a recording", |db, t, _| {
        out(db.touch_synced(SyncKind::Recording, t.recording, 50))
    }),
    ("touch_synced of a flight", |db, t, _| {
        out(db.touch_synced(SyncKind::Flight, t.flight, 50))
    }),
    ("set_sync_problem of a recording", |db, t, _| {
        out(db.set_sync_problem(t.recording, 1, "invalid"))
    }),
    ("sync_media", |db, t, _| out(db.sync_media(t.media))),
    ("sync_file", |db, t, _| out(db.sync_file(t.track, "points"))),
    ("set_synced", |db, t, _| {
        out(db.set_synced(SyncKind::Track, t.track, 1))
    }),
    ("set_synced of a medium", |db, t, _| {
        out(db.set_synced(SyncKind::Media, t.media, 1))
    }),
    ("touch_synced", |db, t, _| {
        out(db.touch_synced(SyncKind::Track, t.track, 50))
    }),
    ("touch_synced of a medium", |db, t, _| {
        out(db.touch_synced(SyncKind::Media, t.media, 50))
    }),
    ("replace_synced_points", |db, t, _| {
        out(db.replace_synced_points(t.track, &[vec![point(5)]]))
    }),
    ("set_synced_media_file", |db, t, _| {
        out(db.set_synced_media_file(t.media, Some("media/x.jpg")))
    }),
    ("put_sync_file", |db, t, _| {
        out(db.put_sync_file(&sync_file(t.track, "points")))
    }),
    ("delete_sync_file", |db, t, _| {
        out(db.delete_sync_file(t.media, "photo"))
    }),
    ("want_track_files", |db, t, _| {
        out(db.want_track_files(t.track, 2))
    }),
    ("set_sync_problem", |db, t, _| {
        out(db.set_sync_problem(t.media, 1, "invalid"))
    }),
    // Not of one id: what matters is that no other owner's row changes.
    (
        "clear_failed_files",
        |db, _, _| out(db.clear_failed_files()),
    ),
    ("restamp_future", |db, _, _| {
        // Every entry is more than a day after this time.
        out(db.restamp_future(-100_000_000).map(|_| ()))
    }),
    ("mark_unsent_deletions_synced", |db, _, _| {
        out(db.mark_unsent_deletions_synced())
    }),
    ("delete_track", |db, t, _| out(db.delete_track(t.track, 50))),
    ("purge_track", |db, t, _| out(db.purge_track(t.flight))),
];

#[test]
fn foreign_ids_behave_like_unknown_ones() {
    let viewers = [
        Scope::Unowned,
        Scope::Owner(alex()),
        Scope::Owner(kim()),
        Scope::Nobody,
    ];
    for viewer in viewers {
        let (mut db, filled) = world();
        let before: Vec<Vec<String>> = filled
            .iter()
            .map(|(scope, ids)| snapshot(&mut db, *scope, ids))
            .collect();
        // Under `Nobody` there is nothing of its own.
        let own = filled
            .iter()
            .find(|(scope, _)| *scope == viewer)
            .map_or_else(Ids::unknown, |(_, ids)| *ids);
        for (owner, target) in filled.iter().filter(|(scope, _)| *scope != viewer) {
            for (name, case) in CASES {
                db.set_scope(viewer);
                let foreign = case(&mut db, target, &own);
                let unknown = case(&mut db, &Ids::unknown(), &own);
                assert_eq!(foreign, unknown, "{name} of {owner:?} under {viewer:?}");
                assert_eq!(db.scope(), viewer);
            }
        }
        for ((scope, ids), before) in filled.iter().zip(&before) {
            if *scope != viewer {
                assert_eq!(&snapshot(&mut db, *scope, ids), before, "{scope:?} changed");
            }
        }
    }
}

#[test]
fn nobody_sees_and_creates_nothing() {
    let (mut db, _) = world();
    db.set_scope(Scope::Nobody);
    assert!(db.list_tracks().unwrap().is_empty());
    assert!(db.readable_tracks().unwrap().is_empty());
    assert!(db.deleted_tracks().unwrap().is_empty());
    assert!(db.open_recording().unwrap().is_none());
    assert!(db.track_activities().unwrap().is_empty());
    assert!(db.list_routes().unwrap().is_empty());
    assert!(db.flights().unwrap().is_empty());
    assert!(db.readable_flights().unwrap().is_empty());
    assert!(db.last_edited_flight().unwrap().is_none());
    assert!(db.last_flight_edit().unwrap().is_none());
    assert!(db.recordings().unwrap().is_empty());
    assert!(db.readable_recordings().unwrap().is_empty());
    assert!(db.recording_states().unwrap().is_empty());
    assert!(db.list_transfer_devices().unwrap().is_empty());
    assert!(db.list_transfer_uploads().unwrap().is_empty());

    let no_owner = |result: Result<(), StorageError>| {
        assert!(matches!(result, Err(StorageError::NoOwner)), "{result:?}");
    };
    let created = db.create_track(None, Activity::Hike, TrackState::Finished, 1);
    no_owner(created.map(|_| ()));
    let (segments, track) = one_segment();
    no_owner(
        db.import_track(&track, Activity::Hike, &TourValues::empty(), 1)
            .map(|_| ()),
    );
    no_owner(db.import_track_with_ids(
        Uuid::now_v7(),
        &segments,
        &track,
        Activity::Hike,
        &TourValues::empty(),
        1,
    ));
    no_owner(db.save_route("R", "hike", 1.0, None, "{}", 1).map(|_| ()));
    no_owner(db.put_synced_route(Uuid::now_v7(), &synced_route(), 1));
    no_owner(db.add_recording(&recording(Uuid::now_v7(), None)));
    let device_id = Uuid::now_v7();
    no_owner(db.save_transfer_device(&device(device_id)));
    no_owner(db.save_transfer_upload(&upload(Uuid::now_v7(), device_id)));

    db.set_scope(Scope::Unowned);
    assert_eq!(db.list_tracks().unwrap().len(), 2, "something was created");
    assert_eq!(db.list_routes().unwrap().len(), 1);
    assert_eq!(db.recordings().unwrap().len(), 1);
    assert_eq!(db.list_transfer_devices().unwrap().len(), 1);
    assert_eq!(db.list_transfer_uploads().unwrap().len(), 1);
}

#[test]
fn same_id_of_another_owner_is_refused() {
    let (mut db, filled) = world();
    let (_, a) = filled[1];
    let before = snapshot(&mut db, Scope::Owner(alex()), &a);
    db.set_scope(Scope::Owner(kim()));
    let other = |result: Result<(), StorageError>| {
        assert!(
            matches!(result, Err(StorageError::OtherOwner)),
            "{result:?}"
        );
    };
    let (segments, track) = one_segment();
    other(db.import_track_with_ids(
        a.track,
        &segments,
        &track,
        Activity::Hike,
        &TourValues::empty(),
        50,
    ));
    other(db.import_track_with_ids(
        a.gone,
        &segments,
        &track,
        Activity::Hike,
        &TourValues::empty(),
        50,
    ));
    other(db.put_synced_route(a.route, &synced_route(), 50));
    other(db.add_recording(&recording(a.recording, None)));
    // A medium of `alex`'s track, onto a track of `kim`.
    let (_, kim_ids) = filled[2];
    other(db.add_media_with_id(a.media, &photo(kim_ids.track, None), false, 50, 50));
    other(db.save_transfer_device(&device(a.device)));
    other(db.save_transfer_upload(&upload(a.upload, a.device)));
    assert_eq!(snapshot(&mut db, Scope::Owner(alex()), &a), before);
    assert_eq!(db.scope(), Scope::Owner(kim()));
    assert!(db.list_media(kim_ids.track).unwrap().len() == 1);
}

#[test]
fn with_scope_restores() {
    let mut db = Storage::open_in_memory().unwrap();
    db.set_scope(Scope::Owner(alex()));
    let inside = db.with_scope(Scope::Owner(kim()), |db| db.scope());
    assert_eq!(inside, Scope::Owner(kim()));
    assert_eq!(db.scope(), Scope::Owner(alex()));

    let failed: Result<(), StorageError> = db.with_scope(Scope::Nobody, |db| {
        db.save_route("R", "hike", 1.0, None, "{}", 1)?;
        Ok(())
    });
    assert!(matches!(failed, Err(StorageError::NoOwner)));
    assert_eq!(db.scope(), Scope::Owner(alex()));

    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        db.with_scope(Scope::Unowned, |_| panic!("expected in this test"))
    }));
    assert!(panicked.is_err());
    assert_eq!(db.scope(), Scope::Owner(alex()));
}

#[test]
fn claim_gives_everything_unowned_to_one() {
    let (mut db, filled) = world();
    let (_, unowned) = filled[0];
    let (_, kim_ids) = filled[2];
    let (segments, track) = one_segment();
    let imported = Uuid::now_v7();
    db.import_track_with_ids(
        imported,
        &segments,
        &track,
        Activity::Hike,
        &TourValues::empty(),
        5,
    )
    .unwrap();
    let kim_before = snapshot(&mut db, Scope::Owner(kim()), &kim_ids);
    assert_eq!(
        db.unowned_counts().unwrap(),
        OwnedCounts {
            tours: 2,
            routes: 1,
            flights: 1,
            ..OwnedCounts::default()
        }
    );

    db.claim_unowned(alex()).unwrap();
    assert_eq!(
        db.unowned_counts().unwrap(),
        OwnedCounts {
            tours: 0,
            routes: 0,
            flights: 0,
            ..OwnedCounts::default()
        }
    );
    assert_eq!(db.scope(), Scope::Unowned);
    assert!(db.list_tracks().unwrap().is_empty());
    assert!(db.deleted_tracks().unwrap().is_empty());
    assert!(db.open_recording().unwrap().is_none());
    assert!(db.recordings().unwrap().is_empty());
    assert!(db.list_transfer_devices().unwrap().is_empty());
    assert!(db.list_transfer_uploads().unwrap().is_empty());

    db.set_scope(Scope::Owner(alex()));
    let (_, a) = filled[1];
    let tracks = sorted(db.list_tracks().unwrap().iter().map(|t| t.id).collect());
    assert_eq!(
        tracks,
        sorted(vec![
            a.track,
            a.flight,
            unowned.track,
            unowned.flight,
            imported
        ])
    );
    let deleted = sorted(db.deleted_tracks().unwrap().iter().map(|d| d.0).collect());
    assert_eq!(deleted, sorted(vec![a.gone, unowned.gone]));
    let routes = sorted(db.list_routes().unwrap().iter().map(|r| r.id).collect());
    assert_eq!(routes, sorted(vec![a.route, unowned.route]));
    let recordings = sorted(db.recordings().unwrap().iter().map(|r| r.id).collect());
    assert_eq!(recordings, sorted(vec![a.recording, unowned.recording]));
    let devices = sorted(
        db.list_transfer_devices()
            .unwrap()
            .iter()
            .map(|d| d.id)
            .collect(),
    );
    assert_eq!(devices, sorted(vec![a.device, unowned.device]));
    let uploads = sorted(
        db.list_transfer_uploads()
            .unwrap()
            .iter()
            .map(|u| u.id)
            .collect(),
    );
    assert_eq!(uploads, sorted(vec![a.upload, unowned.upload]));
    assert_eq!(db.list_media(unowned.track).unwrap().len(), 1);
    assert!(db.is_apart(unowned.recording, unowned.flight).unwrap());

    assert_eq!(snapshot(&mut db, Scope::Owner(kim()), &kim_ids), kim_before);
}

fn account(user: Uuid) -> AccountRow {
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
        sync_level: 1,
    }
}

/// Every create there is under the scope of `db`; all of them must fail with
/// `NoOwner`.
fn nothing_is_created(db: &mut Storage) {
    let no_owner = |result: Result<(), StorageError>| {
        assert!(matches!(result, Err(StorageError::NoOwner)), "{result:?}");
    };
    let created = db.create_track(None, Activity::Hike, TrackState::Finished, 1);
    no_owner(created.map(|_| ()));
    let (segments, track) = one_segment();
    no_owner(
        db.import_track(&track, Activity::Hike, &TourValues::empty(), 1)
            .map(|_| ()),
    );
    no_owner(db.import_track_with_ids(
        Uuid::now_v7(),
        &segments,
        &track,
        Activity::Hike,
        &TourValues::empty(),
        1,
    ));
    no_owner(db.save_route("R", "hike", 1.0, None, "{}", 1).map(|_| ()));
    no_owner(db.put_synced_route(Uuid::now_v7(), &synced_route(), 1));
    no_owner(db.add_recording(&recording(Uuid::now_v7(), None)));
    let device_id = Uuid::now_v7();
    no_owner(db.save_transfer_device(&device(device_id)));
    no_owner(db.save_transfer_upload(&upload(Uuid::now_v7(), device_id)));
}

#[test]
fn with_an_account_nothing_is_created_without_owner() {
    // Without accounts, creating without owner works: `world` does it.
    let (mut db, _) = world();
    db.save_account(&account(alex())).unwrap();
    db.claim_unowned(alex()).unwrap();
    let none = OwnedCounts {
        tours: 0,
        routes: 0,
        flights: 0,
        ..OwnedCounts::default()
    };
    assert_eq!(db.unowned_counts().unwrap(), none);

    // Such as an import that read its owner before the first sign-in.
    db.set_scope(Scope::Unowned);
    nothing_is_created(&mut db);
    let inside = db.transaction(|db| {
        nothing_is_created(db);
        Ok::<_, StorageError>(())
    });
    assert!(inside.is_ok());
    assert_eq!(db.unowned_counts().unwrap(), none);
    assert!(
        db.list_tracks().unwrap().is_empty(),
        "something was created"
    );
    assert!(db.deleted_tracks().unwrap().is_empty());
    assert!(db.list_routes().unwrap().is_empty());
    assert!(db.recordings().unwrap().is_empty());
    assert!(db.list_transfer_devices().unwrap().is_empty());
    assert!(db.list_transfer_uploads().unwrap().is_empty());

    // The account itself creates as before.
    db.set_scope(Scope::Owner(alex()));
    let route = db.save_route("R", "hike", 1.0, None, "{}", 2).unwrap();
    assert!(db.list_routes().unwrap().iter().any(|r| r.id == route));
}

#[test]
fn counts_ignore_the_scope() {
    let (mut db, _) = world();
    let expected = OwnedCounts {
        tours: 1,
        routes: 1,
        flights: 1,
        ..OwnedCounts::default()
    };
    for scope in [Scope::Owner(alex()), Scope::Nobody] {
        db.set_scope(scope);
        assert_eq!(db.unowned_counts().unwrap(), expected, "{scope:?}");
    }
}

#[test]
fn device_and_upload_by_id_ignore_the_scope() {
    let (mut db, filled) = world();
    for viewer in [
        Scope::Unowned,
        Scope::Owner(alex()),
        Scope::Owner(kim()),
        Scope::Nobody,
    ] {
        db.set_scope(viewer);
        for (scope, ids) in &filled {
            let owner = match scope {
                Scope::Owner(user) => Some(*user),
                _ => None,
            };
            let device = db.transfer_device(ids.device).unwrap().unwrap();
            assert_eq!(device.owner, owner, "{viewer:?}");
            let upload = db.transfer_upload(ids.upload).unwrap().unwrap();
            assert_eq!(upload.owner, owner, "{viewer:?}");
            assert_eq!(upload.device_id, ids.device);
        }
    }
}

#[test]
fn the_owner_given_in_a_row_is_not_what_is_stored() {
    let mut db = Storage::open_in_memory().unwrap();
    db.set_scope(Scope::Owner(alex()));
    let id = Uuid::now_v7();
    db.save_transfer_device(&DeviceRow {
        owner: Some(kim()),
        ..device(id)
    })
    .unwrap();
    let stored = db.transfer_device(id).unwrap().unwrap();
    assert_eq!(stored.owner, Some(alex()));
}

#[test]
fn put_flight_of_a_missing_track_is_not_found() {
    let mut db = Storage::open_in_memory().unwrap();
    let missing = Uuid::now_v7();
    let result = db.put_flight(&flight_row(missing, 1));
    assert!(
        matches!(result, Err(StorageError::NotFound(id)) if id == missing),
        "{result:?}"
    );
}

#[test]
fn saving_a_device_or_upload_of_another_owner_is_refused() {
    let (mut db, filled) = world();
    let (_, a) = filled[1];
    let before = snapshot(&mut db, Scope::Owner(alex()), &a);
    for viewer in [Scope::Unowned, Scope::Owner(kim())] {
        db.set_scope(viewer);
        let device = db.save_transfer_device(&device(a.device));
        assert!(
            matches!(device, Err(StorageError::OtherOwner)),
            "{device:?}"
        );
        let upload = db.save_transfer_upload_lasting(&upload(a.upload, a.device));
        assert!(
            matches!(upload, Err(StorageError::OtherOwner)),
            "{upload:?}"
        );
    }
    assert_eq!(snapshot(&mut db, Scope::Owner(alex()), &a), before);
    // The owner may replace its own.
    db.set_scope(Scope::Owner(alex()));
    let renamed = DeviceRow {
        name: "Renamed".into(),
        ..device(a.device)
    };
    db.save_transfer_device(&renamed).unwrap();
    let stored = db.transfer_device(a.device).unwrap().unwrap();
    assert_eq!(
        (stored.name.as_str(), stored.owner),
        ("Renamed", Some(alex()))
    );
}

#[test]
fn another_owner_is_a_refusal() {
    assert!(StorageError::OtherOwner.is_refusal());
    assert!(!StorageError::NoOwner.is_refusal());
}

#[test]
fn a_recording_of_a_flight_of_another_owner_is_refused() {
    let (mut db, filled) = world();
    let (_, a) = filled[1];
    db.set_scope(Scope::Owner(kim()));
    let added = db.add_recording(&recording(Uuid::now_v7(), Some(a.flight)));
    assert!(matches!(added, Err(StorageError::OtherOwner)), "{added:?}");
    let (_, k) = filled[2];
    let mut own = db.recording(k.recording).unwrap().unwrap();
    own.flight = Some(a.flight);
    let updated = db.update_recording(&own, 1);
    assert!(
        matches!(updated, Err(StorageError::OtherOwner)),
        "{updated:?}"
    );
    let stored = db.recording(k.recording).unwrap().unwrap();
    assert_eq!(stored.flight, Some(k.flight));
    // An own flight, or none, is taken.
    db.add_recording(&recording(Uuid::now_v7(), Some(k.flight)))
        .unwrap();
    db.add_recording(&recording(Uuid::now_v7(), None)).unwrap();
}

#[test]
fn housekeeping_reads_see_every_owner() {
    let (mut db, filled) = world();
    for viewer in [
        Scope::Unowned,
        Scope::Owner(alex()),
        Scope::Owner(kim()),
        Scope::Nobody,
    ] {
        db.set_scope(viewer);
        let devices: Vec<Uuid> = db
            .transfer_devices_of_all_owners()
            .unwrap()
            .into_iter()
            .map(|device| device.id)
            .collect();
        let uploads = db.transfer_uploads_of_all_owners().unwrap();
        let states = db.recording_states_of_all_owners().unwrap();
        for (scope, ids) in &filled {
            let owner = match scope {
                Scope::Owner(user) => Some(*user),
                _ => None,
            };
            assert!(devices.contains(&ids.device), "{viewer:?}");
            let upload = uploads.iter().find(|row| row.id == ids.upload).unwrap();
            assert_eq!(upload.owner, owner, "{viewer:?}");
            assert_eq!(states.get(&ids.recording), Some(&false), "{viewer:?}");
            let presence = |id| db.track_presence_of_all_owners(id).unwrap();
            assert_eq!(presence(ids.track), core_storage::Presence::Live);
            assert_eq!(presence(ids.gone), core_storage::Presence::Deleted);
        }
        assert_eq!(devices.len(), filled.len());
        assert_eq!(uploads.len(), filled.len());
        let owners = sorted(db.flight_owners_of_all_owners().unwrap());
        assert_eq!(owners, vec![None, Some(alex()), Some(kim())], "{viewer:?}");
        let unknown = Uuid::now_v7();
        assert_eq!(
            db.track_presence_of_all_owners(unknown).unwrap(),
            core_storage::Presence::Absent
        );
    }
}

#[test]
fn deleted_flights_have_no_owner_that_counts() {
    let mut db = Storage::open_in_memory().unwrap();
    assert_eq!(db.flight_owners_of_all_owners().unwrap(), Vec::new());
    db.with_scope(Scope::Owner(alex()), |db| {
        let flight = db
            .create_track(None, Activity::Flight, TrackState::Finished, 1)
            .unwrap();
        db.put_flight(&flight_row(flight, 1)).unwrap();
        db.delete_track(flight, 2).unwrap();
        // A tour is no flight.
        db.create_track(None, Activity::Hike, TrackState::Finished, 3)
            .unwrap();
    });
    assert_eq!(db.flight_owners_of_all_owners().unwrap(), Vec::new());
}

#[test]
fn the_owners_of_all_tours() {
    let mut db = Storage::open_in_memory().unwrap();
    assert_eq!(db.tour_owners_of_all_owners().unwrap(), Vec::new());
    let mut add = |scope, activity| {
        db.with_scope(scope, |db| {
            db.create_track(None, activity, TrackState::Finished, 1)
                .unwrap()
        })
    };
    add(Scope::Unowned, Activity::Hike);
    add(Scope::Owner(alex()), Activity::Hike);
    add(Scope::Owner(alex()), Activity::Bike);
    // Neither a flight nor a deleted tour counts.
    add(Scope::Owner(kim()), Activity::Flight);
    let gone = add(Scope::Owner(kim()), Activity::Hike);
    db.with_scope(Scope::Owner(kim()), |db| db.delete_track(gone, 2).unwrap());

    for viewer in [Scope::Unowned, Scope::Owner(kim()), Scope::Nobody] {
        db.set_scope(viewer);
        let owners = sorted(db.tour_owners_of_all_owners().unwrap());
        assert_eq!(owners, vec![None, Some(alex())], "{viewer:?}");
    }
}

#[test]
fn segment_counts_name_exactly_the_own_finished_tracks() {
    let (mut db, filled) = world();
    for (scope, own) in &filled {
        db.set_scope(*scope);
        let counts: BTreeMap<_, _> = db.segment_counts().unwrap().into_iter().collect();
        let wanted: BTreeMap<_, _> = [(own.track, 1), (own.flight, 0)].into_iter().collect();
        assert_eq!(counts, wanted, "{scope:?}");
    }
    db.set_scope(Scope::Nobody);
    assert!(db.segment_counts().unwrap().is_empty());
}

#[test]
fn sync_lists_name_exactly_the_own() {
    let (mut db, filled) = world();
    for (scope, own) in &filled {
        db.set_scope(*scope);
        let changed = db.sync_changed(100, &HashSet::new()).unwrap();
        let states: Vec<Uuid> = db.sync_states().unwrap().into_keys().collect();
        let files = sorted(
            db.sync_files_by_sha(&[1; 32])
                .unwrap()
                .iter()
                .map(|f| f.item)
                .collect(),
        );
        let downloads = sorted(
            db.sync_downloads()
                .unwrap()
                .iter()
                .map(|f| f.item)
                .collect(),
        );
        if let Scope::Owner(_) = scope {
            // The deleted tour goes up as a deletion, the flight as a flight.
            let ids = sorted(changed.iter().map(|c| c.1).collect());
            assert_eq!(
                ids,
                sorted(vec![
                    own.track,
                    own.gone,
                    own.media,
                    own.route,
                    own.flight,
                    own.recording
                ]),
                "{scope:?}"
            );
            assert_eq!(
                sorted(states),
                sorted(vec![own.track, own.route, own.flight]),
                "{scope:?}"
            );
            assert_eq!(files, sorted(vec![own.track, own.media]), "{scope:?}");
            assert_eq!(downloads, files, "{scope:?}");
        } else {
            assert!(changed.is_empty() && states.is_empty() && files.is_empty());
        }
    }
}

#[test]
fn sync_puts_refuse_ids_of_another_owner() {
    let (mut db, filled) = world();
    let (_, a) = filled[1];
    let (_, k) = filled[2];
    let before = snapshot(&mut db, Scope::Owner(alex()), &a);
    db.set_scope(Scope::Owner(kim()));
    let track = SyncTrack {
        id: a.track,
        name: None,
        activity: Activity::Hike,
        ended_at_ms: None,
        stats: None,
        created_at_ms: 1,
        updated_at_ms: 2,
        deleted: false,
        sections: Vec::new(),
        values: None,
        taken_from: None,
        counts: true,
        extra_load_g: None,
    };
    for seen in [None, Some(1)] {
        let put = db.put_synced_track(&track, seen);
        assert!(matches!(put, Err(StorageError::OtherOwner)), "{put:?}");
    }
    let mut media = SyncMedia {
        record: db
            .with_scope(Scope::Owner(alex()), |db| db.media(a.media))
            .unwrap(),
        deleted: false,
    };
    // Onto a track of `kim`: the id is still `alex`'s.
    media.record.track_id = k.track;
    media.record.segment_id = None;
    for seen in [None, Some(1)] {
        let put = db.put_synced_media(&media, seen);
        assert!(matches!(put, Err(StorageError::OtherOwner)), "{put:?}");
    }
    // A new medium onto a track of `alex` is a medium of an unknown track.
    media.record.id = Uuid::now_v7();
    media.record.track_id = a.track;
    let put = db.put_synced_media(&media, None);
    assert!(matches!(put, Err(StorageError::NotFound(_))), "{put:?}");
    assert_eq!(snapshot(&mut db, Scope::Owner(alex()), &a), before);
}

#[test]
fn routes_of_another_owner_do_not_sync() {
    let (mut db, filled) = world();
    let (_, unowned) = filled[0];
    let (_, a) = filled[1];
    // A plan of `alex` waits for its upload.
    db.with_scope(Scope::Owner(alex()), |db| {
        let plan = SyncFile {
            held: true,
            at_server: false,
            ..sync_file(a.route, "plan")
        };
        db.put_sync_file(&plan).unwrap();
        assert!(db.sync_uploads().unwrap().iter().any(|f| f.item == a.route));
    });
    let before = snapshot(&mut db, Scope::Owner(alex()), &a);
    let remote = |id: Uuid| SyncRoute {
        id,
        name: "Taken".into(),
        profile: "hike".into(),
        distance_m: 1.0,
        ascent_m: None,
        created_at_ms: 1,
        updated_at_ms: 2,
        deleted: false,
        has_plan: false,
        taken_from: None,
    };

    db.set_scope(Scope::Owner(kim()));
    assert_eq!(out(db.sync_route(a.route)), "NotFound");
    assert_eq!(out(db.sync_route_plan(a.route)), "NotFound");
    assert_eq!(db.sync_mark(SyncKind::Route, a.route).unwrap(), None);
    let changed = db.sync_changed(100, &HashSet::new()).unwrap();
    assert!(changed.iter().all(|c| c.1 != a.route), "{changed:?}");
    assert!(!db.sync_states().unwrap().contains_key(&a.route));
    assert!(db.sync_uploads().unwrap().iter().all(|f| f.item != a.route));
    assert_eq!(db.sync_file(a.route, "plan").unwrap(), None);
    for seen in [None, Some(1)] {
        let put = db.put_server_route(&remote(a.route), seen);
        assert!(matches!(put, Err(StorageError::OtherOwner)), "{put:?}");
    }
    // The route without owner is no account's either.
    let put = db.put_server_route(&remote(unowned.route), None);
    assert!(matches!(put, Err(StorageError::OtherOwner)), "{put:?}");
    assert_eq!(out(db.set_server_plan(a.route, "{}", 1)), "NotFound");
    assert_eq!(out(db.set_synced(SyncKind::Route, a.route, 1)), "NotFound");

    for scope in [Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert_eq!(out(db.sync_route(unowned.route)), "NotFound");
        let put = db.put_server_route(&remote(Uuid::now_v7()), None);
        assert!(matches!(put, Err(StorageError::NoOwner)), "{put:?}");
        let plan = db.set_server_plan(unowned.route, "{}", 1);
        assert!(matches!(plan, Err(StorageError::NoOwner)), "{plan:?}");
    }
    assert_eq!(snapshot(&mut db, Scope::Owner(alex()), &a), before);
}

fn rain_jacket() -> GearFields<'static> {
    GearFields {
        name: "Regenjacke",
        category: "clothing",
        weight_g: Some(310),
        worn: false,
    }
}

#[test]
fn claim_unowned_takes_gear_and_modules() {
    let mut db = Storage::open_in_memory().unwrap();
    let gear = db.save_gear(&rain_jacket(), 1).unwrap();
    let module = db.save_module("Regen", "{}", 1).unwrap();
    let gone = db.save_gear(&rain_jacket(), 1).unwrap();
    db.delete_gear(gone, 2).unwrap();
    db.with_scope(Scope::Owner(kim()), |db| {
        db.save_gear(&rain_jacket(), 1).unwrap();
    });

    db.claim_unowned(alex()).unwrap();
    assert!(db.list_gear().unwrap().is_empty());
    assert!(db.list_modules().unwrap().is_empty());

    db.set_scope(Scope::Owner(alex()));
    let ids: Vec<Uuid> = db.list_gear().unwrap().iter().map(|g| g.id).collect();
    assert_eq!(ids, [gear]);
    let ids: Vec<Uuid> = db.list_modules().unwrap().iter().map(|m| m.id).collect();
    assert_eq!(ids, [module]);
    // The deleted one went along: it is no longer a tombstone of nobody.
    assert_eq!(out(db.delete_gear(gone, 3)), "NotFound");
    db.set_scope(Scope::Unowned);
    assert_eq!(out(db.delete_gear(gone, 3)), "NotFound");
    db.set_scope(Scope::Owner(kim()));
    assert_eq!(db.list_gear().unwrap().len(), 1);
}

#[test]
fn removing_an_account_removes_its_gear_and_modules() {
    let mut db = Storage::open_in_memory().unwrap();
    let unowned_gear = db.save_gear(&rain_jacket(), 1).unwrap();
    let unowned_module = db.save_module("Regen", "{}", 1).unwrap();
    let mut kept = Vec::new();
    for user in [alex(), kim()] {
        db.save_account(&account(user)).unwrap();
        db.with_scope(Scope::Owner(user), |db| {
            let gear = db.save_gear(&rain_jacket(), 1).unwrap();
            let module = db.save_module("Regen", "{}", 1).unwrap();
            let gone = db.save_gear(&rain_jacket(), 1).unwrap();
            db.delete_gear(gone, 2).unwrap();
            kept.push((user, gear, module));
        });
    }

    db.set_scope(Scope::Owner(kim()));
    db.purge_owner(alex()).unwrap();
    assert_eq!(db.scope(), Scope::Owner(kim()));

    db.set_scope(Scope::Owner(alex()));
    assert!(db.list_gear().unwrap().is_empty());
    assert!(db.list_modules().unwrap().is_empty());
    // Not even a tombstone: alex's ids are unknown to everybody.
    let (_, alex_gear, alex_module) = kept[0];
    for scope in [Scope::Owner(alex()), Scope::Owner(kim()), Scope::Unowned] {
        db.set_scope(scope);
        assert_eq!(out(db.delete_gear(alex_gear, 3)), "NotFound");
        assert_eq!(out(db.delete_module(alex_module, 3)), "NotFound");
    }
    db.set_scope(Scope::Owner(kim()));
    let (_, kim_gear, kim_module) = kept[1];
    let ids: Vec<Uuid> = db.list_gear().unwrap().iter().map(|g| g.id).collect();
    assert_eq!(ids, [kim_gear]);
    let ids: Vec<Uuid> = db.list_modules().unwrap().iter().map(|m| m.id).collect();
    assert_eq!(ids, [kim_module]);
    db.set_scope(Scope::Unowned);
    let ids: Vec<Uuid> = db.list_gear().unwrap().iter().map(|g| g.id).collect();
    assert_eq!(ids, [unowned_gear]);
    let ids: Vec<Uuid> = db.list_modules().unwrap().iter().map(|m| m.id).collect();
    assert_eq!(ids, [unowned_module]);
}

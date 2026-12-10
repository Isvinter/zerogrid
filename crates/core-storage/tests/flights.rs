#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use core_storage::{
    FlightFields, FlightRow, HandTime, Launch, MediaKind, MediaSource, NewMedia, RecordingRow,
    Storage, StorageError, TrackState,
};
use core_track::{
    Activity, SECTION_RULES_VERSION, Segment, SegmentReason, TourSections, TourValues, Track,
    TrackPoint, TrackStats,
};
use uuid::Uuid;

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

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn flight_track(db: &mut Storage, now_ms: i64) -> Uuid {
    db.create_track(None, Activity::Flight, TrackState::Finished, now_ms)
        .unwrap()
}

fn flight(track: Uuid, edited_at: i64) -> FlightRow {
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

fn recording(n: u128, track: Option<Uuid>) -> RecordingRow {
    RecordingRow {
        id: id(n),
        sha256: [n as u8; 32],
        flight: track,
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

fn medium(track: Uuid, segment: Option<Uuid>) -> NewMedia<'static> {
    NewMedia {
        track_id: track,
        segment_id: segment,
        kind: MediaKind::Photo,
        source: MediaSource::Camera,
        time_ms: Some(5),
        lat: Some(45.5),
        lon: Some(-20.0),
        file: Some("media/a.jpg"),
        text: Some("Gipfel"),
    }
}

#[test]
fn flights_and_recordings_come_back() {
    let mut db = Storage::open_in_memory().unwrap();
    let (a, b, c) = (
        flight_track(&mut db, 1),
        flight_track(&mut db, 2),
        flight_track(&mut db, 3),
    );

    let full = FlightRow {
        track_id: a,
        by_hand: true,
        confirmed: true,
        hand: Some(HandTime {
            date: "2026-11-29".into(),
            start_ms: Some(1_000),
            duration_s: Some(3_600),
        }),
        fields: FlightFields {
            pilot: Some("Pia".into()),
            glider: Some("Sky 3".into()),
            launch: Some(Launch::Other("Motor".into())),
            takeoff_site: Some("Berg".into()),
            landing_site: Some("Tal".into()),
        },
        active: Some(id(77)),
        data_json: Some("{\"a\":1}".into()),
        edited_at: 55,
    };
    db.put_flight(&full).unwrap();
    assert_eq!(db.flight(a).unwrap(), Some(full.clone()));

    let date_only = FlightRow {
        track_id: b,
        hand: Some(HandTime {
            date: "2026-11-30".into(),
            start_ms: None,
            duration_s: None,
        }),
        fields: FlightFields {
            launch: Some(Launch::Winch),
            ..FlightFields::default()
        },
        ..flight(b, 7)
    };
    db.put_flight(&date_only).unwrap();
    assert_eq!(db.flight(b).unwrap(), Some(date_only));

    let empty = flight(c, 8);
    db.put_flight(&empty).unwrap();
    assert_eq!(db.flight(c).unwrap(), Some(empty));
    assert_eq!(db.flights().unwrap().len(), 3);
    // Replaced by track id.
    db.put_flight(&FlightRow {
        fields: FlightFields {
            launch: Some(Launch::Hill),
            ..FlightFields::default()
        },
        ..flight(c, 9)
    })
    .unwrap();
    assert_eq!(db.flights().unwrap().len(), 3);
    assert_eq!(
        db.flight(c).unwrap().unwrap().fields.launch,
        Some(Launch::Hill)
    );
    assert_eq!(db.flight(id(1)).unwrap(), None);

    let mut full_rec = recording(1, Some(a));
    full_rec.waiting = true;
    full_rec.asked = Some(id(9));
    full_rec.device = Some("Sky".into());
    full_rec.pilot = Some("Pia".into());
    full_rec.glider = Some("Sky 3".into());
    full_rec.damaged = 3;
    full_rec.note = "windy".into();
    full_rec.corrected = Some((3_000, 7_000));
    db.add_recording(&full_rec).unwrap();
    let plain = recording(2, None);
    db.add_recording(&plain).unwrap();

    let got = db.recording(id(1)).unwrap().unwrap();
    assert_ne!(got.seq, 0);
    assert_eq!(
        RecordingRow {
            seq: 0,
            ..got.clone()
        },
        full_rec
    );
    assert_eq!(got.times(), (3_000, 7_000));
    let got = db.recording(id(2)).unwrap().unwrap();
    assert_eq!(
        RecordingRow {
            seq: 0,
            ..got.clone()
        },
        plain
    );
    assert_eq!(got.times(), (2_000, 8_000));
    assert_eq!(db.recording(id(3)).unwrap(), None);
}

#[test]
fn recordings_keep_their_order() {
    let mut db = Storage::open_in_memory().unwrap();
    db.add_recording(&recording(9, None)).unwrap();
    db.add_recording(&recording(1, None)).unwrap();
    let ids =
        |db: &Storage| -> Vec<Uuid> { db.recordings().unwrap().iter().map(|r| r.id).collect() };
    assert_eq!(ids(&db), [id(9), id(1)]);
    let mut first = db.recording(id(9)).unwrap().unwrap();
    let seq = first.seq;
    first.note = "changed".into();
    first.seq = 12345;
    db.update_recording(&first, 1).unwrap();
    assert_eq!(ids(&db), [id(9), id(1)]);
    let after = db.recording(id(9)).unwrap().unwrap();
    assert_eq!(after.seq, seq);
    assert_eq!(after.note, "changed");
}

#[test]
fn apart_pairs() {
    let mut db = Storage::open_in_memory().unwrap();
    assert!(!db.is_apart(id(1), id(2)).unwrap());
    db.set_apart(id(1), id(2), 1).unwrap();
    db.set_apart(id(1), id(2), 1).unwrap();
    db.set_apart(id(1), id(3), 1).unwrap();
    assert!(db.is_apart(id(1), id(2)).unwrap());
    assert!(!db.is_apart(id(2), id(1)).unwrap());
    db.clear_apart(id(1), 1).unwrap();
    assert!(!db.is_apart(id(1), id(2)).unwrap());
    assert!(!db.is_apart(id(1), id(3)).unwrap());
}

#[test]
fn deleting_marks_recordings() {
    let mut db = Storage::open_in_memory().unwrap();
    let (a, b) = (flight_track(&mut db, 1), flight_track(&mut db, 2));
    db.put_flight(&flight(a, 1)).unwrap();
    db.put_flight(&flight(b, 1)).unwrap();
    let mut waiting = recording(1, Some(a));
    waiting.waiting = true;
    waiting.asked = Some(id(5));
    db.add_recording(&waiting).unwrap();
    db.add_recording(&recording(2, Some(b))).unwrap();

    db.delete_track(a, 10).unwrap();
    assert_eq!(db.flight(a).unwrap(), None);
    assert!(db.flight(b).unwrap().is_some());
    let ids: Vec<Uuid> = db.recordings().unwrap().iter().map(|r| r.id).collect();
    assert_eq!(ids, [id(2)]);
    let gone = db.recording(id(1)).unwrap().unwrap();
    assert!(gone.deleted);
    assert!(!gone.waiting);
    assert_eq!(gone.asked, None);
    assert!(!db.recording(id(2)).unwrap().unwrap().deleted);
}

#[test]
fn last_edited_skips_deleted() {
    let mut db = Storage::open_in_memory().unwrap();
    assert_eq!(db.last_edited_flight().unwrap(), None);
    let (a, b, c) = (
        flight_track(&mut db, 1),
        flight_track(&mut db, 2),
        flight_track(&mut db, 3),
    );
    db.put_flight(&flight(a, 10)).unwrap();
    db.put_flight(&flight(b, 20)).unwrap();
    db.put_flight(&flight(c, 20)).unwrap();
    let want = if b > c { b } else { c };
    assert_eq!(db.last_edited_flight().unwrap().unwrap().track_id, want);
    db.delete_track(b, 30).unwrap();
    db.delete_track(c, 30).unwrap();
    assert_eq!(db.last_edited_flight().unwrap().unwrap().track_id, a);
}

fn two_sections() -> Track {
    let section = |lat| Segment {
        points: vec![TrackPoint::new(lat, 11.0)],
        activity: None,
        reason: SegmentReason::Start,
    };
    Track {
        segments: vec![section(47.0), section(47.1)],
        ..Track::default()
    }
}

#[test]
fn media_move_and_empty_tracks() {
    let mut db = Storage::open_in_memory().unwrap();
    let track = two_sections();
    let (from, to) = (id(1), id(2));
    for t in [from, to] {
        let sections = [Uuid::now_v7(), Uuid::now_v7()];
        db.import_track_with_ids(t, &sections, &track, Activity::Hike, &no_values(), 1)
            .unwrap();
    }
    let section = db.segment_ids(from).unwrap()[0];
    let m = db.add_media(&medium(from, Some(section)), 5).unwrap();
    db.move_media(from, to, 9).unwrap();
    let moved = db.media(m).unwrap();
    assert_eq!(moved.track_id, to);
    assert_eq!(moved.segment_id, None);
    assert_eq!(moved.text.as_deref(), Some("Gipfel"));
    assert_eq!((moved.lat, moved.lon), (Some(45.5), Some(-20.0)));
    assert_eq!(moved.updated_at_ms, 9);
    assert!(db.list_media(from).unwrap().is_empty());
    db.delete_track(from, 10).unwrap();
    assert_eq!(db.media(m).unwrap().track_id, to);

    // A track without any section keeps its media on the whole track.
    let n = db
        .add_media(&medium(to, Some(db.segment_ids(to).unwrap()[0])), 11)
        .unwrap();
    db.replace_segments(to, &[], &Track::default(), &no_values(), 12)
        .unwrap();
    assert_eq!(db.media(n).unwrap().segment_id, None);
    assert!(db.load_track(to).unwrap().segments.is_empty());
}

#[test]
fn activities_leave_rests_out() {
    let mut db = Storage::open_in_memory().unwrap();
    let section = |activity, reason| Segment {
        points: vec![TrackPoint::new(47.0, 11.0)],
        activity: Some(activity),
        reason,
    };
    let track = Track {
        segments: vec![
            section(Activity::Hike, SegmentReason::Start),
            section(Activity::Other, SegmentReason::Rest),
            section(Activity::Mtb, SegmentReason::ActivityChange),
        ],
        ..Track::default()
    };
    let ids: Vec<Uuid> = (0..3).map(|_| Uuid::now_v7()).collect();
    let mixed = Uuid::now_v7();
    db.import_track_with_ids(mixed, &ids, &track, Activity::Other, &no_values(), 1)
        .unwrap();
    let empty = Uuid::now_v7();
    db.import_track_with_ids(
        empty,
        &[],
        &Track::default(),
        Activity::Flight,
        &no_values(),
        1,
    )
    .unwrap();
    let gone = Uuid::now_v7();
    db.import_track_with_ids(
        gone,
        &[],
        &Track::default(),
        Activity::Bike,
        &no_values(),
        1,
    )
    .unwrap();
    db.delete_track(gone, 2).unwrap();

    let activities = db.track_activities().unwrap();
    assert_eq!(activities[&mixed], [Activity::Hike, Activity::Mtb]);
    assert_eq!(activities[&empty], [Activity::Flight]);
    assert!(!activities.contains_key(&gone));
}

#[test]
fn damaged_rows_are_errors() {
    let dir = std::env::temp_dir().join(format!("core-storage-flights-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let mut db = Storage::open(&path).unwrap();
    let track = flight_track(&mut db, 1);
    let raw = rusqlite::Connection::open(&path).unwrap();

    // Each case sets the columns of the flight row to bad values.
    let flight_cases = [
        ("launch = 'glide'", "unknown launch kind"),
        ("launch = 'other'", "other without text"),
        ("launch = 'hill', launch_text = 'x'", "hill with text"),
        ("launch = 'winch', launch_text = 'x'", "winch with text"),
        ("launch_text = 'x'", "text without launch"),
        ("date = '2026-01-01', duration_s = -1", "negative duration"),
        (
            "date = '2026-01-01', duration_s = 4294967296",
            "huge duration",
        ),
    ];
    for (set, what) in flight_cases {
        db.put_flight(&flight(track, 1)).unwrap();
        raw.execute(&format!("UPDATE flights SET {set}"), [])
            .unwrap();
        assert!(
            matches!(db.flight(track), Err(StorageError::Corrupt(_))),
            "{what}"
        );
        assert!(
            matches!(db.flights(), Err(StorageError::Corrupt(_))),
            "{what}"
        );
    }

    let recording_cases = [
        ("start_ms = 5", "start without end"),
        ("end_ms = 5", "end without start"),
        ("sha256 = x'0102'", "short hash"),
        ("damaged = -1", "negative damaged"),
        ("damaged = 4294967296", "huge damaged"),
    ];
    for (set, what) in recording_cases {
        raw.execute("DELETE FROM flight_recordings", []).unwrap();
        db.add_recording(&recording(1, None)).unwrap();
        raw.execute(&format!("UPDATE flight_recordings SET {set}"), [])
            .unwrap();
        assert!(
            matches!(db.recording(id(1)), Err(StorageError::Corrupt(_))),
            "{what}"
        );
        assert!(
            matches!(db.recordings(), Err(StorageError::Corrupt(_))),
            "{what}"
        );
    }
}

#[test]
fn damaged_rows_hide_no_others() {
    let dir = std::env::temp_dir().join(format!(
        "core-storage-readable-flights-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let mut db = Storage::open(&path).unwrap();
    let [a, b] = [1, 2].map(|now_ms| flight_track(&mut db, now_ms));
    for (n, track) in [(1, a), (2, b)] {
        db.put_flight(&flight(track, 1)).unwrap();
        db.add_recording(&recording(n, Some(track))).unwrap();
    }
    assert_eq!(db.readable_flights().unwrap(), db.flights().unwrap());
    assert_eq!(db.readable_recordings().unwrap(), db.recordings().unwrap());
    let (flight_b, recording_b) = (db.flight(b).unwrap(), db.recording(id(2)).unwrap());

    let raw = rusqlite::Connection::open(&path).unwrap();
    // A wrong value, and one of which not even the type fits.
    for set in ["launch = 'glide'", "active = x'01'"] {
        let sql = format!("UPDATE flights SET {set} WHERE track_id = ?1");
        raw.execute(&sql, [a]).unwrap();
        assert!(db.flights().is_err(), "{set}");
        let readable = db.readable_flights().unwrap();
        assert_eq!(readable, Vec::from_iter(flight_b.clone()), "{set}");
        db.put_flight(&flight(a, 1)).unwrap();
    }
    for set in ["start_ms = 5", "asked = x'01'"] {
        let sql = format!("UPDATE flight_recordings SET {set} WHERE id = ?1");
        raw.execute(&sql, [id(1)]).unwrap();
        assert!(db.recordings().is_err(), "{set}");
        let readable = db.readable_recordings().unwrap();
        assert_eq!(readable, Vec::from_iter(recording_b.clone()), "{set}");
        assert!(db.recordings_of(a).is_err(), "{set}");
        let of_b = db.recordings_of(b).unwrap();
        assert_eq!(of_b, Vec::from_iter(recording_b.clone()), "{set}");
        db.update_recording(&recording(1, Some(a)), 1).unwrap();
    }
    // Trouble with the database itself is no damaged row.
    raw.execute_batch("ALTER TABLE flights RENAME TO gone")
        .unwrap();
    assert!(db.readable_flights().is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn recordings_of_one_flight_and_the_last_edit() {
    let mut db = Storage::open_in_memory().unwrap();
    assert_eq!(db.last_flight_edit().unwrap(), None);
    let [a, b] = [1, 2].map(|now_ms| flight_track(&mut db, now_ms));
    db.put_flight(&flight(a, 70)).unwrap();
    db.put_flight(&flight(b, 60)).unwrap();
    assert_eq!(db.last_flight_edit().unwrap(), Some(70));

    for (n, track) in [(3, Some(a)), (2, Some(b)), (4, None), (1, Some(a))] {
        db.add_recording(&recording(n, track)).unwrap();
    }
    db.add_recording(&RecordingRow {
        deleted: true,
        ..recording(5, Some(a))
    })
    .unwrap();
    let ids = |db: &Storage, track| -> Vec<Uuid> {
        let rows = db.recordings_of(track).unwrap();
        rows.iter().map(|row| row.id).collect()
    };
    assert_eq!(ids(&db, a), [id(3), id(1)]);
    assert_eq!(ids(&db, b), [id(2)]);
    assert!(ids(&db, id(99)).is_empty());
}

#[test]
fn damaged_rows_do_not_hide_the_last_edit() {
    let dir = std::env::temp_dir().join(format!("core-storage-last-edit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let mut db = Storage::open(&path).unwrap();
    let [a, b, c] = [1, 2, 3].map(|now_ms| flight_track(&mut db, now_ms));
    for (track, edited_at) in [(a, 10), (b, 20), (c, 30)] {
        db.put_flight(&flight(track, edited_at)).unwrap();
    }
    let raw = rusqlite::Connection::open(&path).unwrap();
    let damage = |set: &str, track: Uuid| {
        let sql = format!("UPDATE flights SET {set} WHERE track_id = ?1");
        assert_eq!(raw.execute(&sql, [track]).unwrap(), 1);
    };
    let last = |db: &Storage| db.last_edited_flight().unwrap().map(|row| row.track_id);

    damage("launch = 'glide'", c);
    assert_eq!(last(&db), Some(b));
    assert_eq!(db.last_flight_edit().unwrap(), Some(30));

    // Only a table that is not strict can have such a time.
    raw.execute_batch(
        "CREATE TABLE loose AS SELECT * FROM flights; DROP TABLE flights;
         ALTER TABLE loose RENAME TO flights;",
    )
    .unwrap();
    damage("launch = NULL, edited_at = 'later'", c);
    assert_eq!(last(&db), Some(b));
    assert_eq!(db.last_flight_edit().unwrap(), Some(20));
    for track in [a, b] {
        damage("edited_at = x'01'", track);
    }
    assert_eq!(last(&db), None);
    assert_eq!(db.last_flight_edit().unwrap(), None);

    raw.execute_batch("ALTER TABLE flights RENAME TO gone")
        .unwrap();
    assert!(db.last_edited_flight().is_err());
    assert!(db.last_flight_edit().is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn damaged_tracks_hide_no_others() {
    let dir = std::env::temp_dir().join(format!(
        "core-storage-readable-tracks-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let mut db = Storage::open(&path).unwrap();
    let stats = no_values();
    let named = Track {
        name: Some("Name".into()),
        ..two_sections()
    };
    let [damaged, good, tour] = [Activity::Flight, Activity::Flight, Activity::Hike]
        .map(|activity| db.import_track(&named, activity, &stats, 1).unwrap());
    db.create_track(None, Activity::Hike, TrackState::Recording, 2)
        .unwrap();
    let all = db.list_tracks().unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(db.readable_tracks().unwrap(), all);

    let raw = rusqlite::Connection::open(&path).unwrap();
    let set = |table: &str, column: &str, value: &str| {
        let key = if table == "tracks" { "id" } else { "track_id" };
        let sql = format!("UPDATE {table} SET {column} = {value} WHERE {key} = ?1");
        assert!(raw.execute(&sql, [damaged]).unwrap() > 0, "{sql}");
    };
    let text = "CAST(x'ff' AS TEXT)";
    let expect = |change: &dyn Fn(&mut core_storage::TrackRecord)| {
        let mut expected = all.clone();
        change(expected.iter_mut().find(|t| t.id == damaged).unwrap());
        expected
    };

    for bad in ["'{'", text] {
        set("tracks", "stats_json", bad);
        assert!(db.list_tracks().unwrap_err().is_damage(), "{bad}");
        let expected = expect(&|track| track.stats = None);
        assert_eq!(db.readable_tracks().unwrap(), expected, "{bad}");
    }
    set("tracks", "stats_json", "NULL");
    set("tracks", "name", text);
    let expected = expect(&|track| (track.name, track.stats) = (None, None));
    assert_eq!(db.readable_tracks().unwrap(), expected);

    let rest = expect(&|_| {});
    let rest: Vec<_> = rest.into_iter().filter(|t| t.id != damaged).collect();
    set("tracks", "name", "NULL");
    for bad in ["'glide'", text] {
        set("tracks", "activity", bad);
        assert!(db.list_tracks().unwrap_err().is_damage(), "{bad}");
        assert_eq!(db.readable_tracks().unwrap(), rest, "{bad}");
        let activities = db.track_activities().unwrap();
        assert!(!activities.contains_key(&damaged), "{bad}");
        assert_eq!(activities[&good], [Activity::Flight], "{bad}");
        assert_eq!(activities[&tour], [Activity::Hike], "{bad}");
    }
    // A section without a readable one has that of its track.
    set("tracks", "activity", "'flight'");
    set("track_segments", "activity", text);
    let activities = db.track_activities().unwrap();
    assert_eq!(activities[&damaged], [Activity::Flight]);
    assert_eq!(activities.len(), 4);

    // Trouble with the database itself is no damaged row.
    raw.execute_batch("ALTER TABLE track_segments RENAME TO gone")
        .unwrap();
    assert!(db.track_activities().is_err());
    raw.execute_batch("ALTER TABLE tracks RENAME TO gone_too")
        .unwrap();
    assert!(db.readable_tracks().is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn states_of_recordings_are_certain() {
    let dir = std::env::temp_dir().join(format!("core-storage-states-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let mut db = Storage::open(&path).unwrap();
    assert!(db.recording_states().unwrap().is_empty());
    let [a, b] = [1, 2].map(|now_ms| flight_track(&mut db, now_ms));
    for (n, track) in [(1, Some(a)), (2, Some(b)), (3, None), (4, Some(a))] {
        db.add_recording(&recording(n, track)).unwrap();
    }
    db.delete_track(b, 5).unwrap();
    let states = [(1, false), (2, true), (3, false), (4, false)];
    let states = states.map(|(n, deleted)| (id(n), deleted)).into();
    assert_eq!(db.recording_states().unwrap(), states);
    assert_eq!(db.recording_ids_of(a).unwrap(), [id(1), id(4)]);
    assert_eq!(db.recording_ids_of(b).unwrap(), [id(2)]);

    // Whatever else is wrong with a row, its id counts.
    let raw = rusqlite::Connection::open(&path).unwrap();
    let damage = |set: &str, n| {
        let sql = format!("UPDATE flight_recordings SET {set} WHERE id = ?1");
        assert_eq!(raw.execute(&sql, [id(n)]).unwrap(), 1, "{set}");
    };
    damage("start_ms = 5, sha256 = x'01', note = ''", 1);
    assert!(db.recording(id(1)).is_err());
    assert_eq!(db.recording_states().unwrap(), states);
    assert_eq!(db.recording_ids_of(a).unwrap(), [id(1), id(4)]);

    // Without knowing all ids and which are deleted, none is certain.
    damage("deleted = 2", 4);
    assert!(db.recording_states().is_err());
    damage("deleted = 0", 4);
    assert_eq!(db.recording_states().unwrap(), states);
    damage("id = x'01'", 4);
    assert!(db.recording_states().is_err());
    assert_eq!(db.recording_ids_of(a).unwrap(), [id(1)]);
    std::fs::remove_dir_all(&dir).unwrap();
}

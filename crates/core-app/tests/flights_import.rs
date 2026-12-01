//! Importing IGC files as flights, and what becomes of the files.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};

use common::{open, ramp_png, temp_dir};
use core_app::{
    App, FLIGHTS_DIR, FlightChange, FlightDetail, FlightImport, FlightMode, MAX_IGC_BYTES,
    MediaInput, TrackDetail, recording_id, wire,
};
use core_maps::{ArchiveInfo, TileType, write_archive};
use core_storage::{Launch, MediaKind, MediaSource, TrackRecord};
use flight_core::flight_data::AltitudeSource;
use flight_core::flight_times::TimesNote;
use uuid::Uuid;

/// First and last point of `gaggle.igc`: 2026-11-14 13:00:00 and 13:12:47 UTC.
const FIRST: i64 = 1_794_661_200_000;
const LAST: i64 = FIRST + 767_000;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/flights")
        .join(name)
}

fn import(app: &App, name: &str, mode: FlightMode) -> FlightImport {
    app.import_flight(&fixture(name), mode).unwrap()
}

/// Imports a file that is new to the app.
fn imported(app: &App, name: &str) -> Uuid {
    match import(app, name, FlightMode::Default) {
        FlightImport::Imported { flight } => flight,
        other => panic!("{name}: {other:?}"),
    }
}

fn detail(app: &App, id: Uuid) -> (TrackDetail, FlightDetail) {
    let detail = app.track_detail(id).unwrap();
    let flight = detail.flight.clone().expect("a flight");
    (detail, flight)
}

fn id_of(bytes: &[u8]) -> Uuid {
    recording_id(&wire::sha256(bytes))
}

fn original(dir: &Path, bytes: &[u8]) -> PathBuf {
    dir.join(FLIGHTS_DIR).join(format!("{}.igc", id_of(bytes)))
}

/// The names in the folder of the originals, sorted; none if it is missing.
fn files(dir: &Path) -> Vec<String> {
    let Ok(files) = fs::read_dir(dir.join(FLIGHTS_DIR)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = files
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn near(ms: i64, seconds: i64) -> bool {
    (ms - FIRST - seconds * 1000).abs() <= 5000
}

#[test]
fn recording_id_is_fixed() {
    let expected = "e3b0c442-98fc-8c14-9afb-f4c8996fb924";
    assert_eq!(id_of(b"").to_string(), expected);
}

#[test]
fn outcomes_and_modes_have_fixed_names() {
    let id = Uuid::from_u128(7);
    let cases = [
        (
            FlightImport::Imported { flight: id },
            serde_json::json!({"kind": "imported", "flight": id}),
        ),
        (
            FlightImport::Waiting { recording: id },
            serde_json::json!({"kind": "waiting", "recording": id}),
        ),
        (
            FlightImport::Known { flight: None },
            serde_json::json!({"kind": "known", "flight": null}),
        ),
        (
            FlightImport::Deleted {
                recording: id,
                start_ms: 5,
            },
            serde_json::json!({"kind": "deleted", "recording": id, "start_ms": 5}),
        ),
    ];
    for (import, json) in cases {
        assert_eq!(serde_json::to_value(&import).unwrap(), json);
    }
    let modes = serde_json::json!(["default", "recreate"]);
    let modes: Vec<FlightMode> = serde_json::from_value(modes).unwrap();
    assert_eq!(modes, [FlightMode::Default, FlightMode::Recreate]);
}

#[test]
fn an_igc_file_becomes_a_flight() {
    let dir = temp_dir("igc-import");
    let app = open(&dir);
    let bytes = fs::read(fixture("gaggle.igc")).unwrap();
    let id = imported(&app, "gaggle.igc");

    let (track, flight) = detail(&app, id);
    assert_eq!(flight.fields.pilot.as_deref(), Some("Alex Muster"));
    assert_eq!(flight.fields.glider.as_deref(), Some("Musterschirm"));
    assert_eq!(flight.fields.launch, None);
    assert!(!flight.by_hand && flight.hand.is_none());
    let [recording] = flight.recordings.as_slice() else {
        panic!("{:?}", flight.recordings);
    };
    assert_eq!(recording.id, id_of(&bytes));
    assert!(recording.active && !recording.corrected);
    assert_eq!(recording.label, "Gaggle,Test");
    assert_eq!(recording.note, TimesNote::Detected);
    assert_eq!((recording.first_ms, recording.last_ms), (FIRST, LAST));
    let (start_ms, end_ms) = (recording.start_ms, recording.end_ms);
    assert!(near(start_ms, 107) && near(end_ms, 742));

    // One section from takeoff to landing, one point per second.
    let points = usize::try_from((end_ms - start_ms) / 1000).unwrap() + 1;
    let [line] = track.line.as_slice() else {
        panic!("{} sections", track.line.len());
    };
    assert_eq!((line.len(), flight.profile.len()), (points, points));
    let ends = [flight.profile[0], flight.profile[points - 1]];
    assert_eq!(ends.map(|p| p.time_ms), [start_ms, end_ms]);
    assert_eq!(line[0], [ends[0].lon, ends[0].lat]);
    let data = flight.data.unwrap();
    assert_eq!(data.altitude_source, Some(AltitudeSource::Gps));
    assert_eq!((data.start_ms, data.end_ms), (start_ms, end_ms));
    let altitudes = [data.start_altitude_m, data.end_altitude_m];
    assert_eq!(ends.map(|p| p.ele), altitudes.map(|m| m.map(f64::from)));
    assert_eq!(track.record.name, None);
    let stats = track.record.stats.clone().unwrap();
    assert_eq!(stats, core_track::TrackStats::default());

    let entry = &flight.entry;
    assert!(entry.confirmed && entry.has_track);
    assert_eq!(entry.start_ms, Some(start_ms));
    assert_eq!(
        app.tours_overview().unwrap().flights,
        std::slice::from_ref(entry)
    );

    let check = |app: &App| {
        assert_eq!(fs::read(original(&dir, &bytes)).unwrap(), bytes);
        assert_eq!(app.export_igc(id).unwrap(), bytes);
        assert_eq!(files(&dir).len(), 1);
    };
    check(&app);
    drop(app);
    let app = open(&dir);
    check(&app);
    assert_eq!(app.track_detail(id).unwrap(), track);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pressure_altitude_is_used_without_gps_altitude() {
    let dir = temp_dir("igc-pressure");
    let app = open(&dir);
    let igc = b"HFDTE141126\r\nB1300004530000N02000000WA0050000000\r\n\
        B1300014530000N01959990WA0050100000\r\n";
    let import = app.import_flight_bytes(igc, "x.igc", FlightMode::Default);
    let FlightImport::Imported { flight } = import.unwrap() else {
        panic!("not imported");
    };
    let flight = detail(&app, flight).1;
    assert_eq!(flight.recordings[0].note, TimesNote::NoTakeoff);
    assert_eq!(flight.recordings[0].label, "x.igc");
    assert!(flight.entry.confirmed);
    let source = flight.data.unwrap().altitude_source;
    assert_eq!(source, Some(AltitudeSource::Pressure));
    let ele: Vec<_> = flight.profile.iter().map(|p| p.ele).collect();
    assert_eq!(ele, [Some(500.0), Some(501.0)]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn same_file_changes_nothing() {
    let dir = temp_dir("igc-same");
    let app = open(&dir);
    let id = imported(&app, "gaggle.igc");
    app.rename_track(id, "Abgleiter").unwrap();
    app.change_flight(id, FlightChange::Pilot("Pia".into()))
        .unwrap();
    let raw = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    let rows = || {
        let name = "SELECT file_name || seq || deleted FROM flight_recordings";
        let edited = "SELECT edited_at FROM flights";
        (
            raw.query_row(name, [], |row| row.get::<_, String>(0)),
            raw.query_row(edited, [], |row| row.get::<_, i64>(0)),
        )
    };
    let before = (app.track_detail(id).unwrap(), rows());
    assert_eq!(before.1.0.as_deref(), Ok("gaggle.igc10"));

    let bytes = fs::read(fixture("gaggle.igc")).unwrap();
    let known = FlightImport::Known { flight: Some(id) };
    for mode in [FlightMode::Default, FlightMode::Recreate] {
        let import = app.import_flight_bytes(&bytes, "other.igc", mode).unwrap();
        assert_eq!(import, known);
    }
    assert_eq!((app.track_detail(id).unwrap(), rows()), before);
    assert_eq!(app.list_tracks().unwrap().len(), 1);
    assert_eq!(files(&dir).len(), 1);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn one_file_imported_twice_at_once_is_one_flight() {
    let dir = temp_dir("igc-at-once");
    let app = open(&dir);
    let imports: Vec<FlightImport> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| import(&app, "gaggle.igc", FlightMode::Recreate)))
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let tracks = app.list_tracks().unwrap();
    let [TrackRecord { id, .. }] = tracks.as_slice() else {
        panic!("{} flights", tracks.len());
    };
    let is_new = FlightImport::Imported { flight: *id };
    let known = FlightImport::Known { flight: Some(*id) };
    assert_eq!(imports.iter().filter(|i| **i == is_new).count(), 1);
    assert_eq!(imports.iter().filter(|i| **i == known).count(), 3);
    assert_eq!(files(&dir).len(), 1);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn damaged_lines_are_counted() {
    let dir = temp_dir("igc-damaged");
    let app = open(&dir);
    let id = imported(&app, "damaged.igc");
    assert_eq!(detail(&app, id).1.recordings[0].damaged, 3);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn refused_files_leave_nothing() {
    let dir = temp_dir("igc-refused");
    let app = open(&dir);
    let gaggle = fs::read(fixture("gaggle.igc")).unwrap();
    let limit = usize::try_from(MAX_IGC_BYTES).unwrap();
    let mut large = gaggle.clone();
    large.resize(limit + 1, b'\n');
    let one_point = b"HFDTE141126\r\nB1300004530000N02000000WA0000001480\r\n";
    let cases: [(&[u8], &str); 4] = [
        (b"B1300004530000N02000000WA0000001480\r\n", "flight_no_date"),
        (b"", "flight_no_date"),
        (one_point, "flight_too_few_points"),
        (&large, "flight_too_large"),
    ];
    let path = dir.join("refused.igc");
    for (bytes, code) in cases {
        for mode in [FlightMode::Default, FlightMode::Recreate] {
            let error = app.import_flight_bytes(bytes, "x.igc", mode).unwrap_err();
            assert_eq!(error.code(), code);
            fs::write(&path, bytes).unwrap();
            let error = app.import_flight(&path, mode).unwrap_err();
            assert_eq!(error.code(), code);
        }
    }
    for unreadable in [dir.join("missing.igc"), dir.clone()] {
        let error = app.import_flight(&unreadable, FlightMode::Default);
        assert_eq!(error.unwrap_err().code(), "flight_file");
    }
    assert!(files(&dir).is_empty());
    assert!(app.list_tracks().unwrap().is_empty());

    // Just small enough.
    large.pop();
    fs::write(&path, &large).unwrap();
    app.import_flight(&path, FlightMode::Default).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_name_of_the_file_is_only_shown() {
    let dir = temp_dir("igc-name").join("a/b");
    fs::create_dir_all(&dir).unwrap();
    let app = open(&dir);
    let long = "ä".repeat(5000);
    let names = [
        ("../../x.igc", "x.igc"),
        ("/tmp/y.igc", "y.igc"),
        (r"..\..\z.igc", "z.igc"),
        (&long, &long[..400]),
    ];
    let mut originals = Vec::new();
    for (n, (name, shown)) in names.into_iter().enumerate() {
        let igc = format!(
            "HFDTE141126\r\nB130{n}004530000N02000000WA0000001480\r\n\
             B130{n}104530000N02000000WA0000001480\r\n"
        );
        let import = app.import_flight_bytes(igc.as_bytes(), name, FlightMode::Default);
        let FlightImport::Imported { flight } = import.unwrap() else {
            panic!("{name}");
        };
        assert_eq!(detail(&app, flight).1.recordings[0].label, shown);
        originals.push(format!("{}.igc", id_of(igc.as_bytes())));
        originals.sort();
        assert_eq!(files(&dir), originals);
    }
    let outside = dir.parent().unwrap();
    assert_eq!(fs::read_dir(outside).unwrap().count(), 1);
    assert_eq!(fs::read_dir(outside.parent().unwrap()).unwrap().count(), 1);
    fs::remove_dir_all(outside.parent().unwrap()).unwrap();
}

#[test]
fn marked_files_are_not_confirmed() {
    let dir = temp_dir("igc-marked");
    let app = open(&dir);
    let id = imported(&app, "sky-no-takeoff.igc");
    let (track, flight) = detail(&app, id);
    assert!(!flight.entry.confirmed);
    let recording = &flight.recordings[0];
    assert_eq!(recording.note, TimesNote::MarkedNoTakeoff);
    let whole = (recording.first_ms, recording.last_ms);
    assert_eq!((recording.start_ms, recording.end_ms), whole);
    assert_eq!(whole.1 - whole.0, 300_000);
    assert_eq!((track.line.len(), track.line[0].len()), (1, 301));

    let renamed = app.rename_track(id, "Neu").unwrap_err();
    let changed = app.change_flight(id, FlightChange::Pilot("Pia".into()));
    for error in [renamed, changed.unwrap_err()] {
        assert_eq!(error.code(), "flight_invalid");
    }
    assert_eq!(app.track_detail(id).unwrap(), track);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_a_flight_with_a_recording_has_an_original() {
    let dir = temp_dir("igc-none");
    let app = open(&dir);
    let gpx =
        r#"<gpx><trk><type>hike</type><trkseg><trkpt lat="45.5" lon="-20"/></trkseg></trk></gpx>"#;
    let tour = app.import_gpx(gpx, None).unwrap().remove(0).id;
    let hand = core_storage::HandTime {
        date: "2026-11-08".into(),
        start_ms: None,
        duration_s: None,
    };
    let by_hand = app.add_flight(hand).unwrap();
    for id in [tour, by_hand] {
        assert_eq!(app.export_igc(id).unwrap_err().code(), "flight_invalid");
        app.delete_track(id).unwrap();
    }
    assert_eq!(app.export_igc(tour).unwrap_err().code(), "storage");
    // Nor does anything else need the folder.
    drop((app, open(&dir)));
    assert!(!dir.join(FLIGHTS_DIR).exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_originals_of_deleted_recordings_are_swept() {
    let dir = temp_dir("igc-sweep");
    let app = open(&dir);
    imported(&app, "gaggle.igc");
    let folder = dir.join(FLIGHTS_DIR);
    let valid = files(&dir).remove(0);
    let deleted = imported(&app, "sky.igc");
    app.delete_track(deleted).unwrap();
    drop(app);
    let deleted = id_of(&fs::read(fixture("sky.igc")).unwrap());
    let (stray, unique) = (Uuid::from_u128(7), Uuid::from_u128(8).simple());
    let swept = [
        format!("{deleted}.igc"),
        format!("{stray}.igc.{unique}.part"),
        format!("{valid}.{unique}.part"),
    ];
    let upper = Uuid::from_u128(0xabc).to_string().to_uppercase();
    let mut kept = vec![
        valid.clone(),
        format!("{stray}.igc"),
        "notes.txt".to_owned(),
        "flight.igc".to_owned(),
        "flight.igc.part".to_owned(),
        format!("{stray}.igc.part"),
        format!("{stray}.igc.bak"),
        format!("{stray}.txt"),
        format!("{upper}.igc"),
    ];
    for name in swept.iter().chain(&kept[1..]) {
        fs::write(folder.join(name), b"x").unwrap();
    }
    let subfolder = format!("{}.igc", Uuid::from_u128(9));
    fs::create_dir(folder.join(&subfolder)).unwrap();
    fs::write(folder.join(&subfolder).join("x"), b"x").unwrap();
    kept.push(subfolder);
    #[cfg(unix)]
    {
        let link = format!("{}.igc", Uuid::from_u128(10));
        std::os::unix::fs::symlink(dir.join("app.sqlite"), folder.join(&link)).unwrap();
        kept.push(link);
    }
    kept.sort();

    // Their recordings are deleted, too.
    let raw = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    for n in [9, 10] {
        let copy = "INSERT INTO flight_recordings (id, sha256, waiting, deleted, file_name,
                 damaged, first_ms, last_ms, detected_start_ms, detected_end_ms, note)
             SELECT ?1, sha256, waiting, deleted, file_name, damaged, first_ms, last_ms,
                 detected_start_ms, detected_end_ms, note
             FROM flight_recordings WHERE id = ?2 AND deleted = 1";
        let added = raw.execute(copy, [Uuid::from_u128(n), deleted]);
        assert_eq!(added.unwrap(), 1);
    }

    // Unless it is certain which recordings there are.
    let mut all: Vec<String> = kept.iter().chain(&swept).cloned().collect();
    all.sort();
    let id = Uuid::parse_str(valid.trim_end_matches(".igc")).unwrap();
    for (damage, repair) in [
        ("deleted = 2", "deleted = 0"),
        ("id = x'01'", "id = ?1"),
        ("id = zeroblob(17)", "id = ?1"),
    ] {
        let update = |set| format!("UPDATE flight_recordings SET {set} WHERE seq = 1");
        raw.execute(&update(damage), []).unwrap();
        drop(open(&dir));
        assert_eq!(files(&dir), all, "{damage}");
        let count = raw.execute(
            &update(repair),
            rusqlite::params_from_iter(repair.contains('?').then_some(id)),
        );
        assert_eq!(count.unwrap(), 1);
    }
    raw.execute_batch("ALTER TABLE flight_recordings RENAME TO gone")
        .unwrap();
    drop(open(&dir));
    assert_eq!(files(&dir), all);
    raw.execute_batch("ALTER TABLE gone RENAME TO flight_recordings")
        .unwrap();

    // Any other damage to the row does not cost the original.
    for set in [
        "start_ms = 5",
        "sha256 = x'01'",
        "note = ''",
        "asked = x'01'",
    ] {
        raw.execute(&format!("UPDATE flight_recordings SET {set}"), [])
            .unwrap();
        drop(open(&dir));
        assert_eq!(files(&dir), kept, "{set}");
    }
    let bytes = fs::read(fixture("gaggle.igc")).unwrap();
    assert_eq!(fs::read(folder.join(&valid)).unwrap(), bytes);
    fs::remove_dir_all(&dir).unwrap();
}

/// Replaces the database of an app that is closed; `None` removes it.
fn replace_database(dir: &Path, with: Option<&Path>) {
    for name in ["app.sqlite-wal", "app.sqlite-shm", "app.sqlite"] {
        let _ = fs::remove_file(dir.join(name));
    }
    if let Some(with) = with {
        fs::copy(with, dir.join("app.sqlite")).unwrap();
    }
}

#[test]
fn a_lost_or_older_database_costs_no_original() {
    let names = ["gaggle.igc", "damaged.igc", "sky.igc"];
    for older in [false, true] {
        let dir = temp_dir("igc-database");
        let app = open(&dir);
        imported(&app, names[0]);
        drop(app);
        let backup = dir.join("backup.sqlite");
        fs::copy(dir.join("app.sqlite"), &backup).unwrap();
        let app = open(&dir);
        for name in &names[1..] {
            imported(&app, name);
        }
        drop(app);
        let newer = dir.join("newer.sqlite");
        fs::copy(dir.join("app.sqlite"), &newer).unwrap();
        let originals = files(&dir);
        assert_eq!(originals.len(), 3);

        replace_database(&dir, older.then_some(backup.as_path()));
        let known = usize::from(older);
        for _ in 0..2 {
            let app = open(&dir);
            assert_eq!(app.list_tracks().unwrap().len(), known);
            assert_eq!(files(&dir), originals, "older: {older}");
        }
        let app = open(&dir);
        for name in &names[known..] {
            let bytes = fs::read(fixture(name)).unwrap();
            assert_eq!(fs::read(original(&dir, &bytes)).unwrap(), bytes);
            let flight = imported(&app, name);
            assert_eq!(app.export_igc(flight).unwrap(), bytes);
        }
        assert_eq!(app.list_tracks().unwrap().len(), 3);
        assert_eq!(files(&dir), originals);
        drop(app);

        // The newer database finds everything again.
        replace_database(&dir, Some(&newer));
        let app = open(&dir);
        for track in app.list_tracks().unwrap() {
            app.export_igc(track.id).unwrap();
        }
        assert_eq!(app.list_tracks().unwrap().len(), 3);
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn other_bytes_without_a_row_make_room_for_the_original() {
    let dir = temp_dir("igc-other-bytes");
    let app = open(&dir);
    let bytes = fs::read(fixture("gaggle.igc")).unwrap();
    fs::create_dir(dir.join(FLIGHTS_DIR)).unwrap();
    fs::write(original(&dir, &bytes), b"other").unwrap();
    let flight = imported(&app, "gaggle.igc");
    assert_eq!(app.export_igc(flight).unwrap(), bytes);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn deleting_takes_the_originals() {
    let dir = temp_dir("igc-delete");
    let app = open(&dir);
    let other = imported(&app, "sky.igc");
    let app_files = files(&dir);
    let id = imported(&app, "gaggle.igc");
    let bytes = fs::read(fixture("gaggle.igc")).unwrap();
    let site = FlightChange::TakeoffSite("Sonnenkopf".into());
    app.change_flight(id, site).unwrap();
    app.change_flight(id, FlightChange::Launch(Some(Launch::Winch)))
        .unwrap();
    app.rename_track(id, "Abgleiter").unwrap();
    fs::write(app.media_dir().join("a.jpg"), b"x").unwrap();
    let medium = |kind, source, file: Option<&str>, text: Option<&str>| MediaInput {
        kind,
        source,
        file: file.map(Into::into),
        text: text.map(Into::into),
        time_ms: None,
        lat: None,
        lon: None,
    };
    let photo = medium(
        MediaKind::Photo,
        MediaSource::Camera,
        Some("media/a.jpg"),
        None,
    );
    let note = medium(MediaKind::Text, MediaSource::Typed, None, Some("schön"));
    for input in [photo, note] {
        app.add_track_media(id, None, input).unwrap();
    }

    // A recording is no longer found under its flight if its row is damaged,
    // but the file goes all the same.
    let raw = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    let damage = "UPDATE flight_recordings SET note = '', start_ms = ?2, end_ms = ?3, \
        damaged = ?4 WHERE id = ?1";
    let start_ms = FIRST + 200_000;
    let recording = id_of(&bytes);
    let set = |start, end: Option<i64>, damaged| {
        raw.execute(damage, rusqlite::params![recording, start, end, damaged])
            .unwrap();
    };
    set(start_ms, None, -1);
    app.delete_track(id).unwrap();
    assert_eq!(files(&dir), app_files);
    set(start_ms, Some(LAST), 0);

    let deleted = FlightImport::Deleted {
        recording,
        start_ms,
    };
    for _ in 0..2 {
        assert_eq!(import(&app, "gaggle.igc", FlightMode::Default), deleted);
        assert_eq!(files(&dir), app_files);
        assert_eq!(app.list_tracks().unwrap().len(), 1);
    }

    raw.execute(
        "INSERT INTO flight_apart (recording_id, track_id) VALUES (?1, ?2)",
        [recording, other],
    )
    .unwrap();
    let again = app.import_flight_bytes(&bytes, "again.igc", FlightMode::Recreate);
    let FlightImport::Imported { flight } = again.unwrap() else {
        panic!("not recreated");
    };
    assert_ne!(flight, id);
    let (track, info) = detail(&app, flight);
    assert_eq!(info.fields.takeoff_site, None);
    assert!(track.media.is_empty());
    assert_eq!(track.record.name, None);
    let [again] = info.recordings.as_slice() else {
        panic!("{:?}", info.recordings);
    };
    assert!(again.active && !again.corrected && near(again.start_ms, 107));
    assert_eq!(again.note, TimesNote::Detected);
    let name = "SELECT file_name FROM flight_recordings WHERE id = ?1";
    let name: String = raw.query_row(name, [recording], |row| row.get(0)).unwrap();
    assert_eq!(name, "again.igc");
    let apart = "SELECT COUNT(*) FROM flight_apart";
    let apart: i64 = raw.query_row(apart, [], |row| row.get(0)).unwrap();
    assert_eq!(apart, 0);
    assert_eq!(app.export_igc(flight).unwrap(), bytes);

    // Only once, and it can be deleted again.
    let known = FlightImport::Known {
        flight: Some(flight),
    };
    assert_eq!(import(&app, "gaggle.igc", FlightMode::Recreate), known);
    assert_eq!(app.list_tracks().unwrap().len(), 2);
    app.delete_track(flight).unwrap();
    assert_eq!(files(&dir), app_files);
    assert!(app.export_igc(other).is_ok());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[cfg(unix)]
fn exports_never_touch_the_originals() {
    use std::os::unix::fs::symlink;

    let dir = temp_dir("igc-export");
    let app = open(&dir);
    let id = imported(&app, "gaggle.igc");
    let other = imported(&app, "sky.igc");
    let bytes = fs::read(fixture("gaggle.igc")).unwrap();
    let folder = dir.join(FLIGHTS_DIR);
    let kept = original(&dir, &fs::read(fixture("sky.igc")).unwrap());
    let out = dir.join("out");
    fs::create_dir_all(out.join("deep")).unwrap();
    fs::create_dir_all(folder.join("sub")).unwrap();
    symlink(&folder, out.join("folder")).unwrap();
    symlink(out.join("folder"), out.join("twice")).unwrap();
    symlink(&kept, out.join("file.igc")).unwrap();
    symlink(folder.join("new.igc"), out.join("dangling.igc")).unwrap();
    symlink("loop.igc", out.join("loop.igc")).unwrap();
    let name = kept.file_name().unwrap();
    let before = files(&dir);
    let refused = [
        kept.clone(),
        folder.join("new.igc"),
        folder.join("sub/new.igc"),
        out.join("../flights").join(name),
        out.join("deep/../..//flights/./new.igc"),
        out.join("folder").join(name),
        out.join("twice/new.igc"),
        out.join("twice/sub/new.igc"),
        out.join("file.igc"),
    ];
    for path in refused {
        let error = app.export_igc_to(id, &path).unwrap_err();
        assert_eq!(error.code(), "flight_export_folder", "{}", path.display());
    }
    // Where they lead cannot be told, or there is nothing to write to.
    for path in [
        "dangling.igc",
        "loop.igc",
        "missing/new.igc",
        "deep",
        "deep/..",
    ] {
        let error = app.export_igc_to(id, &out.join(path)).unwrap_err();
        assert_eq!(error.code(), "export_failed", "{path}");
    }
    assert_eq!(files(&dir), before);
    assert!(app.export_igc(other).is_ok());
    assert_eq!(fs::read_dir(&out).unwrap().count(), 6);
    assert_eq!(fs::read_dir(out.join("deep")).unwrap().count(), 0);

    // Names that only begin alike, and links to elsewhere, are fine.
    fs::create_dir(dir.join("flights-export")).unwrap();
    symlink(out.join("deep"), folder.join("elsewhere")).unwrap();
    for path in [
        dir.join("flights-export/a.igc"),
        out.join("b.igc"),
        folder.join("elsewhere/c.igc"),
    ] {
        app.export_igc_to(id, &path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[cfg(unix)]
fn a_failed_export_leaves_what_is_there() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("igc-export-fails");
    let app = open(&dir);
    let id = imported(&app, "gaggle.igc");
    let bytes = fs::read(fixture("gaggle.igc")).unwrap();
    let out = dir.join("out");
    fs::create_dir(&out).unwrap();
    let target = out.join("flight.igc");
    fs::write(&target, "before").unwrap();
    let names = || fs::read_dir(&out).unwrap().count();

    // Without its original there is nothing to write.
    let path = original(&dir, &bytes);
    fs::rename(&path, dir.join("aside")).unwrap();
    let error = app.export_igc_to(id, &target).unwrap_err();
    assert_eq!(error.code(), "flight_file");
    fs::rename(dir.join("aside"), &path).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"before");

    let mode = |mode| fs::set_permissions(&out, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    // Root may write there all the same.
    if fs::write(out.join("probe"), "").is_err() {
        let error = app.export_igc_to(id, &target).unwrap_err();
        assert_eq!(error.code(), "export_failed");
        assert_eq!(fs::read(&target).unwrap(), b"before");
    }
    mode(0o755);
    let _ = fs::remove_file(out.join("probe"));
    assert_eq!(names(), 1);

    app.export_igc_to(id, &target).unwrap();
    assert_eq!((fs::read(&target).unwrap(), names()), (bytes, 1));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_missing_original_comes_back() {
    let dir = temp_dir("igc-missing");
    let app = open(&dir);
    let id = imported(&app, "gaggle.igc");
    let bytes = fs::read(fixture("gaggle.igc")).unwrap();
    let path = original(&dir, &bytes);
    let before = (app.tours_overview().unwrap(), app.track_detail(id).unwrap());
    let mut changed = bytes.clone();
    changed[200] ^= 1;
    let known = FlightImport::Known { flight: Some(id) };
    let lose = || fs::remove_file(&path).unwrap();
    let change = || fs::write(&path, &changed).unwrap();
    let cut = || fs::write(&path, &bytes[..100]).unwrap();
    let damages: [&dyn Fn(); 3] = [&lose, &change, &cut];
    for (n, damage) in damages.iter().enumerate() {
        for mode in [FlightMode::Default, FlightMode::Recreate] {
            damage();
            let now = (app.tours_overview().unwrap(), app.track_detail(id).unwrap());
            assert_eq!(now, before, "{n}");
            assert_eq!(app.export_igc(id).unwrap_err().code(), "flight_file");
            assert_eq!(import(&app, "gaggle.igc", mode), known, "{n}");
            assert_eq!(app.export_igc(id).unwrap(), bytes, "{n}");
            assert_eq!(files(&dir).len(), 1, "{n}");
            assert_eq!(app.track_detail(id).unwrap(), before.1, "{n}");
        }
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_id_with_another_hash_is_refused() {
    let dir = temp_dir("igc-hash");
    let app = open(&dir);
    let id = imported(&app, "gaggle.igc");
    let raw = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    raw.execute("UPDATE flight_recordings SET sha256 = zeroblob(32)", [])
        .unwrap();
    let path = original(&dir, &fs::read(fixture("gaggle.igc")).unwrap());
    fs::write(&path, b"another file").unwrap();
    let before = app.track_detail(id).unwrap();
    let refused = |mode| {
        let error = app.import_flight(&fixture("gaggle.igc"), mode);
        assert_eq!(error.unwrap_err().code(), "flight_file");
        assert_eq!(app.list_tracks().unwrap().len(), 1);
    };
    for mode in [FlightMode::Default, FlightMode::Recreate] {
        refused(mode);
        assert_eq!(fs::read(&path).unwrap(), b"another file");
    }
    assert_eq!(app.track_detail(id).unwrap(), before);
    raw.execute("UPDATE flight_recordings SET deleted = 1", [])
        .unwrap();
    for mode in [FlightMode::Default, FlightMode::Recreate] {
        refused(mode);
        assert_eq!(fs::read(&path).unwrap(), b"another file");
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// Makes a region with one elevation tile around the invented flights.
fn add_region(dir: &Path, tile: Vec<u8>) {
    const Z: u8 = 10;
    let n = f64::from(1u32 << Z);
    let x = ((-20.0 + 180.0) / 360.0 * n).floor();
    let y = ((1.0 - 45.5_f64.to_radians().tan().asinh() / PI) / 2.0 * n).floor();
    let lon = |x: f64| x / n * 360.0 - 180.0;
    let lat = |y: f64| (PI * (1.0 - 2.0 * y / n)).sinh().atan().to_degrees();
    let bounds = [lon(x), lat(y + 1.0), lon(x + 1.0), lat(y)];
    let region = dir.join("regions/atlantic");
    fs::create_dir_all(&region).unwrap();
    let info = ArchiveInfo {
        tile_type: TileType::Png,
        bounds,
    };
    let tiles = vec![(Z, x as u32, y as u32, tile)];
    let size = write_archive(&region.join("dem.pmtiles"), tiles, &info).unwrap();
    let manifest = serde_json::json!({
        "format": 1, "id": "atlantic", "name": "Atlantic", "bbox": bounds, "version": "1",
        "attribution": [], "size": size,
        "files": [{ "name": "dem.pmtiles", "size": size, "sha256": "0".repeat(64) }],
    });
    fs::write(region.join("manifest.json"), manifest.to_string()).unwrap();
}

#[test]
fn the_terrain_at_the_time_of_the_import_counts() {
    // The launch site is far above this terrain, so it begins in the air.
    let dir = temp_dir("igc-terrain");
    add_region(&dir, ramp_png());
    let app = open(&dir);
    let id = imported(&app, "gaggle.igc");
    let before = app.track_detail(id).unwrap();
    let recording = &before.flight.as_ref().unwrap().recordings[0];
    assert_eq!(recording.start_ms, FIRST);
    assert!(near(recording.end_ms, 742));

    // Without the region, nothing moves.
    drop(app);
    fs::remove_dir_all(dir.join("regions/atlantic")).unwrap();
    let app = open(&dir);
    let known = FlightImport::Known { flight: Some(id) };
    assert_eq!(import(&app, "gaggle.igc", FlightMode::Default), known);
    assert_eq!(app.track_detail(id).unwrap(), before);
    fs::remove_dir_all(&dir).unwrap();

    // Elevation that cannot be read is unknown.
    let dir = temp_dir("igc-broken-terrain");
    add_region(&dir, b"no picture".to_vec());
    let app = open(&dir);
    let id = imported(&app, "gaggle.igc");
    assert!(near(detail(&app, id).1.recordings[0].start_ms, 107));
    fs::remove_dir_all(&dir).unwrap();
}

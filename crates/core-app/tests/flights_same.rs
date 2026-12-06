//! Several recordings of one flight: asking, choosing, detaching, correcting
//! times and confirming.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::{open, open_with, temp_dir};
use core_app::{
    App, AppError, FLIGHTS_DIR, FlightChange, FlightDetail, FlightImport, FlightMode,
    FlightQuestion, MediaInput, RecordingInfo, TrackDetail, recording_id, wire,
};
use core_storage::{FlightFields, HandTime, Launch, MediaKind, MediaSource};
use flight_core::flight_data::AltitudeSource;
use uuid::Uuid;

/// 2026-11-14 13:00:00 UTC.
const T0: i64 = 1_794_661_200_000;

fn fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../fixtures/flights/{name}")))
        .unwrap()
}

fn gaggle() -> Vec<u8> {
    fixture("gaggle.igc")
}

fn second() -> Vec<u8> {
    fixture("second.igc")
}

fn marked() -> Vec<u8> {
    fixture("sky-no-takeoff.igc")
}

/// A recording that does not move, so all of it counts, with a point every
/// 10 s between these seconds after [`T0`].
fn still(from_s: u32, to_s: u32) -> Vec<u8> {
    let mut igc = "HFDTE141126\r\n".to_owned();
    for s in (from_s..=to_s).step_by(10) {
        let (h, m, s) = (13 + s / 3600, s / 60 % 60, s % 60);
        igc += &format!("B{h:02}{m:02}{s:02}4530000N02000000WA0000001480\r\n");
    }
    igc.into_bytes()
}

/// The same recording with all times of day later by `by_s`.
fn later(igc: &[u8], by_s: u32) -> Vec<u8> {
    let text = std::str::from_utf8(igc).unwrap();
    let line = |line: &str| match line.strip_prefix('B') {
        Some(fix) => {
            let part = |at: usize| fix[at..at + 2].parse::<u32>().unwrap();
            let s = part(0) * 3600 + part(2) * 60 + part(4) + by_s;
            let time = format!("{:02}{:02}{:02}", s / 3600, s / 60 % 60, s % 60);
            format!("B{time}{}", &fix[6..])
        }
        None => line.to_owned(),
    };
    text.split_inclusive('\n')
        .map(line)
        .collect::<String>()
        .into_bytes()
}

fn id_of(igc: &[u8]) -> Uuid {
    recording_id(&wire::sha256(igc))
}

fn original(dir: &Path, igc: &[u8]) -> PathBuf {
    dir.join(FLIGHTS_DIR).join(format!("{}.igc", id_of(igc)))
}

fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir.join(FLIGHTS_DIR)).map_or(0, |files| files.count())
}

fn import(app: &App, igc: &[u8]) -> FlightImport {
    app.import_flight_bytes(igc, "x.igc", FlightMode::Default)
        .unwrap()
}

fn imported(app: &App, igc: &[u8]) -> Uuid {
    match import(app, igc) {
        FlightImport::Imported { flight } => flight,
        other => panic!("{other:?}"),
    }
}

/// Imports a file that has to wait and returns its recording.
fn waiting(app: &App, igc: &[u8]) -> Uuid {
    let recording = id_of(igc);
    assert_eq!(import(app, igc), FlightImport::Waiting { recording });
    recording
}

/// Entered by hand, between these seconds after [`T0`].
fn hand(from_s: i64, to_s: i64) -> HandTime {
    HandTime {
        date: "2026-11-14".into(),
        start_ms: Some(T0 + from_s * 1000),
        duration_s: Some(u32::try_from(to_s - from_s).unwrap()),
    }
}

fn detail(app: &App, id: Uuid) -> TrackDetail {
    app.track_detail(id).unwrap()
}

fn flight(app: &App, id: Uuid) -> FlightDetail {
    detail(app, id).flight.expect("a flight")
}

fn count_flights(app: &App) -> usize {
    app.tours_overview().unwrap().flights.len()
}

fn questions(app: &App) -> Vec<FlightQuestion> {
    app.tours_overview().unwrap().questions
}

/// Recording and flight of each question.
fn asked(app: &App) -> Vec<(Uuid, Uuid)> {
    let questions = questions(app);
    questions.iter().map(|q| (q.recording, q.flight)).collect()
}

fn recording(app: &App, flight_id: Uuid, id: Uuid) -> RecordingInfo {
    let recordings = flight(app, flight_id).recordings;
    recordings.into_iter().find(|r| r.id == id).unwrap()
}

/// The ids of the recordings of a flight and the one that is chosen.
fn recordings(app: &App, id: Uuid) -> (Vec<Uuid>, Option<Uuid>) {
    let recordings = flight(app, id).recordings;
    let mut active = recordings.iter().filter(|r| r.active).map(|r| r.id);
    let chosen = active.next();
    assert_eq!(active.next(), None);
    (recordings.iter().map(|r| r.id).collect(), chosen)
}

/// The flight with only this recording.
fn flight_of(app: &App, id: Uuid) -> Uuid {
    let flights = app.tours_overview().unwrap().flights;
    let mut found = flights
        .iter()
        .filter(|f| recordings(app, f.id) == (vec![id], Some(id)));
    let flight = found.next().expect("a flight of its own").id;
    assert_eq!(found.next(), None);
    flight
}

fn raw(dir: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(dir.join("app.sqlite")).unwrap()
}

/// All that is stored about flights.
fn rows(dir: &Path) -> Vec<String> {
    let db = raw(dir);
    let mut all = Vec::new();
    for table in [
        "flights",
        "flight_recordings",
        "flight_apart",
        "tracks",
        "track_segments",
        "track_points",
        "track_media",
    ] {
        let mut read = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let columns = read.column_count();
        let row = |row: &rusqlite::Row<'_>| {
            let values: Result<Vec<rusqlite::types::Value>, _> =
                (0..columns).map(|i| row.get(i)).collect();
            Ok(format!("{table}: {:?}", values?))
        };
        let found = read.query_map([], row).unwrap();
        all.extend(found.map(Result::unwrap));
    }
    all
}

#[track_caller]
fn assert_code<T: std::fmt::Debug>(result: Result<T, AppError>, code: &str) {
    assert_eq!(result.unwrap_err().code(), code);
}

/// Adds a photo, whose file is `media/<name>`, and a note.
fn add_media(app: &App, id: Uuid, section: Option<usize>, name: &str) {
    fs::write(app.media_dir().join(name), b"x").unwrap();
    let photo = MediaInput {
        kind: MediaKind::Photo,
        source: MediaSource::Camera,
        file: Some(format!("media/{name}")),
        text: None,
        time_ms: None,
        lat: None,
        lon: None,
    };
    let note = MediaInput {
        kind: MediaKind::Text,
        source: MediaSource::Typed,
        file: None,
        text: Some("Ruhige Luft".into()),
        ..photo.clone()
    };
    app.add_track_media(id, section, photo).unwrap();
    app.add_track_media(id, None, note).unwrap();
}

/// Gives a flight a name, a takeoff site, a photo at its section and a note.
fn fill(app: &App, id: Uuid) {
    app.rename_track(id, "Abgleiter").unwrap();
    let site = FlightChange::TakeoffSite("Sonnenkopf".into());
    app.change_flight(id, site).unwrap();
    add_media(app, id, Some(0), "a.jpg");
}

/// What is the pilot's of a flight, so no recording may change it.
fn entered(app: &App, id: Uuid) -> impl PartialEq + std::fmt::Debug + use<> {
    let detail = detail(app, id);
    let flight = detail.flight.unwrap();
    (detail.record.name, detail.media, flight.fields, flight.hand)
}

/// A flight from `gaggle.igc` with `second.igc` as another recording.
fn joined(app: &App) -> (Uuid, Uuid, Uuid) {
    let a = imported(app, &gaggle());
    let b = waiting(app, &second());
    fill(app, a);
    assert_eq!(app.answer_flight_question(b, a, true).unwrap(), a);
    (a, id_of(&gaggle()), b)
}

#[test]
fn the_second_device_waits() {
    let dir = temp_dir("same-waits");
    let app = open(&dir);
    let a = imported(&app, &gaggle());
    let b = waiting(&app, &second());
    let check = |app: &App| {
        let overview = app.tours_overview().unwrap();
        assert_eq!((overview.tracks.len(), overview.flights.len()), (1, 1));
        let [question] = overview.questions.as_slice() else {
            panic!("{:?}", overview.questions);
        };
        assert_eq!((question.recording, question.flight), (b, a));
        assert_eq!(question.label, "Flymaster,Test");
        assert_eq!(recordings(app, a).0, [id_of(&gaggle())]);
        assert_eq!(fs::read(original(&dir, &second())).unwrap(), second());
    };
    check(&app);
    let before = rows(&dir);
    drop(app);
    let app = open(&dir);
    check(&app);
    for mode in [FlightMode::Default, FlightMode::Recreate] {
        let again = app.import_flight_bytes(&second(), "y.igc", mode).unwrap();
        assert_eq!(again, FlightImport::Known { flight: None });
    }
    check(&app);
    assert_eq!(rows(&dir), before);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn yes_keeps_choice_and_entries() {
    let dir = temp_dir("same-yes");
    let app = open(&dir);
    let a = imported(&app, &gaggle());
    let b = waiting(&app, &second());
    fill(&app, a);
    let last = app.add_flight(hand(5000, 5100)).unwrap();
    let change = FlightChange::Launch(Some(Launch::Winch));
    app.change_flight(last, change).unwrap();
    let (before, kept) = (detail(&app, a), entered(&app, a));
    // The chosen recording stays, so no original is needed.
    fs::remove_file(original(&dir, &second())).unwrap();
    assert_eq!(app.answer_flight_question(b, a, true).unwrap(), a);
    fs::write(original(&dir, &second()), second()).unwrap();

    assert_eq!((count_flights(&app), asked(&app)), (2, vec![]));
    let first = id_of(&gaggle());
    assert_eq!(recordings(&app, a), (vec![first, b], Some(first)));
    let after = detail(&app, a);
    assert_eq!(after.line, before.line);
    assert_eq!(after.media, before.media);
    assert_eq!(after.media.len(), 2);
    assert!(after.media.iter().any(|m| m.section == Some(0)));
    assert_eq!(entered(&app, a), kept);
    assert_eq!(after.flight.unwrap().entry, before.flight.unwrap().entry);
    let known = FlightImport::Known { flight: Some(a) };
    assert_eq!(import(&app, &second()), known);
    // The answer was the last edit.
    let next = app.add_flight(hand(6000, 6100)).unwrap();
    assert_eq!(flight(&app, next).fields.launch, None);

    // A second click changes nothing, nor do wrong answers.
    let before = rows(&dir);
    for (recording, flight) in [(b, a), (first, a), (Uuid::nil(), a), (b, last)] {
        for same in [true, false] {
            let again = app.answer_flight_question(recording, flight, same);
            assert_code(again, "flight_question_changed");
        }
    }
    assert_eq!(rows(&dir), before);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn no_makes_a_flight_and_never_asks_again() {
    let dir = temp_dir("same-no");
    let app = open(&dir);
    let a = imported(&app, &gaggle());
    let hand_flight = app.add_flight(hand(110, 700)).unwrap();
    let b = waiting(&app, &second());
    assert_eq!(asked(&app), [(b, a)]);
    // The new flight needs its original.
    let before = rows(&dir);
    fs::remove_file(original(&dir, &second())).unwrap();
    assert_code(app.answer_flight_question(b, a, false), "flight_file");
    assert_eq!(rows(&dir), before);
    fs::write(original(&dir, &second()), second()).unwrap();

    // The flight by hand fits, too, but is not asked about.
    let own = app.answer_flight_question(b, a, false).unwrap();
    assert!(own != a && own != hand_flight);
    let check = |app: &App| {
        assert_eq!((count_flights(app), asked(app)), (3, vec![]));
        assert_eq!(recordings(app, own), (vec![b], Some(b)));
        assert!(flight(app, own).entry.confirmed);
        assert_eq!(app.export_igc(own).unwrap(), second());
        assert_eq!(recordings(app, hand_flight), (vec![], None));
    };
    check(&app);
    let again = app.answer_flight_question(b, a, false);
    assert_code(again, "flight_question_changed");
    drop(app);
    check(&open(&dir));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_largest_overlap_is_asked() {
    let dir = temp_dir("same-largest");
    let app = open(&dir);
    // The recording is 1000 s to 1600 s.
    let small = app.add_flight(hand(1200, 1600)).unwrap();
    let large = app.add_flight(hand(1050, 1550)).unwrap();
    let none = app.add_flight(hand(1400, 2400)).unwrap();
    let igc = still(1000, 1600);
    let id = waiting(&app, &igc);
    assert_eq!(asked(&app), [(id, large)]);
    app.delete_track(large).unwrap();
    assert_eq!(asked(&app), [(id, small)]);

    // Of equal overlaps the one that began earlier, then the smaller id.
    let early = app.add_flight(hand(800, 1400)).unwrap();
    assert_eq!(asked(&app), [(id, early)]);
    let twin = app.add_flight(hand(800, 1400)).unwrap();
    assert_eq!(asked(&app), [(id, early.min(twin))]);
    let other = early.max(twin);
    app.delete_track(early.min(twin)).unwrap();
    assert_eq!(asked(&app), [(id, other)]);
    // Less than half of either one.
    app.change_flight(other, FlightChange::Hand(hand(800, 1100)))
        .unwrap();
    app.delete_track(small).unwrap();
    assert_eq!(asked(&app), []);
    let own = flight_of(&app, id);
    assert!(recordings(&app, none).0.is_empty());
    assert_eq!(flight(&app, own).entry.start_ms, Some(T0 + 1_000_000));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn hand_flights_match_by_time() {
    let dir = temp_dir("same-hand");
    let app = open(&dir);
    // Without both times there is nothing to compare.
    let parts = [
        (None, None),
        (Some(T0 + 107_000), None),
        (None, Some(600)),
        (Some(i64::MAX), Some(600)),
        (Some(i64::MAX - 1), Some(1)),
        (Some(i64::MIN), Some(86_400)),
    ];
    for (start_ms, duration_s) in parts {
        let part = HandTime {
            date: "2026-11-14".into(),
            start_ms,
            duration_s,
        };
        let id = app.add_flight(part).unwrap();
        let own = imported(&app, &gaggle());
        app.delete_track(own).unwrap();
        app.delete_track(id).unwrap();
        raw(&dir)
            .execute("DELETE FROM flight_recordings", [])
            .unwrap();
    }

    let id = app.add_flight(hand(60, 780)).unwrap();
    add_media(&app, id, None, "a.jpg");
    let site = FlightChange::TakeoffSite("Sonnenkopf".into());
    app.change_flight(id, site).unwrap();
    let before = flight(&app, id);
    let kept = entered(&app, id);
    let a = waiting(&app, &gaggle());
    assert_eq!(asked(&app), [(a, id)]);

    // Its original is needed now.
    let stored = rows(&dir);
    fs::write(original(&dir, &gaggle()), b"changed").unwrap();
    assert_code(app.answer_flight_question(a, id, true), "flight_file");
    assert_eq!(rows(&dir), stored);
    fs::write(original(&dir, &gaggle()), gaggle()).unwrap();

    assert_eq!(app.answer_flight_question(a, id, true).unwrap(), id);
    assert_eq!(recordings(&app, id), (vec![a], Some(a)));
    let after = flight(&app, id);
    let info = recording(&app, id, a);
    assert_eq!(after.entry.start_ms, Some(info.start_ms));
    assert!(after.entry.has_track && after.entry.date.is_none() && after.by_hand);
    assert!(after.data.is_some() && !after.profile.is_empty());
    assert_eq!(after.hand, Some(hand(60, 780)));
    assert_eq!(entered(&app, id), kept);
    // While it has a recording, the times entered by hand do not count.
    let far = FlightChange::Hand(hand(9000, 9100));
    app.change_flight(id, far).unwrap();
    assert_eq!(flight(&app, id).entry, after.entry);
    app.change_flight(id, FlightChange::Hand(hand(60, 780)))
        .unwrap();

    let own = app.detach_recording(id, a).unwrap();
    assert_eq!(flight(&app, id), before);
    assert_eq!(entered(&app, id), kept);
    assert!(detail(&app, id).line.is_empty());
    assert_code(app.export_igc(id), "flight_invalid");
    assert_eq!(recordings(&app, own), (vec![a], Some(a)));
    assert_eq!((count_flights(&app), asked(&app)), (2, vec![]));
    assert_eq!(app.export_igc(own).unwrap(), gaggle());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn younger_files_wait_for_older_ones() {
    let dir = temp_dir("same-younger");
    let app = open(&dir);
    let a = imported(&app, &gaggle());
    let first = recording(&app, a, id_of(&gaggle()));
    let times = Some((first.start_ms, T0 + 600_000));
    app.set_recording_times(a, first.id, times).unwrap();
    let b = waiting(&app, &second());
    let third = later(&gaggle(), 4);
    let c = waiting(&app, &third);
    assert_eq!(asked(&app), [(b, a)]);
    assert_eq!(import(&app, &third), FlightImport::Known { flight: None });
    let early = app.answer_flight_question(c, a, true);
    assert_code(early, "flight_question_changed");
    drop(app);
    let app = open(&dir);
    assert_eq!(asked(&app), [(b, a)]);

    let own = app.answer_flight_question(b, a, false).unwrap();
    let question = questions(&app).remove(0);
    assert_eq!(asked(&app).len(), 1);
    assert_eq!(question.recording, c);
    let overlap = |id| {
        let entry = flight(&app, id).entry;
        let start = entry.start_ms.unwrap();
        let end = start + i64::from(entry.duration_s.unwrap()) * 1000;
        question.end_ms.min(end) - question.start_ms.max(start)
    };
    // A began earlier, but ends earlier, too.
    assert!(overlap(a) < overlap(own));
    assert!(flight(&app, a).entry.start_ms < flight(&app, own).entry.start_ms);
    assert_eq!(question.flight, own);

    app.answer_flight_question(c, own, true).unwrap();
    assert_eq!((count_flights(&app), asked(&app)), (2, vec![]));
    assert_eq!(recordings(&app, own), (vec![b, c], Some(b)));
    assert_eq!(count_files(&dir), 3);
    fs::remove_dir_all(&dir).unwrap();
}

/// They wait for each other only if their times overlap.
#[test]
fn files_of_other_times_are_asked_at_once() {
    let dir = temp_dir("same-at-once");
    let app = open(&dir);
    let flights = [(0, 600), (2000, 2600)].map(|(a, b)| app.add_flight(hand(a, b)).unwrap());
    let ids = [still(0, 600), still(2000, 2600)].map(|igc| waiting(&app, &igc));
    // It overlaps the first one, but no flight.
    let third = waiting(&app, &still(300, 1400));
    let pairs = [(ids[0], flights[0]), (ids[1], flights[1])];
    assert_eq!(asked(&app), pairs);
    app.answer_flight_question(ids[0], flights[0], true)
        .unwrap();
    assert_eq!(asked(&app), [(ids[1], flights[1]), (third, flights[0])]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_changed_question_is_refused() {
    let dir = temp_dir("same-changed");
    let app = open(&dir);
    let a = imported(&app, &gaggle());
    let b = waiting(&app, &second());
    let c = app.add_flight(hand(110, 700)).unwrap();
    assert_eq!(asked(&app), [(b, a)]);
    app.delete_track(a).unwrap();
    assert_eq!(asked(&app), [(b, c)]);
    let before = rows(&dir);
    for same in [true, false] {
        let late = app.answer_flight_question(b, a, same);
        assert_code(late, "flight_question_changed");
    }
    assert_eq!(rows(&dir), before);
    assert_eq!(asked(&app), [(b, c)]);
    assert_eq!(recordings(&app, c), (vec![], None));
    assert_eq!(
        import(&app, &second()),
        FlightImport::Known { flight: None }
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn without_a_match_it_becomes_a_flight() {
    for delete in [true, false] {
        let dir = temp_dir("same-no-match");
        let app = open(&dir);
        let a = imported(&app, &gaggle());
        let b = waiting(&app, &second());
        if delete {
            app.delete_track(a).unwrap();
        } else {
            let first = id_of(&gaggle());
            let times = Some((T0, T0 + 60_000));
            app.set_recording_times(a, first, times).unwrap();
        }
        assert_eq!(asked(&app), []);
        let own = flight_of(&app, b);
        assert!(flight(&app, own).entry.confirmed);
        assert_eq!(app.export_igc(own).unwrap(), second());
        assert_eq!(count_flights(&app), if delete { 1 } else { 2 });
        assert_eq!(count_files(&dir), if delete { 1 } else { 2 });
        let known = FlightImport::Known { flight: Some(own) };
        assert_eq!(import(&app, &second()), known);
        fs::remove_dir_all(&dir).unwrap();
    }
}

/// Only the chosen recording of a flight counts, and at once.
#[test]
fn choosing_and_detaching_decide_anew() {
    for detach in [true, false] {
        let dir = temp_dir("same-anew");
        let app = open(&dir);
        let (early, late) = (still(0, 600), still(300, 900));
        let a = imported(&app, &early);
        let second = waiting(&app, &late);
        app.answer_flight_question(second, a, true).unwrap();
        let id = waiting(&app, &still(0, 500));
        assert_eq!(asked(&app), [(id, a)]);
        if detach {
            let own = app.detach_recording(a, id_of(&early)).unwrap();
            assert_eq!(asked(&app), [(id, own)]);
        } else {
            app.choose_recording(a, second).unwrap();
            assert_eq!(asked(&app), []);
            assert!(flight(&app, flight_of(&app, id)).entry.confirmed);
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn choosing_replaces_track_and_data() {
    let dir = temp_dir("same-choose");
    let app = open(&dir);
    let (a, first, b) = joined(&app);
    let other = app.add_flight(hand(5000, 5100)).unwrap();
    let change = FlightChange::Launch(Some(Launch::Winch));
    app.change_flight(other, change).unwrap();
    let (before, kept) = (detail(&app, a), entered(&app, a));
    app.choose_recording(a, b).unwrap();
    let check_b = || {
        assert_eq!(recordings(&app, a), (vec![first, b], Some(b)));
        let after = detail(&app, a);
        let info = flight(&app, a);
        let of_b = recording(&app, a, b);
        assert_eq!(
            info.data.unwrap().climb_source,
            Some(AltitudeSource::Pressure)
        );
        let ends = [info.profile[0], *info.profile.last().unwrap()];
        assert_eq!(ends.map(|p| p.time_ms), [of_b.start_ms, of_b.end_ms]);
        assert_eq!((after.line.len(), info.entry.has_track), (1, true));
        assert_eq!(after.line[0].len(), info.profile.len());
        assert_ne!(after.line, before.line);
        assert_eq!(info.entry.start_ms, Some(of_b.start_ms));
        assert_eq!(after.media, before.media);
        assert_eq!(entered(&app, a), kept);
        assert_eq!(app.export_igc(a).unwrap(), second());
    };
    check_b();
    let next = app.add_flight(hand(6000, 6100)).unwrap();
    assert_eq!(flight(&app, next).fields.launch, None);

    // Each keeps its own correction, whichever is chosen.
    let of_a = (T0 + 200_000, T0 + 400_000);
    let of_b = (T0 + 300_000, T0 + 500_000);
    app.set_recording_times(a, first, Some(of_a)).unwrap();
    check_b();
    app.set_recording_times(a, b, Some(of_b)).unwrap();
    check_b();
    for (id, times, igc) in [
        (first, of_a, gaggle()),
        (b, of_b, second()),
        (first, of_a, gaggle()),
    ] {
        app.choose_recording(a, id).unwrap();
        let data = flight(&app, a).data.unwrap();
        assert_eq!((data.start_ms, data.end_ms), times);
        assert_eq!(flight(&app, a).profile.len(), 201);
        for (id, times) in [(first, of_a), (b, of_b)] {
            let info = recording(&app, a, id);
            assert!(info.corrected);
            assert_eq!((info.start_ms, info.end_ms), times);
        }
        assert_eq!(app.export_igc(a).unwrap(), igc);
        assert_eq!(entered(&app, a), kept);
    }
    for igc in [gaggle(), second()] {
        assert_eq!(fs::read(original(&dir, &igc)).unwrap(), igc);
    }

    // Deleting the flight takes both.
    app.delete_track(a).unwrap();
    assert_eq!(count_files(&dir), 0);
    for igc in [gaggle(), second()] {
        let again = import(&app, &igc);
        assert!(matches!(again, FlightImport::Deleted { .. }), "{again:?}");
    }
    assert_eq!(count_flights(&app), 2);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn times_can_be_corrected_and_reset() {
    let dir = temp_dir("same-times");
    let app = open(&dir);
    let (a, first, b) = joined(&app);
    let (before, kept) = (detail(&app, a), entered(&app, a));
    let of_b = recording(&app, a, b);
    let detected = recording(&app, a, first);
    assert!(!detected.corrected);

    // Two points are enough, up to both ends of the file.
    let (from, to) = (detected.first_ms, detected.last_ms);
    for times in [
        (T0 + 200_000, T0 + 300_000),
        (from, to),
        (from, from + 1000),
    ] {
        app.set_recording_times(a, first, Some(times)).unwrap();
        let after = detail(&app, a);
        let info = flight(&app, a);
        let seconds = u32::try_from((times.1 - times.0) / 1000).unwrap();
        assert_eq!(info.entry.start_ms, Some(times.0));
        assert_eq!(info.entry.duration_s, Some(seconds));
        assert_eq!(after.line[0].len(), seconds as usize + 1);
        assert_eq!(info.data.unwrap().duration_s, f64::from(seconds));
        assert!(recording(&app, a, first).corrected);
        assert_eq!(recording(&app, a, b), of_b);
        assert_eq!(after.media, before.media);
        assert_eq!(entered(&app, a), kept);
    }

    let stored = rows(&dir);
    for times in [
        (T0 + 300_000, T0 + 200_000),
        (T0 + 300_000, T0 + 300_000),
        (from - 1, to),
        (from, to + 1),
        (i64::MIN, i64::MAX),
        (T0 + 200_500, T0 + 201_500),
        (T0 + 200_100, T0 + 200_200),
    ] {
        let set = app.set_recording_times(a, first, Some(times));
        assert_code(set, "flight_invalid");
        let range = (of_b.first_ms, of_b.last_ms);
        if times != (from, to + 1) || to >= range.1 {
            let set = app.set_recording_times(a, b, Some(times));
            assert_code(set, "flight_invalid");
        }
    }
    assert_eq!(rows(&dir), stored);

    app.set_recording_times(a, first, None).unwrap();
    assert_eq!(recording(&app, a, first), detected);
    let after = detail(&app, a);
    assert_eq!((&after.line, &after.flight), (&before.line, &before.flight));
    // The detected times can be set, too.
    let same = Some((detected.start_ms, detected.end_ms));
    app.set_recording_times(a, first, same).unwrap();
    assert!(recording(&app, a, first).corrected);
    assert_eq!(detail(&app, a).line, before.line);
    // Not the chosen one: only its own times change.
    app.set_recording_times(a, b, Some((T0 + 200_000, T0 + 300_000)))
        .unwrap();
    assert_eq!(detail(&app, a).line, before.line);
    app.set_recording_times(a, b, None).unwrap();
    assert_eq!(recording(&app, a, b), of_b);

    // Correcting is an edit.
    let other = app.add_flight(hand(5000, 5100)).unwrap();
    let change = FlightChange::Launch(Some(Launch::Winch));
    app.change_flight(other, change).unwrap();
    app.set_recording_times(a, b, None).unwrap();
    let next = app.add_flight(hand(6000, 6100)).unwrap();
    assert_eq!(flight(&app, next).fields.launch, None);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn detaching() {
    let dir = temp_dir("same-detach");
    let app = open(&dir);
    let (a, first, b) = joined(&app);
    let times = Some((T0 + 200_000, T0 + 400_000));
    app.set_recording_times(a, first, times).unwrap();
    let last = app.add_flight(hand(5000, 5100)).unwrap();
    for change in [
        FlightChange::Pilot("Pia".into()),
        FlightChange::Launch(Some(Launch::Winch)),
    ] {
        app.change_flight(last, change).unwrap();
    }
    let (before, kept) = (detail(&app, a), entered(&app, a));

    let own = app.detach_recording(a, first).unwrap();
    let check = |app: &App| {
        assert_eq!((count_flights(app), asked(app)), (3, vec![]));
        assert_eq!(recordings(app, own), (vec![first], Some(first)));
        assert_eq!(recordings(app, a), (vec![b], Some(b)));
        assert_eq!(app.export_igc(own).unwrap(), gaggle());
        assert_eq!(app.export_igc(a).unwrap(), second());
    };
    check(&app);
    let new = detail(&app, own);
    assert!(new.media.is_empty() && new.record.name.is_none());
    let new = new.flight.unwrap();
    assert!(new.entry.confirmed && !new.by_hand);
    let prefilled = FlightFields {
        pilot: Some("Alex Muster".into()),
        glider: Some("Musterschirm".into()),
        launch: Some(Launch::Winch),
        takeoff_site: None,
        landing_site: None,
    };
    assert_eq!(new.fields, prefilled);
    // The correction belongs to the recording.
    assert!(new.recordings[0].corrected);
    assert_eq!(new.entry.start_ms, times.map(|t| t.0));
    let after = detail(&app, a);
    assert_eq!(after.media, before.media);
    assert_ne!(after.line, before.line);
    assert_eq!(entered(&app, a), kept);

    let stored = rows(&dir);
    for (flight, id) in [(a, b), (own, first), (a, first), (last, b)] {
        assert_code(app.detach_recording(flight, id), "flight_invalid");
    }
    // Not even without its original.
    fs::remove_file(original(&dir, &second())).unwrap();
    assert_code(app.detach_recording(a, b), "flight_invalid");
    fs::write(original(&dir, &second()), second()).unwrap();
    assert_eq!(rows(&dir), stored);
    drop(app);
    let app = open(&dir);
    check(&app);

    // Detaching was an edit of the flight that keeps the rest.
    let next = app.add_flight(hand(6000, 6100)).unwrap();
    assert_eq!(flight(&app, next).fields.launch, None);

    // Deleting one of them spares the other.
    app.delete_track(a).unwrap();
    assert_eq!(app.export_igc(own).unwrap(), gaggle());
    assert_eq!(count_files(&dir), 1);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn detaching_another_one_leaves_the_choice() {
    let dir = temp_dir("same-detach-other");
    let app = open(&dir);
    let (a, first, b) = joined(&app);
    let third = later(&gaggle(), 4);
    let c = waiting(&app, &third);
    app.answer_flight_question(c, a, true).unwrap();
    let before = detail(&app, a);
    let own = app.detach_recording(a, b).unwrap();
    assert_eq!(recordings(&app, a), (vec![first, c], Some(first)));
    assert_eq!(detail(&app, a).line, before.line);
    assert_eq!(recordings(&app, own), (vec![b], Some(b)));

    // The oldest of those left counts, not the one that was there longest.
    let (d, e) = (still(100, 740), still(110, 750));
    for igc in [&d, &e] {
        let id = waiting(&app, igc);
        let asked = asked(&app)[0].1;
        assert_eq!(asked, a);
        app.answer_flight_question(id, a, true).unwrap();
    }
    app.choose_recording(a, id_of(&e)).unwrap();
    app.detach_recording(a, id_of(&e)).unwrap();
    assert_eq!(
        recordings(&app, a),
        (vec![first, c, id_of(&d)], Some(first))
    );
    app.detach_recording(a, first).unwrap();
    assert_eq!(recordings(&app, a), (vec![c, id_of(&d)], Some(c)));
    assert_eq!((count_flights(&app), asked(&app)), (4, vec![]));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn marked_files_ask_on_confirming() {
    let start = || hand(4 * 3600, 4 * 3600 + 300);
    for same in [true, false] {
        let dir = temp_dir("same-marked");
        let app = open(&dir);
        let by_hand = app.add_flight(start()).unwrap();
        let site = FlightChange::TakeoffSite("Sonnenkopf".into());
        app.change_flight(by_hand, site).unwrap();
        let shell = imported(&app, &marked());
        let id = id_of(&marked());
        assert_eq!((count_flights(&app), asked(&app)), (2, vec![]));
        add_media(&app, shell, Some(0), "a.jpg");
        let media = detail(&app, shell).media;
        let photo = app.media_dir().join("a.jpg");

        // It cannot be changed yet.
        let stored = rows(&dir);
        let times = Some((T0 + 4 * 3_600_000, T0 + 4 * 3_600_000 + 60_000));
        let refused = || {
            assert_code(app.choose_recording(shell, id), "flight_invalid");
            assert_code(app.detach_recording(shell, id), "flight_invalid");
            for times in [times, None] {
                let set = app.set_recording_times(shell, id, times);
                assert_code(set, "flight_invalid");
            }
            assert_code(app.confirm_flight(by_hand), "flight_invalid");
        };
        refused();
        assert_eq!(rows(&dir), stored);

        app.confirm_flight(shell).unwrap();
        let check = |app: &App| {
            assert_eq!((count_flights(app), asked(app)), (2, vec![(id, by_hand)]));
            assert!(!flight(app, shell).entry.confirmed);
            let known = FlightImport::Known {
                flight: Some(shell),
            };
            assert_eq!(import(app, &marked()), known);
        };
        check(&app);
        let stored = rows(&dir);
        app.confirm_flight(shell).unwrap();
        refused();
        assert_eq!(rows(&dir), stored);
        drop(app);
        let app = open(&dir);
        check(&app);
        assert_eq!(rows(&dir), stored);

        let hand_flight = flight(&app, by_hand);
        if same {
            fs::remove_file(original(&dir, &marked())).unwrap();
            let failed = app.answer_flight_question(id, by_hand, true);
            assert_code(failed, "flight_file");
            assert_eq!(rows(&dir), stored);
            fs::write(original(&dir, &marked()), marked()).unwrap();
        }
        let result = app.answer_flight_question(id, by_hand, same).unwrap();
        assert_eq!(result, if same { by_hand } else { shell });
        assert_eq!(asked(&app), []);
        let moved = detail(&app, result);
        let found: Vec<Uuid> = moved.media.iter().map(|m| m.record.id).collect();
        let expected: Vec<Uuid> = media.iter().map(|m| m.record.id).collect();
        assert_eq!(found, expected);
        assert_eq!(recordings(&app, result), (vec![id], Some(id)));
        assert_eq!(app.export_igc(result).unwrap(), marked());
        if same {
            assert_eq!(count_flights(&app), 1);
            assert_eq!(app.track_detail(shell).unwrap_err().code(), "storage");
            let after = flight(&app, by_hand);
            assert_eq!(after.fields, hand_flight.fields);
            assert_eq!(after.hand, hand_flight.hand);
            assert!(after.entry.has_track);
        } else {
            assert_eq!(count_flights(&app), 2);
            assert!(flight(&app, shell).entry.confirmed);
            assert_eq!(detail(&app, shell).media, media);
            assert_eq!(flight(&app, by_hand), hand_flight);
            assert_code(app.confirm_flight(shell), "flight_invalid");
        }
        // Opening it again removes nothing either.
        drop(app);
        let app = open(&dir);
        assert_eq!(app.export_igc(result).unwrap(), marked());
        assert!(photo.exists());
        app.delete_track(result).unwrap();
        assert!(!photo.exists());
        assert_eq!(count_files(&dir), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    let dir = temp_dir("same-marked-alone");
    let app = open(&dir);
    let tour = app
        .import_gpx(
            r#"<gpx><trk><type>hike</type><trkseg><trkpt lat="45.5" lon="-20"/></trkseg></trk></gpx>"#,
            None,
        )
        .unwrap();
    assert_code(app.confirm_flight(tour[0].id), "flight_invalid");
    assert_code(app.confirm_flight(Uuid::nil()), "storage");
    let id = imported(&app, &marked());
    app.confirm_flight(id).unwrap();
    assert!(flight(&app, id).entry.confirmed);
    assert_eq!(asked(&app), []);
    assert_code(app.confirm_flight(id), "flight_invalid");
    app.rename_track(id, "Hüpfer").unwrap();

    // An unconfirmed flight is nothing to ask about, a confirmed one is.
    let other = later(&marked(), 4);
    let unconfirmed = imported(&app, &other);
    app.delete_track(id).unwrap();
    let alone = imported(&app, &still(4 * 3600, 4 * 3600 + 300));
    app.confirm_flight(unconfirmed).unwrap();
    assert_eq!(asked(&app), [(id_of(&other), alone)]);
    // It goes with its flight.
    app.delete_track(unconfirmed).unwrap();
    assert_eq!(asked(&app), []);
    assert_eq!(count_files(&dir), 1);

    // If the asked flight goes, it needs no answer any more.
    let last = imported(&app, &later(&marked(), 8));
    app.confirm_flight(last).unwrap();
    assert_eq!(asked(&app).len(), 1);
    fs::remove_file(original(&dir, &later(&marked(), 8))).unwrap();
    app.delete_track(alone).unwrap();
    assert_eq!(asked(&app), []);
    assert!(flight(&app, last).entry.confirmed);
    fs::remove_dir_all(&dir).unwrap();
}

/// Whatever makes it wait again.
#[test]
fn an_answer_lasts() {
    for detach in [true, false] {
        let dir = temp_dir("same-lasts");
        let app = open(&dir);
        let a = imported(&app, &gaggle());
        let b = waiting(&app, &second());
        let own = if detach {
            app.answer_flight_question(b, a, true).unwrap();
            app.detach_recording(a, b).unwrap()
        } else {
            app.answer_flight_question(b, a, false).unwrap()
        };
        drop(app);
        let db = raw(&dir);
        db.execute(
            "UPDATE flight_recordings SET waiting = 1 WHERE id = ?1",
            [b],
        )
        .unwrap();
        db.execute(
            "UPDATE flights SET confirmed = 0 WHERE track_id = ?1",
            [own],
        )
        .unwrap();
        let app = open(&dir);
        assert_eq!((count_flights(&app), asked(&app)), (2, vec![]));
        assert!(flight(&app, own).entry.confirmed);
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn recreated_files_are_checked_again() {
    let dir = temp_dir("same-recreated");
    let app = open(&dir);
    let a = imported(&app, &gaggle());
    let b = waiting(&app, &second());
    let own = app.answer_flight_question(b, a, false).unwrap();
    app.delete_track(own).unwrap();
    let recreate = || app.import_flight_bytes(&second(), "x.igc", FlightMode::Recreate);
    assert_eq!(recreate().unwrap(), FlightImport::Waiting { recording: b });
    assert_eq!((count_flights(&app), asked(&app)), (1, vec![(b, a)]));
    assert_eq!(recreate().unwrap(), FlightImport::Known { flight: None });
    app.answer_flight_question(b, a, true).unwrap();
    assert_eq!(app.export_igc(a).unwrap(), gaggle());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_unreadable_waiting_file_blocks_nothing() {
    let dir = temp_dir("same-unreadable");
    let app = open(&dir);
    let a = imported(&app, &gaggle());
    waiting(&app, &second());
    let path = original(&dir, &second());
    fs::remove_file(&path).unwrap();
    app.delete_track(a).unwrap();
    assert_eq!((count_flights(&app), asked(&app)), (0, vec![]));
    let other = imported(&app, &still(5000, 5600));
    app.delete_track(other).unwrap();
    drop(app);
    let app = open(&dir);
    assert_eq!((count_flights(&app), asked(&app)), (0, vec![]));
    let own = match import(&app, &second()) {
        FlightImport::Known { flight } => flight.unwrap(),
        other => panic!("{other:?}"),
    };
    assert_eq!((count_flights(&app), asked(&app)), (1, vec![]));
    assert_eq!(own, flight_of(&app, id_of(&second())));
    assert_eq!(app.export_igc(own).unwrap(), second());

    // A repaired one may also have a question, or become a flight on opening.
    let third = later(&second(), 4);
    let c = waiting(&app, &third);
    fs::write(original(&dir, &third), b"changed").unwrap();
    assert_eq!(import(&app, &third), FlightImport::Known { flight: None });
    assert_eq!(fs::read(original(&dir, &third)).unwrap(), third);
    assert_eq!(asked(&app), [(c, own)]);
    fs::write(original(&dir, &third), b"changed").unwrap();
    app.delete_track(own).unwrap();
    assert_eq!(count_flights(&app), 0);
    fs::write(original(&dir, &third), &third).unwrap();
    drop(app);
    let app = open(&dir);
    let own = flight_of(&app, c);
    assert_eq!(app.export_igc(own).unwrap(), third);
    fs::remove_dir_all(&dir).unwrap();
}

/// It has no question to wait for. It is asked itself once there is a flight
/// it may be of, so that nothing counts twice.
#[test]
fn an_unreadable_file_without_a_question_blocks_no_other() {
    for reopen in [true, false] {
        let dir = temp_dir("same-no-block");
        let app = open(&dir);
        let a = imported(&app, &gaggle());
        let b = waiting(&app, &second());
        fs::remove_file(original(&dir, &second())).unwrap();
        app.delete_track(a).unwrap();
        assert_eq!((count_flights(&app), asked(&app)), (0, vec![]));

        let third = later(&gaggle(), 4);
        let own = imported(&app, &third);
        assert_eq!(app.export_igc(own).unwrap(), third);
        let check = |app: &App| {
            assert_eq!((count_flights(app), asked(app)), (1, vec![(b, own)]));
            assert_eq!(
                recordings(app, own),
                (vec![id_of(&third)], Some(id_of(&third)))
            );
        };
        // Nothing is left for a later change to decide.
        check(&app);
        let stored = rows(&dir);
        drop(app);
        let mut app = open(&dir);
        assert_eq!(rows(&dir), stored);

        if reopen {
            drop(app);
            fs::write(original(&dir, &second()), second()).unwrap();
            app = open(&dir);
        } else {
            let known = FlightImport::Known { flight: None };
            assert_eq!(import(&app, &second()), known);
        }
        check(&app);
        assert_eq!(fs::read(original(&dir, &second())).unwrap(), second());
        app.answer_flight_question(b, own, true).unwrap();
        assert_eq!((count_flights(&app), asked(&app)), (1, vec![]));
        assert_eq!(recordings(&app, own).0.len(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }
}

/// Several files are freed at once, but the first new flight gives the oldest
/// one a question, which the others have to wait for.
#[test]
fn each_new_flight_decides_anew() {
    let dir = temp_dir("same-each-new");
    let app = open(&dir);
    let a = imported(&app, &still(0, 1000));
    let oldest = still(0, 990);
    let b = waiting(&app, &oldest);
    let c = waiting(&app, &still(0, 400));
    let d = waiting(&app, &still(500, 900));
    assert_eq!(asked(&app), [(b, a)]);
    fs::remove_file(original(&dir, &oldest)).unwrap();
    app.delete_track(a).unwrap();
    assert_eq!(count_flights(&app), 1);
    let of_c = flight_of(&app, c);
    assert_eq!(asked(&app), [(b, of_c)]);

    let known = FlightImport::Known { flight: None };
    assert_eq!(import(&app, &oldest), known);
    let of_b = app.answer_flight_question(b, of_c, false).unwrap();
    let check = |app: &App| {
        assert_eq!((count_flights(app), asked(app)), (2, vec![(d, of_b)]));
    };
    check(&app);
    let stored = rows(&dir);
    drop(app);
    let app = open(&dir);
    check(&app);
    assert_eq!(rows(&dir), stored);
    app.answer_flight_question(d, of_b, true).unwrap();
    assert_eq!((count_flights(&app), asked(&app)), (2, vec![]));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn waiting_for_one_that_waits() {
    let dir = temp_dir("same-chain");
    let app = open(&dir);
    let by_hand = app.add_flight(hand(0, 600)).unwrap();
    let a = waiting(&app, &still(0, 600));
    let b = waiting(&app, &still(300, 1400));
    // It overlaps only the second one, and no flight.
    let c = waiting(&app, &still(1000, 1400));
    assert_eq!((count_flights(&app), asked(&app)), (1, vec![(a, by_hand)]));
    app.answer_flight_question(a, by_hand, true).unwrap();
    assert_eq!((count_flights(&app), asked(&app)), (1, vec![(b, by_hand)]));
    let own = app.answer_flight_question(b, by_hand, false).unwrap();
    assert_eq!((count_flights(&app), asked(&app)), (2, vec![(c, own)]));
    app.answer_flight_question(c, own, true).unwrap();
    assert_eq!((count_flights(&app), asked(&app)), (2, vec![]));
    assert_eq!(recordings(&app, by_hand), (vec![a], Some(a)));
    assert_eq!(recordings(&app, own), (vec![b, c], Some(b)));
    fs::remove_dir_all(&dir).unwrap();
}

/// The pilot can answer it.
#[test]
fn an_unreadable_file_with_a_question_still_blocks() {
    for has_track in [true, false] {
        let dir = temp_dir("same-block");
        let app = open(&dir);
        let flight = if has_track {
            imported(&app, &still(0, 600))
        } else {
            app.add_flight(hand(0, 600)).unwrap()
        };
        let igc = still(10, 590);
        let a = waiting(&app, &igc);
        fs::write(original(&dir, &igc), b"changed").unwrap();
        let b = waiting(&app, &still(20, 580));
        drop(app);
        let app = open(&dir);
        let stored = rows(&dir);
        let failed = |same| {
            let answer = app.answer_flight_question(a, flight, same);
            assert_code(answer, "flight_file");
            assert_eq!(rows(&dir), stored);
            assert_eq!((count_flights(&app), asked(&app)), (1, vec![(a, flight)]));
        };
        failed(false);
        if !has_track {
            failed(true);
            fs::write(original(&dir, &igc), &igc).unwrap();
        }
        app.answer_flight_question(a, flight, true).unwrap();
        assert_eq!((count_flights(&app), asked(&app)), (1, vec![(b, flight)]));
        assert_eq!(recordings(&app, flight).0.last(), Some(&a));
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn without_an_original_nothing_changes() {
    let dir = temp_dir("same-no-original");
    let app = open(&dir);
    let (a, first, b) = joined(&app);
    let stored = rows(&dir);
    let some = Some((T0 + 200_000, T0 + 300_000));
    let lose = |igc: &[u8]| fs::write(original(&dir, igc), b"changed").unwrap();
    let restore = |igc: &[u8]| fs::write(original(&dir, igc), igc).unwrap();

    lose(&second());
    assert_code(app.choose_recording(a, b), "flight_file");
    assert_code(app.detach_recording(a, b), "flight_file");
    assert_code(app.set_recording_times(a, b, some), "flight_file");
    // The chosen one would be detached, but the other one could not follow.
    assert_code(app.detach_recording(a, first), "flight_file");
    assert_eq!(rows(&dir), stored);
    restore(&second());

    lose(&gaggle());
    assert_code(app.detach_recording(a, first), "flight_file");
    for times in [some, None] {
        let set = app.set_recording_times(a, first, times);
        assert_code(set, "flight_file");
    }
    assert_eq!(rows(&dir), stored);
    // Only its own is needed.
    let own = app.detach_recording(a, b).unwrap();
    assert_eq!(app.export_igc(own).unwrap(), second());
    assert_eq!(recordings(&app, a), (vec![first], Some(first)));

    // Recordings of other flights and other tracks are refused.
    let stored = rows(&dir);
    for (flight, id) in [(a, b), (own, first), (a, Uuid::nil())] {
        assert_code(app.choose_recording(flight, id), "flight_invalid");
        assert_code(app.detach_recording(flight, id), "flight_invalid");
        let set = app.set_recording_times(flight, id, None);
        assert_code(set, "flight_invalid");
    }
    let c = waiting(&app, &later(&second(), 4));
    assert_code(app.choose_recording(own, c), "flight_invalid");
    assert_code(app.choose_recording(Uuid::nil(), b), "storage");
    assert_eq!(rows(&dir).len(), stored.len() + 1);
    fs::remove_dir_all(&dir).unwrap();
}

/// They are left out, as if they were not there.
#[test]
fn damaged_flights_are_not_asked_about() {
    let flights = |set| format!("UPDATE flights SET {set} WHERE track_id = ?1");
    let of_flight = |set| format!("UPDATE flight_recordings SET {set} WHERE track_id = ?1");
    let tracks = |set| format!("UPDATE tracks SET {set} WHERE id = ?1");
    let max = i64::MAX;
    let cases = [
        flights("data_json = '{'"),
        flights("launch = 'glide'"),
        flights("active = zeroblob(16)"),
        "DELETE FROM flights WHERE track_id = ?1".to_owned(),
        of_flight("note = 'nonsense'"),
        of_flight("sha256 = x'01'"),
        of_flight("start_ms = 5"),
        of_flight(&format!("start_ms = -{max}, end_ms = {max}")),
        tracks("activity = 'glide'"),
        tracks("activity = 'hike'"),
        tracks("state = 'recording'"),
        tracks("stats_json = '{'"),
        tracks("name = CAST(x'ff' AS TEXT)"),
        "UPDATE track_segments SET activity = CAST(x'ff' AS TEXT) WHERE track_id = ?1".to_owned(),
        "UPDATE track_media SET kind = 'film' WHERE track_id = ?1 AND kind = 'text'".to_owned(),
    ];
    for sql in cases {
        let dir = temp_dir("same-damaged");
        let app = open(&dir);
        let a = imported(&app, &gaggle());
        add_media(&app, a, None, "a.jpg");
        let far = imported(&app, &still(5000, 5600));
        let b = waiting(&app, &second());
        assert_eq!(asked(&app), [(b, a)], "{sql}");
        let sibling = app.add_flight(hand(9000, 9100)).unwrap();
        assert_eq!(raw(&dir).execute(&sql, [a]).unwrap(), 1, "{sql}");
        // It cannot be joined with it any more, and the question goes.
        let late = app.answer_flight_question(b, a, true);
        assert_code(late, "flight_question_changed");
        let own = flight_of_readable(&app, &dir, b);
        assert_eq!(asked(&app), [], "{sql}");
        // Neither other changes nor opening are blocked.
        imported(&app, &still(7000, 7600));
        app.delete_track(far).unwrap();
        app.change_flight(sibling, FlightChange::Hand(hand(9000, 9200)))
            .unwrap();
        drop(app);
        let app = open(&dir);
        assert_eq!(app.export_igc(own).unwrap(), second(), "{sql}");
        fs::remove_dir_all(&dir).unwrap();
    }
}

/// Like [`flight_of`], if other flights may be damaged.
fn flight_of_readable(app: &App, dir: &Path, id: Uuid) -> Uuid {
    let sql = "SELECT track_id FROM flight_recordings WHERE id = ?1 AND waiting = 0";
    let flight = raw(dir).query_row(sql, [id], |row| row.get(0)).unwrap();
    assert_eq!(recordings(app, flight), (vec![id], Some(id)));
    flight
}

#[test]
fn no_still_works_if_the_asked_flight_is_damaged() {
    let dir = temp_dir("same-damaged-no");
    let app = open(&dir);
    let a = imported(&app, &gaggle());
    let b = waiting(&app, &second());
    raw(&dir)
        .execute("UPDATE flights SET launch = 'glide'", [])
        .unwrap();
    let own = app.answer_flight_question(b, a, false).unwrap();
    raw(&dir)
        .execute("UPDATE flights SET launch = NULL", [])
        .unwrap();
    assert_eq!((count_flights(&app), asked(&app)), (2, vec![]));
    assert_eq!(recordings(&app, own).0, [b]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_damaged_waiting_recording_is_left_alone() {
    for set in [
        "damaged = -1",
        "note = 'nonsense'",
        "start_ms = 5",
        "asked = x'01'",
        "start_ms = -9223372036854775807, end_ms = 9223372036854775807",
    ] {
        let dir = temp_dir("same-damaged-waiting");
        let app = open(&dir);
        let a = imported(&app, &gaggle());
        let b = waiting(&app, &second());
        let sql = format!("UPDATE flight_recordings SET {set} WHERE id = ?1");
        assert_eq!(raw(&dir).execute(&sql, [b]).unwrap(), 1);
        // The next one does not wait for it.
        let third = later(&second(), 4);
        let c = waiting(&app, &third);
        assert_eq!(asked(&app), [(c, a)], "{set}");
        app.answer_flight_question(c, a, false).unwrap();
        app.delete_track(a).unwrap();
        drop(app);
        let app = open(&dir);
        assert_eq!((count_flights(&app), asked(&app)), (1, vec![]), "{set}");
        flight_of(&app, c);
        assert_eq!(fs::read(original(&dir, &second())).unwrap(), second());
        let sql = "SELECT waiting FROM flight_recordings WHERE id = ?1";
        let waits: i64 = raw(&dir).query_row(sql, [b], |row| row.get(0)).unwrap();
        assert_eq!(waits, 1, "{set}");
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn a_damaged_shell_without_a_question_blocks_no_other() {
    let dir = temp_dir("same-shell-no-block");
    let app = open(&dir);
    let alone = imported(&app, &still(4 * 3600, 4 * 3600 + 300));
    let shell = imported(&app, &marked());
    app.confirm_flight(shell).unwrap();
    let sql = "UPDATE flights SET launch = 'glide' WHERE track_id = ?1";
    assert_eq!(raw(&dir).execute(sql, [shell]).unwrap(), 1);
    app.delete_track(alone).unwrap();
    assert_eq!(asked(&app), []);
    let own = imported(&app, &still(4 * 3600 + 10, 4 * 3600 + 290));
    assert_eq!(asked(&app), [(id_of(&marked()), own)]);
    fs::remove_dir_all(&dir).unwrap();
}

/// Its values can be read, but a flight with it could not be opened.
#[test]
fn an_unusable_waiting_recording_is_not_applied() {
    let wide = "start_ms = -9223372036854775807, end_ms = 9223372036854775807";
    for set in ["note = 'nonsense'", wide] {
        for answer in [Some(true), Some(false), None] {
            let what = format!("{set} {answer:?}");
            let dir = temp_dir("same-unusable");
            let app = open(&dir);
            let a = imported(&app, &gaggle());
            let b = waiting(&app, &second());
            assert_eq!(asked(&app), [(b, a)]);
            let update = |set: &str| {
                let sql = format!("UPDATE flight_recordings SET {set} WHERE id = ?1");
                assert_eq!(raw(&dir).execute(&sql, [b]).unwrap(), 1);
            };
            update(set);
            let (stored, before) = (rows(&dir), detail(&app, a));
            if let Some(same) = answer {
                let late = app.answer_flight_question(b, a, same);
                assert_code(late, "flight_question_changed");
                assert_eq!(asked(&app), [], "{what}");
                assert_eq!(detail(&app, a), before, "{what}");
                // Only the question is gone.
                let sql = "UPDATE flight_recordings SET asked = ?2 WHERE id = ?1";
                raw(&dir).execute(sql, [b, a]).unwrap();
                assert_eq!(rows(&dir), stored, "{what}");
            } else {
                app.delete_track(a).unwrap();
                assert_eq!((count_flights(&app), asked(&app)), (0, vec![]), "{what}");
                let sql = "SELECT waiting = 1 AND track_id IS NULL AND asked IS NULL
                     FROM flight_recordings WHERE id = ?1";
                let waits = raw(&dir).query_row(sql, [b], |row| row.get(0));
                assert_eq!(waits, Ok(true), "{what}");
            }
            drop(app);
            let app = open(&dir);
            assert_eq!(asked(&app), [], "{what}");

            // It blocks no other, and nothing counts twice without a question.
            let third = later(&second(), 4);
            let flight_now = if answer.is_some() {
                let c = waiting(&app, &third);
                assert_eq!(asked(&app), [(c, a)], "{what}");
                a
            } else {
                imported(&app, &third)
            };
            assert_eq!(count_flights(&app), 1, "{what}");
            detail(&app, flight_now);

            // Once it can be used, it is asked about, whatever was answered.
            update("note = 'detected', start_ms = NULL, end_ms = NULL");
            drop(app);
            let app = open(&dir);
            assert_eq!(asked(&app), [(b, flight_now)], "{what}");
            app.answer_flight_question(b, flight_now, true).unwrap();
            assert_eq!(count_flights(&app), 1, "{what}");
            detail(&app, flight_now);
            fs::remove_dir_all(&dir).unwrap();
        }
    }
}

#[test]
fn an_unusable_recording_does_not_confirm_its_flight() {
    let dir = temp_dir("same-unusable-shell");
    let app = open(&dir);
    let alone = imported(&app, &still(4 * 3600, 4 * 3600 + 300));
    let shell = imported(&app, &marked());
    let id = id_of(&marked());
    let set = |note: &str| {
        let sql = "UPDATE flight_recordings SET note = ?2 WHERE id = ?1";
        let changed = raw(&dir).execute(sql, rusqlite::params![id, note]);
        assert_eq!(changed, Ok(1));
    };
    let confirmed = |app: &App| {
        let flights = app.tours_overview().unwrap().flights;
        flights.iter().find(|f| f.id == shell).unwrap().confirmed
    };
    app.confirm_flight(shell).unwrap();
    for same in [true, false] {
        set("nonsense");
        let late = app.answer_flight_question(id, alone, same);
        assert_code(late, "flight_question_changed");
        assert_eq!((count_flights(&app), asked(&app)), (2, vec![]));
        assert!(!confirmed(&app));
        set("marked_no_takeoff");
        // Anything that settles.
        let other = app.add_flight(hand(0, 60)).unwrap();
        app.delete_track(other).unwrap();
        assert_eq!(asked(&app), [(id, alone)]);
    }
    set("nonsense");
    app.delete_track(alone).unwrap();
    assert!(!confirmed(&app));
    set("marked_no_takeoff");
    drop(app);
    let app = open(&dir);
    assert!(confirmed(&app));
    detail(&app, shell);
    fs::remove_dir_all(&dir).unwrap();
}

/// They would make it impossible to open or delete a flight that is fine.
#[test]
fn damaged_media_are_not_moved_to_another_flight() {
    let dir = temp_dir("same-damaged-media");
    let app = open(&dir);
    let alone = imported(&app, &still(4 * 3600, 4 * 3600 + 300));
    add_media(&app, alone, Some(0), "a.jpg");
    let shell = imported(&app, &marked());
    let id = id_of(&marked());
    add_media(&app, shell, Some(0), "b.jpg");
    app.confirm_flight(shell).unwrap();
    let sql = "UPDATE track_media SET kind = 'film' WHERE track_id = ?1 AND kind = 'text'";
    assert_eq!(raw(&dir).execute(sql, [shell]).unwrap(), 1);
    let (stored, before) = (rows(&dir), detail(&app, alone));
    assert_code(app.answer_flight_question(id, alone, true), "storage");
    assert_eq!(rows(&dir), stored);
    assert_eq!(detail(&app, alone), before);
    assert_eq!(asked(&app), [(id, alone)]);
    assert!(app.media_dir().join("b.jpg").exists());
    assert_eq!(fs::read(original(&dir, &marked())).unwrap(), marked());

    let own = app.answer_flight_question(id, alone, false).unwrap();
    assert_eq!((own, count_flights(&app), asked(&app)), (shell, 2, vec![]));
    let flights = app.tours_overview().unwrap().flights;
    assert!(flights.iter().all(|flight| flight.confirmed));
    // The answer is a change of the flight (it is synchronised), nothing else is.
    let mut after = detail(&app, alone);
    assert_eq!(after.record.rev, before.record.rev + 1);
    after.record.rev = before.record.rev;
    after.record.updated_at_ms = before.record.updated_at_ms;
    assert_eq!(after, before);
    app.delete_track(alone).unwrap();
    assert_eq!(app.export_igc(shell).unwrap(), marked());
    fs::remove_dir_all(&dir).unwrap();
}

/// Its own unconfirmed flight can be damaged, too.
#[test]
fn a_damaged_shell_blocks_nothing() {
    let dir = temp_dir("same-damaged-shell");
    let app = open(&dir);
    let alone = imported(&app, &still(4 * 3600, 4 * 3600 + 300));
    let shell = imported(&app, &marked());
    app.confirm_flight(shell).unwrap();
    assert_eq!(asked(&app), [(id_of(&marked()), alone)]);
    let set = |launch: Option<&str>| {
        let sql = "UPDATE flights SET launch = ?2 WHERE track_id = ?1";
        raw(&dir)
            .execute(sql, rusqlite::params![shell, launch])
            .unwrap();
    };
    set(Some("glide"));
    app.delete_track(alone).unwrap();
    assert_eq!(asked(&app), []);
    imported(&app, &still(5000, 5600));
    set(None);
    assert!(!flight(&app, shell).entry.confirmed);
    drop(app);
    let app = open(&dir);
    assert!(flight(&app, shell).entry.confirmed);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn damaged_times_are_never_applied() {
    let dir = temp_dir("same-damaged-times");
    let app = open(&dir);
    let (a, first, b) = joined(&app);
    let max = i64::MAX;
    for (start, end) in [(-max, max), (max, -max)] {
        let sql = "UPDATE flight_recordings SET start_ms = ?2, end_ms = ?3 WHERE id = ?1";
        raw(&dir)
            .execute(sql, rusqlite::params![b, start, end])
            .unwrap();
        let stored = rows(&dir);
        assert_code(app.choose_recording(a, b), "flight_invalid");
        assert_code(app.detach_recording(a, b), "flight_invalid");
        assert_code(app.detach_recording(a, first), "flight_invalid");
        assert_eq!(rows(&dir), stored);
    }
    // They can be corrected.
    app.set_recording_times(a, b, None).unwrap();
    app.choose_recording(a, b).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

#[derive(Default)]
struct Errors(Mutex<Vec<String>>);

impl core_app::AppListener for Errors {
    fn on_position(&self, _: &core_location::Fix) {}
    fn on_recording(&self, _: &core_app::RecordingStatus) {}
    fn on_source_status(&self, _: &core_location::SourceStatus) {}
    fn on_error(&self, message: &str) {
        self.0.lock().unwrap().push(message.to_owned());
    }
}

/// Either both the change and what follows from it are stored, or neither.
#[test]
fn a_change_and_its_questions_are_one() {
    let dir = temp_dir("same-atomic");
    let app = open(&dir);
    let a = imported(&app, &gaggle());
    let b = waiting(&app, &second());
    let far = app.add_flight(hand(9000, 9100)).unwrap();
    let before = rows(&dir);
    let db = raw(&dir);
    // Refuses what deciding anew has to store.
    db.execute_batch(
        "CREATE TRIGGER refuses BEFORE UPDATE OF asked ON flight_recordings
         WHEN OLD.waiting = 1 BEGIN SELECT RAISE(ABORT, 'expected in this test'); END",
    )
    .unwrap();
    let first = id_of(&gaggle());
    let wide = hand(0, 800);
    assert_code(app.delete_track(a), "storage");
    let times = Some((T0, T0 + 60_000));
    assert_code(app.set_recording_times(a, first, times), "storage");
    assert_code(app.answer_flight_question(b, a, false), "storage");
    assert_code(app.answer_flight_question(b, a, true), "storage");
    assert_eq!(rows(&dir), before);
    assert_eq!(app.export_igc(a).unwrap(), gaggle());
    // A flight by hand that fits better would change the question.
    let exact = questions(&app).remove(0);
    let exact = HandTime {
        start_ms: Some(exact.start_ms),
        duration_s: Some(u32::try_from((exact.end_ms - exact.start_ms) / 1000).unwrap()),
        ..wide
    };
    db.execute_batch("DROP TRIGGER refuses").unwrap();
    app.set_recording_times(a, first, Some((T0 + 200_000, T0 + 700_000)))
        .unwrap();
    assert_eq!(asked(&app), [(b, a)]);
    let before = rows(&dir);
    db.execute_batch(
        "CREATE TRIGGER refuses BEFORE UPDATE OF asked ON flight_recordings
         WHEN OLD.waiting = 1 BEGIN SELECT RAISE(ABORT, 'expected in this test'); END",
    )
    .unwrap();
    assert_code(app.add_flight(exact.clone()), "storage");
    let change = FlightChange::Hand(exact.clone());
    assert_code(app.change_flight(far, change.clone()), "storage");
    assert_eq!(rows(&dir), before);

    // Opening reports the error and goes on.
    raw(&dir)
        .execute("UPDATE flights SET confirmed = 0", [])
        .unwrap();
    drop(app);
    let errors = Arc::new(Errors::default());
    let app = open_with(&dir, errors.clone());
    assert_eq!(errors.0.lock().unwrap().len(), 1);
    raw(&dir)
        .execute("UPDATE flights SET confirmed = 1", [])
        .unwrap();
    assert_eq!(rows(&dir), before);
    db.execute_batch("DROP TRIGGER refuses").unwrap();
    app.change_flight(far, change).unwrap();
    assert_eq!(asked(&app), [(b, far)]);
    let errors = Arc::new(Errors::default());
    drop((app, open_with(&dir, errors.clone())));
    assert!(errors.0.lock().unwrap().is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

//! Flights entered by hand, their fields, the starting value and the overview.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Cursor;
use std::path::Path;

use common::{SIZE, open, position, ramp_routing_dir, temp_dir};
use core_app::{
    App, AppError, FlightChange, FlightDetail, MediaInput, StartValue, ToursOverview, TrackDetail,
};
use core_storage::{FlightFields, HandTime, Launch, MediaKind, MediaSource};
use core_track::Activity;
use exif::experimental::Writer;
use exif::{Field, In, Rational, Tag, Value};
use uuid::Uuid;

const DAY: &str = "2026-11-08";
/// 2026-11-08 12:00:00 UTC.
const NOON: i64 = 1_794_139_200_000;

/// 10 s hiking, then 10 s by mountain bike.
const TOUR: &str = r#"<gpx><trk><name>Runde</name><type>hike</type>
<trkseg><trkpt lat="45.5" lon="-20"><time>2026-11-01T10:00:00Z</time></trkpt>
<trkpt lat="45.5001" lon="-20"><time>2026-11-01T10:00:10Z</time></trkpt></trkseg>
<trkseg><trkpt lat="45.5002" lon="-20"><time>2026-11-01T10:01:00Z</time></trkpt>
<trkpt lat="45.5003" lon="-20"><time>2026-11-01T10:01:10Z</time></trkpt></trkseg>
</trk></gpx>"#;

fn hand(date: &str) -> HandTime {
    HandTime {
        date: date.into(),
        start_ms: None,
        duration_s: None,
    }
}

fn detail(app: &App, id: Uuid) -> (TrackDetail, FlightDetail) {
    let detail = app.track_detail(id).unwrap();
    let flight = detail.flight.clone().expect("a flight");
    (detail, flight)
}

fn fields(app: &App, id: Uuid) -> FlightFields {
    detail(app, id).1.fields
}

fn change(app: &App, id: Uuid, change: FlightChange) {
    app.change_flight(id, change).unwrap();
}

fn assert_invalid<T: std::fmt::Debug>(result: Result<T, AppError>, what: &str) {
    let error = result.expect_err(what);
    assert_eq!(error.code(), "flight_invalid", "{what}: {error}");
}

#[test]
fn a_flight_needs_only_a_date() {
    let dir = temp_dir("flights-date");
    let app = open(&dir);
    let wrong = |date: &str, duration_s| HandTime {
        duration_s,
        ..hand(date)
    };
    let refused = [
        wrong("2026-02-30", None),
        wrong("", None),
        wrong("2026-11-8", None),
        wrong("2026-+1-08", None),
        wrong("08.11.2026", None),
        wrong("2026-11-08T10", None),
        wrong("2026-1ä-8", None),
        wrong(DAY, Some(0)),
        wrong(DAY, Some(86_401)),
    ];
    for hand in &refused {
        assert_invalid(app.add_flight(hand.clone()), &format!("{hand:?}"));
    }
    assert_eq!(app.tours_overview().unwrap(), ToursOverview::default());

    let id = app.add_flight(hand(DAY)).unwrap();
    let (track, flight) = detail(&app, id);
    assert_eq!(flight.entry.id, id);
    assert_eq!(flight.entry.start_ms, None);
    assert_eq!(flight.entry.duration_s, None);
    assert_eq!(flight.entry.date.as_deref(), Some(DAY));
    assert!(!flight.entry.has_track);
    assert!(flight.entry.confirmed);
    assert!(flight.by_hand);
    assert_eq!(flight.hand, Some(hand(DAY)));
    assert!(flight.recordings.is_empty() && flight.profile.is_empty());
    assert_eq!(flight.data, None);
    assert_eq!(track.record.activity, Activity::Flight);
    assert!(track.line.is_empty() && track.sections.is_empty());
    assert_eq!(track.dem_stats, None);
    assert_eq!(app.list_tracks().unwrap(), [track.record]);

    // With a time of day and the longest duration; leap days exist.
    let timed = HandTime {
        start_ms: Some(NOON),
        duration_s: Some(86_400),
        ..hand("2028-02-29")
    };
    change(&app, id, FlightChange::Hand(timed.clone()));
    let (_, flight) = detail(&app, id);
    assert_eq!(flight.entry.start_ms, Some(NOON));
    assert_eq!(flight.entry.duration_s, Some(86_400));
    assert_eq!(flight.entry.date.as_deref(), Some("2028-02-29"));
    for hand in refused {
        let what = format!("{hand:?}");
        assert_invalid(app.change_flight(id, FlightChange::Hand(hand)), &what);
    }
    assert_eq!(detail(&app, id).1.hand, Some(timed));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The fixture JPEG taken on [`DAY`] at noon UTC, at 45.5° N, 20° W if `gps`.
fn jpeg(gps: bool) -> Vec<u8> {
    let plain =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/tours/src/a.jpg"))
            .unwrap();
    let ascii = |s: &str| Value::Ascii(vec![s.as_bytes().to_vec()]);
    let dms = |d, m| Value::Rational([d, m, 0].map(|num| Rational { num, denom: 1 }).to_vec());
    let mut values = vec![
        (Tag::DateTimeOriginal, ascii("2026:11:08 12:00:00")),
        (Tag::OffsetTimeOriginal, ascii("+00:00")),
    ];
    if gps {
        values.extend([
            (Tag::GPSLatitudeRef, ascii("N")),
            (Tag::GPSLatitude, dms(45, 30)),
            (Tag::GPSLongitudeRef, ascii("W")),
            (Tag::GPSLongitude, dms(20, 0)),
        ]);
    }
    let fields: Vec<Field> = values
        .into_iter()
        .map(|(tag, value)| Field {
            tag,
            ifd_num: In::PRIMARY,
            value,
        })
        .collect();
    let mut writer = Writer::new();
    for field in &fields {
        writer.push_field(field);
    }
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, false).unwrap();
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(tiff.into_inner());
    let mut out = plain[..2].to_vec();
    out.extend([0xFF, 0xE1]);
    out.extend(((app1.len() + 2) as u16).to_be_bytes());
    out.extend(app1);
    out.extend(&plain[2..]);
    out
}

#[test]
fn flights_without_track_have_photos_and_notes() {
    let dir = temp_dir("flights-media");
    let app = open(&dir);
    let id = app.add_flight(hand(DAY)).unwrap();
    let mut added = Vec::new();
    for (name, gps) in [("gps.jpg", true), ("plain.jpg", false)] {
        let source = dir.join(name);
        std::fs::write(&source, jpeg(gps)).unwrap();
        let photo = app.add_photo_file(id, &source, 0).unwrap();
        assert_eq!(photo.record.time_ms, Some(NOON), "{name}");
        assert_eq!(photo.section, None, "{name}");
        let place = photo.record.lat.zip(photo.record.lon);
        assert_eq!(place, gps.then_some((45.5, -20.0)), "{name}");
        added.push(photo);
    }
    let note = MediaInput {
        kind: MediaKind::Text,
        source: MediaSource::Typed,
        file: None,
        text: Some("Ruhige Luft".into()),
        time_ms: None,
        lat: None,
        lon: None,
    };
    added.push(app.add_track_media(id, None, note).unwrap());

    let media = detail(&app, id).0.media;
    assert_eq!(media.len(), 3);
    assert!(added.iter().all(|medium| media.contains(medium)));
    let files = || std::fs::read_dir(app.media_dir()).unwrap().count();
    assert_eq!(files(), 2);

    app.delete_track(id).unwrap();
    assert_eq!(files(), 0);
    assert_eq!(app.tours_overview().unwrap(), ToursOverview::default());
    assert!(app.track_detail(id).is_err());
    assert!(
        app.change_flight(id, FlightChange::Pilot("Alex".into()))
            .is_err()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn fields_are_prefilled_once() {
    let dir = temp_dir("flights-prefilled");
    let app = open(&dir);
    let a = app.add_flight(hand(DAY)).unwrap();
    assert_eq!(fields(&app, a), FlightFields::default());
    change(&app, a, FlightChange::Pilot("Alex".into()));
    change(&app, a, FlightChange::Glider("Schirm 1".into()));
    change(&app, a, FlightChange::Launch(Some(Launch::Hill)));
    change(&app, a, FlightChange::TakeoffSite("Sonnenkopf".into()));
    change(&app, a, FlightChange::LandingSite("Wiese".into()));
    let of_a = fields(&app, a);

    let b = app.add_flight(hand("2026-11-09")).unwrap();
    let taken = FlightFields {
        takeoff_site: None,
        landing_site: None,
        ..of_a.clone()
    };
    assert_eq!(fields(&app, b), taken);
    assert_eq!(taken.launch, Some(Launch::Hill));

    change(&app, b, FlightChange::Glider("Schirm 2".into()));
    change(&app, b, FlightChange::Launch(Some(Launch::Winch)));
    assert_eq!(fields(&app, a), of_a);

    change(&app, a, FlightChange::Pilot("Alex B.".into()));
    let c = app.add_flight(hand("2026-11-10")).unwrap();
    let taken = FlightFields {
        pilot: Some("Alex B.".into()),
        ..taken
    };
    assert_eq!(fields(&app, c), taken);

    // A new name is an edit, too.
    app.rename_track(b, "Abgleiter").unwrap();
    let d = app.add_flight(hand("2026-11-11")).unwrap();
    assert_eq!(fields(&app, d).launch, Some(Launch::Winch));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn one_change_leaves_the_rest() {
    let dir = temp_dir("flights-change");
    let app = open(&dir);
    let id = app.add_flight(hand(DAY)).unwrap();
    change(&app, id, FlightChange::Pilot(" Alex ".into()));
    change(&app, id, FlightChange::TakeoffSite("Sonnenkopf".into()));
    let (_, flight) = detail(&app, id);
    assert_eq!(flight.fields.pilot.as_deref(), Some("Alex"));
    assert_eq!(flight.fields.takeoff_site.as_deref(), Some("Sonnenkopf"));
    assert_eq!(flight.entry.takeoff_site.as_deref(), Some("Sonnenkopf"));
    assert_eq!(flight.hand, Some(hand(DAY)));

    change(&app, id, FlightChange::Pilot(String::new()));
    let expected = FlightFields {
        takeoff_site: Some("Sonnenkopf".into()),
        ..FlightFields::default()
    };
    assert_eq!(fields(&app, id), expected);

    let launches = [
        (
            Some(Launch::Other(" Gummiseil ".into())),
            Some(Launch::Other("Gummiseil".into())),
        ),
        (Some(Launch::Other(" \n".into())), None),
        (Some(Launch::Winch), Some(Launch::Winch)),
        (None, None),
    ];
    for (entered, stored) in launches {
        change(&app, id, FlightChange::Launch(entered));
        assert_eq!(fields(&app, id).launch, stored);
    }
    assert_eq!(fields(&app, id), expected);

    let tour = app.import_gpx(TOUR, None).unwrap().remove(0).id;
    let pilot = || FlightChange::Pilot("Alex".into());
    assert_invalid(app.change_flight(tour, pilot()), "a tour");
    let missing = app.change_flight(Uuid::nil(), pilot()).unwrap_err();
    assert_eq!(missing.code(), "storage");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn overview_has_everything() {
    let dir = temp_dir("flights-overview");
    let app = open(&dir);
    assert_eq!(app.tours_overview().unwrap(), ToursOverview::default());
    let tour = app.import_gpx(TOUR, None).unwrap().remove(0).id;
    app.set_section_activity(tour, 1, Activity::Mtb).unwrap();
    let flight = app.add_flight(hand(DAY)).unwrap();
    let start_value = StartValue {
        flights: 10,
        minutes: Some(150),
    };
    app.set_start_value(start_value).unwrap();
    for (flights, minutes) in [(100_001, None), (0, Some(6_000_001))] {
        let value = StartValue { flights, minutes };
        assert_invalid(app.set_start_value(value), &format!("{value:?}"));
    }

    let overview = app.tours_overview().unwrap();
    assert_eq!(overview.tracks, app.list_tracks().unwrap());
    assert_eq!(overview.tracks.len(), 2);
    assert_eq!(overview.activities.len(), 2);
    assert_eq!(overview.activities[&tour], [Activity::Hike, Activity::Mtb]);
    assert_eq!(overview.activities[&flight], [Activity::Flight]);
    assert_eq!(overview.flights, [detail(&app, flight).1.entry]);
    assert!(overview.questions.is_empty());
    assert_eq!(overview.start_value, start_value);
    assert_eq!(app.track_detail(tour).unwrap().flight, None);

    drop(app);
    let app = open(&dir);
    assert_eq!(app.tours_overview().unwrap(), overview);
    let largest = StartValue {
        flights: 100_000,
        minutes: Some(6_000_000),
    };
    app.set_start_value(largest).unwrap();
    assert_eq!(app.tours_overview().unwrap().start_value, largest);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_flight_has_no_gpx() {
    let dir = temp_dir("flights-gpx");
    let app = open(&dir);
    let flight = app.add_flight(hand(DAY)).unwrap();
    let error = app.export_gpx(flight).unwrap_err();
    assert_eq!(error.code(), "flight_activity");
    let tour = app.import_gpx(TOUR, None).unwrap().remove(0).id;
    assert!(app.export_gpx(tour).unwrap().contains("Runde"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn flights_take_no_elevation_from_the_terrain() {
    let dir = ramp_routing_dir("flights-terrain");
    let app = open(&dir);
    let middle = SIZE as f64 / 2.0;
    let points: String = [middle, middle + 4.0]
        .map(|col| {
            let p = position(col, middle);
            format!(r#"<trkpt lat="{}" lon="{}"/>"#, p.lat, p.lon)
        })
        .concat();
    let gpx = format!("<gpx><trk><type>hike</type><trkseg>{points}</trkseg></trk></gpx>");
    let id = app.import_gpx(&gpx, None).unwrap().remove(0).id;
    assert!(app.track_detail(id).unwrap().dem_stats.is_some());

    let raw = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    raw.execute("UPDATE tracks SET activity = 'flight'", [])
        .unwrap();
    assert_eq!(app.track_detail(id).unwrap().dem_stats, None);
    std::fs::remove_dir_all(&dir).unwrap();
}

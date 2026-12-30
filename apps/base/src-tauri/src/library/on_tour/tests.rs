use std::fmt::Write;
use std::fs;
use std::time::{Duration, Instant};

use jiff::civil::DateTime;
use rusqlite::{Connection, params};
use serde_json::json;

use super::super::find::tests::Setup;
use super::*;
use crate::account::tests::ALEX;
use crate::books::tests::{PASSWORD, Place, code, json_of};

/// At this distance beside the line of the tours here, which goes to the north.
fn beside(metres: f64) -> Option<[f64; 2]> {
    let degree = 111_195.0 * 10.05_f64.to_radians().cos();
    Some([10.05, 20.0 + metres / degree])
}

fn berlin() -> TimeZone {
    TimeZone::get("Europe/Berlin").unwrap()
}

/// As the library keeps the time that a camera showed.
fn shown(time: &str) -> i64 {
    let time: DateTime = time.parse().unwrap();
    let time = TimeZone::UTC.to_timestamp(time).unwrap();
    time.as_millisecond()
}

/// A photo of a folder: its number, when it was taken, and where.
struct Shot {
    id: u128,
    time: i64,
    day_only: bool,
    place: Option<[f64; 2]>,
}

fn shot(id: u128, time: &str, place: Option<[f64; 2]>) -> Shot {
    Shot {
        id,
        time: shown(time),
        day_only: false,
        place,
    }
}

/// Enters photos of a folder; none of the files is there.
fn enter(s: &Setup, owner: Option<Uuid>, shots: &[Shot]) {
    let library = s.place.photos.library().unwrap();
    let path = s.folders.with(&Uuid::now_v7().to_string(), &[]);
    let folder = library.add_folder(owner, &path).unwrap();
    let owner = owner.map_or_else(Vec::new, |user| user.as_bytes().to_vec());
    let mut conn = Connection::open(s.place.dir.join("photos.sqlite")).unwrap();
    let tx = conn.transaction().unwrap();
    for shot in shots {
        let (id, [lat, lon]) = (
            Uuid::from_u128(shot.id),
            shot.place.map_or([None; 2], |p| p.map(Some)),
        );
        let print = id.as_bytes().repeat(2);
        tx.execute(
            "INSERT INTO photos VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, owner, print, shot.time, shot.day_only, lat, lon],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO files VALUES (?1, ?2, 1, 1, ?3, 0)",
            params![folder, format!("{}.jpg", shot.id).as_bytes(), id],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    // Written past the library, which does not count it.
    s.place.photos.forget_found();
}

/// A tour from 10.0 to 10.1 north; begin and end in UTC.
fn tour(s: &Setup, begin: &str, end: &str) -> Uuid {
    let gpx = format!(
        r#"<gpx version="1.1" creator="t"><trk><name>Seeweg</name><type>hiking</type><trkseg>
        <trkpt lat="10.0" lon="20.0"><time>{begin}</time></trkpt>
        <trkpt lat="10.1" lon="20.0"><time>{end}</time></trkpt>
        </trkseg></trk></gpx>"#
    );
    s.place.app.import_gpx(&gpx, None).unwrap()[0].id
}

fn on(s: &Setup, tour: Uuid) -> Vec<FolderPhoto> {
    let photos = s.place.photos.on_tour(&s.place.app, tour, &berlin());
    photos.unwrap()
}

/// The numbers of the photos on the tour, in their order.
fn ids(s: &Setup, tour: Uuid) -> Vec<u128> {
    on(s, tour).iter().map(|photo| photo.id.as_u128()).collect()
}

#[test]
fn summer_and_winter_have_the_same_limits() {
    for (day, utc) in [("2023-07-14", 8), ("2023-01-14", 9)] {
        let s = Setup::new();
        // From 10 to 12 by the clock there.
        let tour = tour(
            &s,
            &format!("{day}T{utc:02}:00:00Z"),
            &format!("{day}T{:02}:00:00Z", utc + 2),
        );
        let at = |id, clock: &str, place| shot(id, &format!("{day}T{clock}"), place);
        let shots = [
            at(1, "09:44:59", None),
            at(2, "09:45:00", None),
            at(3, "12:15:00", None),
            at(4, "12:15:01", None),
            at(5, "08:29:59", beside(500.0)),
            at(6, "08:30:00", beside(500.0)),
            at(7, "13:30:00", beside(500.0)),
            at(8, "13:30:01", beside(500.0)),
            at(9, "11:00:00", beside(1500.0)),
            at(10, "11:00:00", beside(990.0)),
            // The same clock on another day.
            shot(11, "2023-07-15T11:00:00", None),
        ];
        enter(&s, None, &shots);
        assert_eq!(ids(&s, tour), [6, 2, 10, 3, 7], "{day}");
    }
}

#[test]
fn a_photo_without_a_place_is_where_the_tour_was() {
    let s = Setup::new();
    let tour = tour(&s, "2023-07-14T08:00:00Z", "2023-07-14T10:00:00Z");
    let shots = [
        shot(1, "2023-07-14T09:50:00", None),
        shot(2, "2023-07-14T10:30:00", None),
        shot(3, "2023-07-14T11:00:00", beside(500.0)),
        shot(4, "2023-07-14T12:10:00", None),
    ];
    enter(&s, None, &shots);
    let found = on(&s, tour);
    let places: Vec<_> = found
        .iter()
        .map(|p| (p.lat.unwrap(), p.lon.unwrap()))
        .collect();
    assert_eq!((places[0], places[3]), ((10.0, 20.0), (10.1, 20.0)));
    assert!((places[1].0 - 10.025).abs() < 1e-9, "{}", places[1].0);
    assert_eq!(beside(500.0), Some([places[2].0, places[2].1]));
    assert_eq!(
        json_of(&found[0]),
        json!({
            "id": Uuid::from_u128(1),
            // 7:50 in UTC.
            "time_ms": shown("2023-07-14T07:50:00"),
            "lat": 10.0, "lon": 20.0, "section": 0,
        })
    );
}

#[test]
fn photos_come_by_time_and_then_by_id() {
    let s = Setup::new();
    let tour = tour(&s, "2023-07-14T08:00:00Z", "2023-07-14T10:00:00Z");
    let shots = [
        shot(7, "2023-07-14T11:00:00", None),
        shot(3, "2023-07-14T11:00:00", beside(10.0)),
        shot(9, "2023-07-14T10:00:00", None),
        shot(5, "2023-07-14T11:00:00", None),
    ];
    enter(&s, None, &shots);
    assert_eq!(ids(&s, tour), [9, 3, 5, 7]);
}

#[test]
fn a_photo_of_which_only_the_day_is_known_is_on_no_tour() {
    let s = Setup::new();
    let tour = tour(&s, "2023-07-13T22:05:00Z", "2023-07-14T01:00:00Z");
    let mut day = shot(1, "2023-07-14T00:00:00", None);
    day.day_only = true;
    enter(&s, None, &[day, shot(2, "2023-07-14T00:00:00", None)]);
    assert_eq!(ids(&s, tour), [2]);
}

#[test]
fn a_photo_between_two_tours_is_in_both() {
    let s = Setup::new();
    let first = tour(&s, "2023-07-14T08:00:00Z", "2023-07-14T10:00:00Z");
    let second = tour(&s, "2023-07-14T10:20:00Z", "2023-07-14T11:00:00Z");
    enter(&s, None, &[shot(1, "2023-07-14T12:10:00", None)]);
    assert_eq!((ids(&s, first), ids(&s, second)), (vec![1], vec![1]));
}

/// In this night the clock goes from 2 to 3, at 1 in UTC.
#[test]
fn the_limits_hold_where_an_hour_is_left_out() {
    let s = Setup::new();
    let across = tour(&s, "2023-03-26T00:50:00Z", "2023-03-26T01:30:00Z");
    // Begins at 3:05.
    let after = tour(&s, "2023-03-26T01:05:00Z", "2023-03-26T02:00:00Z");
    let shots = [
        shot(1, "2023-03-26T01:34:59", None),
        shot(2, "2023-03-26T01:35:00", None),
        shot(3, "2023-03-26T01:50:00", None),
        shot(4, "2023-03-26T03:45:00", None),
        shot(5, "2023-03-26T03:45:01", None),
    ];
    enter(&s, None, &shots);
    assert_eq!(ids(&s, across), [2, 3, 4]);
    assert_eq!(ids(&s, after), [3, 4, 5]);
    assert_eq!(on(&s, across)[2].time_ms, shown("2023-03-26T01:45:00"));
}

/// In this night the clock goes from 3 back to 2, at 1 in UTC.
#[test]
fn the_limits_hold_where_an_hour_is_there_twice() {
    let s = Setup::new();
    // From 2:30 to 2:10, so the clock ends before it began.
    let across = tour(&s, "2023-10-29T00:30:00Z", "2023-10-29T01:10:00Z");
    // From 2:20 to 2:40, when the clock shows it for the second time.
    let second = tour(&s, "2023-10-29T01:20:00Z", "2023-10-29T01:40:00Z");
    let shots = [
        shot(1, "2023-10-29T01:59:59", None),
        shot(2, "2023-10-29T02:05:00", None),
        shot(3, "2023-10-29T02:20:00", None),
        shot(4, "2023-10-29T02:50:00", None),
        shot(5, "2023-10-29T03:00:00", None),
    ];
    enter(&s, None, &shots);
    // 2:20 is within the limits both times: the earlier one counts.
    assert_eq!(ids(&s, across), [3, 4, 2]);
    assert_eq!(on(&s, across)[0].time_ms, shown("2023-10-29T00:20:00"));
    // The earlier 2:20 would be an hour before the tour.
    assert_eq!(ids(&s, second), [2, 3, 4]);
    assert_eq!(on(&s, second)[1].time_ms, shown("2023-10-29T01:20:00"));
}

/// Two photos of a folder, taken at 11:00 and at 11:01 of 2023-07-14.
fn two_photos(s: &Setup) -> [std::path::PathBuf; 2] {
    let (_, path) = s.folder("a", &["Emma.jpg", "Oma.jpg"]);
    let files = ["Emma.jpg", "Oma.jpg"].map(|name| path.join(name));
    let conn = Connection::open(s.place.dir.join("photos.sqlite")).unwrap();
    for (n, file) in files.iter().enumerate() {
        let time = shown("2023-07-14T11:00:00") + n as i64 * 60_000;
        let changed = conn.execute(
            "UPDATE photos SET local_ms = ?1, day_only = 0 WHERE id = ?2",
            params![time, s.id(file)],
        );
        assert_eq!(changed.unwrap(), 1);
    }
    s.place.photos.forget_found();
    files
}

#[test]
fn a_photo_that_a_tour_has_is_not_there_again() {
    let s = Setup::new();
    let here = tour(&s, "2023-07-14T08:00:00Z", "2023-07-14T10:00:00Z");
    let files = two_photos(&s);
    let [emma, oma] = files.each_ref().map(|file| s.id(file).as_u128());
    assert_eq!(ids(&s, here), [emma, oma]);

    // Of the tour itself also if nobody has read its photo yet.
    let own = s.place.app.add_photo_file(here, &files[0], 0).unwrap();
    assert_eq!(ids(&s, here), [oma]);
    s.hand_over();
    assert_eq!(ids(&s, here), [oma]);

    // Of any other tour, also if its file is not here.
    let other = s
        .place
        .app
        .add_photo_file(s.place.tour, &files[1], 0)
        .unwrap();
    s.hand_over();
    assert!(ids(&s, here).is_empty());
    for photo in [own.record.id, other.record.id] {
        fs::remove_file(s.place.app.photo_file(photo).unwrap()).unwrap();
    }
    s.place.photos.forget_found();
    assert!(ids(&s, here).is_empty());

    for photo in [own.record.id, other.record.id] {
        s.place.app.delete_media(photo).unwrap();
    }
    assert_eq!(ids(&s, here), [emma, oma]);
}

#[test]
fn a_flight_does_not_show_its_own_photos_again() {
    let s = Setup::new();
    let flight = tour(&s, "2023-07-14T08:00:00Z", "2023-07-14T10:00:00Z");
    let conn = Connection::open(s.place.dir.join("outdoor.sqlite")).unwrap();
    let sql = "UPDATE tracks SET activity = 'flight' WHERE id = ?1";
    assert_eq!(conn.execute(sql, [flight]).unwrap(), 1);
    let files = two_photos(&s);
    s.place.app.add_photo_file(flight, &files[0], 0).unwrap();
    s.hand_over();
    assert_eq!(ids(&s, flight), [s.id(&files[1]).as_u128()]);
}

#[test]
fn an_account_sees_only_its_own() {
    let (place, accounts) = Place::signed_in("library-on-tour");
    let s = Setup {
        accounts,
        ..Setup::of(place)
    };
    let tour = tour(&s, "2023-07-14T08:00:00Z", "2023-07-14T10:00:00Z");
    let kim = Some(Uuid::from_u128(0xb2));
    enter(&s, Some(ALEX), &[shot(1, "2023-07-14T11:00:00", None)]);
    enter(&s, kim, &[shot(2, "2023-07-14T11:00:00", None)]);
    assert_eq!(ids(&s, tour), [1]);

    // The account goes while it is computed.
    let (app, photos) = (&s.place.app, &s.place.photos);
    let late = photos.on_tour_while(app, tour, &berlin(), || s.switch(|app| app.lock()));
    assert_eq!(late.err().unwrap().code, "busy");
    // Nobody is signed in.
    assert!(ids(&s, tour).is_empty());
    s.switch(|app| app.unlock(ALEX, PASSWORD));
    assert_eq!(ids(&s, tour), [1]);
    fs::remove_dir_all(&s.place.dir).unwrap();
}

#[test]
fn without_a_library_there_are_none() {
    let mut s = Setup::new();
    let tour = tour(&s, "2023-07-14T08:00:00Z", "2023-07-14T10:00:00Z");
    // Without a folder.
    assert!(ids(&s, tour).is_empty());
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("photos.sqlite"), b"no database".repeat(100)).unwrap();
    s.place.photos = Photos::open(dir.path());
    assert!(ids(&s, tour).is_empty());
}

#[test]
fn a_tour_without_times_has_none_and_one_that_is_gone_is_not_found() {
    let s = Setup::new();
    enter(&s, None, &[shot(1, "2023-07-14T11:00:00", beside(0.0))]);
    let gpx = r#"<gpx version="1.1" creator="t"><trk><type>hiking</type><trkseg>
        <trkpt lat="10.0" lon="20.0"/><trkpt lat="10.1" lon="20.0"/></trkseg></trk></gpx>"#;
    let untimed = s.place.app.import_gpx(gpx, None).unwrap()[0].id;
    assert!(ids(&s, untimed).is_empty());
    let gone = Uuid::from_u128(5);
    let gone = s.place.photos.on_tour(&s.place.app, gone, &berlin());
    assert_eq!(code(gone.map(|_| ())), "not_found");
}

/// `cargo test --release -p zerogrid-base forty_thousand -- --ignored --nocapture`.
#[test]
#[ignore = "takes a while; for the release build"]
fn forty_thousand_photos_and_a_long_tour_take_a_moment() {
    const POINTS: i32 = 12_000;
    const ON_IT: i64 = 4_000;
    let s = Setup::new();
    let begin = shown("2023-07-14T06:00:00");
    // Ten hours, to and fro, so that the line is often near.
    let point = |n: i32| {
        let along = f64::from((n % 4_000 - 2_000).abs()) * 1e-4;
        (10.0 + along, 20.0 + f64::from(n) * 1e-6)
    };
    let mut gpx = r#"<gpx version="1.1" creator="t"><trk><type>hiking</type><trkseg>"#.to_owned();
    for n in 0..POINTS {
        let (lat, lon) = point(n);
        let time = jiff::Timestamp::from_millisecond(begin + i64::from(n) * 3_000).unwrap();
        write!(
            gpx,
            r#"<trkpt lat="{lat}" lon="{lon}"><time>{time}</time></trkpt>"#
        )
        .unwrap();
    }
    gpx += "</trkseg></trk></gpx>";
    let tour = s.place.app.import_gpx(&gpx, None).unwrap()[0].id;
    // One in ten on the day of the tour, the others over ten years. Of those on it a
    // third has no place, a third is near, and a third far away.
    let shots: Vec<Shot> = (0..40_000)
        .map(|n: i64| {
            let time = match n < ON_IT {
                true => begin + 2 * 3_600_000 + n * 9_000,
                false => begin - n * 9_000_000,
            };
            let (lat, lon) = point((n * 3) as i32 % POINTS);
            let place = [None, Some([lat, lon + 0.008]), Some([lat, lon + 0.05])];
            Shot {
                id: n as u128 + 1,
                time,
                day_only: false,
                place: place[n as usize % 3],
            }
        })
        .collect();
    enter(&s, None, &shots);
    let mut most = Duration::ZERO;
    for _ in 0..5 {
        s.place.photos.forget_found();
        let began = Instant::now();
        s.place.photos.all(&s.place.app, &berlin()).unwrap();
        let of_library = began.elapsed();
        let began = Instant::now();
        let found = on(&s, tour).len();
        let took = began.elapsed();
        println!("the photos {of_library:.0?}, those on the tour {took:.0?}: {found}");
        assert_eq!(found, 2_667);
        most = most.max(took);
    }
    assert!(most <= Duration::from_millis(200), "{most:?}");
}

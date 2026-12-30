use std::path::PathBuf;
use std::sync::Arc;

use core_location::{Fix, SourceStatus};
use core_storage::{AccountRow, StorageError, SyncFile};
use core_track::{Segment, SegmentReason, TrackPoint};

use super::*;
use crate::{AppListener, RecordingStatus};
use core_sync::items::ROLE_POINTS;

struct Quiet;
impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

fn new_app(name: &str) -> (App, PathBuf) {
    let dir = std::env::temp_dir().join(format!("core-app-path-{name}-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).unwrap();
    let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
    (app, dir)
}

/// Metres to degrees of latitude, and of longitude at the equator.
fn degrees(metres: f64) -> f64 {
    metres / M_PER_DEG
}

/// Time in seconds, latitude and longitude of each point.
type Points<'a> = &'a [(Option<i64>, f64, f64)];

fn path(sections: &[Points]) -> TourPath {
    let segment = |points: &Points| Segment {
        points: points
            .iter()
            .map(|(seconds, lat, lon)| TrackPoint {
                lat: *lat,
                lon: *lon,
                ele: None,
                time_ms: seconds.map(|seconds| seconds * 1000),
                h_accuracy_m: None,
                speed_mps: None,
            })
            .collect(),
        activity: None,
        reason: SegmentReason::default(),
    };
    let track = Track {
        name: None,
        activity: None,
        segments: sections.iter().map(segment).collect(),
    };
    let ids = (1..=sections.len() as u128).map(Uuid::from_u128).collect();
    TourPath::new(&track, ids)
}

#[test]
fn a_place_beside_a_long_straight_line_is_near() {
    // To the east on the equator, and to the north where a degree of longitude is short.
    let east = path(&[&[(None, 0.0, 20.0), (None, 0.0, 20.0 + degrees(5000.0))]]);
    let middle = 20.0 + degrees(2500.0);
    assert!(east.is_near(degrees(900.0), middle, 1000.0));
    assert!(!east.is_near(degrees(1100.0), middle, 1000.0));
    assert!(east.is_near(degrees(-900.0), middle, 1000.0));

    let north = path(&[&[(None, 60.0, 20.0), (None, 60.0 + degrees(5000.0), 20.0)]]);
    let lat = 60.0 + degrees(2500.0);
    let beside = |metres: f64| 20.0 + degrees(metres) / lat.to_radians().cos();
    assert!(north.is_near(lat, beside(900.0), 1000.0));
    assert!(!north.is_near(lat, beside(1100.0), 1000.0));
    // Before the first point and after the last one the line does not go on.
    assert!(north.is_near(60.0 - degrees(900.0), 20.0, 1000.0));
    assert!(!north.is_near(60.0 - degrees(1100.0), 20.0, 1000.0));
    assert!(!north.is_near(60.0 + degrees(6100.0), 20.0, 1000.0));
}

#[test]
fn every_line_of_a_long_section_counts() {
    // Points 100 m apart, more than one box holds: also from box to box.
    let points: Vec<_> = (0..500)
        .map(|n| (None, 0.0, degrees(f64::from(n) * 100.0)))
        .collect();
    let long = path(&[&points]);
    for n in 0..499 {
        let lon = degrees((f64::from(n) + 0.5) * 100.0);
        assert!(long.is_near(degrees(1.0), lon, 2.0), "{n}");
        assert!(!long.is_near(degrees(3.0), lon, 2.0), "{n}");
    }
}

#[test]
fn gaps_between_sections_are_no_line() {
    let (a, b) = (degrees(5000.0), degrees(10_000.0));
    let gap = path(&[
        &[(None, 0.0, 0.0), (None, 0.0, 10.0 * degrees(1.0))],
        &[],
        &[(None, 0.0, b)],
    ]);
    assert!(!gap.is_near(0.0, a, 1000.0));
    // A section of one point is a place.
    assert!(gap.is_near(degrees(900.0), b, 1000.0));
    assert!(!path(&[]).is_near(0.0, 0.0, 1000.0));
}

#[test]
fn a_tour_stands_still_before_its_begin_and_after_its_end() {
    let tour = path(&[
        &[
            (None, 1.0, 1.0),
            (Some(100), 10.0, 20.0),
            (Some(200), 11.0, 22.0),
        ],
        &[(None, 2.0, 2.0)],
        &[(Some(300), 12.0, 24.0), (Some(400), 13.0, 26.0)],
    ]);
    assert_eq!(tour.span(), Some((100_000, 400_000)));
    assert_eq!(tour.position_at(150_000), Some((10.5, 21.0)));
    assert_eq!(tour.position_at(250_000), Some((11.5, 23.0)));
    assert_eq!(tour.position_at(1000), Some((10.0, 20.0)));
    assert_eq!(tour.position_at(900_000), Some((13.0, 26.0)));

    let sections = [1000, 100_000, 250_000, 300_000, 900_000].map(|ms| tour.section_at(ms));
    assert_eq!(sections, [Some(0), Some(0), Some(0), Some(2), Some(2)]);
}

#[test]
fn a_wrong_time_moves_nobody() {
    const HOUR: i64 = 3600;
    let years = 9 * 365 * 24 * HOUR;
    let tour = path(&[&[
        // Of a clock that went wrong, before and after the others.
        (Some(years), 10.0, 20.0),
        (Some(100 * HOUR), 10.0, 20.0),
        (Some(-years), 10.5, 20.0),
        (Some(101 * HOUR), 11.0, 20.0),
        (Some(111 * HOUR), 12.0, 20.0),
    ]]);
    assert_eq!(tour.span(), Some((-years * 1000, years * 1000)));
    let ms = |hours: i64| hours * HOUR * 1000;
    let stretches: Vec<_> = tour.stretches().collect();
    let alone = |time: i64| (time * 1000, time * 1000);
    // A pause of hours is part of the tour.
    let whole = [alone(-years), (ms(100), ms(111)), alone(years)];
    assert_eq!(stretches, whole);
    let half = ms(100) + ms(1) / 2;
    assert_eq!(tour.position_at(half), Some((10.5, 20.0)));
    assert_eq!(tour.position_at(ms(106)), Some((11.5, 20.0)));
    // Never nowhere.
    for time_ms in [i64::MIN, -years * 1000, 0, ms(112), i64::MAX] {
        assert!(tour.position_at(time_ms).is_some(), "{time_ms}");
    }
}

#[test]
fn a_position_is_the_one_a_photo_from_the_disk_gets() {
    let points = [
        (Some(100), 10.0, 20.0),
        (Some(200), 11.0, 22.0),
        (Some(200), 11.5, 22.0),
    ];
    let segment = |(seconds, lat, lon): &(Option<i64>, f64, f64)| {
        let mut point = TrackPoint::new(*lat, *lon);
        point.time_ms = seconds.map(|seconds| seconds * 1000);
        point
    };
    let track = Track {
        name: None,
        activity: None,
        segments: vec![Segment {
            points: points.iter().map(segment).collect(),
            activity: None,
            reason: SegmentReason::default(),
        }],
    };
    for time_ms in [100_000, 133_000, 200_000] {
        let wanted = crate::photos::position_at(&track, time_ms);
        assert_eq!(path(&[&points]).position_at(time_ms), wanted);
    }
}

#[test]
fn a_tour_without_times_has_no_span() {
    let tour = path(&[&[(None, 1.0, 1.0), (None, 1.0, 2.0)]]);
    assert_eq!(tour.span(), None);
    assert_eq!(tour.position_at(0), None);
    assert_eq!(tour.section_at(0), None);
    assert!(tour.is_near(1.0, 1.5, 10.0));
}

const GPX: &str = r#"<gpx version="1.1" creator="t"><trk><name>Seeweg</name>
    <type>hiking</type><trkseg>
    <trkpt lat="50.0" lon="10.0"><time>2024-05-01T10:00:00Z</time></trkpt>
    <trkpt lat="50.1" lon="10.0"><time>2024-05-01T11:00:00Z</time></trkpt>
    </trkseg></trk></gpx>"#;

#[test]
fn points_not_fetched_yet_have_no_span() {
    let (app, dir) = new_app("fetched");
    let user = Uuid::from_u128(0xa1);
    let account = AccountRow {
        user_id: user,
        login: "emma".into(),
        display: "Emma".into(),
        server: "http://192.0.2.1:8080".into(),
        device_id: Uuid::from_u128(0xd1),
        token: None,
        verifier: None,
        cursor: 0,
        added_at: 1,
        last_login_at: None,
        last_sync_at: None,
        sync_level: 1,
    };
    app.shared.inner().storage.save_account(&account).unwrap();
    crate::testing::open_account(&app, user).unwrap();
    let id = app.import_gpx(GPX, None).unwrap()[0].id;
    let (begin, end) = app.tour_path(id).unwrap().span().unwrap();
    assert_eq!(end - begin, 3_600_000);

    let row = SyncFile {
        item: id,
        role: ROLE_POINTS.to_owned(),
        sha256: [1; 32],
        size: 1,
        held: false,
        at_server: true,
        wanted: 1,
        failed: false,
    };
    app.shared.inner().storage.put_sync_file(&row).unwrap();
    let path = app.tour_path(id).unwrap();
    assert_eq!(path.span(), None);
    assert_eq!(path.position_at(begin), None);
    assert!(!path.is_near(50.0, 10.0, 1000.0));

    // Nor is a tour that is not there.
    let gone = app.tour_path(Uuid::from_u128(5)).err();
    let not_found = AppError::Storage(StorageError::NotFound(Uuid::from_u128(5)));
    assert_eq!(gone.unwrap().to_string(), not_found.to_string());
    drop(app);
    std::fs::remove_dir_all(&dir).unwrap();
}

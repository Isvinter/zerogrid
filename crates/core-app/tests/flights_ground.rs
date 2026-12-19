//! The ground elevation below the points of a flight.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};

use common::{app_with_mini, open, temp_dir};
use core_app::{App, FlightImport, FlightMode};
use core_maps::RegionStore;
use uuid::Uuid;

fn import_sylvenstein(app: &App) -> Uuid {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/flights-map/sylvenstein.igc");
    match app.import_flight(&path, FlightMode::Default).unwrap() {
        FlightImport::Imported { flight } => flight,
        other => panic!("{other:?}"),
    }
}

fn profile_len(app: &App, id: Uuid) -> usize {
    app.track_detail(id).unwrap().flight.unwrap().profile.len()
}

#[test]
fn ground_follows_the_profile() {
    let (app, dir) = app_with_mini("ground-follows");
    let id = import_sylvenstein(&app);
    let profile = app.track_detail(id).unwrap().flight.unwrap().profile;
    let store = RegionStore::open(&dir.join("regions")).unwrap();

    let ground = app.flight_ground(id).unwrap();

    assert!(!profile.is_empty());
    assert_eq!(ground.len(), profile.len());
    assert!(ground.iter().any(Option::is_some));
    for (point, value) in profile.iter().zip(&ground) {
        let expected = store
            .elevation(point.lat, point.lon)
            .unwrap()
            .map(f64::from);
        assert_eq!(*value, expected);
    }
}

#[test]
fn no_region_no_ground() {
    let dir: PathBuf = temp_dir("ground-none");
    let app = open(&dir);
    let id = import_sylvenstein(&app);

    let ground = app.flight_ground(id).unwrap();

    assert_eq!(ground.len(), profile_len(&app, id));
    assert!(!ground.is_empty());
    assert!(ground.iter().all(Option::is_none));
}

#[test]
fn a_tour_has_no_ground() {
    let (app, _) = app_with_mini("ground-tour");
    let gpx = r#"<?xml version="1.0"?><gpx version="1.1" creator="t" xmlns="http://www.topografix.com/GPX/1/1"><trk><type>hike</type><trkseg><trkpt lat="47.57" lon="11.55"><time>2026-11-14T13:00:00Z</time></trkpt><trkpt lat="47.571" lon="11.55"><time>2026-11-14T13:01:00Z</time></trkpt></trkseg></trk></gpx>"#;
    let tour = app
        .import_gpx(gpx, Some(core_track::Activity::Hike))
        .unwrap()[0]
        .id;

    assert!(app.flight_ground(tour).unwrap().is_empty());
}

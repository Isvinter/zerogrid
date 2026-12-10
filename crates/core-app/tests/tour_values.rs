//! The pass that brings the stored values of tours up to date
//! (`App::refresh_tour_values`), and the refusal to change the activity of a
//! tour whose points are not on the device.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;

use common::sync::World;
use common::{app_with_ramp, open, position, ramp_routing_dir, temp_dir};
use core_app::{App, AppError, MediaInput, ValuesRefresh};
use core_gpx::{GpxDocument, write_gpx};
use core_storage::{HandTime, MediaKind, MediaSource, Storage, TrackRecord};
use core_sync::items::ROLE_POINTS;
use core_track::{Activity, Segment, Track, TrackPoint, tour_values};
use rusqlite::types::Value;
use uuid::Uuid;

/// A hike outside of every terrain model.
const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Imported</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><ele>500</ele><time>2026-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><ele>510</ele><time>2026-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

/// Two sections along the elevation ramp (hike, then bike) whose receiver
/// reports noisy elevations.
fn ramp_track() -> Track {
    let point = |i: i32| {
        let at = position(10.0 + f64::from(i) / 10.0, 32.0);
        TrackPoint {
            lat: at.lat,
            lon: at.lon,
            ele: Some(500.0 + if (i / 20) % 2 == 0 { 0.0 } else { 12.0 }),
            time_ms: Some(1_700_000_000_000 + i64::from(i) * 8000),
            h_accuracy_m: None,
            speed_mps: None,
        }
    };
    Track {
        name: Some("Ramp".into()),
        activity: Some(Activity::Hike),
        segments: vec![
            Segment {
                points: (0..=200).map(point).collect(),
                ..Default::default()
            },
            Segment {
                points: (201..=400).map(point).collect(),
                activity: Some(Activity::Bike),
                ..Default::default()
            },
        ],
    }
}

fn import_ramp_tour(app: &App) -> TrackRecord {
    let xml = write_gpx(&GpxDocument {
        name: None,
        waypoints: Vec::new(),
        tracks: vec![ramp_track()],
    })
    .unwrap();
    app.import_gpx(&xml, None).unwrap().remove(0)
}

fn import_outside(app: &App) -> TrackRecord {
    app.import_gpx(GPX, None).unwrap().remove(0)
}

fn record(app: &App, id: Uuid) -> TrackRecord {
    app.track_detail(id).unwrap().record
}

/// The database of the app in `dir` without accounts, seen from outside.
fn storage(dir: &Path) -> Storage {
    Storage::open(&dir.join("app.sqlite")).unwrap()
}

fn execute(dir: &Path, sql: &str, id: Uuid) {
    let conn = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    assert_eq!(conn.execute(sql, [id]).unwrap(), 1, "{sql}");
}

/// Every row `sql` selects, all columns.
fn rows(dir: &Path, sql: &str) -> Vec<Vec<Value>> {
    let conn = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    let mut stmt = conn.prepare(sql).unwrap();
    let columns = stmt.column_count();
    let rows = stmt
        .query_map([], |row| {
            (0..columns)
                .map(|i| row.get::<_, Value>(i))
                .collect::<Result<Vec<_>, _>>()
        })
        .unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

/// Everything stored of the tours but their values, the mark and the change stamps.
fn all_but_the_values(dir: &Path) -> Vec<Vec<Vec<Value>>> {
    let conn = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    let mut stmt = conn
        .prepare("SELECT name FROM pragma_table_info('tracks')")
        .unwrap();
    let names = stmt.query_map([], |row| row.get::<_, String>(0)).unwrap();
    let kept: Vec<String> = names
        .map(Result::unwrap)
        .filter(|name| {
            ![
                "stats_json",
                "sections_json",
                "sections_checked",
                "rev",
                "updated_at",
            ]
            .contains(&name.as_str())
        })
        .collect();
    assert!(kept.contains(&"activity".to_string()));
    vec![
        rows(
            dir,
            &format!("SELECT {} FROM tracks ORDER BY id", kept.join(", ")),
        ),
        rows(dir, "SELECT * FROM track_segments ORDER BY id"),
        rows(dir, "SELECT * FROM track_points ORDER BY segment_id, seq"),
        rows(dir, "SELECT * FROM track_media ORDER BY id"),
    ]
}

/// Copies the region of the ramp into the regions folder of `dir`.
fn install_ramp_region(dir: &Path) {
    let source = ramp_routing_dir(&format!(
        "{}-source",
        dir.file_name().unwrap().to_string_lossy()
    ))
    .join("regions/ramp");
    let target = dir.join("regions/ramp");
    std::fs::create_dir_all(&target).unwrap();
    for entry in std::fs::read_dir(&source).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), target.join(entry.file_name())).unwrap();
    }
}

#[test]
fn old_tours_get_values_and_fresh_stats() {
    let dir = temp_dir("values-old");
    let app = open(&dir);
    let id = import_outside(&app).id;
    execute(
        &dir,
        "UPDATE tracks SET sections_json = NULL, sections_checked = NULL,
         stats_json = json_set(stats_json, '$.distance_m', 12345.0) WHERE id = ?1",
        id,
    );
    assert_eq!(record(&app, id).sections, None);
    assert_eq!(record(&app, id).stats.unwrap().distance_m, 12345.0);

    let done = app.refresh_tour_values().unwrap();

    assert_eq!(done.recomputed, 1, "{done:?}");
    assert_eq!(done.waiting, 0);
    let fresh = tour_values(&storage(&dir).load_track(id).unwrap());
    let after = record(&app, id);
    assert_eq!(after.stats, Some(fresh.stats));
    assert_eq!(after.sections, Some(fresh.sections));
}

#[test]
fn a_second_run_writes_nothing() {
    let dir = temp_dir("values-second");
    let app = open(&dir);
    let ids = [import_outside(&app).id, import_ramp_tour(&app).id];
    execute(
        &dir,
        "UPDATE tracks SET sections_json = NULL WHERE id = ?1",
        ids[0],
    );
    app.refresh_tour_values().unwrap();
    let revs = |app: &App| ids.map(|id| record(app, id).rev);
    let before = revs(&app);

    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
    assert_eq!(revs(&app), before);

    // The mark holds after a restart, too.
    drop(app);
    let app = open(&dir);
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
    assert_eq!(revs(&app), before);
}

#[test]
fn received_values_that_fit_are_only_marked() {
    let dir = temp_dir("values-marked");
    let app = open(&dir);
    let id = import_outside(&app).id;
    // As a round leaves a tour it took: the values of the sender, no mark.
    execute(
        &dir,
        "UPDATE tracks SET sections_checked = NULL WHERE id = ?1",
        id,
    );
    let before = record(&app, id);
    assert!(before.sections.is_some());

    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());

    let after = record(&app, id);
    assert_eq!(after.rev, before.rev);
    assert_eq!(after.updated_at_ms, before.updated_at_ms);
    // Checked: the mark was set without a change of the tour.
    let marks = rows(&dir, "SELECT sections_checked FROM tracks");
    assert!(marks.iter().all(|row| row[0] != Value::Null), "{marks:?}");
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
}

#[test]
fn terrain_is_filled_where_the_model_covers_the_tour() {
    let app = app_with_ramp("values-terrain");
    let covered = import_ramp_tour(&app).id;
    let outside = import_outside(&app).id;
    assert!(
        record(&app, covered).sections.unwrap().sections[0]
            .dem_ascent_m
            .is_none()
    );

    let done = app.refresh_tour_values().unwrap();

    assert_eq!(
        done,
        ValuesRefresh {
            recomputed: 0,
            terrain: 1,
            waiting: 0
        }
    );
    let detail = app.track_detail(covered).unwrap();
    let sections = detail.record.sections.clone().unwrap().sections;
    assert_eq!(sections.len(), 2);
    for (stored, shown) in sections.iter().zip(&detail.sections) {
        assert_eq!(stored.dem_ascent_m, Some(shown.stats.ascent_m));
        assert_eq!(stored.dem_descent_m, Some(shown.stats.descent_m));
    }
    let first = sections[0].dem_ascent_m.unwrap();
    assert!(first > 30.0 && first < 50.0, "{first}");
    let none = record(&app, outside).sections.unwrap();
    assert!(none.sections.iter().all(|s| s.dem_ascent_m.is_none()));

    let revs = [record(&app, covered).rev, record(&app, outside).rev];
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
    assert_eq!([record(&app, covered).rev, record(&app, outside).rev], revs);
}

#[test]
fn terrain_already_there_stays() {
    let dir = ramp_routing_dir("values-terrain-stays");
    let app = open(&dir);
    let id = import_ramp_tour(&app).id;
    // The values of another device whose terrain model says otherwise.
    let mut values = tour_values(&ramp_track());
    for section in &mut values.sections.sections {
        section.dem_ascent_m = Some(1.0);
        section.dem_descent_m = Some(1.0);
    }
    storage(&dir)
        .set_tour_values(id, &values, 7, 1_800_000_000_000)
        .unwrap();
    let before = record(&app, id);

    let done = app.refresh_tour_values().unwrap();

    assert_eq!(done, ValuesRefresh::default());
    let after = record(&app, id);
    assert_eq!(after.rev, before.rev);
    for section in after.sections.unwrap().sections {
        assert_eq!(section.dem_ascent_m, Some(1.0));
        assert_eq!(section.dem_descent_m, Some(1.0));
    }
}

#[test]
fn nothing_but_the_values_changes() {
    let dir = ramp_routing_dir("values-nothing-else");
    let app = open(&dir);
    let ids = [import_ramp_tour(&app).id, import_outside(&app).id];
    app.add_track_media(
        ids[0],
        Some(1),
        MediaInput {
            kind: MediaKind::Text,
            source: MediaSource::Typed,
            file: None,
            text: Some("Oben".into()),
            time_ms: None,
            lat: None,
            lon: None,
        },
    )
    .unwrap();
    for id in ids {
        execute(
            &dir,
            "UPDATE tracks SET sections_json = NULL, stats_json = NULL WHERE id = ?1",
            id,
        );
    }
    let before = all_but_the_values(&dir);

    let done = app.refresh_tour_values().unwrap();

    assert_eq!(done.recomputed, 2, "{done:?}");
    assert_eq!(done.terrain, 1, "{done:?}");
    assert_eq!(all_but_the_values(&dir), before);
}

#[test]
fn flights_are_left_alone() {
    let dir = temp_dir("values-flights");
    let app = open(&dir);
    let flight = app
        .add_flight(HandTime {
            date: "2026-11-08".into(),
            start_ms: None,
            duration_s: None,
        })
        .unwrap();
    execute(
        &dir,
        "UPDATE tracks SET sections_json = NULL WHERE id = ?1",
        flight,
    );
    let before = rows(&dir, "SELECT * FROM tracks");

    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
    assert_eq!(rows(&dir, "SELECT * FROM tracks"), before);
}

/// A Trail that holds a tour of Base without its points: the server lost them.
fn tour_without_points(name: &str) -> (World, Uuid) {
    let world = World::new(name);
    let id = world.b.import_gpx(GPX, None).unwrap()[0].id;
    world.round(&world.b);
    let item = world.server_item(id).unwrap();
    let points = item.files.iter().find(|f| f.role == ROLE_POINTS).unwrap();
    std::fs::remove_file(world.stored(points)).unwrap();
    assert_eq!(world.round(&world.a).failed_files, 1);
    assert!(!world.a.track_detail(id).unwrap().points_here);
    (world, id)
}

#[test]
fn tours_without_points_wait() {
    let (world, id) = tour_without_points("values-waiting");
    // Without the values of the sender, as from an older one.
    execute(
        &world.a_dir(),
        "UPDATE tracks SET sections_json = NULL WHERE id = ?1",
        id,
    );
    let before = record(&world.a, id);

    let done = world.a.refresh_tour_values().unwrap();

    assert_eq!(
        done,
        ValuesRefresh {
            recomputed: 0,
            terrain: 0,
            waiting: 1
        }
    );
    assert_eq!(record(&world.a, id), before);
    assert_eq!(world.a.refresh_tour_values().unwrap().waiting, 1);
}

#[test]
fn changing_the_activity_without_points_is_refused() {
    let (world, id) = tour_without_points("values-refused");
    let before = record(&world.a, id);

    assert!(matches!(
        world.a.set_track_activity(id, Activity::Bike),
        Err(AppError::NotFetchedYet)
    ));
    assert!(matches!(
        world.a.set_section_activity(id, 0, Activity::Bike),
        Err(AppError::NotFetchedYet)
    ));
    assert!(matches!(
        world.a.retag_activity(Activity::Hike, Activity::Bike, true),
        Err(AppError::NotFetchedYet)
    ));

    assert_eq!(record(&world.a, id), before);
}

#[test]
fn a_new_region_makes_tours_checkable_again() {
    let dir = temp_dir("values-new-region");
    let app = open(&dir);
    let id = import_ramp_tour(&app).id;
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
    assert!(
        record(&app, id).sections.unwrap().sections[0]
            .dem_ascent_m
            .is_none()
    );
    drop(app);

    install_ramp_region(&dir);
    let app = open(&dir);
    let done = app.refresh_tour_values().unwrap();

    assert_eq!(done.terrain, 1, "{done:?}");
    assert!(
        record(&app, id).sections.unwrap().sections[0]
            .dem_ascent_m
            .is_some()
    );

    // Switching the region off and on changes what the device knows, too.
    app.set_region_enabled("ramp", false).unwrap();
    let rev = record(&app, id).rev;
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
    assert_eq!(record(&app, id).rev, rev);
    let marks = rows(&dir, "SELECT sections_checked FROM tracks");
    app.set_region_enabled("ramp", true).unwrap();
    app.refresh_tour_values().unwrap();
    assert_ne!(rows(&dir, "SELECT sections_checked FROM tracks"), marks);
}

#[test]
fn values_of_old_rules_are_computed_anew_without_terrain_here() {
    let dir = temp_dir("values-old-rules");
    let app = open(&dir);
    let id = import_ramp_tour(&app).id;
    // Under older rules, with terrain values of a device that has the model.
    let mut values = tour_values(&ramp_track());
    values.sections.v = 0;
    values
        .sections
        .set_terrain(&[Default::default(), Default::default()]);
    storage(&dir)
        .set_tour_values(id, &values, 7, 1_800_000_000_000)
        .unwrap();

    let done = app.refresh_tour_values().unwrap();

    assert_eq!(done.recomputed, 1, "{done:?}");
    let sections = record(&app, id).sections.unwrap();
    let stored = storage(&dir).load_track(id).unwrap();
    assert_eq!(sections, tour_values(&stored).sections);
    assert!(sections.sections.iter().all(|s| s.dem_ascent_m.is_none()));
}

#[test]
fn a_damaged_tour_waits_and_the_others_go_on() {
    let dir = temp_dir("values-damaged");
    let app = open(&dir);
    let damaged = import_outside(&app).id;
    let fine = import_outside(&app).id;
    for id in [damaged, fine] {
        execute(
            &dir,
            "UPDATE tracks SET sections_json = NULL WHERE id = ?1",
            id,
        );
    }
    execute(
        &dir,
        "UPDATE tracks SET activity = 'unknown' WHERE id = ?1",
        damaged,
    );

    let done = app.refresh_tour_values().unwrap();

    assert_eq!(
        done,
        ValuesRefresh {
            recomputed: 1,
            terrain: 0,
            waiting: 1
        }
    );
    assert!(record(&app, fine).sections.is_some());
}

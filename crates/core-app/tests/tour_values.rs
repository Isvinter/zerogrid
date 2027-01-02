//! The pass that brings the stored values of tours up to date
//! (`App::refresh_tour_values`), and the refusal to change the activity of a
//! tour whose points are not on the device.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;

use common::sync::{World, quiet};
use common::{app_with_ramp, open, position, ramp_routing_dir, temp_dir};
use core_app::{App, AppError, MediaInput, ValuesRefresh};
use core_gpx::{GpxDocument, write_gpx};
use core_storage::{HandTime, MediaKind, MediaSource, Storage, TrackRecord};
use core_sync::items::{PushOutcome, ROLE_POINTS};
use core_track::{
    Activity, SECTION_RULES_VERSION, Segment, StatsParams, TourValues, Track, TrackPoint,
    section_blocks, tour_values,
};
use rusqlite::types::Value;
use serde_json::json;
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
            upgraded: 0,
            terrain: 1,
            waiting: 0,
            failed: 0,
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
        section.dem_energy = section.energy;
        assert!(section.dem_energy.is_some());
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
        assert_eq!(section.dem_energy, section.energy);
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
    assert!(!app.has_values_coming(flight).unwrap());
    execute(
        &dir,
        "UPDATE tracks SET sections_json = NULL WHERE id = ?1",
        flight,
    );
    let before = rows(&dir, "SELECT * FROM tracks");
    assert!(!app.has_values_coming(flight).unwrap());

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
    assert!(!world.a.has_values_coming(id).unwrap());

    let done = world.a.refresh_tour_values().unwrap();

    assert_eq!(
        done,
        ValuesRefresh {
            recomputed: 0,
            upgraded: 0,
            terrain: 0,
            waiting: 1,
            failed: 0,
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
fn values_of_old_rules_that_do_not_fit_are_computed_anew_without_terrain_here() {
    let dir = temp_dir("values-old-rules");
    let app = open(&dir);
    let id = import_ramp_tour(&app).id;
    // Under older rules, with terrain values of a device that has the model,
    // but one section short: they cannot be completed.
    let mut values = tour_values(&ramp_track());
    values.sections.v = 1;
    assert!(
        values
            .sections
            .set_terrain(&[Default::default(), Default::default()], &[None, None])
    );
    values.sections.sections.pop();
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

    assert!(!app.has_values_coming(damaged).unwrap());

    let done = app.refresh_tour_values().unwrap();

    assert_eq!(
        done,
        ValuesRefresh {
            recomputed: 1,
            upgraded: 0,
            terrain: 0,
            waiting: 1,
            failed: 0,
        }
    );
    assert!(record(&app, fine).sections.is_some());
}

/// What is promised is what the refresh does then; no promise for what no refresh ever does.
#[test]
fn it_is_known_which_tours_get_values() {
    let dir = temp_dir("values-coming");
    let app = open(&dir);
    let lose = "UPDATE tracks SET sections_json = NULL WHERE id = ?1";
    let tour = import_outside(&app).id;
    execute(&dir, lose, tour);
    assert!(app.has_values_coming(tour).unwrap());
    app.refresh_tour_values().unwrap();
    assert!(record(&app, tour).sections.is_some());
    // Also if they came just now: who asks has not seen them yet.
    assert!(app.has_values_coming(tour).unwrap());

    // Elevations no sum of which is a number. It is stored all the same.
    let wild = GPX.replace("500", "1e308").replace("510", "-1e308");
    app.import_gpx(&wild, None).unwrap_err();
    let ids = storage(&dir).finished_tours().unwrap();
    let wild = ids.into_iter().find(|id| *id != tour).unwrap();
    execute(
        &dir,
        "UPDATE tracks SET sections_json = NULL,
             stats_json = (SELECT stats_json FROM tracks WHERE id <> ?1) WHERE id = ?1",
        wild,
    );
    for _ in 0..2 {
        assert!(!app.has_values_coming(wild).unwrap());
        assert_eq!(app.refresh_tour_values().unwrap().waiting, 1);
        assert!(record(&app, wild).sections.is_none());
    }

    // Checked, and nothing says that it is to be done once more.
    execute(
        &dir,
        "UPDATE tracks SET sections_json = replace(sections_json, '[{', '[{},{') WHERE id = ?1",
        tour,
    );
    assert_eq!(app.refresh_tour_values().unwrap().recomputed, 0);
    assert!(!app.has_values_coming(tour).unwrap());
    assert!(!app.has_values_coming(Uuid::nil()).unwrap());
}

/// Its values are there, but who asks could not read its points, and no refresh mends that.
#[test]
fn a_tour_that_cannot_be_read_has_no_values_coming() {
    let dir = temp_dir("values-unreadable");
    let app = open(&dir);
    let tour = import_outside(&app).id;
    app.refresh_tour_values().unwrap();
    let change = |sql: &str| {
        let conn = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
        conn.pragma_update(None, "foreign_keys", false).unwrap();
        assert_eq!(conn.execute(sql, [tour]).unwrap(), 1, "{sql}");
    };
    assert!(app.has_values_coming(tour).unwrap());
    change("UPDATE track_segments SET id = CAST(id || x'00' AS BLOB) WHERE track_id = ?1");
    assert!(!app.has_values_coming(tour).unwrap());
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
    change("UPDATE track_segments SET id = substr(id, 1, 16) WHERE track_id = ?1");
    assert!(app.has_values_coming(tour).unwrap());
}

/// Puts `values` as the section values of the tour `id` at the server, as a
/// newer app would send them.
fn push_values(world: &World, id: Uuid, values: serde_json::Value) {
    let mut item = world.server_item(id).unwrap();
    item.updated_at_ms += 1_000;
    item.data["values"] = values;
    let outcomes = world.client().push(&[item]).unwrap();
    assert!(matches!(outcomes[..], [PushOutcome::Accepted { .. }]));
}

#[test]
fn received_values_of_a_newer_version_are_only_marked() {
    let world = World::new("values-newer");
    let id = import_ramp_tour(&world.a).id;
    world.round(&world.a);
    // Values of newer rules in a shape this build cannot read.
    let newer = json!({
        "v": SECTION_RULES_VERSION + 1,
        "sections": {"by_kind": [{"kind": "glide", "m": 0.1}]},
        "more": true,
    });
    push_values(&world, id, newer.clone());
    world.round(&world.b);
    let stored = |world: &World| {
        let conn = rusqlite::Connection::open(world.b_dir.join("app.sqlite")).unwrap();
        conn.query_row(
            "SELECT sections_json, rev, updated_at, sections_checked FROM tracks WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                ))
            },
        )
        .unwrap()
    };
    let (json, rev, updated, checked) = stored(&world);
    // Stored as received, not left out as unreadable.
    let json = json.expect("the values as received");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap(),
        newer
    );
    assert_eq!(checked, None);
    assert!(world.b.track_detail(id).unwrap().points_here);
    assert!(!world.b.has_values_coming(id).unwrap());

    // Base has the terrain of the tour, but neither computes nor completes them.
    assert_eq!(
        world.b.refresh_tour_values().unwrap(),
        ValuesRefresh::default()
    );

    let (json_after, rev_after, updated_after, checked) = stored(&world);
    assert_eq!(json_after.as_deref(), Some(json.as_str()));
    assert_eq!((rev_after, updated_after), (rev, updated));
    let checked = checked.expect("marked as checked");
    assert!(
        world
            .b_storage()
            .tours_to_check(checked, SECTION_RULES_VERSION)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        world.b.refresh_tour_values().unwrap(),
        ValuesRefresh::default()
    );
    assert_eq!(world.round(&world.b).pushed, 0);
}

#[test]
fn unsound_values_are_never_written() {
    let dir = ramp_routing_dir("values-unsound");
    let app = open(&dir);
    let id = import_ramp_tour(&app).id;
    // Values of another device with a number that cannot be right, and no
    // terrain values, which the maps here could fill in.
    let mut values = tour_values(&ramp_track());
    values.sections.sections[0].distance_m = -1.0;
    storage(&dir)
        .set_tour_values(id, &values, 7, 1_800_000_000_000)
        .unwrap();
    let stored = "SELECT stats_json, sections_json, rev, updated_at FROM tracks";
    let before = rows(&dir, stored);

    let done = app.refresh_tour_values().unwrap();

    assert_eq!(
        done,
        ValuesRefresh {
            waiting: 1,
            ..ValuesRefresh::default()
        }
    );
    assert_eq!(rows(&dir, stored), before);
    // Checked: not read again until the maps change.
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
}

#[test]
fn unreadable_terrain_is_counted_and_not_read_again() {
    let dir = ramp_routing_dir("values-terrain-unreadable");
    // The elevation tile cannot be decoded.
    let path = dir.join("regions/ramp/dem.pmtiles");
    let mut bytes = std::fs::read(&path).unwrap();
    let png = bytes.windows(4).position(|w| w == b"\x89PNG").unwrap();
    bytes[png + 8..png + 40].fill(0x55);
    std::fs::write(&path, bytes).unwrap();
    let app = open(&dir);
    let ids = [import_ramp_tour(&app).id, import_ramp_tour(&app).id];
    execute(
        &dir,
        "UPDATE tracks SET sections_json = NULL WHERE id = ?1",
        ids[1],
    );

    let done = app.refresh_tour_values().unwrap();

    // The one without values gets them, without terrain values.
    assert_eq!(
        done,
        ValuesRefresh {
            recomputed: 1,
            failed: 2,
            ..ValuesRefresh::default()
        }
    );
    for id in ids {
        let sections = storage(&dir).track(id).unwrap().sections.unwrap();
        assert!(sections.sections.iter().all(|s| s.dem_ascent_m.is_none()));
    }
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
}

/// The values of the tour `id` as an app of rules 1 stored them: no energy
/// blocks, with a distance of its own and terrain values of a device with the
/// model, checked under the stamp 7.
fn store_rules_1_values(dir: &Path, id: Uuid) -> TourValues {
    store_rules_1_values_in(&mut storage(dir), id)
}

/// The same in an opened `storage` (one of an account, say).
fn store_rules_1_values_in(storage: &mut Storage, id: Uuid) -> TourValues {
    let mut values = tour_values(&storage.load_track(id).unwrap());
    values.sections.v = 1;
    values.stats.distance_m += 1000.0;
    for section in &mut values.sections.sections {
        section.distance_m += 500.0;
        section.dem_ascent_m = Some(1.0);
        section.dem_descent_m = Some(2.0);
        section.energy = None;
        section.dem_energy = None;
    }
    storage
        .set_tour_values(id, &values, 7, 1_800_000_000_000)
        .unwrap();
    values
}

/// The stamp the tour `id` was last checked under.
fn checked_mark(dir: &Path, id: Uuid) -> Option<i64> {
    let conn = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    conn.query_row(
        "SELECT sections_checked FROM tracks WHERE id = ?1",
        [id],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn rules_1_tour_is_upgraded_not_recomputed() {
    let dir = temp_dir("values-upgrade");
    let app = open(&dir);
    let id = import_ramp_tour(&app).id;
    let before = store_rules_1_values(&dir, id);

    let done = app.refresh_tour_values().unwrap();

    assert_eq!(
        done,
        ValuesRefresh {
            upgraded: 1,
            ..ValuesRefresh::default()
        }
    );
    let after = record(&app, id);
    assert_eq!(after.stats, Some(before.stats));
    let sections = after.sections.unwrap();
    assert_eq!(sections.v, SECTION_RULES_VERSION);
    let blocks = section_blocks(
        &storage(&dir).load_track(id).unwrap(),
        StatsParams::for_activity,
    );
    assert_eq!(sections.sections.len(), before.sections.sections.len());
    for ((now, then), blocks) in sections
        .sections
        .iter()
        .zip(&before.sections.sections)
        .zip(blocks)
    {
        assert!(now.energy.is_some());
        assert_eq!(now.energy, blocks);
        // Everything else stays as stored, bit for bit.
        assert_eq!(now.distance_m.to_bits(), then.distance_m.to_bits());
        assert_eq!(now.dem_ascent_m.map(f64::to_bits), Some(1f64.to_bits()));
        assert_eq!(now.dem_descent_m.map(f64::to_bits), Some(2f64.to_bits()));
        assert_eq!(now.dem_energy, None);
        let mut rest = now.clone();
        rest.energy = None;
        assert_eq!(&rest, then);
    }
}

#[test]
fn checked_tour_of_rules_1_is_taken_again() {
    let dir = temp_dir("values-rules-1-again");
    let app = open(&dir);
    let id = import_ramp_tour(&app).id;
    store_rules_1_values(&dir, id);
    assert_eq!(checked_mark(&dir, id), Some(7));

    assert_eq!(
        storage(&dir)
            .tours_to_check(7, SECTION_RULES_VERSION)
            .unwrap(),
        [id]
    );
    // Under rules 1 itself it counts as checked.
    assert!(storage(&dir).tours_to_check(7, 1).unwrap().is_empty());

    app.refresh_tour_values().unwrap();
    let stamp = checked_mark(&dir, id).unwrap();
    assert!(
        storage(&dir)
            .tours_to_check(stamp, SECTION_RULES_VERSION)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn second_run_writes_nothing() {
    let dir = ramp_routing_dir("values-upgrade-second");
    let app = open(&dir);
    let ids = [import_ramp_tour(&app).id, import_outside(&app).id];
    for id in ids {
        store_rules_1_values(&dir, id);
    }

    let done = app.refresh_tour_values().unwrap();

    assert_eq!(
        done,
        ValuesRefresh {
            upgraded: 2,
            terrain: 1,
            ..ValuesRefresh::default()
        }
    );
    let revs = |app: &App| ids.map(|id| record(app, id).rev);
    let before = revs(&app);
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
    assert_eq!(revs(&app), before);
    drop(app);
    let app = open(&dir);
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
    assert_eq!(revs(&app), before);
}

#[test]
fn terrain_blocks_are_added_where_terrain_values_exist() {
    let dir = ramp_routing_dir("values-terrain-blocks");
    let app = open(&dir);
    let id = import_ramp_tour(&app).id;
    // Rules 2, with the terrain values of another device but no terrain blocks.
    let mut values = tour_values(&storage(&dir).load_track(id).unwrap());
    for section in &mut values.sections.sections {
        section.dem_ascent_m = Some(1.0);
        section.dem_descent_m = Some(2.0);
    }
    storage(&dir)
        .set_tour_values(id, &values, 7, 1_800_000_000_000)
        .unwrap();

    let done = app.refresh_tour_values().unwrap();

    assert_eq!(
        done,
        ValuesRefresh {
            terrain: 1,
            ..ValuesRefresh::default()
        }
    );
    let after = record(&app, id);
    assert_eq!(after.stats, Some(values.stats));
    let sections = after.sections.unwrap();
    assert_eq!(sections.v, SECTION_RULES_VERSION);
    for (now, then) in sections.sections.iter().zip(&values.sections.sections) {
        assert!(now.dem_energy.is_some());
        assert_ne!(now.dem_energy, now.energy);
        assert_eq!(now.dem_ascent_m.map(f64::to_bits), Some(1f64.to_bits()));
        assert_eq!(now.dem_descent_m.map(f64::to_bits), Some(2f64.to_bits()));
        let mut rest = now.clone();
        rest.dem_energy = None;
        assert_eq!(&rest, then);
    }
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
}

#[test]
fn section_without_blocks_is_not_rewritten_forever() {
    let dir = ramp_routing_dir("values-no-blocks");
    let app = open(&dir);
    // The bike section has no times: no energy blocks, by receiver or terrain.
    let mut track = ramp_track();
    for point in &mut track.segments[1].points {
        point.time_ms = None;
    }
    let xml = write_gpx(&GpxDocument {
        name: None,
        waypoints: Vec::new(),
        tracks: vec![track],
    })
    .unwrap();
    let id = app.import_gpx(&xml, None).unwrap().remove(0).id;
    assert_eq!(app.refresh_tour_values().unwrap().terrain, 1);
    let sections = record(&app, id).sections.unwrap();
    assert!(sections.lacks_terrain_energy());
    assert!(sections.sections[0].dem_energy.is_some());
    assert_eq!(sections.sections[1].dem_energy, None);
    let before = record(&app, id);

    // Checked again, as after a round that took the tour.
    execute(
        &dir,
        "UPDATE tracks SET sections_checked = NULL WHERE id = ?1",
        id,
    );
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());

    assert_eq!(record(&app, id), before);
    let stamp = checked_mark(&dir, id).expect("marked as checked");
    assert!(
        storage(&dir)
            .tours_to_check(stamp, SECTION_RULES_VERSION)
            .unwrap()
            .is_empty()
    );
    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());
    assert_eq!(record(&app, id), before);
}

#[test]
fn tour_of_newer_rules_stays() {
    let dir = ramp_routing_dir("values-rules-3");
    let app = open(&dir);
    let id = import_ramp_tour(&app).id;
    // Values of rules 3, without terrain values and blocks, not checked yet.
    execute(
        &dir,
        &format!(
            "UPDATE tracks SET sections_json = json_set(sections_json, '$.v', {}),
             sections_checked = NULL WHERE id = ?1",
            SECTION_RULES_VERSION + 1
        ),
        id,
    );
    let stored = "SELECT stats_json, sections_json, rev, updated_at FROM tracks";
    let before = rows(&dir, stored);

    assert_eq!(app.refresh_tour_values().unwrap(), ValuesRefresh::default());

    assert_eq!(rows(&dir, stored), before);
    let stamp = checked_mark(&dir, id).expect("marked as checked");
    assert!(
        storage(&dir)
            .tours_to_check(stamp, SECTION_RULES_VERSION)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn tour_arriving_by_sync_without_terrain_blocks_gets_them() {
    let world = World::new("values-sync-blocks");
    // Base has the terrain model of the ramp.
    let id = import_ramp_tour(&world.b).id;
    assert_eq!(world.b.refresh_tour_values().unwrap().terrain, 1);
    world.round(&world.b);
    let stamp = checked_mark(&world.b_dir, id).expect("marked as checked");
    assert!(
        world
            .b_storage()
            .tours_to_check(stamp, SECTION_RULES_VERSION)
            .unwrap()
            .is_empty()
    );
    let terrain = world.b_storage().track(id).unwrap().sections.unwrap();
    assert!(terrain.sections.iter().all(|s| s.dem_energy.is_some()));

    // Another device sends the values with the terrain values but without
    // their blocks, as one of rules 1 that has the model would after the upgrade.
    let mut values = world.server_item(id).unwrap().data["values"].clone();
    for section in values["sections"].as_array_mut().unwrap() {
        section.as_object_mut().unwrap().remove("dem_energy");
    }
    push_values(&world, id, values);
    world.round(&world.b);
    let received = world.b_storage().track(id).unwrap().sections.unwrap();
    assert!(received.lacks_terrain_energy());
    assert_eq!(
        world
            .b_storage()
            .tours_to_check(stamp, SECTION_RULES_VERSION)
            .unwrap(),
        [id]
    );

    let done = world.b.refresh_tour_values().unwrap();

    assert_eq!(
        done,
        ValuesRefresh {
            terrain: 1,
            ..ValuesRefresh::default()
        }
    );
    assert_eq!(world.b_storage().track(id).unwrap().sections, Some(terrain));
}

/// Two devices both bring the same old tour to rules 2 on their own: the
/// round that follows asks nobody anything, leaves no problem behind, keeps
/// name and sport, and settles.
#[test]
fn two_devices_upgrading_the_same_tour_settle_without_problems() {
    let world = World::new("values-upgrade-both");
    let id = import_ramp_tour(&world.b).id;
    world.round(&world.b);
    world.round(&world.a);
    let name = record(&world.b, id).name;
    let activity = record(&world.b, id).activity;
    assert_eq!(record(&world.a, id).activity, activity);

    store_rules_1_values_in(&mut world.a_storage(), id);
    store_rules_1_values_in(&mut world.b_storage(), id);
    world.a.refresh_tour_values().unwrap();
    world.b.refresh_tour_values().unwrap();
    for _ in 0..3 {
        world.round(&world.a);
        world.round(&world.b);
    }

    for (app, dir) in [(&world.a, world.a_dir()), (&world.b, world.b_dir.clone())] {
        assert_eq!(World::problems(&dir, id), Vec::<String>::new());
        let tour = record(app, id);
        assert_eq!(tour.name, name);
        assert_eq!(tour.activity, activity);
        assert_eq!(tour.sections.unwrap().v, SECTION_RULES_VERSION);
    }
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
    assert_eq!(record(&world.a, id).stats, record(&world.b, id).stats);
}
